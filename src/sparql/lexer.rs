//! SPARQL 1.2 tokenizer. Never fails: a character no token starts with, an
//! unterminated string and a bare word that is no keyword become `Error`
//! tokens, and lexing goes on after them. Comments are tokens. Whitespace is
//! not. Spans are byte ranges, never empty, never overlapping, always on
//! character boundaries.
//!
//! `<` right after an operand (a variable, literal, name, IRI or `)`) inside
//! an expression's parentheses is the `<` or `<=` operator, as `spargebra`
//! reads it (`?a<=ex:b&&?c>?a`). Elsewhere `<` starts an IRI when an IRI
//! reference follows (`<http://e/>`), else it is an operator (`<`, `<=`,
//! `<<`, `<<(`). Signs are their own tokens
//! (`-1` is `-` and `1`), as in the grammar's `INTEGER_NEGATIVE`. A word
//! followed by `:` is a prefixed name (`select:x` is a prefixed name, not a
//! keyword), except `PREFIX:` before an IRI (spaces and comments between),
//! not after `PREFIX` and outside every bracket, which is the keyword and
//! the empty prefix.
//!
//! [`too_complex`] reads the tokens for a text `spargebra` must not be given.

use crate::syntax::Span;
use crate::syntax::names::{is_pn_chars, is_pn_chars_base, is_pn_chars_u};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    /// `<...>`.
    Iri,
    /// `prefix:local` or `prefix:`.
    PName,
    /// `?name` or `$name`.
    Var,
    /// Any string, `"..."`, `'...'`, `"""..."""` or `'''...'''`.
    String,
    /// An unsigned integer, decimal or double (`-` / `+` are [`Punct`](TokenKind::Punct)).
    Number,
    /// `true` / `false`.
    Boolean,
    /// `@en`, `@en-GB`, `@ar--rtl`.
    LangTag,
    /// `_:label`.
    BlankNode,
    /// A keyword (`SELECT`, `WHERE`, `OPTIONAL`, `NOT`, `EXISTS`, `AS`, ...),
    /// any case; [`keyword`] gives its upper-case form.
    Keyword,
    /// A built-in function or aggregate name (`STRLEN`, `isBLANK`, `COUNT`),
    /// any case; [`function`] gives its grammar spelling.
    Function,
    /// The `a` keyword (`rdf:type`).
    A,
    /// Punctuation and operators: `{ } ( ) [ ] . , ; * + - / ! ? ^ | = ~ < >`,
    /// `<= >= != && || ^^`, `<< >> <<( )>> {| |}`.
    Punct,
    /// `# ...` to the end of the line.
    Comment,
    /// A character no SPARQL token starts with, an unterminated string, or a
    /// word that is no keyword or function.
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    /// A `<` or `<=` read as a comparison (after an operand, in an
    /// expression): any other `<` starts an IRI or a triple term.
    pub(crate) less_than: bool,
}

impl Token {
    pub fn text<'a>(&self, src: &'a str) -> &'a str {
        &src[self.span.start as usize..self.span.end as usize]
    }
}

/// Keywords, upper case. Matched case-insensitively.
const KEYWORDS: &[&str] = &[
    "ADD",
    "ALL",
    "AS",
    "ASC",
    "ASK",
    "BASE",
    "BIND",
    "BY",
    "CLEAR",
    "CONSTRUCT",
    "COPY",
    "CREATE",
    "DATA",
    "DEFAULT",
    "DELETE",
    "DESC",
    "DESCRIBE",
    "DISTINCT",
    "DROP",
    "EXISTS",
    "FILTER",
    "FROM",
    "GRAPH",
    "GROUP",
    "HAVING",
    "IN",
    "INSERT",
    "INTO",
    "LATERAL",
    "LIMIT",
    "LOAD",
    "MINUS",
    "MOVE",
    "NAMED",
    "NOT",
    "OFFSET",
    "OPTIONAL",
    "ORDER",
    "PREFIX",
    "REDUCED",
    "SELECT",
    "SEPARATOR",
    "SERVICE",
    "SILENT",
    "TO",
    "UNDEF",
    "UNION",
    "USING",
    "VALUES",
    "VERSION",
    "WHERE",
    "WITH",
];

/// Built-in function names in their grammar spelling (what the formatter
/// writes). Aggregates are listed in [`AGGREGATES`].
const FUNCTIONS: &[&str] = &[
    "ABS",
    "BNODE",
    "BOUND",
    "CEIL",
    "COALESCE",
    "CONCAT",
    "CONTAINS",
    "DATATYPE",
    "DAY",
    "ENCODE_FOR_URI",
    "FLOOR",
    "HOURS",
    "IF",
    "IRI",
    "LANG",
    "LANGDIR",
    "LCASE",
    "MD5",
    "MINUTES",
    "MONTH",
    "NOW",
    "OBJECT",
    "PREDICATE",
    "RAND",
    "REGEX",
    "REPLACE",
    "ROUND",
    "SECONDS",
    "SHA1",
    "SHA256",
    "SHA384",
    "SHA512",
    "STR",
    "STRAFTER",
    "STRBEFORE",
    "STRDT",
    "STRENDS",
    "STRLANG",
    "STRLANGDIR",
    "STRLEN",
    "STRSTARTS",
    "STRUUID",
    "SUBJECT",
    "SUBSTR",
    "TIMEZONE",
    "TRIPLE",
    "TZ",
    "UCASE",
    "URI",
    "UUID",
    "YEAR",
    "hasLANG",
    "hasLANGDIR",
    "isBLANK",
    "isIRI",
    "isLITERAL",
    "isNUMERIC",
    "isTRIPLE",
    "isURI",
    "langMatches",
    "sameTerm",
];

/// Aggregate function names in their grammar spelling.
pub(crate) const AGGREGATES: &[&str] = &[
    "AVG",
    "COUNT",
    "GROUP_CONCAT",
    "MAX",
    "MIN",
    "SAMPLE",
    "SUM",
];

/// The keyword `word` is, in upper case, if it is one.
pub(crate) fn keyword(word: &str) -> Option<&'static str> {
    KEYWORDS
        .iter()
        .find(|k| k.eq_ignore_ascii_case(word))
        .copied()
}

/// The grammar spelling of built-in function or aggregate `word` (`STRLEN`,
/// `isBLANK`, `langMatches`, `GROUP_CONCAT`), if it is one.
pub(crate) fn function(word: &str) -> Option<&'static str> {
    FUNCTIONS
        .iter()
        .chain(AGGREGATES)
        .find(|k| k.eq_ignore_ascii_case(word))
        .copied()
}

/// Whether `word` names an aggregate (`COUNT`, `SUM`, ...).
pub(crate) fn is_aggregate(word: &str) -> bool {
    AGGREGATES.iter().any(|k| k.eq_ignore_ascii_case(word))
}

/// Every keyword (upper case) and every built-in function and aggregate (in
/// its grammar spelling), for completion.
pub(crate) fn words() -> impl Iterator<Item = (&'static str, TokenKind)> {
    KEYWORDS.iter().map(|k| (*k, TokenKind::Keyword)).chain(
        FUNCTIONS
            .iter()
            .chain(AGGREGATES)
            .map(|f| (*f, TokenKind::Function)),
    )
}

fn is_varname_rest(c: char) -> bool {
    is_pn_chars_u(c)
        || c.is_ascii_digit()
        || c == '\u{B7}'
        || ('\u{300}'..='\u{36F}').contains(&c)
        || ('\u{203F}'..='\u{2040}').contains(&c)
}

/// Characters that end an IRI reference without closing it.
fn bad_in_iri(c: char) -> bool {
    matches!(c, '<' | '"' | '{' | '}' | '|' | '^' | '`') || c <= ' '
}

/// What an open bracket holds.
#[derive(Clone, Copy, PartialEq)]
enum Open {
    /// An expression: `FILTER(`, `BIND(`, a function's arguments, a `(` in a
    /// SELECT clause or a solution modifier, any `(` inside an expression.
    Expr,
    /// A group `{`, with whether a SELECT clause or solution modifier was
    /// open before it.
    Group(bool),
    /// A collection, `[`, `<<(`, a VALUES row.
    Other,
}

/// All the lexer keeps of the text before a point between tokens: how the
/// rest lexes depends on nothing else, so it may start there from this.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct State {
    open: Vec<Open>,
    /// In a SELECT clause or a solution modifier (GROUP BY, HAVING, ORDER BY).
    clause: bool,
    /// The last two tokens that are no comment, the last first.
    last: [Option<Last>; 2],
}

/// A token as the lexer remembers it: its kind, and the keyword (upper case)
/// or `)` it is.
#[derive(Clone, Copy, PartialEq)]
struct Last {
    kind: TokenKind,
    word: Option<&'static str>,
}

/// The least distance between two [`State`]s kept by
/// [`tokenize_with_states`]; a deeper stack of open brackets spaces them
/// further, so together they hold no more entries than the text has bytes.
const STATE_EVERY: usize = 512;

struct Lexer<'a> {
    src: &'a str,
    b: &'a [u8],
    out: Vec<Token>,
    st: State,
    /// (offset, state) at token starts after whitespace, when asked for.
    states: Option<Vec<(u32, State)>>,
    /// The lexer stops at the first token start from here.
    stop: usize,
}

impl Lexer<'_> {
    /// Whether an IRI's `<` comes at `i`, after spaces and comments.
    fn iri_after(&self, mut i: usize) -> bool {
        let b = self.b;
        loop {
            match b.get(i) {
                Some(b' ' | b'\t' | b'\r' | b'\n') => i += 1,
                Some(b'#') => {
                    i = b[i..]
                        .iter()
                        .position(|&c| c == b'\n' || c == b'\r')
                        .map_or(b.len(), |p| i + p);
                }
                c => return c == Some(&b'<'),
            }
        }
    }

    fn char_at(&self, i: usize) -> Option<char> {
        self.src.get(i..)?.chars().next()
    }

    fn push(&mut self, kind: TokenKind, start: usize, end: usize) {
        debug_assert!(start < end);
        let text = &self.src[start..end];
        let word = match (kind, text) {
            (TokenKind::Keyword, _) => keyword(text),
            (TokenKind::Punct, ")" | ")>>") => Some(")"),
            _ => None,
        };
        let st = &mut self.st;
        match (kind, text) {
            (TokenKind::Punct, "(") => {
                let kw = |t: Option<Last>, w: &str| {
                    t.is_some_and(|t| t.kind == TokenKind::Keyword && t.word == Some(w))
                };
                let [prev, prev2] = st.last;
                let call = prev
                    .is_some_and(|t| matches!(t.kind, TokenKind::Iri | TokenKind::PName))
                    && kw(prev2, "FILTER");
                let expr = st.open.last() == Some(&Open::Expr)
                    || st.clause
                    || kw(prev, "FILTER")
                    || kw(prev, "BIND")
                    || prev.is_some_and(|t| t.kind == TokenKind::Function)
                    || call;
                st.open.push(if expr { Open::Expr } else { Open::Other });
            }
            (TokenKind::Punct, "[" | "<<(") => st.open.push(Open::Other),
            (TokenKind::Punct, ")" | "]" | ")>>") => {
                if matches!(st.open.last(), Some(Open::Expr | Open::Other)) {
                    st.open.pop();
                }
            }
            (TokenKind::Punct, "{") => {
                st.open.push(Open::Group(st.clause));
                st.clause = false;
            }
            (TokenKind::Punct, "}") => {
                while let Some(o) = st.open.pop() {
                    if let Open::Group(clause) = o {
                        st.clause = clause;
                        break;
                    }
                }
            }
            (TokenKind::Keyword, _) => match word {
                Some("SELECT" | "GROUP" | "ORDER" | "HAVING") => st.clause = true,
                Some("WHERE" | "FROM" | "LIMIT" | "OFFSET" | "VALUES") => st.clause = false,
                _ => {}
            },
            _ => {}
        }
        if kind != TokenKind::Comment {
            st.last = [Some(Last { kind, word }), st.last[0]];
        }
        self.out.push(Token {
            kind,
            span: Span::new(start as u32, end as u32),
            less_than: false,
        });
    }

    /// Whether a `<` here is a comparison: it follows an operand inside an
    /// expression, where `spargebra` reads no IRI.
    fn comparison(&self) -> bool {
        self.st.open.last() == Some(&Open::Expr)
            && self.st.last[0].is_some_and(|t| match t.kind {
                TokenKind::Var
                | TokenKind::String
                | TokenKind::Number
                | TokenKind::Boolean
                | TokenKind::LangTag
                | TokenKind::Iri
                | TokenKind::PName => true,
                TokenKind::Punct => t.word == Some(")"),
                _ => false,
            })
    }

    /// End of the IRI reference starting with `<` at `i`, if one does.
    fn iri_end(&self, i: usize) -> Option<usize> {
        let mut j = i + 1;
        while let Some(c) = self.char_at(j) {
            if c == '>' {
                return Some(j + 1);
            }
            if bad_in_iri(c) {
                return None;
            }
            j += c.len_utf8();
        }
        None
    }

    /// End of a string starting with its quote at `i`; `Err` with the end of
    /// what was read when it is not terminated.
    fn string_end(&self, i: usize) -> Result<usize, usize> {
        let q = self.b[i];
        let long = self.b.get(i + 1) == Some(&q) && self.b.get(i + 2) == Some(&q);
        if long {
            let mut j = i + 3;
            while j < self.b.len() {
                match self.b[j] {
                    b'\\' => j += 2,
                    c if c == q
                        && self.b.get(j + 1) == Some(&q)
                        && self.b.get(j + 2) == Some(&q) =>
                    {
                        // `""""` ends with the last three quotes.
                        let mut end = j + 3;
                        while self.b.get(end) == Some(&q) && end - j < 5 {
                            end += 1;
                        }
                        return Ok(end);
                    }
                    _ => j += 1,
                }
            }
            Err(self.b.len())
        } else if self.b.get(i + 1) == Some(&q) {
            Ok(i + 2)
        } else {
            let mut j = i + 1;
            while j < self.b.len() {
                match self.b[j] {
                    b'\\' if !matches!(self.b.get(j + 1), None | Some(b'\n' | b'\r')) => j += 2,
                    b'\n' | b'\r' => return Err(j),
                    c if c == q => return Ok(j + 1),
                    _ => j += 1,
                }
            }
            Err(self.b.len())
        }
    }

    /// End of `PN_LOCAL` from `j` (`j` itself when there is none).
    fn local_end(&self, mut j: usize) -> usize {
        let start = j;
        let mut end = j;
        while let Some(c) = self.char_at(j) {
            let first = j == start;
            if c == '%' {
                let hex = |k: usize| self.b.get(k).is_some_and(u8::is_ascii_hexdigit);
                if hex(j + 1) && hex(j + 2) {
                    j += 3;
                    end = j;
                    continue;
                }
                break;
            }
            if c == '\\' {
                if self
                    .char_at(j + 1)
                    .is_some_and(|e| "_~.-!$&'()*+,;=/?#@%".contains(e))
                {
                    j += 2;
                    end = j;
                    continue;
                }
                break;
            }
            if c == '.' && !first {
                j += 1;
                continue;
            }
            let ok = if first {
                is_pn_chars_u(c) || c == ':' || c.is_ascii_digit()
            } else {
                is_pn_chars(c) || c == ':'
            };
            if !ok {
                break;
            }
            j += c.len_utf8();
            end = j;
        }
        end
    }

    /// End of `PN_PREFIX` starting at `i` (a `PN_CHARS_BASE` character).
    fn prefix_end(&self, i: usize) -> usize {
        let mut j = i;
        let mut end = i;
        while let Some(c) = self.char_at(j) {
            if c == '.' && j > i {
                j += 1;
                continue;
            }
            if !(if j == i {
                is_pn_chars_base(c)
            } else {
                is_pn_chars(c)
            }) {
                break;
            }
            j += c.len_utf8();
            end = j;
        }
        end
    }

    fn number(&mut self, i: usize) -> usize {
        let b = self.b;
        let digits = |mut k: usize| {
            while b.get(k).is_some_and(u8::is_ascii_digit) {
                k += 1;
            }
            k
        };
        let int_end = digits(i);
        let mut end = int_end;
        let mut frac = false;
        if b.get(end) == Some(&b'.') {
            let f = digits(end + 1);
            if f > end + 1 {
                end = f;
                frac = true;
            } else if int_end > i && exponent(b, end + 1).is_some() {
                // `1.e5`
                end += 1;
                frac = true;
            }
        }
        if (int_end > i || frac)
            && let Some(e) = exponent(b, end)
        {
            end = e;
        }
        end
    }

    /// Lexes up to the end, or to where it stops: that offset.
    fn run(&mut self) -> usize {
        let b = self.b;
        let mut i = 0;
        let space = |c: u8| matches!(c, b' ' | b'\t' | b'\r' | b'\n');
        let mut next_state = STATE_EVERY;
        while i < b.len() {
            let c = b[i];
            if i >= self.stop && !space(c) {
                return i;
            }
            if let Some(states) = &mut self.states
                && i >= next_state
                && !space(c)
                && space(b[i - 1])
            {
                states.push((i as u32, self.st.clone()));
                next_state = i + STATE_EVERY.max(self.st.open.len());
            }
            match c {
                b' ' | b'\t' | b'\r' | b'\n' => i += 1,
                b'#' => {
                    let end = b[i..]
                        .iter()
                        .position(|&c| c == b'\n' || c == b'\r')
                        .map_or(b.len(), |p| i + p);
                    self.push(TokenKind::Comment, i, end);
                    i = end;
                }
                b'<' => {
                    if self.comparison() {
                        let len = if b[i..].starts_with(b"<=") { 2 } else { 1 };
                        self.push(TokenKind::Punct, i, i + len);
                        if let Some(t) = self.out.last_mut() {
                            t.less_than = true;
                        }
                        i += len;
                    } else if let Some(end) = self.iri_end(i) {
                        self.push(TokenKind::Iri, i, end);
                        i = end;
                    } else {
                        let len = if b[i..].starts_with(b"<<(") {
                            3
                        } else if b[i..].starts_with(b"<<") || b[i..].starts_with(b"<=") {
                            2
                        } else {
                            1
                        };
                        self.push(TokenKind::Punct, i, i + len);
                        i += len;
                    }
                }
                b'"' | b'\'' => match self.string_end(i) {
                    Ok(end) => {
                        self.push(TokenKind::String, i, end);
                        i = end;
                    }
                    Err(end) => {
                        self.push(TokenKind::Error, i, end);
                        i = end;
                    }
                },
                b'0'..=b'9' => {
                    let end = self.number(i);
                    self.push(TokenKind::Number, i, end);
                    i = end;
                }
                b'.' if b.get(i + 1).is_some_and(u8::is_ascii_digit) => {
                    let end = self.number(i);
                    self.push(TokenKind::Number, i, end);
                    i = end;
                }
                b'?' | b'$' => {
                    let first = self
                        .char_at(i + 1)
                        .filter(|&c| is_pn_chars_u(c) || c.is_ascii_digit());
                    if first.is_some() {
                        let mut j = i + 1;
                        while let Some(c) = self.char_at(j).filter(|&c| is_varname_rest(c)) {
                            j += c.len_utf8();
                        }
                        self.push(TokenKind::Var, i, j);
                        i = j;
                    } else {
                        let kind = if c == b'?' {
                            TokenKind::Punct
                        } else {
                            TokenKind::Error
                        };
                        self.push(kind, i, i + 1);
                        i += 1;
                    }
                }
                b'@' => {
                    let letters = |mut k: usize, digits: bool| {
                        let from = k;
                        while b.get(k).is_some_and(|c| {
                            c.is_ascii_alphabetic() || (digits && c.is_ascii_digit())
                        }) {
                            k += 1;
                        }
                        (k > from).then_some(k)
                    };
                    match letters(i + 1, false) {
                        Some(mut end) => {
                            while b.get(end) == Some(&b'-') && b.get(end + 1) != Some(&b'-') {
                                match letters(end + 1, true) {
                                    Some(e) => end = e,
                                    None => break,
                                }
                            }
                            if b[end..].starts_with(b"--")
                                && let Some(e) = letters(end + 2, false)
                            {
                                end = e;
                            }
                            self.push(TokenKind::LangTag, i, end);
                            i = end;
                        }
                        None => {
                            self.push(TokenKind::Error, i, i + 1);
                            i += 1;
                        }
                    }
                }
                b'_' if b.get(i + 1) == Some(&b':') => {
                    let mut j = i + 2;
                    let mut end = j;
                    if self
                        .char_at(j)
                        .is_some_and(|c| is_pn_chars_u(c) || c.is_ascii_digit())
                    {
                        while let Some(c) = self.char_at(j) {
                            if c == '.' {
                                j += 1;
                                continue;
                            }
                            if !is_pn_chars(c) {
                                break;
                            }
                            j += c.len_utf8();
                            end = j;
                        }
                    }
                    let kind = if end > i + 2 {
                        TokenKind::BlankNode
                    } else {
                        TokenKind::Error
                    };
                    self.push(kind, i, end);
                    i = end;
                }
                b':' => {
                    let end = self.local_end(i + 1);
                    self.push(TokenKind::PName, i, end);
                    i = end;
                }
                _ if c >= 0x80 || c.is_ascii_alphabetic() => {
                    let ch = self.char_at(i).unwrap_or('\u{FFFD}');
                    if !is_pn_chars_base(ch) {
                        self.push(TokenKind::Error, i, i + ch.len_utf8());
                        i += ch.len_utf8();
                        continue;
                    }
                    let pend = self.prefix_end(i);
                    // After the keyword, `PREFIX:` is the name it declares;
                    // inside brackets, where nothing is declared, it is a name
                    // (`{ prefix: <p> <o> }`).
                    let declared = self.st.last[0].is_some_and(|t| t.word == Some("PREFIX"));
                    let prefix_kw = src_eq(&self.src[i..pend], "PREFIX")
                        && !declared
                        && self.st.open.is_empty()
                        && self.iri_after(pend + 1);
                    if b.get(pend) == Some(&b':') && !prefix_kw {
                        let end = self.local_end(pend + 1);
                        self.push(TokenKind::PName, i, end);
                        i = end;
                        continue;
                    }
                    // A word: keywords are ASCII, so a non-ASCII name
                    // character makes it a word that is none, still one token.
                    let wend = self.src[i..]
                        .char_indices()
                        .find(|&(_, c)| {
                            !(c.is_ascii_alphanumeric()
                                || c == '_'
                                || !c.is_ascii() && is_pn_chars(c))
                        })
                        .map_or(b.len(), |(p, _)| i + p);
                    let w = &self.src[i..wend];
                    let kind = if w == "a" {
                        TokenKind::A
                    } else if w.eq_ignore_ascii_case("true") || w.eq_ignore_ascii_case("false") {
                        TokenKind::Boolean
                    } else if keyword(w).is_some() {
                        TokenKind::Keyword
                    } else if function(w).is_some() {
                        TokenKind::Function
                    } else {
                        TokenKind::Error
                    };
                    self.push(kind, i, wend);
                    i = wend;
                }
                _ => {
                    let two = |s: &[u8]| b[i..].starts_with(s);
                    let len = if two(b")>>") {
                        3
                    } else if two(b">>")
                        || two(b">=")
                        || two(b"{|")
                        || two(b"|}")
                        || two(b"||")
                        || two(b"&&")
                        || two(b"!=")
                        || two(b"^^")
                    {
                        2
                    } else if b"{}()[].,;*+-/!^|=~>".contains(&c) {
                        1
                    } else {
                        0
                    };
                    if len == 0 {
                        let n = self.char_at(i).map_or(1, char::len_utf8);
                        self.push(TokenKind::Error, i, i + n);
                        i += n;
                    } else {
                        self.push(TokenKind::Punct, i, i + len);
                        i += len;
                    }
                }
            }
        }
        b.len()
    }
}

fn src_eq(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// End of an exponent (`e`, sign, digits) at `k`.
fn exponent(b: &[u8], k: usize) -> Option<usize> {
    if !matches!(b.get(k), Some(b'e' | b'E')) {
        return None;
    }
    let mut j = k + 1;
    if matches!(b.get(j), Some(b'+' | b'-')) {
        j += 1;
    }
    let from = j;
    while b.get(j).is_some_and(u8::is_ascii_digit) {
        j += 1;
    }
    (j > from).then_some(j)
}

/// Every token of `src`, comments included, in order.
pub fn tokenize(src: &str) -> Vec<Token> {
    lex(src, State::default(), false, usize::MAX).0
}

/// [`tokenize`], with the state at token starts after whitespace about
/// every [`STATE_EVERY`] bytes, the first at 0: places
/// [`resume`] may lex a part of `src` from.
pub(crate) fn tokenize_with_states(src: &str) -> (Vec<Token>, Vec<(u32, State)>) {
    let (out, _, states, _) = lex(src, State::default(), true, usize::MAX);
    (out, states)
}

/// (kind, span) of every token of `src` lexed from `state`, and the state
/// after the last.
pub(crate) fn resume(src: &str, state: State) -> (Vec<(TokenKind, Span)>, State) {
    let (out, state, _) = resume_until(src, state, usize::MAX);
    (out, state)
}

/// [`resume`] up to the first token start at or past `at`, a place it may
/// resume from (the text after it is not edited): the tokens before it, the
/// state there, and the offset (the end of `src` when there is none).
pub(crate) fn resume_until(
    src: &str,
    state: State,
    at: usize,
) -> (Vec<(TokenKind, Span)>, State, usize) {
    let (out, state, _, stop) = lex(src, state, false, at);
    (out.iter().map(|t| (t.kind, t.span)).collect(), state, stop)
}

/// (kind, span) of every token of `src`, for `syntax::names::token_edits`.
pub(crate) fn kinds(src: &str) -> Vec<(TokenKind, Span)> {
    resume(src, State::default()).0
}

fn lex(
    src: &str,
    st: State,
    keep_states: bool,
    stop: usize,
) -> (Vec<Token>, State, Vec<(u32, State)>, usize) {
    let mut l = Lexer {
        src,
        b: src.as_bytes(),
        out: Vec::with_capacity(src.len() / 4),
        st,
        states: keep_states.then(|| vec![(0, State::default())]),
        stop,
    };
    let at = l.run();
    #[cfg(test)]
    LEXED.with(|n| n.set(n.get() + at));
    (l.out, l.st, l.states.unwrap_or_default(), at)
}

/// Nesting `spargebra` is not given: it recurses per level, and a few
/// thousand levels overflow a worker thread's stack. No query comes near.
const MAX_NESTING: u32 = 256;

/// `OPTIONAL` and `MINUS` clauses `spargebra` is not given: each nests the
/// algebra one level deeper (about 20,000 overflow an 8 MB stack).
const MAX_OPTIONALS: u32 = 4096;

// `spargebra` builds and `spareval` plans a chain of binary operators, a
// property path or a run of `!` one level deeper per element, and both
// recurse over it. Measured on an 8 MiB stack (release build; `Document`
// parse, `query::run` and the formatter), the process aborts at about
//
//   `||` or `&&` chain      8,000 operators (`query::run`; parse alone 128,000)
//   `+ - * /` chain        12,500           (`query::run`; parse alone 16,000)
//   `/` path               17,000 or more   (parse; `query::run` is too slow to reach it)
//   `|` path                9,000           (`query::run`; parse alone 84,000)
//   `!` run                12,500           (`query::run`; parse alone 15,500)
//
// Each limit is the lowest abort point of its kind divided by four, rounded.
// No query comes near.

/// Operators (`||`, `&&`, `+`, `-`, `*`, `/`) in one expression.
pub(crate) const MAX_OPERATORS: u32 = 2000;

/// `/` and `|` in one property path.
pub(crate) const MAX_PATH_STEPS: u32 = 2000;

/// `!`, `+` and `-` one after another.
pub(crate) const MAX_UNARY: u32 = 3000;

/// The kinds of chain counted: indexes of [`Frame::runs`] and [`LIMITS`].
const OPERATORS: usize = 0;
const PATH: usize = 1;
const UNARY: usize = 2;
const LIMITS: [u32; 3] = [MAX_OPERATORS, MAX_PATH_STEPS, MAX_UNARY];

/// One kind of chain at one bracket level.
#[derive(Clone, Copy, Default)]
struct Run {
    /// Elements of the chain being read.
    len: u32,
    /// The longest chain that closed inside a bracket of this chain: the
    /// recursion goes through it on top of this one.
    inner: u32,
    /// The longest total of a chain that ended at this level.
    worst: u32,
}

impl Run {
    /// The chain ends here. Its total is the longest so far at this level.
    fn end(&mut self) -> u32 {
        self.worst = self.worst.max(self.len + self.inner);
        self.len = 0;
        self.inner = 0;
        self.worst
    }
}

/// A bracket level of the text: its chains, by kind.
struct Frame {
    /// A `(` level: where an expression's operators are.
    paren: bool,
    runs: [Run; 3],
}

impl Frame {
    fn new(paren: bool) -> Frame {
        Frame {
            paren,
            runs: [Run::default(); 3],
        }
    }
}

/// Why a chain of `kind` is too long.
fn too_long(kind: usize) -> String {
    let n = LIMITS[kind];
    let what = match kind {
        OPERATORS => "operators in one expression",
        PATH => "steps in one property path",
        _ => "unary operators in a row",
    };
    format!("SPARQL syntax error: too large to check (more than {n} {what})")
}

/// Why `spargebra` is not given the text, and where: the bracket that opens
/// nesting level [`MAX_NESTING`] + 1, the `OPTIONAL` / `MINUS` past
/// [`MAX_OPTIONALS`], or the token that makes an expression, a property path
/// or a run of unary operators longer than [`MAX_OPERATORS`],
/// [`MAX_PATH_STEPS`] or [`MAX_UNARY`]. A chain counts with the longest chain
/// inside its brackets, which the recursion also goes through.
pub(crate) fn too_complex(text: &str, tokens: &[Token]) -> Option<(Span, String)> {
    let mut depth = 0u32;
    let mut optionals = 0u32;
    let mut frames = vec![Frame::new(false)];
    for t in tokens {
        if t.kind == TokenKind::Comment {
            continue;
        }
        let word = t.text(text);
        let w = if t.kind == TokenKind::Punct { word } else { "" };
        let open = matches!(w, "{" | "(" | "[" | "<<" | "<<(" | "{|");
        let close = matches!(w, "}" | ")" | "]" | ">>" | ")>>" | "|}");
        let frame = frames.last_mut().expect("the root frame stays");

        // A run of unary operators goes on. Any other token but a bracket's
        // opening ends it (the chains in a bracket add to it).
        if matches!(w, "!" | "+" | "-") {
            let run = &mut frame.runs[UNARY];
            run.len += 1;
            if run.len + run.inner > MAX_UNARY {
                return Some((t.span, too_long(UNARY)));
            }
        } else if !open && frame.runs[UNARY].end() > MAX_UNARY {
            return Some((t.span, too_long(UNARY)));
        }
        if frame.paren && matches!(w, "||" | "&&" | "+" | "-" | "*" | "/") {
            let run = &mut frame.runs[OPERATORS];
            run.len += 1;
            if run.len + run.inner > MAX_OPERATORS {
                return Some((t.span, too_long(OPERATORS)));
            }
        }
        if matches!(w, "/" | "|") {
            let run = &mut frame.runs[PATH];
            run.len += 1;
            if run.len + run.inner > MAX_PATH_STEPS {
                return Some((t.span, too_long(PATH)));
            }
        }
        // A separator ends the expression or the path. So does a group
        // opening outside an expression.
        if matches!(w, "." | ";" | ",") || (w == "{" && !frame.paren) {
            for kind in [OPERATORS, PATH] {
                if frame.runs[kind].end() > LIMITS[kind] {
                    return Some((t.span, too_long(kind)));
                }
            }
        }

        if open {
            depth += 1;
            if depth > MAX_NESTING {
                return Some((
                    t.span,
                    format!(
                        "SPARQL syntax error: nested too deeply (more than {MAX_NESTING} levels)"
                    ),
                ));
            }
            frames.push(Frame::new(w == "("));
        } else if close {
            depth = depth.saturating_sub(1);
            if frames.len() > 1 {
                if let Some(why) = close_frame(&mut frames, t.span) {
                    return Some(why);
                }
                // The closing bracket ends the unary run around it, and a
                // group's the chains of the level (a group is no operand).
                let outer = frames.last_mut().expect("the root frame stays");
                let ended: &[usize] = if w == "}" && !outer.paren {
                    &[OPERATORS, PATH, UNARY]
                } else {
                    &[UNARY]
                };
                for &kind in ended {
                    if outer.runs[kind].end() > LIMITS[kind] {
                        return Some((t.span, too_long(kind)));
                    }
                }
            }
        } else if t.kind == TokenKind::Keyword
            && (word.eq_ignore_ascii_case("OPTIONAL") || word.eq_ignore_ascii_case("MINUS"))
        {
            optionals += 1;
            if optionals > MAX_OPTIONALS {
                return Some((
                    t.span,
                    format!(
                        "SPARQL syntax error: too large to check (more than {MAX_OPTIONALS} OPTIONAL and MINUS clauses)"
                    ),
                ));
            }
        }
    }
    // Brackets left open: the chains in them count the same.
    let at = tokens.last().map_or(Span::new(0, 0), |t| t.span);
    while frames.len() > 1 {
        if let Some(why) = close_frame(&mut frames, at) {
            return Some(why);
        }
    }
    let root = frames.last_mut().expect("the root frame stays");
    (0..LIMITS.len())
        .find_map(|kind| (root.runs[kind].end() > LIMITS[kind]).then(|| (at, too_long(kind))))
}

/// Pops the innermost frame: its chains add to the chains of the level
/// around it. `Some` when one is too long.
fn close_frame(frames: &mut Vec<Frame>, at: Span) -> Option<(Span, String)> {
    let mut child = frames.pop()?;
    let outer = frames.last_mut()?;
    for (kind, limit) in LIMITS.iter().enumerate() {
        let total = child.runs[kind].end();
        if total > *limit {
            return Some((at, too_long(kind)));
        }
        outer.runs[kind].inner = outer.runs[kind].inner.max(total);
    }
    None
}

#[cfg(test)]
thread_local! {
    /// Bytes this thread has lexed: an edit's cost without a clock.
    pub(crate) static LEXED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
