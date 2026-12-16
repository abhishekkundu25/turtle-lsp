//! JSON with spans: the tree the JSON-LD stages read. Every value, object
//! key and bracket keeps its byte span, so each triple and each diagnostic
//! can point at the text that produced it.
//!
//! The parser is fault-tolerant: it reports `json-syntax` errors, recovers
//! at commas, colons and brackets, and still returns the values it could
//! read. A value it could not read is [`Value::Invalid`], so a key with a
//! broken value keeps its span.
//!
//! Recovery, in short:
//! - a missing `,` is reported at the token that should follow it, and that
//!   token starts the next member or item;
//! - a trailing `,` is reported at the comma; a missing value at the token
//!   found instead, with an empty [`Value::Invalid`] in its place;
//! - an unclosed `{` or `[` is reported at the bracket itself; a closing
//!   bracket of the wrong kind closes the inner container when an enclosing
//!   one matches it, and is skipped otherwise;
//! - an unclosed string ends at the end of its line;
//! - anything after the top-level value is one error.
//!
//! Nesting is limited to [`MAX_DEPTH`] (deeper values are skipped without
//! recursion), and a document stops being checked after [`MAX_ERRORS`]
//! errors. Spans are byte offsets, as everywhere in the crate.
//!
//! What is an error and what is only a warning:
//! - **Errors** ([`JsonDoc::errors`], code `json-syntax`) are text that is
//!   not JSON. Consumers that need valid JSON (a remote context, an
//!   `rdf:JSON` literal) refuse a document with any.
//! - **Warnings** ([`JsonDoc::warnings`]) are valid JSON that is almost
//!   certainly not what its author meant, or that a reader may not take
//!   as written. They never make a document invalid:
//!   - `json-lone-surrogate`: a `\uD800`..`\uDFFF` escape with no partner.
//!     RFC 8259 allows it and other JSON-LD processors accept it, but a Rust
//!     string cannot hold it, so it is read as U+FFFD;
//!   - `json-duplicate-key`, at the *earlier* key of each pair: JSON-LD
//!     reads an object as a map, so only the last member of a key counts
//!     (see [`Object::get`]). Every earlier one is reported, so a key
//!     written three times has two warnings.
//!
//!   The number of warnings is capped at [`MAX_ERRORS`] too, without a
//!   message.
//! - A leading byte order mark is skipped by the parser and kept by the
//!   formatter ([`super::format`]).
//! - Past [`MAX_ERRORS`] errors, one more error says so. It is empty and
//!   sits at the end of the reported range (after the last error and the
//!   text read so far), so it sorts after every other error and points at
//!   where the checking stopped.

use crate::syntax::{Severity, Span, SyntaxError};
use std::borrow::Cow;
use std::fmt::Write as _;

/// A parsed JSON document.
#[derive(Clone, Debug, Default)]
pub struct JsonDoc {
    /// The top-level value; `None` for an empty (or whitespace-only) text.
    pub root: Option<Json>,
    /// `json-syntax` errors, in text order. Text that is not JSON.
    pub errors: Vec<SyntaxError>,
    /// Warnings about valid JSON (`json-lone-surrogate`,
    /// `json-duplicate-key`), in text order; see the module doc.
    pub(crate) warnings: Vec<SyntaxError>,
}

/// A JSON value and where it is written.
#[derive(Clone, Debug, PartialEq)]
pub struct Json {
    pub value: Value,
    /// The whole value: a string with its quotes, an object or array from
    /// its opening bracket to its closing one (or to its last member when
    /// unclosed).
    pub(crate) span: Span,
    /// A string's text without its quotes (an unclosed string has only the
    /// opening one); any other value's span.
    pub(crate) inner: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    /// The number as written (`1`, `-0.5`, `1e3`): JSON-LD tells integers
    /// from doubles by the value, and the lexical form keeps every digit.
    Number(Box<str>),
    /// The string with its escapes decoded.
    String(Box<str>),
    Array(Array),
    Object(Object),
    /// What could not be read as a value (a missing value after `:`, a stray
    /// word); its span covers the skipped text and may be empty.
    Invalid,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Array {
    pub items: Vec<Json>,
    /// The `[`.
    pub(crate) open: Span,
    /// The `]`; `None` when the array is unclosed.
    pub(crate) close: Option<Span>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    /// Members in text order, duplicates included.
    pub members: Vec<Member>,
    /// Whether two members have the same key, as the parser found.
    pub(crate) duplicates: bool,
    /// The `{`.
    pub(crate) open: Span,
    /// The `}`; `None` when the object is unclosed.
    pub(crate) close: Option<Span>,
}

/// A `"key": value` pair.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    /// The key with its escapes decoded.
    pub key: Box<str>,
    /// The key with its quotes.
    pub(crate) key_span: Span,
    /// The key without its quotes, as [`Json::inner`].
    pub(crate) key_inner: Span,
    pub value: Json,
}

impl Object {
    /// The member for `key`; with duplicate keys, the last one (JSON-LD
    /// processors read objects as maps).
    pub(crate) fn get(&self, key: &str) -> Option<&Member> {
        self.members.iter().rev().find(|m| &*m.key == key)
    }

    /// The members as a map reads them, in text order: with duplicate keys,
    /// only the last one. Linear in the member count; without a duplicate
    /// key it allocates nothing.
    pub(crate) fn entries(&self) -> impl Iterator<Item = &Member> + Clone {
        let last = self.duplicates.then(|| last_per_key(&self.members));
        self.members
            .iter()
            .enumerate()
            .filter(move |(i, _)| last.as_ref().is_none_or(|last| last[*i]))
            .map(|(_, m)| m)
    }
}

/// Whether two of `members` have the same key. Allocates nothing for up to
/// 16 members.
fn has_duplicate_key(members: &[Member]) -> bool {
    if members.len() <= 16 {
        return members
            .iter()
            .enumerate()
            .any(|(i, m)| members[i + 1..].iter().any(|later| later.key == m.key));
    }
    last_per_key(members).contains(&false)
}

/// Per member of `members`, whether no later member has its key: the one a
/// map keeps. [`Object::entries`] keeps those, and the parser warns at the
/// others (`json-duplicate-key`). Linear in the member count.
fn last_per_key(members: &[Member]) -> Vec<bool> {
    if members.len() <= 16 {
        return members
            .iter()
            .enumerate()
            .map(|(i, m)| !members[i + 1..].iter().any(|later| later.key == m.key))
            .collect();
    }
    let mut last: rustc_hash::FxHashMap<&str, usize> = rustc_hash::FxHashMap::default();
    for (i, m) in members.iter().enumerate() {
        last.insert(&m.key, i);
    }
    members
        .iter()
        .enumerate()
        .map(|(i, m)| last[&*m.key] == i)
        .collect()
}

impl Json {
    pub(crate) fn as_str(&self) -> Option<&str> {
        match &self.value {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    pub(crate) fn as_object(&self) -> Option<&Object> {
        match &self.value {
            Value::Object(o) => Some(o),
            _ => None,
        }
    }

    #[cfg(test)]
    pub(crate) fn as_array(&self) -> Option<&Array> {
        match &self.value {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }
}

/// How deep objects and arrays may nest. A deeper value is reported and
/// skipped, so no input can overflow the stack.
pub(crate) const MAX_DEPTH: u32 = 256;

/// After this many errors the rest of the document is not checked (and no
/// more warnings are kept).
pub(crate) const MAX_ERRORS: usize = 100;

/// What a [`Token`] is, for highlighting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Colon,
    Comma,
    /// A string, key or value, with its quotes.
    String,
    Number,
    /// `true`, `false` or `null`.
    Literal,
    /// A `//` or `/* */` comment (not JSON, but skipped as space).
    Comment,
    /// A stray word or a malformed number.
    Invalid,
}

/// A lexical token of a JSON text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

/// The tokens of a JSON text, in order, without whitespace. Never fails:
/// anything that is not JSON is a [`TokenKind::Invalid`] token.
pub fn tokens(text: &str) -> Vec<Token> {
    lex(text).map(|l| l.token).collect()
}

/// A [`Token`] and whether it closed: a string with its quote, a block
/// comment with its `*/`. A line comment runs to the end of its line and
/// never closes; other tokens always do.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lexeme {
    pub(crate) token: Token,
    pub(crate) closed: bool,
}

/// [`tokens`] one at a time, with whether each closed, for a scan that
/// stops early.
pub(crate) fn lex(text: &str) -> impl Iterator<Item = Lexeme> + '_ {
    let mut p = Parser::new(text, true);
    std::iter::from_fn(move || {
        let t = p.lex();
        let closed = match t.kind {
            K::Str { closed, .. } | K::Comment { closed } => closed,
            _ => true,
        };
        let kind = match t.kind {
            K::Eof => return None,
            K::LBrace => TokenKind::LBrace,
            K::RBrace => TokenKind::RBrace,
            K::LBracket => TokenKind::LBracket,
            K::RBracket => TokenKind::RBracket,
            K::Colon => TokenKind::Colon,
            K::Comma => TokenKind::Comma,
            K::Str { .. } => TokenKind::String,
            K::Num { valid: true } => TokenKind::Number,
            K::Num { valid: false } | K::Word => TokenKind::Invalid,
            K::True | K::False | K::Null => TokenKind::Literal,
            K::Comment { .. } => TokenKind::Comment,
        };
        Some(Lexeme {
            token: Token {
                kind,
                span: t.span(),
            },
            closed,
        })
    })
}

/// Parse JSON text (RFC 8259) into a tree of spans, with `json-syntax`
/// errors for whatever is not JSON. A leading byte order mark is skipped.
pub fn parse(text: &str) -> JsonDoc {
    parse_with(text, None)
}

/// [`parse`] without the inside of the objects `skip` knows: for the offset
/// of a `{`, it gives where that object ends (after its `}`) when its
/// members need not be read. Such an object is in the tree with no member.
/// The end may be that of a later object, when nothing up to it is read.
/// For a reader of one place of a large text ([`path_to`]) that knows where
/// the objects of an earlier parse of the same text end.
pub(crate) fn parse_skipping(text: &str, skip: &dyn Fn(u32) -> Option<u32>) -> JsonDoc {
    parse_with(text, Some(skip))
}

fn parse_with(text: &str, skip: Option<&dyn Fn(u32) -> Option<u32>>) -> JsonDoc {
    #[cfg(test)]
    parses::COUNT.with(|c| c.set(c.get() + 1));
    let mut p = Parser::new(text, false);
    p.skip = skip;
    let t = p.peek();
    let root = match t.kind {
        K::Eof => None,
        K::RBrace | K::RBracket | K::Comma | K::Colon => {
            let span = Span::new(t.start, trimmed_end(text).max(t.end));
            p.error(
                span,
                format!("Expected a JSON value, found {}", p.describe(t)),
            );
            Some(Json {
                value: Value::Invalid,
                span,
                inner: span,
            })
        }
        _ => {
            let root = p.value();
            let t = p.peek();
            if t.kind != K::Eof {
                let span = Span::new(t.start, trimmed_end(text).max(t.end));
                p.error(span, "Unexpected text after the top-level value");
            }
            Some(root)
        }
    };
    let mut errors = p.errors;
    errors.sort_by_key(|e| e.span.start);
    let mut warnings = p.warnings;
    warnings.sort_by_key(|e| e.span.start);
    JsonDoc {
        root,
        errors,
        warnings,
    }
}

/// Where an offset of a parsed text is, from [`path_to`].
pub(crate) struct Path<'a> {
    /// The objects around the offset, outermost first.
    pub(crate) objects: Vec<&'a Object>,
    /// The members whose values (an object or an array) the offset is
    /// inside, outermost first.
    pub(crate) members: Vec<&'a Member>,
    pub(crate) at: At<'a>,
}

/// What an offset is in, inside the last of [`Path::objects`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum At<'a> {
    /// In the key of this member ([`key_word`]); with no member, where a
    /// key goes: after the `{` or a `,`.
    Key(Option<&'a Member>),
    /// In a scalar: the value of `member`, or (`in_array`) an item of the
    /// array that is its value.
    Value {
        member: &'a Member,
        value: &'a Json,
        in_array: bool,
    },
    Comment,
    /// At no key and in no value: between tokens where no key goes, in text
    /// the parser dropped or did not read, or outside the top-level value.
    Outside,
}

/// Where `offset` is in `text`, whose parse is `doc`: the one answer to
/// "what is the cursor in". It is read from the parser's own members, so
/// half-typed text is read with the parser's recovery (an unquoted key, a
/// member after a missing comma, an unclosed string that ends at its line).
/// An offset at the end of a string or of a bare word is in it.
pub(crate) fn path_to<'a>(doc: &'a JsonDoc, text: &str, offset: u32) -> Path<'a> {
    let mut path = Path {
        objects: Vec::new(),
        members: Vec::new(),
        at: At::Outside,
    };
    // Past the place where the parser stopped (MAX_ERRORS), nothing is read.
    if doc.errors.len() > MAX_ERRORS && doc.errors.last().is_some_and(|e| e.span.start <= offset) {
        return path;
    }
    // An unclosed object or array runs to the end of the one around it.
    let holds = |open: Span, close: Option<Span>| {
        open.start < offset && close.is_none_or(|c| offset <= c.start)
    };
    let inside = |v: &Json| match &v.value {
        Value::Object(o) => holds(o.open, o.close),
        Value::Array(a) => holds(a.open, a.close),
        _ => false,
    };
    // Whether the offset is in the scalar `v`.
    let touches = |v: &Json| match v.value {
        Value::Object(_) | Value::Array(_) => false,
        Value::String(_) => v.span.start < offset && offset <= v.inner.end,
        _ => v.span.start < v.span.end && v.span.start <= offset && offset <= v.span.end,
    };
    // The first offset that is in a key or value written at `span`: after
    // the quote of a string, at the start of anything else.
    let reach = |span: Span, inner: Span| span.start + u32::from(inner.start > span.start);
    let Some(mut v) = doc.root.as_ref().filter(|v| inside(v)) else {
        return path;
    };
    // The member whose value `v` is.
    let mut owner: Option<&'a Member> = None;
    path.at = loop {
        match &v.value {
            Value::Object(o) => {
                path.objects.push(o);
                let members = &o.members;
                let n = members.partition_point(|m| reach(m.key_span, m.key_inner) <= offset);
                let Some(m) = n.checked_sub(1).map(|i| &members[i]) else {
                    break gap(text, o.open.end, offset, Some(true));
                };
                if offset <= key_word(m, text).end {
                    break At::Key(Some(m));
                }
                let value = &m.value;
                if inside(value) {
                    path.members.push(m);
                    (owner, v) = (Some(m), value);
                } else if touches(value) {
                    let member = m;
                    break At::Value {
                        member,
                        value,
                        in_array: false,
                    };
                } else if offset <= value.span.start {
                    break gap(text, m.key_span.end, offset, None);
                } else {
                    let end = value.span.end.max(m.key_span.end);
                    break gap(text, end, offset, Some(false));
                }
            }
            Value::Array(a) => {
                let n = a
                    .items
                    .partition_point(|i| reach(i.span, i.inner) <= offset);
                let from = match n.checked_sub(1).map(|i| &a.items[i]) {
                    Some(item) if inside(item) => {
                        (owner, v) = (None, item);
                        continue;
                    }
                    Some(value) if touches(value) => {
                        break owner.map_or(At::Outside, |member| At::Value {
                            member,
                            value,
                            in_array: true,
                        });
                    }
                    Some(item) => item.span.end,
                    None => a.open.end,
                };
                break gap(text, from, offset, None);
            }
            _ => break At::Outside,
        }
    };
    path
}

/// What the text from `from` (the end of a token) to `offset` says of
/// `offset`: in a comment, or where a key goes, or neither. A key goes
/// after a `,` of an object (`open` is `Some`) and after its `{` with
/// nothing between (`Some(true)`).
fn gap(text: &str, from: u32, offset: u32, open: Option<bool>) -> At<'static> {
    let Some(between) = text.get(from as usize..offset as usize) else {
        return At::Outside;
    };
    // The last token, and the brackets left open: text the parser dropped
    // (`{ "a": 1, [ 2, |`), where no key goes.
    let (mut last, mut depth) = (None, 0u32);
    for l in lex(between) {
        match l.token.kind {
            // A line comment, or a block comment left open, takes in the
            // end of its text too.
            TokenKind::Comment if !l.closed && l.token.span.end as usize == between.len() => {
                return At::Comment;
            }
            TokenKind::Comment => continue,
            TokenKind::LBrace | TokenKind::LBracket => depth += 1,
            TokenKind::RBrace | TokenKind::RBracket => depth = depth.saturating_sub(1),
            _ => {}
        }
        last = Some(l.token.kind);
    }
    match (open, last) {
        (Some(_), Some(TokenKind::Comma)) if depth == 0 => At::Key(None),
        (Some(true), None) => At::Key(None),
        _ => At::Outside,
    }
}

/// The text the key of `m` is written in, without its quotes. An unquoted
/// key with a `:` and a word that is no JSON value touching it (`foaf:na`,
/// which the parser reads as the key `foaf` and a value it cannot read) is
/// one word: all of it. Any other colon is the member's separator.
pub(crate) fn key_word(m: &Member, text: &str) -> Span {
    let (key, v) = (m.key_inner, &m.value.span);
    let b = text.as_bytes();
    let word = m.key_span.start == key.start
        && m.value.value == Value::Invalid
        && (v.start, v.end > v.start) == (key.end + 1, true)
        && b.get(key.end as usize) == Some(&b':')
        // Not a value nested too deep.
        && !matches!(b.get(v.start as usize), Some(b'{' | b'['));
    Span::new(key.start, if word { v.end } else { key.end })
}

/// Whether `text` is JSON with no syntax errors: what an `rdf:JSON` literal must be.
pub fn valid(text: &str) -> bool {
    let doc = parse(text);
    doc.root.is_some() && doc.errors.is_empty()
}

/// How many times [`parse`] ran on this thread, for tests that check a
/// feature reads a text once.
#[cfg(test)]
pub(crate) mod parses {
    use std::cell::Cell;

    thread_local! {
        pub(crate) static COUNT: Cell<usize> = const { Cell::new(0) };
    }

    /// The parses `f` makes.
    pub(crate) fn during<R>(f: impl FnOnce() -> R) -> (R, usize) {
        let before = COUNT.with(Cell::get);
        let r = f();
        (r, COUNT.with(Cell::get) - before)
    }
}

/// The end of `text` without trailing JSON whitespace.
fn trimmed_end(text: &str) -> u32 {
    let b = text.as_bytes();
    let mut end = b.len();
    while end > 0 && is_space(b[end - 1]) {
        end -= 1;
    }
    end as u32
}

fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r')
}

const fn byte_set(bytes: &[u8]) -> [bool; 256] {
    let mut set = [false; 256];
    let mut i = 0;
    while i < bytes.len() {
        set[bytes[i] as usize] = true;
        i += 1;
    }
    set
}

/// Bytes that end a bare word (a literal, a number or a stray word).
static WORD_END: [bool; 256] = byte_set(b" \t\n\r{}[],:\"");

/// Bytes the string scanner must look at: the closing quote, an escape, and
/// control characters (a raw newline ends an unclosed string).
static STRING_STOP: [bool; 256] = {
    let mut set = byte_set(b"\"\\");
    let mut c = 0;
    while c < 0x20 {
        set[c] = true;
        c += 1;
    }
    set
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum K {
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Colon,
    Comma,
    /// `escaped`: has a backslash (decode it); `closed`: ends with its
    /// quote. A single-quoted string (an error) is a string too.
    Str {
        escaped: bool,
        closed: bool,
    },
    Num {
        valid: bool,
    },
    True,
    False,
    Null,
    Word,
    /// `closed`: a block comment that ends with its `*/` (a line comment
    /// runs to the end of its line and never closes).
    Comment {
        closed: bool,
    },
    Eof,
}

#[derive(Clone, Copy, Debug)]
struct Lexed {
    kind: K,
    start: u32,
    end: u32,
}

impl Lexed {
    fn span(self) -> Span {
        Span::new(self.start, self.end)
    }
}

fn is_number(w: &[u8]) -> bool {
    let digits = |mut i: usize| {
        while w.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        i
    };
    let mut i = usize::from(w.first() == Some(&b'-'));
    match w.get(i) {
        Some(b'0') => i += 1,
        Some(b'1'..=b'9') => i = digits(i + 1),
        _ => return false,
    }
    if w.get(i) == Some(&b'.') {
        let from = i + 1;
        i = digits(from);
        if i == from {
            return false;
        }
    }
    if matches!(w.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(w.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        let from = i;
        i = digits(from);
        if i == from {
            return false;
        }
    }
    i == w.len()
}

fn hex4(b: &[u8], at: usize, end: usize) -> Option<u32> {
    if at + 4 > end {
        return None;
    }
    let mut v = 0;
    for &c in &b[at..at + 4] {
        v = v * 16 + (c as char).to_digit(16)?;
    }
    Some(v)
}

/// Where a string scanned by [`scan_string`] ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StringScan {
    /// After the closing quote; unclosed, the end of the line (or text).
    pub(crate) end: usize,
    pub(crate) closed: bool,
    /// Has a backslash.
    pub(crate) escaped: bool,
}

/// Scans the string whose opening `"` is at `open` in `b`, the way the
/// lexer does and the editor scans ([`string_end`]) must: a backslash takes
/// the next byte with it, except a line break, which still ends an unclosed
/// string. `control` is called with the offset of each raw control
/// character before the end of the string.
pub(crate) fn scan_string(b: &[u8], open: usize, mut control: impl FnMut(usize)) -> StringScan {
    let mut i = open + 1;
    let mut escaped = false;
    loop {
        while i < b.len() && !STRING_STOP[b[i] as usize] {
            i += 1;
        }
        match b.get(i) {
            Some(b'"') => {
                return StringScan {
                    end: i + 1,
                    closed: true,
                    escaped,
                };
            }
            Some(b'\\') => {
                escaped = true;
                i += 1;
                if i < b.len() && !matches!(b[i], b'\n' | b'\r') {
                    i += 1;
                }
            }
            Some(b'\n' | b'\r') | None => {
                return StringScan {
                    end: i,
                    closed: false,
                    escaped,
                };
            }
            Some(_) => {
                control(i);
                i += 1;
            }
        }
    }
}

/// For the closing quote of the string whose opening `"` is at `open`: its
/// offset, or (unclosed) the end of its line or of the text. The flag says
/// whether it closed. The same string [`tokens`] gives, for scans of text
/// that may be half typed.
pub(crate) fn string_end(b: &[u8], open: usize) -> (usize, bool) {
    let s = scan_string(b, open, |_| {});
    if s.closed {
        (s.end - 1, true)
    } else {
        (s.end, false)
    }
}

/// What is wrong with an escape [`step`] read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    /// A backslash that ends the string.
    Incomplete,
    /// A backslash before a character that starts no escape; read as that
    /// character.
    Invalid,
    /// `\u` without 4 hex digits; read as U+FFFD.
    Hex,
    /// A `\u` surrogate with no partner; read as U+FFFD.
    LoneSurrogate,
}

/// An escape, read by [`step`].
#[derive(Clone, Copy, Debug)]
struct Escape {
    /// What it reads as; `None` for an incomplete one.
    ch: Option<char>,
    /// Where the text after it starts.
    end: usize,
    fault: Option<Fault>,
}

/// The escape whose backslash is at `at` in `raw`, the text of a string
/// between its quotes: the one reading of escapes, for the parser,
/// [`value`] and [`source_offset`]. A surrogate pair is one escape.
fn step(raw: &str, at: usize) -> Escape {
    let b = raw.as_bytes();
    let to = b.len();
    let read = |ch: char, end: usize, fault: Option<Fault>| Escape {
        ch: Some(ch),
        end,
        fault,
    };
    let Some(&c) = b.get(at + 1) else {
        return Escape {
            ch: None,
            end: to,
            fault: Some(Fault::Incomplete),
        };
    };
    let simple = match c {
        b'"' => '"',
        b'\\' => '\\',
        b'/' => '/',
        b'b' => '\u{8}',
        b'f' => '\u{c}',
        b'n' => '\n',
        b'r' => '\r',
        b't' => '\t',
        b'u' => {
            let digits = at + 2;
            let Some(hi) = hex4(b, digits, to) else {
                let n = b[digits..]
                    .iter()
                    .take(4)
                    .take_while(|c| c.is_ascii_hexdigit())
                    .count();
                return read('\u{fffd}', digits + n, Some(Fault::Hex));
            };
            let next = digits + 4;
            let ch = match hi {
                0xD800..=0xDBFF => {
                    let lo = (b.get(next..next + 2) == Some(b"\\u"))
                        .then(|| hex4(b, next + 2, to))
                        .flatten()
                        .filter(|lo| (0xDC00..=0xDFFF).contains(lo));
                    if let Some(lo) = lo {
                        let c = 0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00);
                        return read(char::from_u32(c).unwrap_or('\u{fffd}'), next + 6, None);
                    }
                    None
                }
                0xDC00..=0xDFFF => None,
                _ => char::from_u32(hi),
            };
            return match ch {
                Some(ch) => read(ch, next, None),
                None => read('\u{fffd}', next, Some(Fault::LoneSurrogate)),
            };
        }
        _ => {
            let ch = raw[at + 1..].chars().next().unwrap_or('\u{fffd}');
            return read(ch, at + 1 + ch.len_utf8(), Some(Fault::Invalid));
        }
    };
    read(simple, at + 2, None)
}

/// A piece of the text of a string, from [`parts`].
enum Part<'a> {
    /// Text as written, with no backslash.
    Text(&'a str),
    Escape(Escape),
}

/// The pieces of `raw` (the text of a string between its quotes) in order,
/// each with where it starts.
fn parts(raw: &str) -> impl Iterator<Item = (usize, Part<'_>)> {
    let mut i = 0;
    std::iter::from_fn(move || {
        let at = i;
        let rest = raw.get(at..).filter(|r| !r.is_empty())?;
        if rest.starts_with('\\') {
            let e = step(raw, at);
            i = e.end;
            Some((at, Part::Escape(e)))
        } else {
            let n = rest.find('\\').unwrap_or(rest.len());
            i = at + n;
            Some((at, Part::Text(&rest[..n])))
        }
    })
}

/// The value of the string whose text between the quotes is `raw`, read as
/// the parser reads it (without its diagnostics).
pub(crate) fn value(raw: &str) -> Cow<'_, str> {
    if !raw.contains('\\') {
        return Cow::Borrowed(raw);
    }
    let mut out = String::with_capacity(raw.len());
    for (_, part) in parts(raw) {
        match part {
            Part::Text(s) => out.push_str(s),
            Part::Escape(e) => out.extend(e.ch),
        }
    }
    Cow::Owned(out)
}

/// Where byte `decoded` of [`value`]`(raw)` is written in `raw`: at an
/// escape's character, the start of the escape. `None` inside a character
/// an escape wrote, or past the end.
pub(crate) fn source_offset(raw: &str, decoded: usize) -> Option<usize> {
    // No escape before it, as in most strings: the same offset.
    if raw
        .as_bytes()
        .get(..decoded)
        .is_some_and(|b| !b.contains(&b'\\'))
    {
        return Some(decoded);
    }
    let mut d = 0;
    for (at, part) in parts(raw) {
        if d == decoded {
            return Some(at);
        }
        let n = match part {
            Part::Text(s) if decoded < d + s.len() => return Some(at + decoded - d),
            Part::Text(s) => s.len(),
            Part::Escape(e) => e.ch.map_or(0, char::len_utf8),
        };
        if decoded < d + n {
            return None;
        }
        d += n;
    }
    (d == decoded).then_some(raw.len())
}

/// `text` escaped for the inside of a JSON string: a quote, a backslash
/// and the control characters.
pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

/// `text` as a JSON string, with its quotes.
pub(crate) fn quoted(text: &str) -> String {
    format!("\"{}\"", escape(text))
}

struct Parser<'a> {
    text: &'a str,
    b: &'a [u8],
    pos: usize,
    peeked: Option<Lexed>,
    errors: Vec<SyntaxError>,
    warnings: Vec<SyntaxError>,
    /// Lexing for [`tokens`]: no errors.
    quiet: bool,
    /// [`MAX_ERRORS`] reached: the lexer reports the end of the text.
    stopped: bool,
    /// [`parse_skipping`]: where the object at an offset ends, when it is
    /// not read.
    skip: Option<&'a dyn Fn(u32) -> Option<u32>>,
    depth: u32,
    /// Enclosing arrays and objects, so a closing bracket of the wrong kind
    /// can close the inner container when an outer one matches it.
    open_arrays: u32,
    open_objects: u32,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str, quiet: bool) -> Self {
        Parser {
            text,
            b: text.as_bytes(),
            pos: if text.starts_with('\u{feff}') { 3 } else { 0 },
            peeked: None,
            errors: Vec::new(),
            warnings: Vec::new(),
            quiet,
            stopped: false,
            skip: None,
            depth: 0,
            open_arrays: 0,
            open_objects: 0,
        }
    }

    fn error(&mut self, span: Span, message: impl Into<Cow<'static, str>>) {
        if self.quiet || self.stopped {
            return;
        }
        let (span, message) = if self.errors.len() >= MAX_ERRORS {
            self.stopped = true;
            // At the end of the reported range: after every error so far and
            // after the text read, where the checking stops.
            let at = self
                .errors
                .iter()
                .map(|e| e.span.end)
                .chain([span.start, self.pos as u32])
                .max()
                .unwrap_or(span.start)
                .min(self.b.len() as u32);
            (
                Span::new(at, at),
                Cow::Owned(format!(
                    "More than {MAX_ERRORS} syntax errors; the rest of the file is not checked"
                )),
            )
        } else {
            (span, message.into())
        };
        self.errors.push(SyntaxError::new(
            span,
            message,
            Severity::Error,
            "json-syntax",
        ));
    }

    /// A warning: valid JSON that deserves a second look (see the module
    /// doc). Not counted with the errors; capped on its own.
    fn warn(&mut self, span: Span, code: &'static str, message: impl Into<Cow<'static, str>>) {
        if self.quiet || self.stopped || self.warnings.len() >= MAX_ERRORS {
            return;
        }
        self.warnings
            .push(SyntaxError::new(span, message, Severity::Warning, code));
    }

    fn eof(&self) -> Lexed {
        let n = self.b.len() as u32;
        Lexed {
            kind: K::Eof,
            start: n,
            end: n,
        }
    }

    // ---- lexing ----

    fn peek(&mut self) -> Lexed {
        if let Some(t) = self.peeked {
            return t;
        }
        let t = loop {
            if self.stopped {
                break self.eof();
            }
            let t = self.lex();
            if !matches!(t.kind, K::Comment { .. }) {
                break t;
            }
        };
        self.peeked = Some(t);
        t
    }

    fn bump(&mut self) {
        self.peeked = None;
    }

    fn slice(&self, t: Lexed) -> &'a str {
        &self.text[t.start as usize..t.end as usize]
    }

    fn lex(&mut self) -> Lexed {
        let b = self.b;
        let mut i = self.pos;
        while i < b.len() && is_space(b[i]) {
            i += 1;
        }
        let start = i;
        if i >= b.len() {
            self.pos = i;
            return self.eof();
        }
        let kind = match b[i] {
            b'{' => K::LBrace,
            b'}' => K::RBrace,
            b'[' => K::LBracket,
            b']' => K::RBracket,
            b':' => K::Colon,
            b',' => K::Comma,
            b'"' => return self.string(start),
            b'/' if matches!(b.get(i + 1), Some(b'/' | b'*')) => return self.comment(start),
            b'\'' => match self.single_quoted(start) {
                Some(t) => return t,
                None => K::Word,
            },
            _ => K::Word,
        };
        i = if kind == K::Word {
            let mut j = i + 1;
            while j < b.len() && !WORD_END[b[j] as usize] {
                j += 1;
            }
            j
        } else {
            i + 1
        };
        self.pos = i;
        let t = Lexed {
            kind,
            start: start as u32,
            end: i as u32,
        };
        if kind != K::Word {
            return t;
        }
        let kind = match &b[start..i] {
            b"true" => K::True,
            b"false" => K::False,
            b"null" => K::Null,
            w if matches!(w[0], b'-' | b'+' | b'.' | b'0'..=b'9') => {
                let valid = is_number(w);
                if !valid {
                    self.error(
                        t.span(),
                        format!("Invalid number `{}`", short(self.slice(t))),
                    );
                }
                K::Num { valid }
            }
            _ => K::Word,
        };
        Lexed { kind, ..t }
    }

    /// A string from its opening quote. Unclosed, it ends at the end of its
    /// line.
    fn string(&mut self, start: usize) -> Lexed {
        let mut controls: Vec<usize> = Vec::new();
        let s = scan_string(self.b, start, |i| controls.push(i));
        for i in controls {
            let at = Span::new(i as u32, i as u32 + 1);
            self.pos = s.end;
            self.error(
                at,
                "Control character in a string: write it as an escape (\\t, \\u0001)",
            );
        }
        self.pos = s.end;
        if !s.closed {
            self.error(
                Span::new(start as u32, s.end as u32),
                "Unclosed string: expected '\"' before the end of the line",
            );
        }
        Lexed {
            kind: K::Str {
                escaped: s.escaped,
                closed: s.closed,
            },
            start: start as u32,
            end: s.end as u32,
        }
    }

    /// `'text'` on one line: an error, read as a string. `None` when there
    /// is no closing quote on the line (a stray word).
    fn single_quoted(&mut self, start: usize) -> Option<Lexed> {
        let b = self.b;
        let mut i = start + 1;
        let mut escaped = false;
        loop {
            match b.get(i)? {
                b'\'' => break,
                b'\n' | b'\r' => return None,
                b'\\' => {
                    if matches!(b.get(i + 1), None | Some(b'\n' | b'\r')) {
                        return None;
                    }
                    escaped = true;
                    i += 2;
                }
                _ => i += 1,
            }
        }
        i += 1;
        self.pos = i;
        let t = Lexed {
            kind: K::Str {
                escaped,
                closed: true,
            },
            start: start as u32,
            end: i as u32,
        };
        self.error(t.span(), "Strings use double quotes");
        Some(t)
    }

    fn comment(&mut self, start: usize) -> Lexed {
        let b = self.b;
        let (end, closed) = if b[start + 1] == b'/' {
            let end = b[start..]
                .iter()
                .position(|&c| matches!(c, b'\n' | b'\r'))
                .map_or(b.len(), |n| start + n);
            (end, false)
        } else {
            b[start + 2..]
                .windows(2)
                .position(|w| w == b"*/")
                .map_or((b.len(), false), |n| (start + 2 + n + 2, true))
        };
        self.pos = end;
        let t = Lexed {
            kind: K::Comment { closed },
            start: start as u32,
            end: end as u32,
        };
        self.error(t.span(), "JSON has no comments");
        t
    }

    /// `t`'s text without its quotes: a string loses the opening quote and,
    /// when it closed, the closing one; anything else keeps its span.
    fn inner(t: Lexed) -> Span {
        match t.kind {
            K::Str { closed, .. } => Span::new(t.start + 1, t.end - u32::from(closed)),
            _ => t.span(),
        }
    }

    /// The string `t` with its escapes decoded; invalid escapes are errors
    /// at the escape, and a lone surrogate a warning.
    fn decode(&mut self, t: Lexed) -> Box<str> {
        let K::Str { escaped, closed } = t.kind else {
            return self.slice(t).into();
        };
        let from = t.start as usize + 1;
        let raw = &self.text[from..t.end as usize - usize::from(closed)];
        if !escaped {
            return raw.into();
        }
        let mut out = String::with_capacity(raw.len());
        for (at, part) in parts(raw) {
            let e = match part {
                Part::Text(s) => {
                    out.push_str(s);
                    continue;
                }
                Part::Escape(e) => e,
            };
            out.extend(e.ch);
            let Some(fault) = e.fault else { continue };
            let span = Span::new((from + at) as u32, (from + e.end) as u32);
            match fault {
                Fault::Incomplete => self.error(span, "Incomplete escape"),
                Fault::Invalid => {
                    let ch = e.ch.unwrap_or('\u{fffd}');
                    self.error(span, format!("Invalid escape `\\{ch}`"));
                }
                Fault::Hex => self.error(span, "Invalid `\\u` escape: expected 4 hex digits"),
                Fault::LoneSurrogate => self.warn(
                    span,
                    "json-lone-surrogate",
                    "Unpaired surrogate in a `\\u` escape; it is read as U+FFFD",
                ),
            }
        }
        out.into()
    }

    fn describe(&self, t: Lexed) -> String {
        match t.kind {
            K::LBrace => "'{'".into(),
            K::RBrace => "'}'".into(),
            K::LBracket => "'['".into(),
            K::RBracket => "']'".into(),
            K::Colon => "':'".into(),
            K::Comma => "','".into(),
            K::Str { .. } => "a string".into(),
            K::Num { .. } => "a number".into(),
            K::True | K::False | K::Null | K::Word | K::Comment { .. } => {
                format!("`{}`", short(self.slice(t)))
            }
            K::Eof => "the end of the file".into(),
        }
    }

    // ---- values ----

    fn value(&mut self) -> Json {
        let t = self.peek();
        let value = match t.kind {
            K::LBrace => return self.object(t),
            K::LBracket => return self.array(t),
            K::Str { .. } => Value::String(self.decode(t)),
            K::Num { valid: true } => Value::Number(self.slice(t).into()),
            K::Num { valid: false } => Value::Invalid,
            K::True => Value::Bool(true),
            K::False => Value::Bool(false),
            K::Null => Value::Null,
            K::Word => {
                self.error(
                    t.span(),
                    format!("Expected a value, found {}", self.describe(t)),
                );
                Value::Invalid
            }
            K::RBrace | K::RBracket | K::Colon | K::Comma | K::Comment { .. } | K::Eof => {
                self.error(
                    t.span(),
                    format!("Expected a value, found {}", self.describe(t)),
                );
                let span = Span::new(t.start, t.start);
                return Json {
                    value: Value::Invalid,
                    span,
                    inner: span,
                };
            }
        };
        self.bump();
        Json {
            value,
            span: t.span(),
            inner: Self::inner(t),
        }
    }

    /// The value after a key: `: value`. A missing colon is reported, and a
    /// value after it is still read.
    fn member_value(&mut self, key: Span) -> Json {
        let t = self.peek();
        if t.kind == K::Colon {
            self.bump();
            return self.value();
        }
        let at = if t.kind == K::Eof {
            Span::new(key.end, key.end)
        } else {
            t.span()
        };
        self.error(
            at,
            format!("Expected ':' after the key, found {}", self.describe(t)),
        );
        match t.kind {
            K::RBrace | K::RBracket | K::Colon | K::Comma | K::Comment { .. } | K::Eof => Json {
                value: Value::Invalid,
                span: Span::new(key.end, key.end),
                inner: Span::new(key.end, key.end),
            },
            _ => self.value(),
        }
    }

    /// A value nested past [`MAX_DEPTH`], skipped by counting brackets.
    fn too_deep(&mut self, open: Lexed) -> Json {
        self.error(
            open.span(),
            format!("Nested more than {MAX_DEPTH} levels deep"),
        );
        let mut depth = 0u32;
        let mut end = open.end;
        loop {
            let t = self.peek();
            match t.kind {
                K::LBrace | K::LBracket => depth += 1,
                K::RBrace | K::RBracket => depth = depth.saturating_sub(1),
                K::Eof => break,
                _ => {}
            }
            self.bump();
            end = t.end;
            if depth == 0 {
                break;
            }
        }
        let span = Span::new(open.start, end);
        Json {
            value: Value::Invalid,
            span,
            inner: span,
        }
    }

    fn object(&mut self, open: Lexed) -> Json {
        if self.depth >= MAX_DEPTH {
            return self.too_deep(open);
        }
        if let Some(end) = self.skip.and_then(|ends| ends(open.start)) {
            (self.pos, self.peeked) = (end as usize, None);
            let span = Span::new(open.start, end);
            let object = Object {
                members: Vec::new(),
                duplicates: false,
                open: open.span(),
                close: Some(Span::new(end - 1, end)),
            };
            return Json {
                value: Value::Object(object),
                span,
                inner: span,
            };
        }
        self.bump();
        self.depth += 1;
        self.open_objects += 1;
        let open = open.span();
        let mut members = Vec::new();
        let mut close = None;
        let mut end = open.end;
        let mut comma: Option<Span> = None;
        loop {
            let t = self.peek();
            let key = match t.kind {
                K::RBrace => {
                    if let Some(c) = comma {
                        self.error(c, "Trailing comma before '}'");
                    }
                    self.bump();
                    close = Some(t.span());
                    end = t.end;
                    break;
                }
                K::Eof => {
                    self.error(open, "Unclosed object: expected '}'");
                    break;
                }
                K::RBracket if self.open_arrays > 0 => {
                    self.error(open, "Unclosed object: expected '}' before ']'");
                    break;
                }
                K::RBracket => {
                    self.error(t.span(), "Unexpected ']'");
                    self.bump();
                    continue;
                }
                K::Comma => {
                    self.error(t.span(), "Unexpected ','");
                    self.bump();
                    comma = Some(t.span());
                    continue;
                }
                K::Str { .. } => {
                    self.bump();
                    Some((self.decode(t), t.span(), Self::inner(t)))
                }
                // An unquoted key (`a`, `1`, `true`): read as the key.
                K::Word | K::Num { .. } | K::True | K::False | K::Null => {
                    self.error(t.span(), "Object keys must be strings in double quotes");
                    self.bump();
                    Some((self.slice(t).into(), t.span(), t.span()))
                }
                K::Colon => {
                    self.error(t.span(), "Expected a key before ':'");
                    self.bump();
                    end = self.value().span.end.max(t.end);
                    None
                }
                // `{` or `[`: read and dropped, with a value after it.
                _ => {
                    let msg = format!(
                        "Expected a key in double quotes, found {}",
                        self.describe(t)
                    );
                    self.error(t.span(), msg);
                    end = self.value().span.end;
                    if self.peek().kind == K::Colon {
                        self.bump();
                        end = self.value().span.end;
                    }
                    None
                }
            };
            comma = None;
            if let Some((key, key_span, key_inner)) = key {
                let value = self.member_value(key_span);
                end = value.span.end.max(key_span.end);
                members.push(Member {
                    key,
                    key_span,
                    key_inner,
                    value,
                });
            }
            // What follows a member: a comma, the end, or a recovery.
            loop {
                let t = self.peek();
                match t.kind {
                    K::Comma => {
                        self.bump();
                        comma = Some(t.span());
                        break;
                    }
                    K::RBrace | K::RBracket | K::Eof => break,
                    K::Str { .. } | K::Word => {
                        // On the value before the missing ',', as Turtle marks
                        // the token before a missing '.'.
                        let prev = members.last().map(|m| m.value.span);
                        self.missing_separator(prev, t.span(), "Expected ',' between members");
                        break;
                    }
                    K::Colon => {
                        self.error(t.span(), "Unexpected ':'");
                        self.bump();
                    }
                    _ => {
                        let msg = format!("Expected ',' or '}}', found {}", self.describe(t));
                        self.error(t.span(), msg);
                        end = self.value().span.end;
                    }
                }
            }
        }
        self.depth -= 1;
        self.open_objects -= 1;
        let duplicates = self.duplicate_keys(&members);
        Json {
            value: Value::Object(Object {
                members,
                duplicates,
                open,
                close,
            }),
            span: Span::new(open.start, end),
            inner: Span::new(open.start, end),
        }
    }

    /// Whether two of `members` have the same key; warns at each key that a
    /// later member repeats.
    fn duplicate_keys(&mut self, members: &[Member]) -> bool {
        if !has_duplicate_key(members) {
            return false;
        }
        if self.quiet || self.stopped {
            return true;
        }
        for (m, last) in members.iter().zip(last_per_key(members)) {
            if !last {
                self.warn(
                    m.key_span,
                    "json-duplicate-key",
                    format!(
                        "Duplicate key \"{}\": only the last member with it counts",
                        short(&m.key)
                    ),
                );
            }
        }
        true
    }

    /// A missing ',' is reported on the value before it, as Turtle marks the
    /// token before a missing '.'; at `next` when that value has no text. Not
    /// at all when the value already has an error there (an unclosed string
    /// swallows the comma).
    fn missing_separator(&mut self, prev: Option<Span>, next: Span, message: &'static str) {
        let at = prev.filter(|s| s.end > s.start).unwrap_or(next);
        if self.errors.iter().rev().any(|e| e.span == at) {
            return;
        }
        self.error(at, message);
    }

    fn array(&mut self, open: Lexed) -> Json {
        if self.depth >= MAX_DEPTH {
            return self.too_deep(open);
        }
        self.bump();
        self.depth += 1;
        self.open_arrays += 1;
        let open = open.span();
        let mut items = Vec::new();
        let mut close = None;
        let mut end = open.end;
        let mut comma: Option<Span> = None;
        loop {
            let t = self.peek();
            match t.kind {
                K::RBracket => {
                    if let Some(c) = comma {
                        self.error(c, "Trailing comma before ']'");
                    }
                    self.bump();
                    close = Some(t.span());
                    end = t.end;
                    break;
                }
                K::Eof => {
                    self.error(open, "Unclosed array: expected ']'");
                    break;
                }
                K::RBrace if self.open_objects > 0 => {
                    self.error(open, "Unclosed array: expected ']' before '}'");
                    break;
                }
                K::RBrace => {
                    self.error(t.span(), "Unexpected '}'");
                    self.bump();
                    continue;
                }
                K::Comma => {
                    self.error(t.span(), "Expected a value before ','");
                    self.bump();
                    comma = Some(t.span());
                    continue;
                }
                K::Colon => {
                    self.error(t.span(), "Unexpected ':'");
                    self.bump();
                    continue;
                }
                _ => {
                    let item = self.value();
                    end = item.span.end;
                    items.push(item);
                }
            }
            comma = None;
            loop {
                let t = self.peek();
                match t.kind {
                    K::Comma => {
                        self.bump();
                        comma = Some(t.span());
                        break;
                    }
                    K::RBracket | K::RBrace | K::Eof => break,
                    K::Colon => {
                        self.error(t.span(), "Unexpected ':'");
                        self.bump();
                    }
                    _ => {
                        let prev = items.last().map(|i| i.span);
                        self.missing_separator(prev, t.span(), "Expected ',' between items");
                        break;
                    }
                }
            }
        }
        self.depth -= 1;
        self.open_arrays -= 1;
        Json {
            value: Value::Array(Array { items, open, close }),
            span: Span::new(open.start, end),
            inner: Span::new(open.start, end),
        }
    }
}

/// `s`, cut to 40 characters for a message.
fn short(s: &str) -> String {
    match s.char_indices().nth(40) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}

#[cfg(test)]
mod tests;
