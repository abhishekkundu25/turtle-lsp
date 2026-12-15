//! Completion inside JSON-LD.
//!
//! The slot comes from the text before the cursor, read with the parser's
//! tokens as JSON that may be half typed (an unclosed string ends at its
//! line, a comment is skipped): a key (in quotes or not), an `@type` value
//! (or a value of one of its aliases), or nothing. A cursor in a comment has
//! no slot.
//! What is offered comes from the active context of the innermost object
//! around the cursor ([`crate::jsonld::SourceIndex::scope_at`]):
//!
//! - keys: keywords, the context's terms, `prefix:` for its prefixes, the
//!   workspace's properties under `@vocab` by local name, and compact IRIs
//!   `prefix:local` of properties in the context's namespaces;
//! - `@type` values: classes the same way.
//!
//! Typing `prefix:` for a prefix the context lacks but the prefix catalogue
//! knows offers that vocabulary's terms, and accepting one adds the prefix to
//! the nearest `@context` object. (The idea is SWLS's, the Semantic Web
//! Language Server by IMEC – IDLab – Ghent University, MIT licensed; no code
//! is taken from it.)
//!
//! Ranking, item building and resolve are Turtle's: the item's text edit
//! replaces the word between the quotes, never the quotes.

use super::ranking::{self, Subject};
use super::{
    Best, Candidate, LIMIT, Slot, finish, fuzzy, guess_kind, items, local_name_candidates,
    namespace_terms, prefix_candidates, prefixed_terms,
};
use crate::analysis::{Analysis, Encoding};
use crate::features::prefixes::Scope;
use crate::jsonld::context::{ActiveContext, is_keyword};
use crate::jsonld::context_edit::{MEMBER, context_edit};
use crate::jsonld::json::{self, TokenKind};
use crate::jsonld::source::UseRole;
use crate::knowledge::Knowledge;
use crate::syntax::{Iri, PrefixMap, Span};
use crate::vocab::{TermKind, VOCABS};
use lsp_types::*;
use rustc_hash::FxHashSet;
use std::cell::RefCell;

/// Keywords offered in a key.
const KEYWORDS: &[&str] = &[
    "@id",
    "@type",
    "@context",
    "@graph",
    "@reverse",
    "@included",
    "@nest",
    "@value",
    "@language",
    "@direction",
    "@list",
    "@set",
    "@index",
];

/// What belongs at the cursor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    Key,
    Type,
}

/// Where the cursor is, from [`scan`].
struct Cursor {
    place: Option<Place>,
    /// The word to replace: inside the quotes, or a bare word.
    word: (usize, usize),
    quoted: bool,
    /// The `{` of each object around the cursor, outermost first.
    objects: Vec<usize>,
}

pub(super) fn complete(
    a: &Analysis,
    k: &Knowledge,
    enc: Encoding,
    offset: usize,
) -> CompletionResponse {
    complete_cut(a, k, enc, offset, true)
}

/// [`complete`], with the long lists cut to what would be shown when `cut`
/// (else built whole, which gives the same items).
fn complete_cut(
    a: &Analysis,
    k: &Knowledge,
    enc: Encoding,
    offset: usize,
    cut: bool,
) -> CompletionResponse {
    let empty = CompletionResponse::Array(vec![]);
    let text: &str = &a.text;
    let index = &a.source_index;
    let scope = index.scope_at(offset as u32);
    let initial;
    let ctx = match scope {
        Some(s) => index.context(s),
        None => {
            initial = ActiveContext::new(None);
            &initial
        }
    };
    let is_type =
        |key: &str| key == "@type" || ctx.term(key).and_then(|d| d.iri.as_deref()) == Some("@type");
    let cur = scan(text, offset, &is_type);
    let Some(place) = cur.place else {
        return empty;
    };
    let typed = &text[cur.word.0..offset];
    let slot = match place {
        Place::Key => Slot::Predicate,
        Place::Type => Slot::Class,
    };
    let prefixes = Scope::at(a, offset as u32);

    // Ranked first: the long lists are cut around what the ranking moves up.
    let ranked = match place {
        Place::Key => {
            let types = scope
                .filter(|s| cur.objects.last() == Some(&(s.span.start as usize)))
                .map(|s| types_in(a, s.span))
                .unwrap_or_default();
            (!types.is_empty()).then(|| {
                ranking::predicates_for(
                    k,
                    &[Subject {
                        types,
                        path: vec![],
                    }],
                    &prefixes,
                )
            })
        }
        Place::Type => None,
    };
    let promoted = |i: Iri| ranked.as_ref().is_some_and(|r| r.iris.contains_key(&i));
    let best = cut.then_some(Best {
        typed,
        promoted: &promoted,
    });
    // One item per IRI, the first way of writing it (terms, then
    // vocab-relative names, then compact IRIs), and only what fits the
    // slot: checked before a long list is cut, so that the terms it keeps
    // fill it.
    let seen = RefCell::new(Seen::default());
    let first = |iri: &str| seen.borrow_mut().insert(iri);
    let fits = |iri: &str, vocab: Option<TermKind>| fits(place, k, iri, vocab) && first(iri);

    let mut cands: Vec<Candidate> = Vec::new();
    let mut incomplete = false;
    if let Some((pfx, local)) = typed.split_once(':') {
        match prefixed_terms(k, pfx, local, slot, &prefixes, best, &fits) {
            Some(c) => cands = c,
            None => return empty,
        }
    } else {
        incomplete = true;
        if place == Place::Key {
            for kw in KEYWORDS {
                if typed.is_empty() || kw.starts_with(typed) || kw[1..].starts_with(typed) {
                    cands.push(Candidate::plain(
                        kw.to_string(),
                        CompletionItemKind::KEYWORD,
                        "keyword".into(),
                        2,
                    ));
                }
            }
        }
        term_candidates(&mut cands, ctx, typed, place, k);
        cands.retain(|c| c.iri.as_deref().is_none_or(first));
        if let Some(vocab) = ctx.vocab() {
            // A word under `@vocab`: no colon, and no term of that name.
            let under_vocab = |iri: &str, kind: Option<TermKind>| {
                let local = &iri[vocab.len()..];
                !local.contains(':') && ctx.term(local).is_none() && fits(iri, kind)
            };
            let label = |l: &str| l.to_string();
            cands.extend(namespace_terms(
                k,
                vocab,
                typed,
                slot,
                &label,
                None,
                best,
                &under_vocab,
            ));
        }
        if !typed.starts_with('@') {
            prefix_candidates(&mut cands, typed, &prefixes, "@context", false);
            if !typed.is_empty() {
                let mut namespaces = FxHashSet::default();
                for (p, ns) in prefixes.iter() {
                    if namespaces.insert(ns.as_str()) {
                        let label = |l: &str| format!("{p}:{l}");
                        cands.extend(namespace_terms(
                            k, ns, typed, slot, &label, None, best, &fits,
                        ));
                    }
                }
            }
            local_name_candidates(&mut cands, typed, slot, &prefixes, &fits);
        }
    }
    // A prefix is added only under a name no term has: a second member of
    // that name would be a duplicate key, and the compact IRI would not
    // read back.
    cands.retain(|c| !c.import.as_ref().is_some_and(|(p, _)| prefixes.taken(p)));

    if let Some(ranked) = ranked {
        incomplete |= apply_ranking(&mut cands, ranked, typed, ctx, &prefixes);
    }

    incomplete |= finish(
        &mut cands,
        ranking::Ranking::default(),
        slot,
        typed,
        k,
        &prefixes,
    );
    let (start, end) = cur.word;
    let replace = a.range(enc, Span::new(start as u32, end as u32));
    let insertion = std::cell::OnceCell::new();
    let mut items = items(cands, replace, &prefixes, "@context", |p, ns| {
        let (at, del, new_text) = insertion
            .get_or_init(|| context_edit(text, &cur.objects, offset))
            .clone();
        let member = format!(
            "{}: {}",
            serde_json::to_string(p).unwrap_or_default(),
            serde_json::to_string(ns).unwrap_or_default()
        );
        TextEdit {
            range: Range::new(
                a.position(enc, at as u32),
                a.position(enc, (at + del) as u32),
            ),
            new_text: new_text.replace(MEMBER, &member),
        }
    });
    // The label is the name; the edit writes it as JSON.
    for item in &mut items {
        if let Some(CompletionTextEdit::Edit(e)) = &mut item.text_edit {
            e.new_text = if cur.quoted {
                json::escape(&e.new_text)
            } else {
                json::quoted(&e.new_text)
            };
        }
    }
    CompletionResponse::List(CompletionList {
        is_incomplete: incomplete,
        items,
    })
}

/// The context's terms that fit `place`: in a key, every term but prefixes
/// and classes (aliases as keywords); in an `@type` value, terms for
/// classes. All of them when there are few (the client filters), else those
/// matching `typed`.
fn term_candidates(
    cands: &mut Vec<Candidate>,
    ctx: &ActiveContext,
    typed: &str,
    place: Place,
    k: &Knowledge,
) {
    let few = ctx.terms().count() <= LIMIT;
    for (term, d) in ctx.terms() {
        let Some(iri) = d.iri.as_deref() else {
            continue;
        };
        if d.prefix || !(few || fuzzy(typed, term)) {
            continue;
        }
        if is_keyword(iri) {
            if place == Place::Key {
                cands.push(Candidate::plain(
                    term.to_string(),
                    CompletionItemKind::KEYWORD,
                    iri.to_string(),
                    1,
                ));
            }
            continue;
        }
        let kind = kind_of(k, iri);
        let fits = match place {
            Place::Key => kind != Some(TermKind::Class),
            Place::Type => {
                kind == Some(TermKind::Class)
                    || (kind.is_none() && term.starts_with(char::is_uppercase))
            }
        };
        if !fits {
            continue;
        }
        cands.push(Candidate {
            tier: ranking::NONE,
            label: term.to_string(),
            kind: match place {
                Place::Key => CompletionItemKind::PROPERTY,
                Place::Type => CompletionItemKind::CLASS,
            },
            detail: iri.to_string(),
            iri: Some(iri.to_string()),
            rank: 0,
            import: None,
        });
    }
}

/// What the bundled vocabularies or the workspace say `iri` is; `None` when
/// neither knows it.
fn kind_of(k: &Knowledge, iri: &str) -> Option<TermKind> {
    if let Some(t) = VOCABS.lookup(iri).and_then(|(v, l)| v.term(l)) {
        return Some(t.kind);
    }
    let i = Iri::get(iri)?;
    if !k.instances(&i).is_empty() {
        return Some(TermKind::Class);
    }
    match guess_kind(k, &i) {
        TermKind::Individual if !k.is_described(&i) => None,
        kind => Some(kind),
    }
}

/// Whether a term belongs at `place`: in a key a property; in an `@type`
/// value a class, or a workspace term guessed an individual that has
/// instances. `vocab` is its kind in the bundled vocabulary; a workspace
/// term's is guessed as its candidate's is.
fn fits(place: Place, k: &Knowledge, iri: &str, vocab: Option<TermKind>) -> bool {
    let kind = match vocab {
        Some(kind) => kind,
        None => match Iri::get(iri) {
            Some(i) => guess_kind(k, &i),
            None => return false,
        },
    };
    match (place, kind) {
        (Place::Key, kind) => kind == TermKind::Property,
        (Place::Type, TermKind::Class) => true,
        (Place::Type, TermKind::Individual) => {
            vocab.is_none() && Iri::get(iri).is_some_and(|i| !k.instances(&i).is_empty())
        }
        (Place::Type, TermKind::Property) => false,
    }
}

/// The IRIs offered so far.
#[derive(Default)]
struct Seen {
    iris: FxHashSet<Iri>,
    /// Those not interned (bundled vocabulary terms).
    others: FxHashSet<String>,
}

impl Seen {
    /// Whether `iri` was not offered yet; it is after.
    fn insert(&mut self, iri: &str) -> bool {
        match Iri::get(iri) {
            // Not interned at the first insert, it may be by now.
            Some(i) => !self.others.contains(iri) && self.iris.insert(i),
            None => self.others.insert(iri.to_string()),
        }
    }
}

/// The `@type` values of the object `span` itself (not of objects inside it).
fn types_in(a: &Analysis, span: Span) -> Vec<Iri> {
    let index = &a.source_index;
    let uses = &index.uses;
    let from = uses.partition_point(|u| u.span.start < span.start);
    uses[from..]
        .iter()
        .take_while(|u| u.span.start < span.end)
        .filter(|u| u.role == UseRole::Type)
        .filter(|u| index.scope_at(u.span.start).is_some_and(|s| s.span == span))
        .filter_map(|u| Iri::get(u.iri.as_deref()?))
        .collect()
}

/// Tags the candidates the ranking knows about and adds the ranked
/// properties not offered yet, written for this context. Returns whether the
/// ranking left some out.
fn apply_ranking(
    cands: &mut Vec<Candidate>,
    ranked: ranking::Ranking,
    typed: &str,
    ctx: &ActiveContext,
    prefixes: &PrefixMap,
) -> bool {
    let mut present: FxHashSet<Iri> = FxHashSet::default();
    for c in cands.iter_mut() {
        let Some(iri) = c.iri.as_deref().and_then(Iri::get) else {
            continue;
        };
        present.insert(iri);
        if let Some(h) = ranked.iris.get(&iri) {
            c.tier = h.tier;
            if let Some(d) = &h.detail {
                c.detail = d.clone();
            }
        }
    }
    for (iri, h) in &ranked.iris {
        if present.contains(iri) {
            continue;
        }
        let label = written(iri, ctx, prefixes);
        if !fuzzy(typed, &label) {
            continue;
        }
        cands.push(Candidate {
            tier: h.tier,
            label,
            kind: CompletionItemKind::PROPERTY,
            detail: h.detail.clone().unwrap_or_else(|| iri.to_string()),
            iri: Some(iri.to_string()),
            rank: 0,
            import: None,
        });
    }
    ranked.truncated
}

/// How to write `iri` as a key here: a term, a word under `@vocab`, a
/// compact IRI, else in full.
fn written(iri: &str, ctx: &ActiveContext, prefixes: &PrefixMap) -> String {
    if let Some((t, _)) = ctx
        .terms()
        .filter(|(_, d)| !d.prefix && d.iri.as_deref() == Some(iri))
        .min_by_key(|(t, _)| (t.len(), *t))
    {
        return t.to_string();
    }
    if let Some(local) = ctx.vocab().and_then(|v| iri.strip_prefix(v))
        && !local.is_empty()
        && !local.contains([':', '/', '#'])
        && ctx.term(local).is_none()
    {
        return local.to_string();
    }
    super::shorten(iri, prefixes).unwrap_or_else(|| iri.to_string())
}

// ---- the text around the cursor ----

#[derive(Clone, Copy, PartialEq, Eq)]
enum Expect {
    Key,
    Colon,
    Value,
}

enum Frame {
    Object {
        start: usize,
        expect: Expect,
        key: Option<(usize, usize)>,
        in_context: bool,
    },
    Array {
        key: Option<(usize, usize)>,
        in_context: bool,
    },
}

impl Frame {
    fn in_context(&self) -> bool {
        match self {
            Frame::Object { in_context, .. } | Frame::Array { in_context, .. } => *in_context,
        }
    }
}

/// A token that is a bare word, or the start of one. `ex:a` (`ex`, `:`, `a`)
/// is one word too: a colon belongs to a word when a word that is no JSON
/// value touches it on the right. Any other colon is the member's separator.
fn is_bare_token(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Number | TokenKind::Literal | TokenKind::Invalid
    )
}

fn is_bare(c: u8) -> bool {
    !(c.is_ascii_whitespace() || matches!(c, b'"' | b',' | b':' | b'{' | b'}' | b'[' | b']'))
}

/// Scans the JSON before `offset` (forgiving errors) for what the cursor is
/// in. `is_type(key)` tells whether a key's value is an `@type` value.
///
/// It reads the parser's tokens ([`json::lex`]), so a quote in a comment is
/// no string here either, each object it reports is a `{` token, and a bare
/// word is the tokens the parser reads as one.
fn scan(text: &str, offset: usize, is_type: &dyn Fn(&str) -> bool) -> Cursor {
    let b = text.as_bytes();
    let mut stack: Vec<Frame> = Vec::new();
    let mut in_string: Option<(usize, usize)> = None;
    // The run of touching bare tokens (`ex`, `:`, `a`) the last token ends.
    let mut bare: Option<(usize, usize)> = None;
    // That run with a colon that touches it, until the next token says
    // whether the colon is part of the word.
    let mut colon: Option<(usize, usize)> = None;
    let mut lexemes = json::lex(text);
    let mut after = None;
    for l in lexemes.by_ref() {
        let t = l.token;
        let (i, t_end) = (t.span.start as usize, t.span.end as usize);
        if i >= offset {
            after = Some(l);
            break;
        }
        let with_colon = colon.take().filter(|&(_, e)| e == i);
        bare = match (t.kind, with_colon) {
            (TokenKind::Colon, _) => {
                colon = bare.filter(|&(_, e)| e == i).map(|(s, _)| (s, t_end));
                None
            }
            (TokenKind::Invalid, Some((s, _))) => Some((s, t_end)),
            (kind, _) => is_bare_token(kind).then_some((i, t_end)),
        };
        match t.kind {
            TokenKind::Comment => {
                // A line comment, or a block comment left open, takes in the
                // end of its text too.
                if offset < t_end || (offset == t_end && !l.closed) {
                    return Cursor {
                        place: None,
                        word: (offset, offset),
                        quoted: false,
                        objects: Vec::new(),
                    };
                }
            }
            TokenKind::String => {
                // Its closing quote, or (unclosed) the end of its line.
                let end = if l.closed { t_end - 1 } else { t_end };
                if offset <= end {
                    // The cursor is in this string; a bare end runs to the
                    // end of the word.
                    let mut e = end;
                    if !l.closed {
                        e = offset;
                        while e < end && (is_bare(b[e]) || b[e] == b':') {
                            e += 1;
                        }
                    }
                    in_string = Some((i + 1, e));
                    break;
                }
                if let Some(Frame::Object { expect, key, .. }) = stack.last_mut()
                    && *expect == Expect::Key
                {
                    *key = Some((i + 1, end));
                    *expect = Expect::Colon;
                }
            }
            TokenKind::LBrace => {
                let in_context = context_child(&stack, text);
                stack.push(Frame::Object {
                    start: i,
                    expect: Expect::Key,
                    key: None,
                    in_context,
                });
            }
            TokenKind::LBracket => {
                let in_context = context_child(&stack, text);
                let key = match stack.last() {
                    Some(Frame::Object { key, .. }) => *key,
                    _ => None,
                };
                stack.push(Frame::Array { key, in_context });
            }
            TokenKind::RBrace | TokenKind::RBracket => {
                stack.pop();
            }
            TokenKind::Colon => {
                if let Some(Frame::Object { expect, .. }) = stack.last_mut() {
                    *expect = Expect::Value;
                }
            }
            TokenKind::Comma => {
                if let Some(Frame::Object { expect, key, .. }) = stack.last_mut() {
                    *expect = Expect::Key;
                    *key = None;
                }
            }
            TokenKind::Number | TokenKind::Literal | TokenKind::Invalid => {}
        }
    }
    let (word, quoted) = match in_string {
        Some(w) => (w, true),
        None => {
            // The bare run at the cursor, and the bare tokens touching it after.
            let (s, mut e) = bare
                .filter(|&(_, e)| e >= offset)
                .unwrap_or((offset, offset));
            let mut rest = after.into_iter().chain(lexemes).map(|l| l.token);
            while let Some(mut t) = rest.next().filter(|t| t.span.start as usize == e) {
                if t.kind == TokenKind::Colon && e > s {
                    match rest.next() {
                        Some(n) if n.kind == TokenKind::Invalid && n.span.start == t.span.end => {
                            t = n
                        }
                        _ => break,
                    }
                } else if !is_bare_token(t.kind) {
                    break;
                }
                e = t.span.end as usize;
            }
            ((s, e), false)
        }
    };
    let key_is_type = |key: &Option<(usize, usize)>| key.is_some_and(|(s, e)| is_type(&text[s..e]));
    let place = match stack.last() {
        Some(f) if f.in_context() => None,
        Some(Frame::Object {
            expect: Expect::Key,
            ..
        }) => Some(Place::Key),
        Some(Frame::Object {
            expect: Expect::Value,
            key,
            ..
        }) if key_is_type(key) => Some(Place::Type),
        Some(Frame::Array { key, .. }) if key_is_type(key) => Some(Place::Type),
        _ => None,
    };
    // A bare word in a value is a number or a literal, not a type.
    let place = place.filter(|p| quoted || *p == Place::Key);
    let objects = stack
        .iter()
        .filter_map(|f| match f {
            Frame::Object { start, .. } => Some(*start),
            Frame::Array { .. } => None,
        })
        .collect();
    Cursor {
        place,
        word,
        quoted,
        objects,
    }
}

/// Whether a container opened now is inside a `@context`: its parent is, or
/// it is the parent's `@context` value.
fn context_child(stack: &[Frame], text: &str) -> bool {
    match stack.last() {
        None => false,
        Some(f @ Frame::Array { .. }) => f.in_context(),
        Some(Frame::Object {
            in_context, key, ..
        }) => *in_context || key.is_some_and(|(s, e)| &text[s..e] == "@context"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(text: &str) -> (Option<Place>, String, bool) {
        let offset = text.find('|').unwrap();
        let text = text.replace('|', "");
        let c = scan(&text, offset, &|k| k == "@type" || k == "type");
        (c.place, text[c.word.0..c.word.1].to_string(), c.quoted)
    }

    #[test]
    fn finds_the_slot_in_half_typed_json() {
        assert_eq!(
            place(r#"{ "na|me": 1 }"#),
            (Some(Place::Key), "name".into(), true)
        );
        assert_eq!(
            place("{ \"na|\n  \"x\": 1 }"),
            (Some(Place::Key), "na".into(), true)
        );
        assert_eq!(
            place(r#"{ "a": 1, |"#),
            (Some(Place::Key), "".into(), false)
        );
        assert_eq!(
            place(r#"{ "a": 1, fo|"#),
            (Some(Place::Key), "fo".into(), false)
        );
        assert_eq!(
            place(r#"{ "@type": "Wi|dget" }"#),
            (Some(Place::Type), "Widget".into(), true)
        );
        assert_eq!(
            place(r#"{ "type": ["A", "|"#),
            (Some(Place::Type), "".into(), true)
        );
        assert_eq!(place(r#"{ "name": "A|"#).0, None);
        assert_eq!(place(r#"{ "name"|: 1 }"#).0, None);
        assert_eq!(place(r#"{ "@context": { "na|" } }"#).0, None);
        assert_eq!(place(r#"{ "@context": [ "x", { "na|" } ] }"#).0, None);
        assert_eq!(place(r#"{ "@graph": [ { "na|" } ] }"#).0, Some(Place::Key));
        assert_eq!(
            place(r#"{ "a": "x\"y", "@type": "fo:B|"#),
            (Some(Place::Type), "fo:B".into(), true)
        );
    }

    /// Quotes in a comment are not strings: the slot is the one the parser
    /// sees, and a cursor in a comment has none.
    #[test]
    fn comments_are_read_as_the_parser_reads_them() {
        assert_eq!(
            place(r#"{ /* " */ "@type": "Wi|dget" }"#),
            (Some(Place::Type), "Widget".into(), true)
        );
        assert_eq!(
            place("{ // \"\n  \"na|me\": 1 }"),
            (Some(Place::Key), "name".into(), true)
        );
        assert_eq!(place(r#"{ "a": 1, /* "na| */ }"#).0, None);
        assert_eq!(place("{ \"a\": 1, // \"na|\n}").0, None);
        assert_eq!(place("{ \"a\": 1, // na|\n}").0, None);
    }

    /// A bare word is the tokens the parser reads: it stops at a comment or
    /// a string before it, so accepting an item replaces neither.
    #[test]
    fn a_bare_word_is_the_parser_s_tokens() {
        assert_eq!(
            place(r#"{ "a": 1, /* c */ex|"#),
            (Some(Place::Key), "ex".into(), false)
        );
        assert_eq!(place(r#"{ "a": 1, ex:na|me }"#).1, "ex:name");
        assert_eq!(place(r#"{ 'x'ab|"#).1, "ab");
        assert_eq!(
            place(r#"{ "a": 1, |/* c */"#),
            (Some(Place::Key), "".into(), false)
        );
    }

    /// A term is written as a JSON string: escaped between the quotes typed,
    /// quoted for a bare word. The label stays the term's name.
    #[test]
    fn a_term_is_inserted_as_json() {
        use crate::knowledge::Knowledge;
        use std::sync::Arc;
        let accept = |marked: &str| {
            let offset = marked.find('|').unwrap();
            let text = marked.replacen('|', "", 1);
            let a = Analysis::new("file:///t/doc.jsonld".into(), &text, Arc::default(), true);
            let pos = a.position(Encoding::Utf16, offset as u32);
            let k = Knowledge::default();
            let items = match super::super::complete_in(&a, &k, Encoding::Utf16, pos, true) {
                CompletionResponse::List(l) => l.items,
                CompletionResponse::Array(items) => items,
            };
            let item = items
                .into_iter()
                .find(|i| i.label == "a\"b")
                .expect("the term");
            assert_eq!(item.filter_text.as_deref(), Some("a\"b"));
            let Some(CompletionTextEdit::Edit(e)) = item.text_edit else {
                panic!("no edit")
            };
            let from = a.offset(Encoding::Utf16, e.range.start).unwrap() as usize;
            let to = a.offset(Encoding::Utf16, e.range.end).unwrap() as usize;
            format!("{}{}{}", &text[..from], e.new_text, &text[to..])
        };
        assert_eq!(
            accept(r#"{"@context":{"a\"b":"urn:property"},"a|":1}"#),
            r#"{"@context":{"a\"b":"urn:property"},"a\"b":1}"#
        );
        assert_eq!(
            accept(r#"{"@context":{"a\"b":"urn:property"},a|"#),
            r#"{"@context":{"a\"b":"urn:property"},"a\"b""#
        );
    }

    /// The document at `marked` without its `|`, and the items offered there.
    fn items_at(marked: &str) -> (Analysis, Vec<CompletionItem>) {
        use std::sync::Arc;
        let offset = marked.find('|').unwrap();
        let text = marked.replacen('|', "", 1);
        let a = Analysis::new("file:///t/doc.jsonld".into(), &text, Arc::default(), true);
        let pos = a.position(Encoding::Utf16, offset as u32);
        let k = crate::knowledge::Knowledge::default();
        let items = match super::super::complete(&a, &k, Encoding::Utf16, pos) {
            CompletionResponse::List(l) => l.items,
            CompletionResponse::Array(items) => items,
        };
        (a, items)
    }

    /// The text of `a` after `item` is accepted: its edit and its additional
    /// edits.
    fn accepted(a: &Analysis, item: &CompletionItem) -> String {
        let Some(CompletionTextEdit::Edit(main)) = &item.text_edit else {
            panic!("no edit")
        };
        let mut edits: Vec<&TextEdit> = item.additional_text_edits.iter().flatten().collect();
        edits.push(main);
        let offset = |p: Position| a.offset(Encoding::Utf16, p).unwrap() as usize;
        edits.sort_by_key(|e| std::cmp::Reverse(offset(e.range.start)));
        let mut text = a.text.to_string();
        for e in edits {
            text.replace_range(offset(e.range.start)..offset(e.range.end), &e.new_text);
        }
        text
    }

    /// `marked` after the item `label` offered at its `|` is accepted.
    fn accept(marked: &str, label: &str) -> Result<String, String> {
        let (a, items) = items_at(marked);
        let item = items.iter().find(|i| i.label == label);
        let labels = || items.iter().map(|i| &*i.label).collect::<Vec<_>>();
        let item = item.ok_or_else(|| format!("no item {label}: {:?}", labels()))?;
        Ok(accepted(&a, item))
    }

    /// A key written before its value, without quotes: the colon after it is
    /// the member's separator, so accepting an item replaces the key only
    /// and the value stays, whatever it is.
    #[test]
    fn a_key_completion_keeps_the_members_value() {
        let context = r#"{"@context":{"name":"http://example.org/name"},"#;
        let mut failures = Vec::new();
        for (member, value) in [
            ("na|:123}", "123"),
            ("na|:-1.5e+10}", "-1.5e+10"),
            ("na|:true}", "true"),
            ("na|:null}", "null"),
            ("na|:\"x\"}", "\"x\""),
            ("na|: 123}", "123"),
        ] {
            let out = accept(&format!("{context}{member}"), "name").unwrap();
            let doc = json::parse(&out);
            let kept = doc
                .root
                .as_ref()
                .and_then(|r| r.as_object()?.get("name"))
                .map(|m| &out[m.value.span.start as usize..m.value.span.end as usize]);
            if !doc.errors.is_empty() || kept != Some(value) {
                failures.push(format!("{member} gave {out}"));
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    /// The chaos input (seed 42207436534, iteration 80675): a `/* */`
    /// comment with quotes in it. Wherever completion offers a term, the
    /// `@context` edit lands between tokens, never inside one.
    #[test]
    fn the_context_edit_never_cuts_into_a_token() {
        let text = "{/*\n /,/ex:a\", {\"@id\": \"\"}\"ex:b\"]\n  }\n} \"e*/x:p\\u00rop\": {\"\"\n ,   \"@value\"\r: \"value\",\n    \"@type\": [\"ex:a\", \"ex:b\":]\n  }\n}";
        let toks = crate::jsonld::json::tokens(text);
        for offset in (0..=text.len()).filter(|&o| text.is_char_boundary(o)) {
            let c = scan(text, offset, &|k| k == "@type");
            if c.place.is_none() {
                continue;
            }
            let (at, _, _) = context_edit(text, &c.objects, offset);
            let cut = toks
                .iter()
                .find(|t| (t.span.start as usize) < at && at < t.span.end as usize);
            assert!(
                cut.is_none(),
                "at offset {offset} the edit at {at} cuts into {cut:?}"
            );
        }
    }

    fn edit(text: &str) -> String {
        let offset = text.find('|').unwrap();
        let text = text.replace('|', "");
        let c = scan(&text, offset, &|k| k == "@type");
        let (at, del, new) = context_edit(&text, &c.objects, offset);
        let new = new.replace(MEMBER, r#""p": "n""#);
        format!("{}{}{}", &text[..at], new, &text[at + del..])
    }

    #[test]
    fn adds_the_prefix_to_the_nearest_context() {
        assert_eq!(
            edit("{\n  \"@context\": {\n    \"a\": \"b\"\n  },\n  \"x|\"\n}"),
            "{\n  \"@context\": {\n    \"p\": \"n\",\n    \"a\": \"b\"\n  },\n  \"x\"\n}"
        );
        assert_eq!(
            edit(r#"{ "@context": {}, "x|" }"#),
            r#"{ "@context": {"p": "n"}, "x" }"#
        );
        assert_eq!(
            edit(r#"{ "@context": "https://s.org/", "x|" }"#),
            r#"{ "@context": ["https://s.org/", { "p": "n" }], "x" }"#
        );
        assert_eq!(
            edit(r#"{ "@context": ["https://s.org/"], "x|" }"#),
            r#"{ "@context": ["https://s.org/", { "p": "n" }], "x" }"#
        );
        assert_eq!(edit(r#"{ "x|" }"#), r#"{ "@context": { "p": "n" }, "x" }"#);
        // The inner object's own context is nearer.
        assert_eq!(
            edit(r#"{ "@context": { "a": "b" }, "y": { "@context": { "c": "d" }, "x|" } }"#),
            r#"{ "@context": { "a": "b" }, "y": { "@context": { "p": "n", "c": "d" }, "x" } }"#
        );
    }

    /// A prefix is added only under a name no term of the context has: a
    /// second `foaf` member would be a duplicate key, and the compact IRI
    /// would not read back. Whether typed as a compact IRI, a prefix or a
    /// local name.
    #[test]
    fn a_prefix_is_not_added_under_a_term_s_name() {
        use crate::knowledge::Knowledge;
        use std::sync::Arc;
        let added = |marked: &str| -> Vec<String> {
            let offset = marked.find('|').unwrap();
            let text = marked.replacen('|', "", 1);
            let a = Analysis::new("file:///t/doc.jsonld".into(), &text, Arc::default(), true);
            let pos = a.position(Encoding::Utf16, offset as u32);
            let items =
                match super::super::complete(&a, &Knowledge::default(), Encoding::Utf16, pos) {
                    CompletionResponse::List(l) => l.items,
                    CompletionResponse::Array(items) => items,
                };
            items
                .into_iter()
                .flat_map(|i| i.additional_text_edits.unwrap_or_default())
                .map(|e| e.new_text)
                .collect()
        };
        let context = r#"{"@context":{"foaf":{"@id":"urn:field","@prefix":false}},"#;
        for typed in [
            r#""foaf:na|":"Ada"}"#,
            r#""foa|":"Ada"}"#,
            r#""nam|":"Ada"}"#,
        ] {
            let edits = added(&format!("{context}{typed}"));
            assert!(
                edits.iter().all(|e| !e.contains("\"foaf\"")),
                "{typed}: {edits:?}"
            );
        }
        // Not a term: the prefix is added.
        let edits = added(r#"{"@context":{"ex":"urn:ex:"},"foaf:na|":"Ada"}"#);
        assert!(edits.iter().any(|e| e.contains("\"foaf\"")), "{edits:?}");
    }

    /// A `//` comment or an unclosed string, which run to the end of their
    /// line, take in no part of the member.
    #[test]
    fn the_member_lands_outside_comments_and_unclosed_strings() {
        let lexed = |text: &str| -> Vec<String> {
            crate::jsonld::json::tokens(text)
                .iter()
                .map(|t| text[t.span.start as usize..t.span.end as usize].to_string())
                .collect()
        };
        // An unclosed array ends in a comment or an unclosed string: the
        // member goes after its `[`.
        let out = edit(r#"{ "x|": 1, "@context": [ // c"#);
        assert_eq!(out, r#"{ "x": 1, "@context": [{ "p": "n" } // c"#);
        assert_eq!(
            lexed(&out),
            ["{", r#""x""#, ":", "1", ",", r#""@context""#, ":", "["]
                .into_iter()
                .chain(["{", r#""p""#, ":", r#""n""#, "}", "// c"])
                .collect::<Vec<_>>()
        );
        assert_eq!(
            edit(r#"{ "x|": 1, "@context": ["c.jsonld"#),
            r#"{ "x": 1, "@context": [{ "p": "n" }, "c.jsonld"#
        );
        // An unclosed string value: the rest of the array starts a line.
        let out = edit("{ \"@context\": \"c.jsonld\n  \"x|\": 1 }");
        assert_eq!(
            out,
            "{ \"@context\": [\"c.jsonld\n, { \"p\": \"n\" }]\n  \"x\": 1 }"
        );
        assert_eq!(
            lexed(&out)[..6],
            ["{", r#""@context""#, ":", "[", "\"c.jsonld", ","]
        );
    }

    /// A compact IRI listed all 40,000 terms of its namespace (a candidate
    /// each) to keep 200. Labels are built for the terms kept: at most
    /// [`LIMIT`] + 1 per namespace.
    #[test]
    fn labels_are_built_only_for_the_terms_kept() {
        use super::super::tests::{knowledge_of_widgets, labels_for};
        let k = knowledge_of_widgets(40_000);
        let context =
            r#"{"@context": {"ex": "http://example.org/", "ex2": "http://example.org/"}, "#;
        for typed in [
            r#""ex:p|""#,
            r#""p|""#,
            r#""@type": "ex:p|""#,
            r#""@type": "p|""#,
        ] {
            let (labels, items) =
                labels_for(&k, "file:///w/doc.jsonld", &format!("{context}{typed}"));
            assert!(labels <= LIMIT + 1, "{typed}: {labels} labels");
            assert_eq!(items, LIMIT, "{typed}");
        }
        let context =
            r#"{"@context": {"@vocab": "http://example.org/", "ex": "http://example.org/"}, "#;
        let (labels, items) = labels_for(&k, "file:///w/doc.jsonld", &format!(r#"{context}"p|""#));
        assert!(labels <= 2 * (LIMIT + 1), "{labels} labels");
        assert_eq!(items, LIMIT);
    }

    /// The lists cut before the items are built give the items the whole
    /// lists give: with `@vocab`, a term, one namespace under two prefixes,
    /// a namespace inside another, keys and `@type` values, and the ranking
    /// of a typed object.
    #[test]
    fn the_cut_lists_give_the_items_the_whole_lists_give() {
        use super::super::tests::knowledge_of_widgets;
        use crate::knowledge::Knowledge;
        use std::sync::Arc;
        let mut k = knowledge_of_widgets(6000);
        // A shape for `ex:Widget` that requires properties far down the list.
        let shapes = "@prefix ex: <http://example.org/> .\n\
            @prefix sh: <http://www.w3.org/ns/shacl#> .\n\
            ex:S a sh:NodeShape ; sh:targetClass ex:Widget ;\n\
            \x20 sh:property [ sh:path ex:p5958 ; sh:minCount 1 ] , [ sh:path ex:p1 ] .\n";
        let a = Arc::new(Analysis::new(
            "file:///w/shapes.ttl".into(),
            shapes,
            Arc::default(),
            true,
        ));
        k.set("file:///w/shapes.ttl", crate::knowledge::Source::Disk, a);
        let items = |k: &Knowledge, marked: &str, cut: bool| {
            let offset = marked.find('|').unwrap();
            let text = marked.replacen('|', "", 1);
            let a = Analysis::new("file:///w/doc.jsonld".into(), &text, Arc::default(), true);
            match complete_cut(&a, k, Encoding::Utf16, offset, cut) {
                CompletionResponse::List(l) => (
                    l.is_incomplete,
                    l.items
                        .into_iter()
                        .map(|i| format!("{}|{:?}|{:?}", i.label, i.detail, i.sort_text))
                        .collect::<Vec<_>>(),
                ),
                CompletionResponse::Array(items) => {
                    (false, items.into_iter().map(|i| i.label).collect())
                }
            }
        };
        let mut contexts = vec![
            r#""@vocab": "http://example.org/", "ex": "http://example.org/", "p5": "http://example.org/p59""#.to_string(),
            r#""ex": "http://example.org/", "ex2": "http://example.org/", "owl": "http://www.w3.org/2002/07/owl#""#.to_string(),
        ];
        // A namespace inside `ex:`'s, under names that the map holds before
        // or after `ex`.
        for name in ["n", "m", "q", "z", "a1", "nn"] {
            contexts.push(format!(
                r#""ex": "http://example.org/", "{name}": {{"@id": "http://example.org/p5", "@prefix": true}}"#
            ));
        }
        let typed = [
            r#""ex:p|""#,
            r#""ex:P59|""#,
            r#""n:|""#,
            r#""p|""#,
            r#""P59|""#,
            r#""zz|""#,
            r#""9|""#,
            r#""@type": "ex:p|""#,
            r#""@type": "9|""#,
            r#""@type": "p|""#,
            r#""@type": "Cla|""#,
        ];
        let mut full = 0;
        for context in &contexts {
            for typed in typed {
                for object in ["", r#""@type": "ex:Widget", "#] {
                    let doc = format!(r#"{{"@context": {{{context}}}, {object}{typed}"#);
                    let whole = items(&k, &doc, false);
                    full += usize::from(whole.1.len() == LIMIT);
                    assert_eq!(items(&k, &doc, true), whole, "{doc}");
                }
            }
        }
        // Most lists were long enough to be cut.
        assert!(full >= 40, "{full}");
    }
}
