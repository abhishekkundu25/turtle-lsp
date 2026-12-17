//! Adding a member to the nearest `@context` of a place in a JSON-LD text,
//! as completion does when it accepts a term of a prefix the context lacks
//! and the `jsonld-undefined-prefix` quick fix does.
//!
//! The objects around the place come from the document's [`SourceIndex`]
//! ([`Tokens::add_member_in`]): the JSON objects expansion read, so the
//! inside of a `@json` literal is never a target. Only text that did not
//! parse into any object has no index to ask, and [`objects_around`] then
//! scans the text's [`json::tokens`], so this works on text that is half
//! typed. Both read strings as the parser does (an unclosed string ends
//! at its line; a backslash does not take a line break with it).

use super::context::{ActiveContext, TermDefinition};
use super::json::{self, Token, TokenKind};
use super::source::SourceIndex;
use rustc_hash::FxHashMap;
use std::cell::RefCell;

pub(crate) use super::json::string_end;

/// Stands for the `"prefix": "namespace"` member in [`context_edit`]'s text.
pub(crate) const MEMBER: &str = "\u{0}member\u{0}";

/// The tokens of a text (comments left out) with the scans over them.
pub(crate) struct Tokens<'t> {
    text: &'t str,
    toks: Vec<Token>,
    /// [`Tokens::context`] by the `{` token of the object: an object around
    /// many places is read once.
    contexts: RefCell<FxHashMap<usize, Option<usize>>>,
}

impl<'t> Tokens<'t> {
    pub(crate) fn new(text: &'t str) -> Tokens<'t> {
        let toks = json::tokens(text)
            .into_iter()
            .filter(|t| t.kind != TokenKind::Comment)
            .collect();
        Tokens {
            text,
            toks,
            contexts: RefCell::default(),
        }
    }

    fn start(&self, i: usize) -> usize {
        self.toks[i].span.start as usize
    }

    /// The token that starts at `offset`.
    fn at(&self, offset: usize) -> Option<usize> {
        self.toks
            .binary_search_by_key(&(offset as u32), |t| t.span.start)
            .ok()
    }

    /// The content of the string token `i`, without its quotes.
    fn content(&self, i: usize) -> &'t str {
        let start = self.start(i);
        let (end, _) = string_end(self.text.as_bytes(), start);
        self.text.get(start + 1..end).unwrap_or_default()
    }

    /// The token of the value of the member `name` of the object whose `{`
    /// is token `open`: the last member whose key reads as `name`, as a map
    /// reads the object ([`json::Object::get`]).
    fn member_value(&self, open: usize, name: &str) -> Option<usize> {
        let mut depth = 0usize;
        let mut last_key: Option<usize> = None;
        let mut found = None;
        for i in open + 1..self.toks.len() {
            match self.toks[i].kind {
                TokenKind::String if depth == 0 => last_key = Some(i),
                TokenKind::LBrace | TokenKind::LBracket => depth += 1,
                TokenKind::RBrace | TokenKind::RBracket => {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                }
                TokenKind::Colon if depth == 0 => {
                    if last_key.is_some_and(|k| json::value(self.content(k)) == name) {
                        found = (i + 1 < self.toks.len()).then_some(i + 1);
                    }
                }
                TokenKind::Comma if depth == 0 => last_key = None,
                _ => {}
            }
        }
        found
    }

    /// Whether the object whose `{` is the last token before `at` has a
    /// member `name`.
    pub(crate) fn object_before_has(&self, at: usize, name: &str) -> bool {
        let i = self.toks.partition_point(|t| (t.span.start as usize) < at);
        i.checked_sub(1)
            .filter(|&i| self.toks[i].kind == TokenKind::LBrace)
            .is_some_and(|i| self.member_value(i, name).is_some())
    }

    /// The token of the value of the `@context` of the object whose `{` is
    /// token `open`.
    fn context(&self, open: usize) -> Option<usize> {
        let mut known = self.contexts.borrow_mut();
        *known
            .entry(open)
            .or_insert_with(|| self.member_value(open, "@context"))
    }

    /// Whether the context whose value is token `value` reaches a place
    /// whose active context is `at`: a term it defines (in its object, or in
    /// an object of its array) is that term at the place. It is not when the
    /// context does not propagate, or a scoped context resets it on the way.
    /// A context that defines no term is asked whether it propagates; any
    /// context, when `at` is not known, is taken to reach the place.
    fn reaches(&self, value: usize, at: Option<&ActiveContext>) -> bool {
        // How deep the keys of the context are.
        let (Some(at), keys) = (match self.toks[value].kind {
            TokenKind::LBrace => (at, 1),
            TokenKind::LBracket => (at, 2),
            _ => (None, 0),
        }) else {
            return true;
        };
        let (mut depth, mut terms) = (0usize, 0usize);
        for i in value..self.toks.len() {
            match self.toks[i].kind {
                TokenKind::LBrace | TokenKind::LBracket => depth += 1,
                TokenKind::RBrace | TokenKind::RBracket if depth <= 1 => break,
                TokenKind::RBrace | TokenKind::RBracket => depth -= 1,
                TokenKind::String if depth == keys => {
                    // A key as the parser reads it: a keyword is no term.
                    let name = json::value(self.content(i));
                    let colon = self.toks.get(i + 1).map(|t| t.kind) == Some(TokenKind::Colon);
                    if name.starts_with('@') || !colon {
                        continue;
                    }
                    let key = Some(self.start(i) as u32 + 1);
                    let here =
                        |d: &TermDefinition| d.source.is_none() && d.span.map(|s| s.start) == key;
                    if at.term(&name).is_some_and(here) {
                        return true;
                    }
                    terms += 1;
                }
                _ => {}
            }
        }
        // No term to ask. A context that says it does not propagate (an
        // object with `"@propagate": false`; in an array the entry is
        // checked and does nothing) is in force at the place only where the
        // place's context still has the one before it: a value object or a
        // lone `@id` in its own object, not a node object inside.
        let stops = keys == 1
            && self.member_value(value, "@propagate").is_some_and(|v| {
                self.toks[v].kind == TokenKind::Literal
                    && self.text[self.start(v)..].starts_with("false")
            });
        terms == 0 && (!stops || at.previous().is_some())
    }

    /// The objects directly in the array at token `open` after its last
    /// `null`, where that `null` ends, and where the array closes (its `]`,
    /// or the end of the text). A `null` resets the context: the objects
    /// before it no longer count.
    fn array_elements(&self, open: usize) -> (Vec<usize>, Option<usize>, usize) {
        let mut objs = Vec::new();
        let mut reset = None;
        let mut depth = 0usize;
        for i in open + 1..self.toks.len() {
            match self.toks[i].kind {
                TokenKind::Literal if depth == 0 => {
                    let span = self.toks[i].span;
                    if &self.text[span.start as usize..span.end as usize] == "null" {
                        objs.clear();
                        reset = Some(span.end as usize);
                    }
                }
                TokenKind::LBrace | TokenKind::LBracket => {
                    if depth == 0 && self.toks[i].kind == TokenKind::LBrace {
                        objs.push(self.start(i));
                    }
                    depth += 1;
                }
                TokenKind::RBrace | TokenKind::RBracket => {
                    if depth == 0 {
                        return (objs, reset, self.start(i));
                    }
                    depth -= 1;
                }
                _ => {}
            }
        }
        (objs, reset, self.text.len())
    }

    /// The `{` of each object around `offset`, outermost first.
    fn objects_around(&self, offset: usize) -> Vec<usize> {
        let mut stack: Vec<(TokenKind, usize)> = Vec::new();
        for (i, t) in self.toks.iter().enumerate() {
            if self.start(i) >= offset {
                break;
            }
            match t.kind {
                TokenKind::LBrace | TokenKind::LBracket => stack.push((t.kind, self.start(i))),
                TokenKind::RBrace | TokenKind::RBracket => {
                    stack.pop();
                }
                _ => {}
            }
        }
        stack
            .into_iter()
            .filter(|(k, _)| *k == TokenKind::LBrace)
            .map(|(_, i)| i)
            .collect()
    }

    /// The edit adding a member to the nearest `@context` that reaches a
    /// place, as (offset, length replaced, text with [`MEMBER`] for the
    /// member). `objects` is the `{` of each object around the place,
    /// outermost first, and `at` the active context there, when known. The
    /// context is the last `@context` member of the innermost of them that
    /// has one, but for a context of an outer object that does not reach the
    /// place ([`Tokens::reaches`]). With none, a new `@context` is added.
    fn context_edit(
        &self,
        objects: &[usize],
        offset: usize,
        at: Option<&ActiveContext>,
    ) -> (usize, usize, String) {
        let (text, b) = (self.text, self.text.as_bytes());
        let own = objects.last();
        // A context around the place does not reach it.
        let mut stopped = false;
        for o in objects.iter().rev() {
            let Some(open) = self.at(*o) else { continue };
            let Some(vi) = self.context(open) else {
                continue;
            };
            if Some(o) != own && !self.reaches(vi, at) {
                stopped = true;
                continue;
            }
            let v = self.start(vi);
            match self.toks[vi].kind {
                TokenKind::LBrace => return insert_member(b, v, MEMBER),
                TokenKind::LBracket => {
                    let (objs, reset, close) = self.array_elements(vi);
                    if let Some(&last) = objs.last() {
                        return insert_member(b, last, MEMBER);
                    }
                    let sep = match self.toks.get(vi + 1) {
                        Some(t) if t.kind != TokenKind::RBracket => ", ",
                        _ => "",
                    };
                    // Unclosed, the array runs to the end of the text, where a
                    // comment or an unclosed string would take the text in:
                    // the member goes first, or right after the last `null`,
                    // which would reset it.
                    if close == text.len() {
                        return match reset {
                            Some(end) => (end, 0, format!(", {{ {MEMBER} }}")),
                            None => (v + 1, 0, format!("{{ {MEMBER} }}{sep}")),
                        };
                    }
                    return (close, 0, format!("{sep}{{ {MEMBER} }}"));
                }
                TokenKind::String => {
                    let (end, closed) = string_end(b, v);
                    // An unclosed string runs to its line's end: the rest goes on the next.
                    let (end, cut) = if closed { (end + 1, "") } else { (end, "\n") };
                    let s = &text[v..end];
                    return (v, end - v, format!("[{s}{cut}, {{ {MEMBER} }}]"));
                }
                // `null` resets the context: keep the reset before the member.
                TokenKind::Literal if text[v..].starts_with("null") => {
                    return (v, 4, format!("[null, {{ {MEMBER} }}]"));
                }
                _ => {}
            }
        }
        // No context to add to: a new one in the outermost object, which
        // every object reads; in the place's own object when the contexts
        // around it do not reach it.
        match if stopped { own } else { objects.first() } {
            Some(&o) => insert_member(b, o, &format!("\"@context\": {{ {MEMBER} }}")),
            None => (offset, 0, format!("\"@context\": {{ {MEMBER} }}")),
        }
    }

    /// [`Tokens::context_edit`] for the place at `offset` with `member`
    /// (`"name": value`, or [`MEMBER`] to fill in later), from the objects
    /// of `index`, the [`SourceIndex`] of the text, around it.
    pub(crate) fn add_member_in(
        &self,
        index: &SourceIndex,
        offset: usize,
        member: &str,
    ) -> (usize, usize, String) {
        let objects = objects_in(index, self.text, offset);
        let context = index.context_at(offset as u32);
        let (at, del, new_text) = self.context_edit(&objects, offset, context);
        (at, del, new_text.replace(MEMBER, member))
    }
}

/// Inserts `member` first in the object at `brace`, separated from the next
/// member the way the first one is from the brace.
fn insert_member(b: &[u8], brace: usize, member: &str) -> (usize, usize, String) {
    let mut j = brace + 1;
    while j < b.len() && b[j].is_ascii_whitespace() {
        j += 1;
    }
    if j >= b.len() || b[j] == b'}' {
        return (brace + 1, 0, member.to_string());
    }
    let ws = std::str::from_utf8(&b[brace + 1..j]).unwrap_or(" ");
    let ws = if ws.is_empty() { " " } else { ws };
    (j, 0, format!("{member},{ws}"))
}

/// The `{` of each object around `offset` found by reading the text, outermost
/// first. For text with no [`SourceIndex`] scopes; [`objects_in`] asks the
/// index first.
pub(crate) fn objects_around(text: &str, offset: usize) -> Vec<usize> {
    Tokens::new(text).objects_around(offset)
}

/// The `{` of each JSON object expansion read that is around `offset`,
/// outermost first: the scopes of `index` ([`SourceIndex::scope_at`]), which
/// never include the inside of a `@json` literal. When expansion read no
/// object at all (text that is only half typed), the objects the text's
/// tokens show.
pub(crate) fn objects_in(index: &SourceIndex, text: &str, offset: usize) -> Vec<usize> {
    if index.scopes().is_empty() {
        return objects_around(text, offset);
    }
    let mut out = Vec::new();
    let mut scope = index.scope_at(offset as u32);
    while let Some(s) = scope {
        out.push(s.span.start as usize);
        scope = index.parent(s);
    }
    out.reverse();
    out
}

/// [`Tokens::context_edit`] for the place at `offset` with `member`, from
/// the objects the text's tokens show around it.
#[cfg(test)]
pub(crate) fn add_member(text: &str, offset: usize, member: &str) -> (usize, usize, String) {
    let toks = Tokens::new(text);
    let (at, del, new_text) = toks.context_edit(&toks.objects_around(offset), offset, None);
    (at, del, new_text.replace(MEMBER, member))
}

/// [`Tokens::add_member_in`] for one place of `text`.
#[cfg(test)]
pub(crate) fn add_member_in(
    index: &SourceIndex,
    text: &str,
    offset: usize,
    member: &str,
) -> (usize, usize, String) {
    Tokens::new(text).add_member_in(index, offset, member)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jsonld::{NoNetwork, parse_document};

    fn add(text: &str) -> String {
        let offset = text.find('|').unwrap();
        let text = text.replace('|', "");
        let (at, del, new) = add_member(&text, offset, r#""p": "n""#);
        format!("{}{}{}", &text[..at], new, &text[at + del..])
    }

    /// [`add`] with the objects from the document's index.
    fn add_in(text: &str) -> String {
        let offset = text.find('|').unwrap();
        let text = text.replace('|', "");
        let index = parse_document(&text, Some("file:///x/a.jsonld"), &NoNetwork::default()).index;
        let (at, del, new) = add_member_in(&index, &text, offset, r#""p": "n""#);
        format!("{}{}{}", &text[..at], new, &text[at + del..])
    }

    #[test]
    fn adds_to_the_context_around_a_string() {
        for add in [add, add_in] {
            // A key, then an IRI written in the context itself.
            assert_eq!(
                add(r#"{ "@context": { "a": "b" }, "y": { "|x:y": 1 } }"#),
                r#"{ "@context": { "p": "n", "a": "b" }, "y": { "x:y": 1 } }"#
            );
            assert_eq!(
                add(r#"{ "@context": { "a": "|x:y", "t": { "@id": "x:z" } } }"#),
                r#"{ "@context": { "p": "n", "a": "x:y", "t": { "@id": "x:z" } } }"#
            );
            assert_eq!(
                add(r#"{ "@context": { "a": "b", "t": { "@id": "|x:z" } } }"#),
                r#"{ "@context": { "p": "n", "a": "b", "t": { "@id": "x:z" } } }"#
            );
            // Strings with brackets before the place are skipped.
            assert_eq!(
                add(r#"{ "@context": ["{", { "a": "]" }], "k": "}", "|x:y": 1 }"#),
                r#"{ "@context": ["{", { "p": "n", "a": "]" }], "k": "}", "x:y": 1 }"#
            );
            // No context yet, a URL, null and an array of URLs.
            assert_eq!(
                add(r#"{ "|x:y": 1 }"#),
                r#"{ "@context": { "p": "n" }, "x:y": 1 }"#
            );
            assert_eq!(
                add(r#"{ "@context": "c.jsonld", "|x:y": 1 }"#),
                r#"{ "@context": ["c.jsonld", { "p": "n" }], "x:y": 1 }"#
            );
            assert_eq!(
                add(r#"{ "@context": null, "|x:y": 1 }"#),
                r#"{ "@context": [null, { "p": "n" }], "x:y": 1 }"#
            );
            assert_eq!(
                add(r#"{ "@context": ["a.jsonld", "b.jsonld"], "|x:y": 1 }"#),
                r#"{ "@context": ["a.jsonld", "b.jsonld", { "p": "n" }], "x:y": 1 }"#
            );
            // A comment between the colon and the value.
            assert_eq!(
                add("{ \"@context\": /* c */ { \"a\": 1 }, \"|x:y\": 1 }"),
                "{ \"@context\": /* c */ { \"p\": \"n\", \"a\": 1 }, \"x:y\": 1 }"
            );
        }
    }

    /// Issue #206: a node whose `@context` is `null` resets the context
    /// around it; the added prefix keeps the reset, so the node's strings do
    /// not take the outer `@language`.
    #[test]
    fn a_null_context_keeps_its_reset() {
        let text = r#"{
  "@context": {"@language": "en"},
  "@id": "urn:parent",
  "urn:child": {
    "@context": null,
    "@id": "urn:child",
    "urn:name": "Alice",
    "|rdfs:label": "Example"
  }
}"#;
        let member = r#""p": "n""#;
        for add in [add, add_in] {
            let got = add(text);
            assert!(
                got.contains(&format!(r#""@context": [null, {{ {member} }}]"#)),
                "{got}"
            );
            // The helpers add `"p": "n"`, which maps to no IRI: give the
            // context the member the quick fix adds.
            let rdfs = r#""rdfs": "http://www.w3.org/2000/01/rdf-schema#""#;
            let got = got.replace(member, rdfs);
            let parsed = crate::jsonld::parse(&got, None, &NoNetwork::default());
            assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
            let alice = parsed.triples.iter().find_map(|t| match &t.o {
                crate::syntax::Node::Literal { value, lang, .. } if &**value == "Alice" => {
                    Some(*lang)
                }
                _ => None,
            });
            assert_eq!(alice, Some(None), "{got}");
        }
    }

    /// The `@context` member is found by the key the parser reads: one
    /// written with an escape is that member, not a reason for a second.
    #[test]
    fn a_member_joins_the_context_object_that_is_there() {
        let text = r#"{ "\u0040context": { "name": "urn:name" }, "|rdfs:label": 1 }"#;
        let want = r#"{ "\u0040context": { "p": "n", "name": "urn:name" }, "rdfs:label": 1 }"#;
        for add in [add, add_in] {
            assert_eq!(add(text), want);
        }
    }

    /// Of two `@context` members JSON-LD reads the last, as a map does: the
    /// member goes there.
    #[test]
    fn with_two_contexts_the_member_joins_the_last() {
        let text = r#"{ "@context": { "a": "http://a.example/" }, "@context": { "b": "http://b.example/" }, "|x:y": 1 }"#;
        let want = r#"{ "@context": { "a": "http://a.example/" }, "@context": { "p": "n", "b": "http://b.example/" }, "x:y": 1 }"#;
        for add in [add, add_in] {
            assert_eq!(add(text), want);
        }
    }

    /// A `null` in a context array resets what comes before it: the added
    /// prefix goes after the last reset, so the document gets the binding.
    #[test]
    fn a_member_goes_after_the_last_null_of_a_context_array() {
        let text = r#"{ "@context": [{ "ex": "https://example.org/" }, null], "@id": "urn:a", "|rdfs:label": "A" }"#;
        let rdfs = r#""rdfs": "http://www.w3.org/2000/01/rdf-schema#""#;
        for add in [add, add_in] {
            let got = add(text);
            assert_eq!(
                got,
                r#"{ "@context": [{ "ex": "https://example.org/" }, null, { "p": "n" }], "@id": "urn:a", "rdfs:label": "A" }"#
            );
            let got = got.replace(r#""p": "n""#, rdfs);
            let parsed = crate::jsonld::parse(&got, None, &NoNetwork::default());
            assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
            let predicates: Vec<&str> = parsed.triples.iter().map(|t| &*t.p).collect();
            assert_eq!(
                predicates,
                ["http://www.w3.org/2000/01/rdf-schema#label"],
                "{got}"
            );
            // An object after the last reset takes the member; a `null`
            // inside a context object is no reset.
            assert_eq!(
                add(r#"{ "@context": [null, { "a": null }], "|x:y": 1 }"#),
                r#"{ "@context": [null, { "p": "n", "a": null }], "x:y": 1 }"#
            );
            assert_eq!(
                add(r#"{ "@context": [{ "a": "b" }, null, { "c": "d" }], "|x:y": 1 }"#),
                r#"{ "@context": [{ "a": "b" }, null, { "p": "n", "c": "d" }], "x:y": 1 }"#
            );
            // With no object after the reset, a new one goes at the end, as
            // for an array of URLs.
            assert_eq!(
                add(r#"{ "@context": [null, "b.jsonld"], "|x:y": 1 }"#),
                r#"{ "@context": [null, "b.jsonld", { "p": "n" }], "x:y": 1 }"#
            );
        }
        // Half typed: the array is not closed, and the member still goes
        // after the reset.
        assert_eq!(
            add(r#"{ "|x:y": 1, "@context": [{ "a": "b" }, null"#),
            r#"{ "x:y": 1, "@context": [{ "a": "b" }, null, { "p": "n" }"#
        );
    }

    #[test]
    fn a_backslash_before_a_line_break_does_not_hide_the_next_line() {
        // The parser ends the unclosed string at its line; the scan must
        // too, or the quotes after it pair up wrongly and the existing
        // @context is not found (a second one would be added).
        let text = "{\n  \"a\": \"x\\\n  \"@context\": { \"k\": \"v\" },\n  \"|b\": 1\n}";
        let want =
            "{\n  \"a\": \"x\\\n  \"@context\": { \"p\": \"n\", \"k\": \"v\" },\n  \"b\": 1\n}";
        assert_eq!(add(text), want);
        assert_eq!(add_in(text), want);
        // The same in a key and with a carriage return.
        let text = "{\r\n  \"a\\\r\n  \"@context\": {},\r\n  \"|b\": 1\r\n}";
        assert_eq!(add(text).matches("@context").count(), 1, "{}", add(text));
        // The shared scan agrees with the parser's tokens.
        let b = "\"x\\\n\"y\"".as_bytes();
        assert_eq!(string_end(b, 0), (3, false));
    }

    #[test]
    fn the_index_never_targets_the_inside_of_a_json_literal() {
        // The literal holds a `@context` of its own: data, not a context.
        let text = r#"{"@context": {"j": {"@id": "http://ex.org/j", "@type": "@json"}}, "j": {"@context": {"k": "v"}, "|x:y": 1}}"#;
        // Read as text, the literal's `@context` is the nearest.
        assert_eq!(
            add(text),
            r#"{"@context": {"j": {"@id": "http://ex.org/j", "@type": "@json"}}, "j": {"@context": {"p": "n", "k": "v"}, "x:y": 1}}"#
        );
        // From the index, it is the document's.
        assert_eq!(
            add_in(text),
            r#"{"@context": {"p": "n", "j": {"@id": "http://ex.org/j", "@type": "@json"}}, "j": {"@context": {"k": "v"}, "x:y": 1}}"#
        );
        // A value object's literal too.
        let text = r#"{"@context": {"j": {"@id": "http://ex.org/j", "@type": "@json"}}, "j": {"@value": {"@context": {"k": "v"}, "|x:y": 1}, "@type": "@json"}}"#;
        assert!(add_in(text).starts_with(r#"{"@context": {"p": "n", "j""#));
    }

    #[test]
    fn text_with_no_object_to_ask_is_read_by_its_tokens() {
        // Nothing expansion could read: the scan finds the object.
        let text = r#"{ "@context": { "a": "b" }, "y": { "|x:y": "#;
        assert_eq!(
            add_in(text),
            r#"{ "@context": { "p": "n", "a": "b" }, "y": { "x:y": "#
        );
        assert_eq!(add_in(text), add(text));
        assert_eq!(objects_around("[{\"a\": [{", 9), [1, 8]);
    }
}
