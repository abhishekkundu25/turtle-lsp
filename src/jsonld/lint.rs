//! JSON-LD lints, from what [`super::parse_document`] records:
//! - `jsonld-undefined-term` (warning): a key the active context does not
//!   define, or a key, `@id` or `@type` value that looks like a keyword
//!   but is not one. JSON-LD drops both silently. A term the context maps
//!   to `null` is dropped on purpose and is not reported;
//! - `invalid-iri` (warning, as Turtle reports an invalid IRI) at the IRI
//!   whose triples are dropped. A relative IRI with no base to resolve it
//!   is not reported: in the editor and `check`, the document's URL is the
//!   base;
//! - `invalid-language-tag` (warning: JSON-LD processors should only warn
//!   about an ill-formed tag) at the tag whose literal
//!   is dropped;
//! - `jsonld-undefined-prefix` (warning, from [`undefined_prefixes`]): a
//!   key, `@type` or `@id` value, or an IRI written in a context, spelled
//!   `word:rest` where the context defines no `word`. JSON-LD reads it as
//!   an absolute IRI with scheme `word:`, valid and silent; when `word` is a
//!   prefix the workspace knows, it is almost always a forgotten prefix.
//!   Only contexts expansion read are checked ([`SourceIndex::context_strings`]):
//!   a `@context` inside a `@json` literal is data, and one under a key
//!   JSON-LD drops applies nowhere. A prefix counts where the contexts in
//!   force at the string define it, not a later object of the same array.
//!
//! [`vocabulary_iris`] says where the shared vocabulary lints
//! (`unknown-term`, `deprecated-term`) look: a term of the context is
//! checked once, at the IRI its definition writes, not at each use.

use super::context::{compact_split, is_absolute_iri};
use super::source::{ContextRole, SourceIndex, UseKind};
use super::{DropReason, Dropped, UsedTerm};
use crate::syntax::{Form, Iri, Ref, Severity, Span};

pub(crate) const UNDEFINED_TERM: &str = "jsonld-undefined-term";
pub(crate) const INVALID_IRI: &str = "invalid-iri";
pub(crate) const INVALID_LANGUAGE_TAG: &str = "invalid-language-tag";
pub(crate) const UNDEFINED_PREFIX: &str = "jsonld-undefined-prefix";

/// URI schemes `jsonld-undefined-prefix` never takes for a forgotten
/// prefix, even where a vocabulary prefix has the same name (`http`,
/// `geo`): the IANA-registered schemes JSON-LD data writes in `@id` values
/// and keys, and `did` (W3C DIDs) and `doi`.
pub(crate) const URI_SCHEMES: &[&str] = &[
    "http", "https", "urn", "mailto", "did", "tag", "file", "data", "ftp", "tel", "ws", "wss",
    "geo", "ni", "info", "doi",
];

/// One lint result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Finding {
    pub(crate) span: Span,
    pub(crate) severity: Severity,
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

fn at(text: &str, span: Span) -> &str {
    text.get(span.start as usize..span.end as usize)
        .unwrap_or_default()
}

/// The lints for what JSON-LD dropped from `text`, whose source index is
/// `index`: an invalid IRI is named as expansion made it (a term's IRI, a
/// compact or relative IRI in full), not as the text spells it.
pub(crate) fn dropped(text: &str, dropped: &[Dropped], index: &SourceIndex) -> Vec<Finding> {
    dropped
        .iter()
        .filter_map(|d| {
            let written = at(text, d.span);
            let (severity, code, message) = match d.reason {
                DropReason::UndefinedTerm => (
                    Severity::Warning,
                    UNDEFINED_TERM,
                    format!(
                        "'{written}' is not defined by the context (no term, prefix or @vocab maps it), so JSON-LD drops it"
                    ),
                ),
                DropReason::KeywordLike => (
                    Severity::Warning,
                    UNDEFINED_TERM,
                    format!(
                        "'{written}' looks like a keyword but is not one, so JSON-LD ignores it"
                    ),
                ),
                DropReason::InvalidIri => {
                    let used = index.use_at(d.span.start).filter(|u| u.span == d.span);
                    let written = used.and_then(|u| u.iri.as_deref()).unwrap_or(written);
                    let mut m = format!("Invalid IRI '{written}'");
                    if let Err(e) = oxiri::Iri::parse(written) {
                        m.push_str(&format!(": {e}"));
                    }
                    m.push_str(". JSON-LD drops what it is in");
                    (Severity::Warning, INVALID_IRI, m)
                }
                DropReason::InvalidLanguageTag => {
                    let mut m = format!("Invalid language tag '{written}'");
                    if let Err(e) = oxilangtag::LanguageTag::parse(written) {
                        m.push_str(&format!(": {e}"));
                    }
                    m.push_str(". JSON-LD drops the literal");
                    (Severity::Warning, INVALID_LANGUAGE_TAG, m)
                }
                DropReason::NullTerm | DropReason::RelativeIri | DropReason::BlankNodePredicate => {
                    return None;
                }
            };
            Some(Finding {
                span: d.span,
                severity,
                code,
                message,
            })
        })
        .collect()
}

/// The word before the colon of `s` when JSON-LD would read `s` as an
/// absolute IRI with that word as its scheme and it is no common URI
/// scheme: `rdfs` for `rdfs:lable`, nothing for `http://x` or `urn:x`.
fn scheme_word(s: &str) -> Option<&str> {
    let (word, rest) = s.split_once(':')?;
    let scheme = URI_SCHEMES.iter().any(|u| u.eq_ignore_ascii_case(word));
    (!rest.starts_with("//") && !scheme && is_absolute_iri(s)).then_some(word)
}

/// The strings JSON-LD reads as absolute IRIs `word:rest` where the active
/// context defines no `word` and `word` is no common URI scheme, as (span
/// without quotes, `word`), in text order: keys, `@type` and `@id` values
/// written so, and the IRIs of the contexts expansion processed
/// ([`SourceIndex::context_strings`]: a term's IRI, `@id`, `@reverse`,
/// `@type`, `@vocab`, a term key with no IRI of its own), where the
/// contexts before the string define no `word`. Whether `word` is a known
/// prefix is the caller's check. None when a context is not applied (it
/// did not load, or it is invalid): it may define any word. Nor a word
/// whose term definition is in error.
pub(crate) fn undefined_prefixes<'t>(text: &'t str, index: &SourceIndex) -> Vec<(Span, &'t str)> {
    if index.context_failed {
        return Vec::new();
    }
    // The span, and whether the contexts already say `word` is defined
    // (`None`: look it up in the active context at the span).
    let mut spans: Vec<(Span, Option<bool>)> = index
        .uses
        .iter()
        .filter(|u| u.kind == UseKind::Absolute)
        .map(|u| (u.span, None))
        .chain(
            index
                .context_strings
                .iter()
                .filter(|c| {
                    matches!(
                        c.role,
                        ContextRole::KeyIsIri
                            | ContextRole::Value
                            | ContextRole::Id
                            | ContextRole::Type
                            | ContextRole::Vocab
                    )
                })
                .map(|c| (c.span, Some(c.prefix.is_some()))),
        )
        .collect();
    spans.sort_by_key(|(s, _)| (s.start, s.end));
    spans.dedup_by_key(|(s, _)| *s);
    spans
        .into_iter()
        .filter_map(|(span, known)| {
            let word = scheme_word(at(text, span))?;
            // A term defined in error is reported at its definition.
            if index.left_out.iter().any(|s| at(text, *s) == word) {
                return None;
            }
            let defined = known.unwrap_or_else(|| {
                index
                    .context_at(span.start)
                    .is_some_and(|c| c.term(word).is_some())
            });
            (!defined).then_some((span, word))
        })
        .collect()
}

/// A vocabulary IRI where it is written: a reference, or a term
/// definition's IRI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WrittenIri {
    pub(crate) span: Span,
    pub(crate) iri: Iri,
    /// A compact IRI with a defined prefix, or anything else written in
    /// full (an absolute IRI, a `@vocab` word, a relative IRI); never `a`.
    pub(crate) form: Form,
}

/// The IRIs of `refs` for the vocabulary lints, in text order: each
/// reference that spells its IRI itself and, for those that are terms of
/// the context (`used`, sorted by span), the IRI their definition writes,
/// once. A term of a remote context is left out: its definition is not in
/// the document.
pub(crate) fn vocabulary_iris(text: &str, refs: &[Ref], used: &[UsedTerm]) -> Vec<WrittenIri> {
    let mut out = Vec::new();
    let mut definitions = rustc_hash::FxHashSet::default();
    let key = |s: Span| (s.start, s.end);
    let mut u = 0;
    for r in refs.iter().filter(|r| r.form != Form::A) {
        while u < used.len() && key(used[u].span) < key(r.span) {
            u += 1;
        }
        match used.get(u).filter(|t| t.span == r.span) {
            None => out.push(WrittenIri {
                span: r.span,
                iri: r.iri,
                form: r.form,
            }),
            Some(UsedTerm {
                definition: Some(def),
                ..
            }) => {
                if definitions.insert((*def, r.iri)) {
                    out.push(WrittenIri {
                        span: *def,
                        iri: r.iri,
                        form: form_of(at(text, *def), &r.iri),
                    });
                }
            }
            Some(_) => {}
        }
    }
    out.sort_by_key(|w| key(w.span));
    out
}

/// How `written` spells `iri`: a compact IRI when what follows its colon
/// ends the IRI, else in full.
fn form_of(written: &str, iri: &str) -> Form {
    match compact_split(written) {
        Some((prefix, suffix)) if written != iri && iri.ends_with(suffix) => Form::PName {
            prefix_len: prefix.len() as u32,
        },
        _ => Form::Iri,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jsonld::{NoNetwork, parse_document};

    const BASE: &str = "file:///x/a.jsonld";

    fn findings(text: &str) -> Vec<(&'static str, Severity, Span)> {
        let d = parse_document(text, Some(BASE), &NoNetwork::default());
        dropped(text, &d.dropped, &d.index)
            .into_iter()
            .map(|f| (f.code, f.severity, f.span))
            .collect()
    }

    fn iris(text: &str) -> Vec<(&str, String, Form)> {
        let d = parse_document(text, Some(BASE), &NoNetwork::default());
        vocabulary_iris(text, &d.parsed.refs, &d.used_terms)
            .into_iter()
            .map(|w| (at(text, w.span), w.iri.to_string(), w.form))
            .collect()
    }

    /// The span of the only occurrence of `s` in `text`.
    fn span_of(text: &str, s: &str) -> Span {
        assert_eq!(text.matches(s).count(), 1, "{s}");
        let i = text.find(s).unwrap() as u32;
        Span::new(i, i + s.len() as u32)
    }

    /// Every string with a colon that expansion reads as a key, a type or
    /// an `@id` is one thing to the index ([`UseKind`]), to expansion (the
    /// reference's [`Form`] and IRI) and to the lint ([`form_of`]), and
    /// that thing is what [`compact_split`] says: over the W3C expand
    /// inputs, and the shapes that are no compact IRI under a `@vocab`.
    #[test]
    fn the_index_expansion_and_the_lint_agree_on_compact_iris() {
        use crate::jsonld::context::expand_iri;
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/w3c/jsonld/expand");
        let mut texts: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.to_string_lossy().ends_with("-in.jsonld"))
            .map(|p| std::fs::read_to_string(p).unwrap())
            .collect();
        assert!(texts.len() > 300, "{}", texts.len());
        texts.push(
            r#"{"@context": {"@vocab": "http://example.org/v/", "ex": "http://example.org/", "a": "http://example.org/a/", "_": "http://example.org/u/", "t": {"@id": "ex:t", "@type": "@vocab"}},
  "@id": "_:b", "@type": ["ex:T", "a:b:c", "1a://x", ":a", "_:t"],
  "ex:p": 1, "a:b:c": 2, "1a://x": 3, ":a": 4, "_:p": 5, "http://example.org/q": 6,
  "t": ["ex:o", "a:b:c", "1a://x", ":a", "_:o", "http://example.org/o"]}"#
                .to_string(),
        );
        let (mut colons, mut compact) = (0, 0);
        for text in &texts {
            let d = parse_document(text, Some(BASE), &NoNetwork::default());
            for u in &d.index.uses {
                let written = at(text, u.span);
                if !written.contains(':') || written.contains('\\') {
                    continue;
                }
                colons += 1;
                let what = format!("{written:?} ({:?}) in {text}", u.kind);
                let split = compact_split(written);
                let prefix_len = match u.kind {
                    UseKind::Compact { prefix_len, .. } => Some(prefix_len),
                    _ => None,
                };
                compact += usize::from(prefix_len.is_some());
                // The index: a compact IRI splits where the rule splits.
                match u.kind {
                    UseKind::Compact { .. } => {
                        assert_eq!(split.map(|(p, _)| p.len() as u32), prefix_len, "{what}")
                    }
                    UseKind::BlankNode => assert!(split.is_none() && written.starts_with("_:")),
                    UseKind::Absolute | UseKind::VocabRelative | UseKind::Relative => {
                        let ctx = d.index.context_at(u.span.start).expect("a context");
                        let prefix = split
                            .and_then(|(p, _)| ctx.term(p).filter(|d| d.prefix && d.iri.is_some()));
                        assert!(prefix.is_none(), "{what}");
                    }
                    UseKind::Keyword | UseKind::Alias { .. } | UseKind::Term { .. } => continue,
                }
                // Expansion: where the reference at the span is a prefixed
                // name, it has the index's colon. (The key of an index map
                // that names a property is written in full for expansion,
                // whatever its form.)
                for r in d.parsed.refs.iter().filter(|r| r.span == u.span) {
                    if let Form::PName { prefix_len: p } = r.form {
                        assert_eq!(Some(p), prefix_len, "{what}");
                    }
                }
                let Some(iri) = u.iri.as_deref() else {
                    continue;
                };
                // IRI Expansion outside the walk: the same IRI, whichever
                // flags gave it.
                let ctx = d.index.context_at(u.span.start).expect("a context");
                let expansions = [(false, false), (false, true), (true, false), (true, true)]
                    .map(|(doc, vocab)| expand_iri(ctx, written, doc, vocab));
                if prefix_len.is_some() || u.kind == UseKind::BlankNode {
                    assert!(
                        expansions.iter().all(|e| e.as_deref() == Some(iri)),
                        "{what}: {expansions:?}"
                    );
                }
                // The lint: a compact IRI is one for it too, and what is
                // written in full is not.
                match u.kind {
                    UseKind::Compact { prefix_len, .. } => {
                        assert_eq!(form_of(written, iri), Form::PName { prefix_len }, "{what}")
                    }
                    UseKind::BlankNode | UseKind::Absolute => {
                        assert_eq!(form_of(written, iri), Form::Iri, "{what}")
                    }
                    _ => {}
                }
            }
        }
        assert!(
            colons > 400 && compact > 50,
            "{colons} strings, {compact} compact"
        );
    }

    // LINTS of test/jsonld-fixtures.mjs.
    const LINTS: &str = r#"{
  "@context": {
    "ex": "https://jsonld.example.org/def/",
    "rdfs": "http://www.w3.org/2000/01/rdf-schema#",
    "vcard": "http://www.w3.org/2006/vcard/ns#",
    "weight": "ex:weight",
    "title": "rdfs:lable",
    "seeAlso": { "@id": "rdfs:seeAlso", "@type": "@id" }
  },
  "@id": "ex:w11",
  "@type": "vcard:Email",
  "weight": 3,
  "wieght": 4,
  "rdfs:labl": "Widget eleven",
  "title": "Eleven",
  "seeAlso": "http://exa mple.org/x",
  "rdfs:comment": { "@value": "Hallo", "@language": "de_DE" }
}
"#;

    #[test]
    fn dropped_keys_iris_and_tags_at_their_spans() {
        use Severity::*;
        assert_eq!(
            findings(LINTS),
            [
                (UNDEFINED_TERM, Warning, Span::new(344, 350)),
                (INVALID_IRI, Warning, Span::new(423, 444)),
                (INVALID_LANGUAGE_TAG, Warning, Span::new(500, 505)),
            ]
        );
        assert_eq!(span_of(LINTS, "wieght"), Span::new(344, 350));
        assert_eq!(span_of(LINTS, "http://exa mple.org/x"), Span::new(423, 444));
        assert_eq!(span_of(LINTS, "de_DE"), Span::new(500, 505));
    }

    #[test]
    fn keyword_like_is_reported_and_null_terms_are_not() {
        let text = r#"{"@context": {"@vocab": "http://ex.org/", "gone": null}, "@foo": 1, "gone": 2, "p": {"@id": "@bar"}, "@type": "@baz", "q": 3}"#;
        let w = Severity::Warning;
        assert_eq!(
            findings(text),
            [
                (UNDEFINED_TERM, w, span_of(text, "@foo")),
                (UNDEFINED_TERM, w, span_of(text, "@bar")),
                (UNDEFINED_TERM, w, span_of(text, "@baz")),
            ]
        );
    }

    /// The message of each finding of `text`.
    fn messages(text: &str) -> Vec<String> {
        let d = parse_document(text, Some(BASE), &NoNetwork::default());
        let found = dropped(text, &d.dropped, &d.index);
        found.into_iter().map(|f| f.message).collect()
    }

    #[test]
    fn a_type_or_vocab_value_mapped_to_null_is_not_reported() {
        // c4 and c4b of the audit: a `@type` value, a `@vocab`-coerced one.
        for text in [
            r#"{"@context": {"@vocab": "http://example.org/", "gone": null}, "@id": "http://example.org/a", "@type": "gone", "p": 1}"#,
            r#"{"@context": {"@vocab": "http://example.org/", "gone": null, "p": {"@type": "@vocab"}}, "@id": "http://example.org/a", "p": "gone"}"#,
        ] {
            assert_eq!(messages(text), [""; 0], "{text}");
        }
        // What only looks like a keyword is still reported there.
        for text in [
            r#"{"@context": {"@vocab": "http://example.org/"}, "@id": "http://example.org/a", "@type": "@gone", "p": 1}"#,
            r#"{"@context": {"@vocab": "http://example.org/", "p": {"@type": "@vocab"}}, "@id": "http://example.org/a", "p": "@gone"}"#,
        ] {
            assert_eq!(
                messages(text),
                ["'@gone' looks like a keyword but is not one, so JSON-LD ignores it"],
                "{text}"
            );
        }
    }

    #[test]
    fn an_invalid_iri_from_a_term_names_the_iri() {
        // c5 of the audit: the key is the term, the IRI is its definition's.
        let text = r#"{"@context": {"name": "http://exa mple.org/name"}, "@id": "http://example.org/a", "name": "x"}"#;
        assert_eq!(
            messages(text),
            [
                "Invalid IRI 'http://exa mple.org/name': Invalid IRI code point ' '. JSON-LD drops what it is in"
            ]
        );
        // A relative IRI is named as resolved, with what is wrong in it.
        let text = r#"{"@id": "a b", "http://example.org/p": 1}"#;
        assert_eq!(
            messages(text),
            [
                "Invalid IRI 'file:///x/a b': Invalid IRI code point ' '. JSON-LD drops what it is in"
            ]
        );
    }

    /// Every invalid IRI is named as the index records it at its span, with
    /// what is wrong in that IRI: over the W3C toRdf inputs and each way of
    /// writing an IRI (in full, compact, through a term, `@vocab`-relative,
    /// relative to the base).
    #[test]
    fn an_invalid_iri_is_named_as_the_index_records_it() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/w3c/jsonld/toRdf");
        let mut texts: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.to_string_lossy().ends_with("-in.jsonld"))
            .map(|p| std::fs::read_to_string(p).unwrap())
            .collect();
        assert!(texts.len() > 300, "{}", texts.len());
        texts.push(LINTS.to_string());
        texts.push(
            r#"{"@context": {"@vocab": "http://exa mple.org/v/", "ex": "http://exa mple.org/", "name": "http://example.org/na me", "ref": {"@id": "http://example.org/ref", "@type": "@id"}},
  "@id": "a b", "@type": ["ex:T", "U", "http://example.org/a b"], "name": 1, "ex:p": 2, "word": 3, "ref": ["c d", "ex:o"]}"#
                .to_string(),
        );
        let mut seen = 0;
        for text in &texts {
            let d = parse_document(text, Some(BASE), &NoNetwork::default());
            for f in dropped(text, &d.dropped, &d.index) {
                if f.code != INVALID_IRI {
                    continue;
                }
                let u = d.index.use_at(f.span.start).filter(|u| u.span == f.span);
                let Some(iri) = u.and_then(|u| u.iri.as_deref()) else {
                    continue;
                };
                seen += 1;
                let error = oxiri::Iri::parse(iri).expect_err("an invalid IRI");
                assert_eq!(
                    f.message,
                    format!("Invalid IRI '{iri}': {error}. JSON-LD drops what it is in"),
                    "{} in {text}",
                    at(text, f.span)
                );
            }
        }
        assert!(seen >= 10, "{seen}");
    }

    #[test]
    fn keys_the_context_defines_are_not_undefined() {
        // LINTS_CLEAN and VOCAB_KEYS of test/jsonld-fixtures.mjs.
        let clean = r#"{
  "@context": { "ex": "https://jsonld.example.org/def/", "weight": "ex:weight" },
  "@id": "ex:w18",
  "@type": "ex:Widget",
  "weight": 18,
  "ex:colour": "green",
  "http://www.w3.org/2000/01/rdf-schema#label": "w18"
}"#;
        let vocab = r#"{
  "@context": { "@vocab": "https://jsonld.example.org/def/" },
  "@id": "https://jsonld.example.org/def/w12",
  "colour": "red",
  "colur": "blue",
  "http://www.w3.org/2000/01/rdf-schema#label": "w12"
}"#;
        assert_eq!(findings(clean), []);
        assert_eq!(findings(vocab), []);
    }

    #[test]
    fn relative_iris_without_a_base_are_not_reported() {
        let text = r#"{"@context": {"@vocab": "http://ex.org/"}, "@id": "relative", "p": {"@id": "other"}}"#;
        let d = parse_document(text, None, &NoNetwork::default());
        assert!(!d.dropped.is_empty());
        assert_eq!(dropped(text, &d.dropped, &d.index), []);
    }

    #[test]
    fn a_term_is_checked_once_at_the_iri_its_definition_writes() {
        let pn = |n| Form::PName { prefix_len: n };
        let rdfs = "http://www.w3.org/2000/01/rdf-schema#";
        let got: Vec<_> = iris(LINTS);
        assert_eq!(
            got,
            [
                (
                    "ex:weight",
                    "https://jsonld.example.org/def/weight".to_string(),
                    pn(2)
                ),
                ("rdfs:lable", format!("{rdfs}lable"), pn(4)),
                ("rdfs:seeAlso", format!("{rdfs}seeAlso"), pn(4)),
                ("ex:w11", "https://jsonld.example.org/def/w11".into(), pn(2)),
                (
                    "vcard:Email",
                    "http://www.w3.org/2006/vcard/ns#Email".into(),
                    pn(5)
                ),
                ("rdfs:labl", format!("{rdfs}labl"), pn(4)),
                ("rdfs:comment", format!("{rdfs}comment"), pn(4)),
            ]
        );
        // A term used twice is one definition; @vocab words are their uses.
        let text = r#"{"@context": {"l": {"@id": "http://www.w3.org/2000/01/rdf-schema#lable"}, "@vocab": "http://v.org/"}, "@graph": [{"@id": "http://ex.org/a", "l": 1, "T": 2}, {"@id": "http://ex.org/b", "l": 2, "@type": "Persn"}]}"#;
        assert_eq!(
            iris(text),
            [
                (
                    "http://www.w3.org/2000/01/rdf-schema#lable",
                    format!("{rdfs}lable"),
                    Form::Iri
                ),
                ("http://ex.org/a", "http://ex.org/a".into(), Form::Iri),
                ("T", "http://v.org/T".into(), Form::Iri),
                ("http://ex.org/b", "http://ex.org/b".into(), Form::Iri),
                ("Persn", "http://v.org/Persn".into(), Form::Iri),
            ]
        );
    }

    #[test]
    fn terms_their_key_spells_are_checked_at_each_use() {
        // A compact IRI term without @id is checked where it is used; a
        // @reverse definition at its value.
        let text = r#"{"@context": {"rdfs": "http://www.w3.org/2000/01/rdf-schema#", "rdfs:labl": {"@language": "en"}, "back": {"@reverse": "rdfs:seeAlsoo"}}, "@id": "http://ex.org/a", "rdfs:labl": "x", "back": {"@id": "http://ex.org/b"}}"#;
        let got: Vec<_> = iris(text).into_iter().map(|(s, _, f)| (s, f)).collect();
        assert_eq!(
            got,
            [
                ("rdfs:seeAlsoo", Form::PName { prefix_len: 4 }),
                ("http://ex.org/a", Form::Iri),
                ("rdfs:labl", Form::Iri),
                ("http://ex.org/b", Form::Iri),
            ]
        );
    }

    fn undefined(text: &str) -> Vec<(&str, &str)> {
        let d = parse_document(text, Some(BASE), &NoNetwork::default());
        undefined_prefixes(text, &d.index)
            .into_iter()
            .map(|(s, w)| (at(text, s), w))
            .collect()
    }

    /// B1/S10/S10b-1: a context that did not load may define the word, so
    /// no compact IRI of the document is reported; the load error is.
    #[test]
    fn no_undefined_prefix_under_a_context_that_did_not_load() {
        let text = r#"{"@context":"http://127.0.0.1:9/ctx.jsonld","rdfs:label":"x"}"#;
        assert_eq!(undefined(text), []);
        let d = parse_document(text, Some(BASE), &NoNetwork::default());
        let errors: Vec<_> = d.parsed.errors.iter().map(|e| e.message()).collect();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(
            errors[0].starts_with("loading remote context failed"),
            "{errors:?}"
        );
        // One that loads is read: what it does not define is reported.
        let loader = NoNetwork::default().with(
            "http://127.0.0.1:9/ctx.jsonld",
            r#"{"@context": {"ex": "http://ex.org/"}}"#,
        );
        let d = parse_document(text, Some(BASE), &loader);
        let found: Vec<_> = undefined_prefixes(text, &d.index)
            .into_iter()
            .map(|(s, w)| (at(text, s), w))
            .collect();
        assert_eq!(found, [("rdfs:label", "rdfs")]);
        // Nor under one that is invalid: it is not applied either. The fix
        // added a member to it that it never read, once per run.
        for invalid in [
            r#"{"@context": {"foaf": 5}, "foaf:name": "x"}"#,
            r#"{"@context": {"@vocab": 5}, "foaf:name": "x"}"#,
            r#"{"@context": {"@version": 2}, "foaf:name": "x"}"#,
        ] {
            assert_eq!(undefined(invalid), [], "{invalid}");
        }
    }

    #[test]
    fn words_the_context_does_not_define_before_a_colon() {
        let text = r#"{
  "@context": {
    "@vocab": "voc:x",
    "ex": "http://ex.org/",
    "title": "rdfs:lable",
    "own": "ex:own",
    "seeAlso": { "@id": "rdfs:seeAlso", "@type": "xsd:anyURI" },
    "dc:title": { "@language": "en" },
    "s": { "@id": "http://ex.org/s", "@context": { "q": "sc:q", "sc": "http://sc.org/" } }
  },
  "@id": "http://ex.org/a",
  "@type": ["foaf:Person", "ex:Person", "urn:x:y", "http://ex.org/T", "HTTP:z"],
  "skos:prefLabel": "x",
  "ex:p": { "@id": "did:example:1" },
  "sameAs": { "@id": "geo:1,2" },
  "_:b": 1
}"#;
        assert_eq!(
            undefined(text),
            [
                ("voc:x", "voc"),
                ("rdfs:lable", "rdfs"),
                ("rdfs:seeAlso", "rdfs"),
                ("xsd:anyURI", "xsd"),
                ("dc:title", "dc"),
                ("foaf:Person", "foaf"),
                ("skos:prefLabel", "skos"),
            ]
        );
        // Defined in the context, or in one around it.
        let text = r#"{"@context": [{"rdfs": "http://www.w3.org/2000/01/rdf-schema#"}, {"l": "rdfs:label"}], "@graph": [{"@context": {"x": "rdfs:comment"}, "rdfs:seeAlso": {"@id": "rdfs:x"}}]}"#;
        assert_eq!(undefined(text), []);
    }

    #[test]
    fn a_json_literal_holds_no_contexts() {
        // The literal is data: its `@context` is not a context, so its
        // `rdfs:label` is not a forgotten prefix.
        let coerced = r#"{"@context": {"j": {"@id": "http://ex.org/j", "@type": "@json"}}, "@id": "http://ex.org/a", "j": {"@context": {"l": "rdfs:label"}, "foaf:name": "x", "@type": "skos:Concept"}}"#;
        assert_eq!(undefined(coerced), []);
        let value_object = r#"{"@context": {"ex": "http://ex.org/"}, "@id": "ex:a", "ex:j": {"@type": "@json", "@value": {"@context": {"l": "rdfs:label"}, "@id": "foaf:x"}}}"#;
        assert_eq!(undefined(value_object), []);
        let in_array = r#"{"@context": {"j": {"@id": "http://ex.org/j", "@type": "@json"}}, "@id": "http://ex.org/a", "j": [{"@context": [{"l": "rdfs:label"}]}, 1]}"#;
        assert_eq!(undefined(in_array), []);
        // The same strings where expansion reads them are reported.
        let real =
            r#"{"@context": {"l": "rdfs:label"}, "@id": "http://ex.org/a", "foaf:name": "x"}"#;
        assert_eq!(
            undefined(real),
            [("rdfs:label", "rdfs"), ("foaf:name", "foaf")]
        );
        let nested = r#"{"@context": {"ex": "http://ex.org/"}, "@id": "ex:a", "ex:p": {"@context": {"l": "rdfs:label"}, "ex:q": 1}}"#;
        assert_eq!(undefined(nested), [("rdfs:label", "rdfs")]);
    }

    #[test]
    fn a_context_nothing_reads_is_not_linted() {
        // The key is dropped, so expansion never applies the context under
        // it; and what it would define is in force nowhere.
        let text = r#"{"@context": {"ex": "http://ex.org/"}, "@id": "ex:a", "nothing": {"@context": {"l": "rdfs:label"}}}"#;
        assert_eq!(undefined(text), []);
    }

    #[test]
    fn a_prefix_counts_where_the_contexts_in_force_define_it() {
        // Defined by the object itself, by an earlier object of the array,
        // by the document's context for a context nested in a term, and by
        // a context processed before the value.
        let text = r#"{"@context": [{"ex": "http://ex.org/"}, {"a": "ex:a", "t": {"@id": "ex:t", "@context": {"b": "ex:b", "c": "sc:c", "sc": "http://sc.org/"}}}], "@graph": [{"@context": {"d": "ex:d"}, "@id": "ex:x"}]}"#;
        assert_eq!(undefined(text), []);
        // A later object of the array is not applied yet.
        let text =
            r#"{"@context": [{"a": "ex:a"}, {"ex": "http://ex.org/"}], "@id": "http://ex.org/x"}"#;
        assert_eq!(undefined(text), [("ex:a", "ex")]);
        // A term another scope defines does not reach this one.
        let text = r#"{"@context": {"ex": "http://ex.org/", "t": {"@id": "ex:t", "@context": {"sc": "http://sc.org/"}}, "u": "sc:u"}, "@id": "ex:x"}"#;
        assert_eq!(undefined(text), [("sc:u", "sc")]);
    }

    #[test]
    fn terms_of_a_remote_context_are_not_checked() {
        let text = r#"{"@context": "https://schema.org/", "@id": "http://ex.org/a", "name": "x"}"#;
        let d = parse_document(text, Some(BASE), &crate::jsonld::loader::Bundled);
        assert_eq!(
            d.used_terms,
            [UsedTerm {
                span: span_of(text, "name"),
                definition: None
            }]
        );
        let got: Vec<_> = vocabulary_iris(text, &d.parsed.refs, &d.used_terms)
            .into_iter()
            .map(|w| at(text, w.span))
            .collect();
        assert_eq!(got, ["http://ex.org/a"]);
    }
}
