//! Completion inside JSON-LD.
//!
//! The slot comes from the parser's own reading of the text, which may be
//! half typed ([`json::path_to`]: an unclosed string ends at its line, a
//! member starts after a missing comma, a comment is skipped): a key (in
//! quotes or not), an `@type` value (or a value of one of its aliases), or
//! nothing. A cursor in a comment or in a `@context` has no slot.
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
use crate::jsonld::context::{ActiveContext, Container, is_keyword};
use crate::jsonld::context_edit::{MEMBER, Tokens};
use crate::jsonld::json::{self, At};
use crate::jsonld::source::UseRole;
use crate::knowledge::Knowledge;
use crate::syntax::{Iri, PrefixMap, Span};
use crate::vocab::{TermKind, VOCABS};
use lsp_types::*;
use rustc_hash::FxHashSet;
use std::cell::{Cell, RefCell};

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
    // A JSON literal has no RDF properties.
    if index.in_json_literal(offset as u32) {
        return empty;
    }
    // Whether `key` is `keyword` or an alias of it.
    let is = |key: &str, keyword: &str| {
        key == keyword || ctx.term(key).and_then(|d| d.iri.as_deref()) == Some(keyword)
    };
    let (doc, from) = parse_at(a, offset);
    let path = json::path_to(&doc, &text[from..], (offset - from) as u32);
    let is_type = |key: &str| is(key, "@type");
    let found = slot(&path, &text[from..], offset - from, &is_type);
    let Some((place, word, quoted)) = found else {
        return empty;
    };
    let word = Span::new(word.start + from as u32, word.end + from as u32);
    // The keys of a language, index, id or type map are no properties.
    let maps = [
        Container::LANGUAGE,
        Container::INDEX,
        Container::ID,
        Container::TYPE,
    ];
    let map = path.members.last().is_some_and(|m| {
        let own = m.value.as_object().zip(path.objects.last());
        let container = ctx.term(&m.key).map(|d| d.container);
        own.is_some_and(|(o, last)| std::ptr::eq(o, *last))
            && container.is_some_and(|c| maps.iter().any(|m| c.contains(*m)))
    });
    if map && place == Place::Key {
        return empty;
    }
    // The keys the object has beside the one being typed. None of them is
    // offered: a second member of a name would hide the first. With `@value`
    // among them the object is a value object, which takes four keywords.
    let typing = match path.at {
        At::Key(Some(m)) => std::ptr::from_ref(m),
        _ => std::ptr::null(),
    };
    let object = path.objects.last().filter(|_| place == Place::Key);
    let members = object.iter().flat_map(|o| &o.members);
    let keys: FxHashSet<&str> = members
        .filter(|m| !std::ptr::eq(*m, typing))
        .map(|m| &*m.key)
        .collect();
    let compact: FxHashSet<(&str, &str)> = keys.iter().filter_map(|k| k.split_once(':')).collect();
    let free = |p: &str, ns: &str, iri: &str| !compact.contains(&(p, &iri[ns.len()..]));
    let has = |keyword: &str| keys.iter().any(|k| is(k, keyword));
    let value_object = has("@value");
    // Whether a key that is `keyword` fits the object, which has it once,
    // under one name. A value object takes `@type`, `@language`,
    // `@direction` and `@index` beside its `@value`, and `@type` not with
    // one of the next two.
    let fits_object = |keyword: &str| {
        !has(keyword)
            && match keyword {
                "@type" => !(value_object && (has("@language") || has("@direction"))),
                "@language" | "@direction" => !(value_object && has("@type")),
                _ => !value_object || keyword == "@index",
            }
    };
    // What is typed, as the parser reads it: a string with its escapes decoded.
    let typed = &text[word.start as usize..offset];
    let typed = if quoted {
        json::value(typed)
    } else {
        typed.into()
    };
    let typed: &str = &typed;
    let slot = match place {
        Place::Key => Slot::Predicate,
        Place::Type => Slot::Class,
    };
    let prefixes = Scope::at(a, offset as u32);

    // Ranked first: the long lists are cut around what the ranking moves up.
    let ranked = match place {
        Place::Key => {
            let types = scope
                .filter(|s| {
                    path.objects.last().map(|o| o.open.start + from as u32) == Some(s.span.start)
                })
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
        let ns = prefixes.get(pfx).map(String::as_str);
        let ns = ns.or_else(|| VOCABS.by_prefix(pfx).map(|v| v.namespace));
        let fits = |iri: &str, kind| free(pfx, ns.unwrap_or(""), iri) && fits(iri, kind);
        match prefixed_terms(k, pfx, local, slot, &prefixes, best, &fits) {
            Some(c) if !value_object => cands = c,
            _ => return empty,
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
                let free = ctx.term(local).is_none() && !keys.contains(local);
                !local.contains(':') && free && fits(iri, kind)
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
                        let fits = |iri: &str, kind| free(p, ns, iri) && fits(iri, kind);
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
    // The lists that are cut left the object's keys out already.
    cands.retain(|c| {
        // The keyword a candidate is, or (a term) stands for.
        let alias = Some(&c.detail).filter(|d| d.starts_with('@'));
        let keyword = (c.kind == CompletionItemKind::KEYWORD).then(|| alias.unwrap_or(&c.label));
        let fits = keyword.map_or(!value_object, |k| fits_object(k));
        !keys.contains(c.label.as_str()) && fits
    });

    incomplete |= finish(
        &mut cands,
        ranking::Ranking::default(),
        slot,
        typed,
        k,
        &prefixes,
        None,
    );
    let replace = a.range(enc, word);
    // Where a prefix is declared: found for the first item that adds one.
    let insertion = std::cell::OnceCell::new();
    let declared =
        || insertion.get_or_init(|| Tokens::new(text).add_member_in(index, offset, MEMBER));
    // Half-typed text can read so that this place takes in the word (a
    // string that is a key to the parser, and the value of a `@context` by
    // its tokens): two edits of one text. No item adds a prefix then.
    let adds = |c: &Candidate| c.import.as_ref().is_some_and(|(p, _)| !prefixes.taken(p));
    if cands.iter().any(adds) {
        let (at, del, _) = declared();
        let (from, to) = (*at as u32, (at + del) as u32);
        if *del > 0 && from <= word.start && word.end <= to {
            cands.retain(|c| !adds(c));
        }
    }
    let mut items = items(cands, replace, &prefixes, "@context", |p, ns| {
        let (at, del, new_text) = declared().clone();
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
            e.new_text = if quoted {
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

/// The parse that [`json::path_to`] reads for `offset`, and where its text
/// starts in the document's. It costs what the cursor's own object costs,
/// not the document: the index of `a` knows the objects of the document's
/// parse.
///
/// - The text is the innermost closed object around the cursor that
///   expansion read ([`crate::jsonld::SourceIndex::scope_at`]): its parse
///   alone is its part of the document's parse, since nothing before a
///   closed object changes how its text is read. With no such object, the
///   whole text.
/// - A closed object inside it that the cursor is not in is not read
///   ([`json::parse_skipping`]), nor are the items that follow it in an
///   array of such objects: the tree has one object with no member in
///   their place.
fn parse_at(a: &Analysis, offset: usize) -> (json::JsonDoc, usize) {
    let (index, at) = (&a.source_index, offset as u32);
    let mut around = index.scope_at(at);
    while let Some(s) = around.filter(|s| !s.closed) {
        around = index.parent(s);
    }
    let whole = Span::new(0, a.text.len() as u32);
    let read = around.map_or(whole, |s| s.span);
    let scopes = index.scopes();
    // The scope to look at first: the one after the object skipped last and
    // the objects in it (the next item of an array of objects).
    let next = Cell::new(0);
    let ends = |open: u32| {
        let open = open + read.start;
        let mut i = next.get();
        if scopes.get(i).is_none_or(|s| s.span.start != open) {
            i = scopes.partition_point(|s| s.span.start < open);
        }
        let s = scopes.get(i).filter(|s| s.closed && s.span.start == open)?;
        if open < at && at < s.span.end {
            return None;
        }
        // With it go the items after it in an array of objects, each closed
        // and after one `,`, up to the cursor: none of them is read, and the
        // place between two of them is not passed over.
        let (mut end, mut j) = (s.span.end, i + 1);
        loop {
            // Past the objects inside the one skipped.
            j += scopes[j..]
                .iter()
                .take_while(|x| x.span.start < end)
                .count();
            let comma = |x: &&crate::jsonld::source::Scope| {
                let between = &a.text.as_bytes()[end as usize..x.span.start as usize];
                between.iter().filter(|c| !b" \t\n\r".contains(c)).eq(b",")
            };
            match scopes.get(j).filter(comma) {
                Some(x) if x.closed && (at < end || x.span.end <= at) => end = x.span.end,
                _ => break,
            }
        }
        next.set(j);
        Some(end - read.start)
    };
    let text = &a.text[read.start as usize..read.end as usize];
    (json::parse_skipping(text, &ends), read.start as usize)
}

/// What belongs at `offset`, whose place in the text is `path`: the slot,
/// the word to replace (inside the quotes, or a bare word) and whether it is
/// in quotes. `is_type(key)` tells whether a key's value is an `@type`
/// value. `None` where nothing is offered: in a `@context`, in a value that
/// is no type (a bare word is a number or a literal), in a comment, and
/// between tokens where no key goes.
fn slot(
    path: &json::Path,
    text: &str,
    offset: usize,
    is_type: &dyn Fn(&str) -> bool,
) -> Option<(Place, Span, bool)> {
    if path.members.iter().any(|m| &*m.key == "@context") {
        return None;
    }
    let at = offset as u32;
    // A string's text: all of it, or (unclosed, when it runs to the end of
    // its line) to the end of the word at the cursor, which an escape ends
    // too: what follows it stays as it reads.
    // None with the cursor inside an escape of an unclosed string: the
    // escape is no part of a word, and its backslash holds what follows.
    let string = |span: Span, inner: Span| {
        let bytes = text.as_bytes();
        let rest = &bytes[offset..inner.end as usize];
        let ends = |c: &u8| c.is_ascii_whitespace() || br#"",{}[]\"#.contains(c);
        let word = rest.iter().position(ends).unwrap_or(rest.len());
        let closed = span.end > inner.end;
        let typed = &bytes[inner.start as usize..offset];
        let escaping = typed.iter().rev().take_while(|c| **c == b'\\').count() % 2 == 1;
        let end = if closed { inner.end } else { at + word as u32 };
        (closed || !escaping).then(|| Span::new(inner.start, end))
    };
    match path.at {
        At::Key(None) => Some((Place::Key, Span::new(at, at), false)),
        At::Key(Some(m)) if m.key_inner.start > m.key_span.start => {
            Some((Place::Key, string(m.key_span, m.key_inner)?, true))
        }
        At::Key(Some(m)) => Some((Place::Key, json::key_word(m, text), false)),
        At::Value { member, value, .. } if value.as_str().is_some() && is_type(&member.key) => {
            Some((Place::Type, string(value.span, value.inner)?, true))
        }
        At::Value { .. } | At::Comment | At::Outside => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// The slot at `offset` of `text`, the word to replace and whether it
    /// is in quotes.
    fn slot_at(text: &str, offset: usize) -> Option<(Place, Span, bool)> {
        let doc = json::parse(text);
        let path = json::path_to(&doc, text, offset as u32);
        slot(&path, text, offset, &|k| k == "@type" || k == "type")
    }

    fn place(text: &str) -> (Option<Place>, String, bool) {
        let offset = text.find('|').unwrap();
        let text = text.replace('|', "");
        match slot_at(&text, offset) {
            Some((place, word, quoted)) => {
                let word = &text[word.start as usize..word.end as usize];
                (Some(place), word.to_string(), quoted)
            }
            None => (None, String::new(), false),
        }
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

    /// At every offset of a document, whole, half typed and with a bracket
    /// of the wrong kind, the parse of the cursor's object alone gives what
    /// the parse of the document gives: the slot, the word, and the object
    /// around the cursor with its keys.
    #[test]
    fn the_parse_of_the_cursors_object_reads_what_the_whole_parse_reads() {
        let read = |doc: &json::JsonDoc, text: &str, from: usize, offset: usize| {
            let path = json::path_to(doc, &text[from..], (offset - from) as u32);
            let slot = slot(&path, &text[from..], offset - from, &|k| k == "@type");
            let slot = slot.map(|(p, w, q)| (p, w.start as usize + from, w.end as usize + from, q));
            let keys = |o: &&json::Object| o.members.iter().map(|m| m.key.to_string()).collect();
            let object = path.objects.last();
            let object = object.map(|o| (o.open.start as usize + from, keys(o)));
            let object: Option<(usize, Vec<String>)> = object;
            (slot, object, path.at == At::Comment)
        };
        let whole = r#"{ "@context": { "ex": "http://example.org/", "n": { "@id": "ex:n" }, "j": { "@id": "ex:j", "@type": "@json" } },
  "@graph": [ { "@id": "ex:a", "@type": ["ex:T", "ex:U"], "n": [ 1, { "@value": "x", "@language": "en" }, [ true ] ] },
    { "@id": "ex:b", ex:n: null /* c */, "ex:m": { "ex:o": "v", "ex:q": { "@id": "ex:r" } } // d
    , "j": { "k": { "l": 1 } }, "undefined": { "ex:o": { "ex:p": 1 } } },
    { "@id": "ex:c" } , {"@id": "ex:d"},{ "@id": "ex:e", "n": 1 } /* c */, { "@id": "ex:f" } ],
  "ex:last": { "ex:k": [ { "@id": "ex:g" }, "s", { "@id": "ex:h" }, { "@id": "ex:i" } ] } }"#;
        let wrong = r#"{ "@context": { "ex": "http://example.org/" }, "ex:a": [ { "ex:b": 1, "ex:c": { "ex:d": 2 } ], "ex:e": { "ex:f": 3 }, "ex:g": { "ex:h": [ 4 } }"#;
        let cuts = [
            whole.len(),
            whole.find("ex:q").unwrap(),
            whole.find("ex:U").unwrap(),
        ];
        let texts = cuts.iter().map(|&cut| &whole[..cut]).chain([wrong]);
        let mut scoped = 0;
        for text in texts {
            let a = Analysis::new("file:///t/doc.jsonld".into(), text, Arc::default(), true);
            let all = json::parse(text);
            for offset in 0..=text.len() {
                let (doc, from) = parse_at(&a, offset);
                scoped += usize::from(from > 0);
                assert_eq!(
                    read(&doc, text, from, offset),
                    read(&all, text, 0, offset),
                    "at {offset} of {text}"
                );
            }
        }
        // Many offsets were read in an object of their own, and at a key of
        // the top object the objects of the graph were not read.
        assert!(scoped > 300, "{scoped}");
        let a = Analysis::new("file:///t/doc.jsonld".into(), whole, Arc::default(), true);
        let (doc, from) = parse_at(&a, whole.find("ex:last").unwrap());
        let top = doc.root.as_ref().and_then(|r| r.as_object()).unwrap();
        let graph = top.get("@graph").unwrap().value.as_array().unwrap();
        // One object for the run of five, and one for the object after the
        // comment.
        let members = |j: &json::Json| j.as_object().unwrap().members.len();
        let read: Vec<usize> = graph.items.iter().map(members).collect();
        assert_eq!((from, read), (0, vec![0, 0]));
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
        assert_eq!(
            place(r#"{ "a": 1, ex:na|me }"#),
            (Some(Place::Key), "ex:name".into(), false)
        );
        // The value of the key `'x'`, which the parser cannot read.
        assert_eq!(place(r#"{ 'x'ab|"#).0, None);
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

    /// The labels offered at the `|` of `marked`.
    fn labels_at(marked: &str) -> Vec<String> {
        items_at(marked).1.into_iter().map(|i| i.label).collect()
    }

    const FOAF: &str =
        r#"{ "@context": {"foaf": "http://xmlns.com/foaf/0.1/"}, "@id": "http://example.org/a", "#;

    /// The parser starts a new member at a string that follows a complete
    /// value: that string is a key, with or without the comma before it.
    #[test]
    fn a_key_after_a_member_with_no_comma() {
        let with = labels_at(&format!("{FOAF}\"foaf:mbox\": \"x\",\n \"foaf:na|\" }}"));
        assert!(with.contains(&"foaf:name".to_string()), "{with:?}");
        let without = labels_at(&format!("{FOAF}\"foaf:mbox\": \"x\"\n \"foaf:na|\" }}"));
        assert_eq!(without, with);
        // After an `@type` member too: a key, so the same properties (in
        // the order of that type) and no class.
        let (_, items) = items_at(&format!(
            "{FOAF}\"@type\": \"foaf:Person\"\n \"foaf:na|\" }}"
        ));
        let mut labels: Vec<String> = items.iter().map(|i| i.label.clone()).collect();
        labels.sort();
        let mut sorted = with.clone();
        sorted.sort();
        assert_eq!(labels, sorted);
        assert!(
            items
                .iter()
                .all(|i| i.kind != Some(CompletionItemKind::CLASS)),
            "{labels:?}"
        );
    }

    /// A compact IRI typed as a key without quotes is one word: its items
    /// are those of the quoted key, and the edit writes the quotes.
    #[test]
    fn a_bare_key_is_completed_and_quoted() {
        let quoted = labels_at(&format!("{FOAF}\"foaf:na|\" }}"));
        let marked = format!("{FOAF}foaf:na| }}");
        assert_eq!(labels_at(&marked), quoted);
        assert_eq!(
            accept(&marked, "foaf:name").unwrap(),
            format!("{FOAF}\"foaf:name\" }}")
        );
        // In the middle of the word, and before a value.
        assert_eq!(
            accept(&format!("{FOAF}foaf:n|a }}"), "foaf:name").unwrap(),
            format!("{FOAF}\"foaf:name\" }}")
        );
        assert_eq!(
            accept(&format!("{FOAF}foaf:na|: 1 }}"), "foaf:name").unwrap(),
            format!("{FOAF}\"foaf:name\": 1 }}")
        );
    }

    /// A key is matched as the parser reads it, with its escapes decoded:
    /// a compact IRI, a word under `@vocab`, and the key that makes its
    /// value a type.
    #[test]
    fn a_prefixed_key_a_vocab_key_and_a_type_value_find_their_slot() {
        let plain = labels_at(&format!("{FOAF}\"foaf:na|\" }}"));
        assert!(plain.contains(&"foaf:name".to_string()), "{plain:?}");
        assert_eq!(labels_at(&format!("{FOAF}\"\\u0066oaf:na|\" }}")), plain);

        let vocab = r#"{ "@context": {"@vocab": "http://xmlns.com/foaf/0.1/"}, "#;
        let plain = labels_at(&format!("{vocab}\"na|\" }}"));
        assert!(plain.contains(&"name".to_string()), "{plain:?}");
        assert_eq!(labels_at(&format!("{vocab}\"n\\u0061|\" }}")), plain);

        let plain = labels_at(&format!("{FOAF}\"@type\": \"foaf:P|\" }}"));
        assert!(plain.contains(&"foaf:Person".to_string()), "{plain:?}");
        assert_eq!(
            labels_at(&format!("{FOAF}\"@typ\\u0065\": \"foaf:P|\" }}")),
            plain
        );
    }

    /// A key the object has is not offered: a second member of that name
    /// would hide the first one's value. The member being typed does not
    /// count, and neither does a key of another object.
    #[test]
    fn a_key_the_object_has_is_not_offered() {
        let context = r#""@context":{"name":"http://example.org/name","na":"http://example.org/nameAlt","foaf":"http://xmlns.com/foaf/0.1/"}"#;
        let has = |marked: &str, label: &str| labels_at(marked).iter().any(|l| l == label);
        let doc = format!(r#"{{{context},"name":"one","na|":"two"}}"#);
        assert!(!has(&doc, "name"), "{:?}", labels_at(&doc));
        assert!(has(&doc, "na"));
        assert!(has(&format!(r#"{{{context},"na|":"two"}}"#), "name"));
        // Written with an escape, after the cursor, and in another object.
        assert!(!has(
            &format!(r#"{{{context},"na|":"two","n\u0061me":"one"}}"#),
            "name"
        ));
        assert!(has(
            &format!(r#"{{{context},"name":"one","x":{{"na|":"two"}}}}"#),
            "name"
        ));
        // A keyword, and a compact IRI.
        assert!(!has(
            &format!(r#"{{{context},"@id":"urn:a","@i|":1}}"#),
            "@id"
        ));
        assert!(has(&format!(r#"{{{context},"@i|":1}}"#), "@id"));
        let doc = format!(r#"{{{context},"foaf:name":"one","foaf:na|":"two"}}"#);
        assert!(!has(&doc, "foaf:name"), "{:?}", labels_at(&doc));
        assert!(has(&doc, "foaf:surname"));

        // The object's keys are left out before a long list is cut, so the
        // cut list is as full as the whole one: a compact IRI, and a word
        // under `@vocab`.
        let k = super::super::tests::knowledge_of_widgets(6000);
        for (context, key) in [
            (r#""ex": "http://example.org/""#, "ex:p"),
            (r#""@vocab": "http://example.org/""#, "p"),
        ] {
            // The properties of the workspace are every seventh term, from 1.
            let taken: String = (0..9)
                .map(|i| format!(r#""{key}{}": 1, "#, 1 + 7 * i))
                .collect();
            let text = format!(r#"{{"@context": {{{context}}}, {taken}"{key}"#);
            let prefixes = std::sync::Arc::default();
            let a = Analysis::new("file:///w/doc.jsonld".into(), &text, prefixes, true);
            let labels = |cut| match complete_cut(&a, &k, Encoding::Utf16, text.len(), cut) {
                CompletionResponse::List(l) => l.items.into_iter().map(|i| i.label),
                CompletionResponse::Array(_) => panic!("no list"),
            };
            let cut: Vec<String> = labels(true).collect();
            assert_eq!(cut.len(), LIMIT, "{key}");
            assert!(!cut.contains(&format!("{key}1")), "{key}: {cut:?}");
            assert!(cut.contains(&format!("{key}64")), "{key}: {cut:?}");
            assert_eq!(cut, labels(false).collect::<Vec<_>>(), "{key}");
        }
    }

    /// A value object takes `@type`, `@language`, `@direction` and `@index`
    /// beside its `@value` (or an alias of it): no property, no other
    /// keyword.
    #[test]
    fn a_value_object_offers_only_its_keywords() {
        let context = r#""@context":{"name":"http://example.org/name","val":"@value","lang":"@language","foaf":"http://xmlns.com/foaf/0.1/"}"#;
        for (object, expected) in [
            (
                r#"{"@value":"v","|@language":"en"}"#,
                vec!["@direction", "@index", "@language", "@type", "lang"],
            ),
            (
                r#"{"@value":"v","|"}"#,
                vec!["@direction", "@index", "@language", "@type", "lang"],
            ),
            (r#"{"val":"v","@la|":"en"}"#, vec!["@language", "lang"]),
            (r#"{"@la|":"en","@value":"v"}"#, vec!["@language", "lang"]),
            (r#"{"@value":"v","na|":"en"}"#, vec!["lang"]),
            (r#"{"@value":"v","foaf:na|":"en"}"#, vec![]),
        ] {
            let mut labels = labels_at(&format!(r#"{{{context},"name":{object}}}"#));
            labels.sort();
            assert_eq!(labels, expected, "{object}");
        }
        // A value has a datatype, or a language and a direction.
        for (object, expected) in [
            (
                r#"{"@value":"v","@language":"en","|":1}"#,
                vec!["@direction", "@index"],
            ),
            (
                r#"{"@value":"v","@direction":"ltr","|":1}"#,
                vec!["@index", "@language", "lang"],
            ),
            (r#"{"@value":"v","@type":"urn:t","|":1}"#, vec!["@index"]),
            (
                r#"{"val":"v","lang":"en","|":1}"#,
                vec!["@direction", "@index"],
            ),
        ] {
            let mut labels = labels_at(&format!(r#"{{{context},"name":{object}}}"#));
            labels.sort();
            assert_eq!(labels, expected, "{object}");
        }
        // An object under a key of the value object that expansion drops
        // (the chaos input of iteration 10371, seed 278230440) is no part
        // of the value object: it is not read, and gets the keys of any
        // object that is not read.
        for dropped in ["@x.y", "x"] {
            let object = format!(r#"{{"@value":"v","{dropped}":{{"|":1}}}}"#);
            let labels = labels_at(&format!(r#"{{{context},"name":{object}}}"#));
            for key in ["@id", "@value", "name"] {
                assert!(
                    labels.iter().any(|l| l == key),
                    "{dropped}, {key}: {labels:?}"
                );
            }
        }
        // No value object yet: `@value` is one of the keys.
        let labels = labels_at(&format!(r#"{{{context},"name":{{"@va|":"v"}}}}"#));
        for key in ["@value", "val", "name"] {
            assert!(labels.iter().any(|l| l == key), "{key}: {labels:?}");
        }
    }

    /// The keys of an id, type, index or language map are ids, types,
    /// indexes and language tags, not properties (the chaos input of
    /// iteration 371, seed 1592590369): nothing is offered for one. The
    /// objects in the map are node objects, with keys.
    #[test]
    fn nothing_is_offered_for_a_key_of_a_map() {
        for container in ["@id", "@type", "@index", "@language"] {
            let context = format!(
                r#""@context":{{"@vocab":"http://example/","label":"http://example/label","map":{{"@container":"{container}"}}}}"#
            );
            let labels = labels_at(&format!(r#"{{{context},"map":{{"la|":{{"label":"x"}}}}}}"#));
            assert!(labels.is_empty(), "{container}: {labels:?}");
            let labels = labels_at(&format!(r#"{{{context},"map":{{"|"}}}}"#));
            assert!(labels.is_empty(), "{container}: {labels:?}");
        }
        let context = r#""@context":{"@vocab":"http://example/","label":"http://example/label","map":{"@container":"@id"}}"#;
        let labels = labels_at(&format!(r#"{{{context},"map":{{"urn:a":{{"la|":"x"}}}}}}"#));
        assert!(labels.contains(&"label".to_string()), "{labels:?}");
        // The value of a term with no such container is a node object.
        let labels = labels_at(&format!(r#"{{{context},"label":{{"la|":"x"}}}}"#));
        assert!(labels.contains(&"label".to_string()), "{labels:?}");
    }

    /// The value of a term whose type is `@json` is a JSON literal: it has
    /// no RDF properties, so nothing is offered in it.
    #[test]
    fn nothing_is_offered_inside_a_json_literal() {
        let context = r#""@context":{"rdfs":"http://www.w3.org/2000/01/rdf-schema#","data":{"@id":"http://example.org/data","@type":"@json"}}"#;
        for literal in [
            r#""data":{"@context":{"keep":1},"rdfs:lab|":0}"#,
            r#""data":{"a":[{"rdfs:lab|":0}]}"#,
            r#""data":{"|":0}"#,
            r#""http://example.org/p":{"@type":"@json","@value":{"rdfs:lab|":0}}"#,
        ] {
            let labels = labels_at(&format!("{{{context},{literal}}}"));
            assert!(labels.is_empty(), "{literal}: {labels:?}");
        }
        // Beside the literal, keys are offered.
        let labels = labels_at(&format!(r#"{{{context},"data":{{"a":1}},"rdfs:lab|":0}}"#));
        assert!(labels.contains(&"rdfs:label".to_string()), "{labels:?}");
    }

    /// The chaos input (seed 42207436534, iteration 80675): a `/* */`
    /// comment with quotes in it. Wherever completion offers a term, the
    /// `@context` edit lands between tokens, never inside one.
    #[test]
    fn the_context_edit_never_cuts_into_a_token() {
        let text = "{/*\n /,/ex:a\", {\"@id\": \"\"}\"ex:b\"]\n  }\n} \"e*/x:p\\u00rop\": {\"\"\n ,   \"@value\"\r: \"value\",\n    \"@type\": [\"ex:a\", \"ex:b\":]\n  }\n}";
        let toks = crate::jsonld::json::tokens(text);
        let a = Analysis::new("file:///t/doc.jsonld".into(), text, Arc::default(), true);
        for offset in (0..=text.len()).filter(|&o| text.is_char_boundary(o)) {
            if slot_at(text, offset).is_none() {
                continue;
            }
            let (at, _, _) = Tokens::new(text).add_member_in(&a.source_index, offset, MEMBER);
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
        let a = Analysis::new("file:///t/doc.jsonld".into(), &text, Arc::default(), true);
        let tokens = Tokens::new(&text);
        let (at, del, new) = tokens.add_member_in(&a.source_index, offset, r#""p": "n""#);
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
            edit(r#"{ "@context": { "y": "urn:y" }, "y": { "@context": { "c": "d" }, "x|" } }"#),
            r#"{ "@context": { "y": "urn:y" }, "y": { "@context": { "p": "n", "c": "d" }, "x" } }"#
        );
        // An object under a key the context does not define is not read:
        // the member goes to the context of the object around it.
        assert_eq!(
            edit(r#"{ "@context": { "a": "b" }, "y": { "@context": { "c": "d" }, "x|" } }"#),
            r#"{ "@context": { "p": "n", "a": "b" }, "y": { "@context": { "c": "d" }, "x" } }"#
        );
    }

    /// A context that does not propagate stops at its own object: for a key
    /// of an object inside it, the prefix is declared where that key reads
    /// it, so the key written is the item's IRI.
    #[test]
    fn a_prefix_is_added_where_the_key_can_see_it() {
        use crate::features::diagnostics::diagnostics;
        let reads_back = |marked: &str| {
            let out = accept(marked, "foaf:name").unwrap();
            let a = Analysis::new("file:///t/doc.jsonld".into(), &out, Arc::default(), true);
            let k = crate::knowledge::Knowledge::default();
            let codes: Vec<_> = diagnostics(&a, &k, Encoding::Utf16)
                .into_iter()
                .filter_map(|d| d.code)
                .collect();
            assert_eq!(codes, [], "{out}");
            let key = out.find("foaf:name").unwrap() as u32;
            let iri = a.source_index.use_at(key).and_then(|u| u.iri.as_deref());
            assert_eq!(iri, Some("http://xmlns.com/foaf/0.1/name"), "{out}");
            out
        };
        // The parent's context has a `foaf` of its own, which the child does
        // not see.
        let parent = r#""@context":{"@propagate":false,"foaf":"http://example.org/","child":"http://example.org/child"}"#;
        assert_eq!(
            reads_back(&format!(r#"{{{parent},"child":{{"foaf:na|":"v"}}}}"#)),
            format!(
                r#"{{{parent},"child":{{"@context": {{ "foaf": "http://xmlns.com/foaf/0.1/" }}, "foaf:name":"v"}}}}"#
            )
        );
        // Past the parent's, a context that reaches the key takes the member.
        let out = reads_back(&format!(
            r#"{{"@context":{{"top":"http://example.org/top"}},"top":{{{parent},"child":{{"foaf:na|":"v"}}}}}}"#
        ));
        assert!(out.starts_with(r#"{"@context":{"foaf": "http"#), "{out}");
        // In an array, `@propagate` stops nothing: the context reaches the
        // child, and takes the member.
        let parent = r#""@context":[{"child":"http://example.org/child"},{"@propagate":false}]"#;
        let out = reads_back(&format!(r#"{{{parent},"child":{{"foaf:na|":"v"}}}}"#));
        assert!(
            out.contains(r#"{"foaf": "http://xmlns.com/foaf/0.1/", "@propagate":false}"#),
            "{out}"
        );
        // A context scoped to the property resets the one around it (the
        // chaos input of iteration 435, seed 1592590369): the object's own
        // context is read after it.
        let scoped = r#""@context":{"@vocab":"http://example.com/","reset":{"@id":"http://example.com/reset","@context":null}}"#;
        assert_eq!(
            reads_back(&format!(r#"{{{scoped},"reset":{{"foaf:na|":"v"}}}}"#)),
            format!(
                r#"{{{scoped},"reset":{{"@context": {{ "foaf": "http://xmlns.com/foaf/0.1/" }}, "foaf:name":"v"}}}}"#
            )
        );
    }

    /// A context that defines no term has none to ask for: it reaches the
    /// objects inside its own unless it says `"@propagate": false`. Its
    /// keywords are no terms, however they are written.
    #[test]
    fn a_context_with_no_term_reaches_a_key_unless_it_does_not_propagate() {
        use crate::features::diagnostics::diagnostics;
        let accepted = |marked: &str| {
            let out = accept(marked, "foaf:name").unwrap();
            let a = Analysis::new("file:///t/doc.jsonld".into(), &out, Arc::default(), true);
            let k = crate::knowledge::Knowledge::default();
            let codes: Vec<_> = diagnostics(&a, &k, Encoding::Utf16)
                .into_iter()
                .filter_map(|d| d.code)
                .collect();
            assert_eq!(codes, [], "{out}");
            out
        };
        let foaf = r#""foaf": "http://xmlns.com/foaf/0.1/""#;
        // It does not propagate: the child declares the prefix itself.
        let parent = r#""@context":{"@version":1.1,"@propagate":false}"#;
        assert_eq!(
            accepted(&format!(
                r#"{{{parent},"http://example.org/c":{{"foaf:na|":"v"}}}}"#
            )),
            format!(
                r#"{{{parent},"http://example.org/c":{{"@context": {{ {foaf} }}, "foaf:name":"v"}}}}"#
            )
        );
        // It propagates: it takes the member, with its keyword written
        // plainly or with an escape.
        for vocab in ["@vocab", "\\u0040vocab"] {
            let rest = format!(r#""{vocab}":"http://example.org/"}},"child":{{"foaf:"#);
            assert_eq!(
                accepted(&format!(r#"{{"@context":{{{rest}na|":"v"}}}}"#)),
                format!(r#"{{"@context":{{{foaf}, {rest}name":"v"}}}}"#),
                "{vocab}"
            );
        }
    }

    /// Half-typed text whose tokens read a string as the value of a
    /// `@context` and whose parse reads it as a key (the chaos input of
    /// iteration 17565, seed 1592590369): a prefix would be declared by
    /// replacing the string the item is written in. No item declares one.
    #[test]
    fn an_item_and_its_prefix_never_edit_the_same_text() {
        let (a, items) = items_at("{\n/\"@context\": \"http:|//example.com/ctx\"*  \"@");
        let offset = |p: Position| a.offset(Encoding::Utf16, p).unwrap();
        for item in &items {
            let Some(CompletionTextEdit::Edit(main)) = &item.text_edit else {
                panic!("no edit")
            };
            for e in item.additional_text_edits.iter().flatten() {
                let apart = offset(e.range.end) <= offset(main.range.start)
                    || offset(main.range.end) <= offset(e.range.start);
                assert!(apart, "{}: {main:?} and {e:?}", item.label);
            }
        }
    }

    /// In a string left open by an escaped quote (the chaos input of
    /// iteration 11337, seed 77), the word ends before the escape: the item
    /// leaves it, and the rest of the line stays in the string.
    #[test]
    fn a_word_in_an_unclosed_string_ends_at_an_escape() {
        let marked = "{\n  \"@conte|xt\\\": {\n    \"@vocab\"";
        assert_eq!(accept(marked, "@context").unwrap(), marked.replace('|', ""));
        // Inside the escape (iteration 24235, seed 77) nothing is offered:
        // an item there would take the backslash, and close the string.
        let (_, items) = items_at("{\n  \"@context\\|\": {\n    \"@vocab\"");
        assert!(items.is_empty(), "{:?}", items[0].label);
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
