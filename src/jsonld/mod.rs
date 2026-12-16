//! JSON-LD 1.1: a frontend that turns a `.jsonld` document into the same
//! [`Parsed`] Turtle and TriG produce, so knowledge, lints, SHACL, the CLI
//! and the browser engine need no JSON-LD-specific code.
//!
//! The pipeline, one module per stage:
//! - [`json`]: a fault-tolerant JSON parser keeping the span of every key,
//!   value and bracket ([`json::Json`]), reporting `json-syntax` errors;
//! - [`loader`]: where remote `@context` documents come from
//!   ([`ContextLoader`]);
//! - [`context`]: context processing (the active context and its term
//!   definitions), with errors on the offending definition;
//! - [`expand`] and [`to_rdf`]: expansion and deserialization to triples and
//!   named graphs, each triple keeping the spans of the key, `@id` or value
//!   that produced it;
//! - [`lint`]: JSON-LD-specific warnings (undefined keys, invalid IRIs and
//!   language tags, compact IRIs whose prefix no context defines).
//!
//! What a JSON-LD [`Parsed`] holds:
//! - `syntax` is [`Syntax::JsonLd`] and `document_base` the base passed in;
//! - `triples`: `p_span` is the key that gave the predicate, `o_span` the
//!   value that gave the object; `statement` indexes `statements`, one per
//!   node object that has triples, whose span is the object and whose
//!   `subject` is its IRI `@id` (statements nest as node objects do);
//! - `graph` is the named graph (`@graph` with an `@id`), as in TriG;
//! - `refs` are the IRIs written in the document (an `@id`, a key, a type)
//!   with their roles; `errors` carry `json-syntax` and `jsonld-context`
//!   problems, and the warnings of [`json`] (`json-duplicate-key`,
//!   `json-lone-surrogate`);
//! - `prefixes`, `prefix_uses`, `graphs` and `comments` stay empty: JSON-LD
//!   prefixes live in `@context`, and JSON has no comments or graph blocks;
//! - `tokens` stays empty: its kinds are Turtle's. Spans for highlighting
//!   come from the [`json::Json`] tree.
//!
//! Spans: an IRI or term written in a JSON string (a key, an `@id`, a
//! `@type` value, a context entry, a language tag) covers the string's
//! content without the quotes; a literal covers its whole JSON token. A
//! context error sits on the key of the term whose definition is wrong.
//!
//! [`parse_document`] also returns what JSON-LD drops silently ([`Dropped`]:
//! undefined keys, relative or invalid IRIs, ill-formed language tags) and
//! which references are terms whose IRI comes from a definition
//! ([`UsedTerm`]), for the JSON-LD lints, and the [`SourceIndex`] of the
//! text ([`source`]: each key, `@type` and `@id` value with how it is
//! written, the term definitions they use, the context inside each object),
//! for the editor features.

pub(crate) mod context;
pub(crate) mod context_edit;
pub(crate) mod expand;
pub mod format;
pub mod json;
pub(crate) mod lint;
pub(crate) mod loader;
pub(crate) mod rename;
pub(crate) mod source;
pub(crate) mod to_rdf;

pub use loader::{ContextLoader, LoadError, NoNetwork, RemoteDocument};
pub(crate) use source::SourceIndex;

use crate::syntax::{Parsed, Span, Syntax};

/// Something JSON-LD processing leaves out of the graph without an error,
/// and where it is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Dropped {
    /// The key or the string (without quotes) that is dropped.
    pub span: Span,
    pub(crate) reason: DropReason,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum DropReason {
    /// A key the active context does not define: not a term, a compact IRI,
    /// an absolute IRI or a keyword, and no `@vocab` to map it.
    UndefinedTerm,
    /// A key, a type or a `@vocab`-coerced value that is a term the context
    /// maps to `null`, on purpose.
    NullTerm,
    /// A key, `@id` or type of the form `@word` that is not a keyword
    /// (reserved, so ignored).
    KeywordLike,
    /// An IRI (an `@id`, a type, a datatype, a key or a graph name) that is
    /// not a well-formed absolute IRI: the triples it is in are dropped.
    InvalidIri,
    /// An IRI that is still relative: the document has no base to resolve it
    /// against. Its triples are dropped.
    RelativeIri,
    /// A language tag that is not well-formed (BCP 47): its literal is
    /// dropped. Only tags written in the document are recorded, not a
    /// context's `@language`.
    InvalidLanguageTag,
    /// A key that maps to a blank node: RDF has no blank node predicates.
    BlankNodePredicate,
}

/// A key, a type or a `@vocab`-coerced value written as a term of the
/// active context (not a keyword alias) whose IRI the term itself does not
/// spell: the IRI comes from its definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct UsedTerm {
    /// The term as written, without quotes: the span of its reference.
    pub(crate) span: Span,
    /// Where the definition's IRI is written in this document (its content,
    /// without quotes); `None` for a term of a remote context.
    pub(crate) definition: Option<Span>,
}

/// A parsed JSON-LD document: the shared parse model, what JSON-LD dropped
/// from it, and the terms it uses, each in text order, and its source
/// index.
#[derive(Debug, Default)]
pub(crate) struct Document {
    pub(crate) parsed: Parsed,
    pub(crate) dropped: Vec<Dropped>,
    pub(crate) used_terms: Vec<UsedTerm>,
    pub(crate) index: SourceIndex,
}

/// Parse a JSON-LD document into the shared parse model.
///
/// `base` is the document's URL: relative IRIs resolve against it until an
/// `@base` replaces it (`None` leaves them unresolved, as for an untitled
/// buffer). Remote contexts come from `loader`; one it cannot supply is an
/// error on the `@context` entry that names it, never a network access the
/// loader did not allow.
pub fn parse(text: &str, base: Option<&str>, loader: &dyn ContextLoader) -> Parsed {
    parse_document(text, base, loader).parsed
}

/// [`parse`], with the [`Dropped`] records. Remote contexts are processed
/// again for each call: use [`parse_document_with`] to share a cache.
pub(crate) fn parse_document(
    text: &str,
    base: Option<&str>,
    loader: &dyn ContextLoader,
) -> Document {
    parse_document_with(text, base, loader, &context::ContextCache::new())
}

/// [`parse_document`], keeping processed remote contexts in `cache`, which
/// the caller owns and may share between documents.
pub(crate) fn parse_document_with(
    text: &str,
    base: Option<&str>,
    loader: &dyn ContextLoader,
    cache: &context::ContextCache,
) -> Document {
    let doc = json::parse(text);
    let mut parsed = Parsed {
        syntax: Syntax::JsonLd,
        document_base: base.map(str::to_string),
        errors: doc.errors,
        ..Parsed::default()
    };
    parsed.errors.extend(doc.warnings);
    let mut dropped = Vec::new();
    let mut used_terms = Vec::new();
    let mut index = SourceIndex::default();
    if let Some(root) = &doc.root {
        let mut processor = context::Processor::with_cache(loader, cache);
        let expanded = expand::expand(text, root, base, &mut processor);
        parsed.errors.extend(expanded.errors);
        let left_out = processor.take_errors();
        parsed
            .errors
            .extend(left_out.iter().map(context::ContextError::to_syntax_error));
        parsed.errors.extend(processor.take_warnings());
        dropped = expanded.dropped;
        used_terms = expanded.used_terms;
        index = expanded.index;
        to_rdf::to_rdf(&expanded.items, &mut parsed, &mut dropped);
    }
    // The same scoped context can fail at each use: report each error once.
    let mut seen = rustc_hash::FxHashSet::default();
    parsed
        .errors
        .retain(|e| seen.insert((e.span, e.message().to_string())));
    parsed.errors.sort_by_key(|e| (e.span.start, e.span.end));
    dropped.sort_unstable_by_key(|d| (d.span.start, d.span.end, d.reason));
    dropped.dedup();
    used_terms.sort_unstable_by_key(|u| (u.span.start, u.span.end));
    used_terms.dedup();
    Document {
        parsed,
        dropped,
        used_terms,
        index,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jsonld::source::UseKind;
    use crate::syntax::{Form, GraphName, Node, Role, Severity::*};

    const BASE: &str = "file:///x/a.jsonld";

    include!("../../tests/support/jsonld_people.rs");

    /// FNV-1a of the bytes of `text`.
    fn fnv1a(text: &str) -> u64 {
        text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
    }

    /// The Rust and the JavaScript generators of the budget document write
    /// the same bytes: `test/jsonld.test.mjs` asserts the same digest of
    /// `bench/jsonld-gen.mjs`'s 600-line document tagged `w`.
    #[test]
    fn the_budget_document_is_the_one_the_bench_writes() {
        let doc = people_jsonld(600, "w");
        assert_eq!(doc.lines().count(), 609);
        assert_eq!(format!("{:016x}", fnv1a(&doc)), "bbc6c5ea77801ed1");
        // It is JSON-LD: no errors, one node a person.
        let p = parse(&doc, Some(BASE), &NoNetwork::default());
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        assert_eq!(
            doc.matches("\"@type\": \"foaf:Person\"").count(),
            people_count(600)
        );
        // Lines come in whole people, from the template alone.
        assert_eq!(people_count(30_000), 1499);
        assert_eq!(people_jsonld(30_000, "").lines().count(), 30_009);
    }

    fn at(text: &str, span: Span) -> &str {
        &text[span.start as usize..span.end as usize]
    }

    /// Each triple as (subject, predicate, object) in N-Triples-like text,
    /// with the text its predicate and object spans cover.
    fn triples(text: &str, p: &Parsed) -> Vec<(String, String, String, String, String)> {
        let node = |n: &Node| match n {
            Node::Iri(i) => format!("<{i}>"),
            Node::Blank(b) => format!("_:b{}", b.0),
            Node::Literal {
                value,
                datatype,
                lang,
                ..
            } => match lang {
                Some(l) => format!("{value:?}@{l}"),
                None => format!("{value:?}^^<{datatype}>"),
            },
            Node::Triple(_) => unreachable!(),
        };
        p.triples
            .iter()
            .map(|t| {
                (
                    node(&t.s),
                    t.p.to_string(),
                    node(&t.o),
                    at(text, t.p_span).to_string(),
                    at(text, t.o_span).to_string(),
                )
            })
            .collect()
    }

    fn errors<'t>(text: &'t str, p: &Parsed) -> Vec<(&'static str, &'t str)> {
        p.errors
            .iter()
            .map(|e| (e.code, at(text, e.span)))
            .collect()
    }

    #[test]
    fn triples_point_at_the_key_the_id_and_the_value() {
        let text = r#"{
  "@context": {
    "ex": "http://ex.org/",
    "knows": {"@id": "ex:knows", "@type": "@id"},
    "name": "ex:name"
  },
  "@id": "ex:a",
  "@type": "ex:Person",
  "name": "Ann",
  "ex:age": 41,
  "knows": "ex:b",
  "ex:partOf": {"@id": "ex:g", "ex:size": 2.5},
  "ex:with": {"ex:label": {"@value": "x", "@language": "EN"}}
}"#;
        let p = parse(text, Some(BASE), &NoNetwork::default());
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        let got = triples(text, &p);
        let row = |p: &str| got.iter().find(|t| t.1 == p).cloned().unwrap();
        let ty = row(crate::syntax::RDF_TYPE);
        assert_eq!(
            (ty.2.as_str(), ty.3.as_str(), ty.4.as_str()),
            ("<http://ex.org/Person>", "@type", "ex:Person")
        );
        let name = row("http://ex.org/name");
        assert_eq!((name.3.as_str(), name.4.as_str()), ("name", "\"Ann\""));
        let age = row("http://ex.org/age");
        assert_eq!(age.2, "\"41\"^^<http://www.w3.org/2001/XMLSchema#integer>");
        assert_eq!((age.3.as_str(), age.4.as_str()), ("ex:age", "41"));
        let knows = row("http://ex.org/knows");
        assert_eq!(
            (knows.2.as_str(), knows.4.as_str()),
            ("<http://ex.org/b>", "ex:b")
        );
        // A nested node object: the object is its braces, its own triples
        // have their own statement, whose subject is its @id.
        let part = row("http://ex.org/partOf");
        assert_eq!(part.4, r#"{"@id": "ex:g", "ex:size": 2.5}"#);
        let size = row("http://ex.org/size");
        assert_eq!(
            (size.0.as_str(), size.2.as_str()),
            (
                "<http://ex.org/g>",
                "\"2.5E0\"^^<http://www.w3.org/2001/XMLSchema#double>"
            )
        );
        let label = row("http://ex.org/label");
        assert_eq!(
            (label.2.as_str(), label.4.as_str()),
            ("\"x\"@en", r#"{"@value": "x", "@language": "EN"}"#)
        );
        // Statements: the document, ex:g, and the blank node of ex:with.
        let subjects: Vec<_> = p
            .statements
            .iter()
            .map(|s| s.subject.map(|(i, span)| (i.to_string(), at(text, span))))
            .collect();
        assert_eq!(
            subjects,
            [
                Some(("http://ex.org/a".to_string(), "ex:a")),
                Some(("http://ex.org/g".to_string(), "ex:g")),
                None
            ]
        );
        assert!(
            at(text, p.statements[0].span).starts_with('{')
                && at(text, p.statements[2].span).starts_with("{\"ex:label\"")
        );
        let stmt_of = |pred: &str| p.triples.iter().find(|t| t.p == pred).unwrap().statement;
        assert_eq!(
            (
                stmt_of("http://ex.org/name"),
                stmt_of("http://ex.org/size"),
                stmt_of("http://ex.org/label")
            ),
            (0, 1, 2)
        );
        // References, in text order, with roles and forms.
        let refs: Vec<_> = p
            .refs
            .iter()
            .map(|r| (at(text, r.span), r.role, r.form))
            .collect();
        let pn = |n| Form::PName { prefix_len: n };
        assert_eq!(
            refs,
            [
                ("ex:a", Role::Subject, pn(2)),
                ("@type", Role::Predicate, Form::A),
                ("ex:Person", Role::Object, pn(2)),
                ("name", Role::Predicate, Form::Iri),
                ("ex:age", Role::Predicate, pn(2)),
                ("knows", Role::Predicate, Form::Iri),
                ("ex:b", Role::Object, pn(2)),
                ("ex:partOf", Role::Predicate, pn(2)),
                ("ex:g", Role::Subject, pn(2)),
                ("ex:size", Role::Predicate, pn(2)),
                ("ex:with", Role::Predicate, pn(2)),
                ("ex:label", Role::Predicate, pn(2)),
            ]
        );
        assert_eq!(
            (p.syntax, p.document_base.as_deref()),
            (Syntax::JsonLd, Some(BASE))
        );
        assert!(p.tokens.is_empty() && p.prefixes.is_empty() && p.graphs.is_empty());
    }

    #[test]
    fn named_graphs_lists_reverse_nest_included_and_json() {
        let text = r#"{
  "@context": {
    "@vocab": "http://ex.org/",
    "tags": {"@container": "@list"},
    "parentOf": {"@reverse": "http://ex.org/childOf"},
    "meta": "@nest",
    "data": {"@type": "@json"}
  },
  "@id": "http://ex.org/g",
  "@graph": [
    {
      "@id": "http://ex.org/a",
      "tags": ["x", 1],
      "parentOf": {"@id": "http://ex.org/c"},
      "meta": {"note": "nested"},
      "data": {"b": 1, "a": [true, null]},
      "@included": [{"@id": "http://ex.org/i", "note": "inc"}],
      "empty": {"@list": []},
      "rel": {"@id": "_:n"},
      "back": {"@id": "_:n"}
    }
  ]
}"#;
        let p = parse(text, Some(BASE), &NoNetwork::default());
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        let g = GraphName::Iri(crate::syntax::Iri::intern("http://ex.org/g"));
        assert!(p.triples.iter().all(|t| t.graph == Some(g)));
        let got = triples(text, &p);
        let has =
            |s: &str, pr: &str, o: &str| got.iter().any(|t| t.0 == s && t.1 == pr && t.2 == o);
        let first = "http://www.w3.org/1999/02/22-rdf-syntax-ns#first";
        let rest = "http://www.w3.org/1999/02/22-rdf-syntax-ns#rest";
        assert_eq!(
            got.iter().filter(|t| t.1 == first || t.1 == rest).count(),
            4
        );
        let x = got
            .iter()
            .find(|t| t.1 == first && t.2.starts_with("\"x\""))
            .unwrap();
        assert_eq!((x.3.as_str(), x.4.as_str()), ("\"x\"", "\"x\""));
        assert!(has(
            "<http://ex.org/a>",
            "http://ex.org/empty",
            "<http://www.w3.org/1999/02/22-rdf-syntax-ns#nil>"
        ));
        // @reverse: the value is the subject; the predicate span is the key.
        let rev = got.iter().find(|t| t.1 == "http://ex.org/childOf").unwrap();
        assert_eq!(
            (rev.0.as_str(), rev.2.as_str(), rev.3.as_str()),
            ("<http://ex.org/c>", "<http://ex.org/a>", "parentOf")
        );
        assert!(has(
            "<http://ex.org/a>",
            "http://ex.org/note",
            "\"nested\"^^<http://www.w3.org/2001/XMLSchema#string>"
        ));
        assert!(has(
            "<http://ex.org/i>",
            "http://ex.org/note",
            "\"inc\"^^<http://www.w3.org/2001/XMLSchema#string>"
        ));
        assert!(has(
            "<http://ex.org/a>",
            "http://ex.org/data",
            "\"{\\\"a\\\":[true,null],\\\"b\\\":1}\"^^<http://www.w3.org/1999/02/22-rdf-syntax-ns#JSON>"
        ));
        // The same blank node label is one node.
        let rel = got.iter().find(|t| t.1 == "http://ex.org/rel").unwrap();
        let back = got.iter().find(|t| t.1 == "http://ex.org/back").unwrap();
        assert!(rel.2.starts_with("_:b") && rel.2 == back.2);
        // The graph name is a Graph reference.
        let r = p
            .refs
            .iter()
            .find(|r| at(text, r.span) == "http://ex.org/g")
            .unwrap();
        assert_eq!(r.role, Role::Graph);
    }

    /// Subject, predicate and object of each triple of `text`, sorted.
    fn spo(text: &str) -> Vec<(String, String, String)> {
        let p = parse(text, Some(BASE), &NoNetwork::default());
        let errors: Vec<_> = p.errors.iter().filter(|e| e.severity == Error).collect();
        assert!(errors.is_empty(), "{errors:?}");
        let mut got: Vec<_> = triples(text, &p)
            .into_iter()
            .map(|t| (t.0, t.1, t.2))
            .collect();
        got.sort();
        got
    }

    fn integer(n: usize) -> String {
        format!("\"{n}\"^^<http://www.w3.org/2001/XMLSchema#integer>")
    }

    #[test]
    fn an_object_reads_as_a_map_with_and_without_a_duplicate_key() {
        let row = |p: &str, n| {
            (
                "<http://e/s>".to_string(),
                format!("http://e/{p}"),
                integer(n),
            )
        };
        // No key twice: every member counts.
        assert_eq!(
            spo(r#"{"@id": "http://e/s", "http://e/p": 1, "http://e/q": 2}"#),
            [row("p", 1), row("q", 2)]
        );
        // A key twice: only the last member with it counts.
        assert_eq!(
            spo(r#"{"@id": "http://e/x", "http://e/p": 1, "http://e/q": 2,
                    "http://e/p": 3, "@id": "http://e/s"}"#),
            [row("p", 3), row("q", 2)]
        );
        // The same for an object of more than 16 members.
        let members: Vec<String> = (10..30)
            .map(|i| format!("\"http://e/p{i}\": {i}"))
            .collect();
        let mut want: Vec<_> = (10..30).map(|i| row(&format!("p{i}"), i)).collect();
        let text = format!("{{\"@id\": \"http://e/s\", {}}}", members.join(", "));
        assert_eq!(spo(&text), want);
        let text = format!(
            "{{\"@id\": \"http://e/s\", {}, \"http://e/p13\": 99}}",
            members.join(", ")
        );
        want[3] = row("p13", 99);
        want.sort();
        assert_eq!(spo(&text), want);
    }

    #[test]
    fn a_type_scoped_context_applies_where_a_term_has_one() {
        // The predicate `p` expands to, in a node of the types `types`.
        let p_in = |context: &str, types: &str| {
            let text =
                format!(r#"{{"@context": {context}, "@id": "http://e/s", {types}, "p": 1}}"#);
            let got = spo(&text);
            let mut p = got.iter().filter(|t| t.1 != crate::syntax::RDF_TYPE);
            let found = p.next().unwrap().1.clone();
            assert!(p.next().is_none(), "{got:?}");
            found
        };
        // No term has a scoped context.
        let plain = r#"{"@vocab": "http://e/", "t": "@type", "A": "http://e/A"}"#;
        assert_eq!(p_in(plain, r#""@type": "A""#), "http://e/p");
        assert_eq!(p_in(plain, r#""t": "A""#), "http://e/p");
        // Two have one.
        let scoped = r#"{"@vocab": "http://e/", "t": "@type",
            "A": {"@id": "http://e/A", "@context": {"p": "http://a/p"}},
            "B": {"@id": "http://e/B", "@context": {"p": "http://b/p"}}}"#;
        assert_eq!(p_in(scoped, r#""@type": "A""#), "http://a/p");
        assert_eq!(p_in(scoped, r#""t": "B""#), "http://b/p");
        assert_eq!(p_in(scoped, r#""@type": "http://e/C""#), "http://e/p");
        // Types apply in order: `A` before `B`, and the key `@type` before `t`.
        assert_eq!(p_in(scoped, r#""@type": ["B", "A"]"#), "http://b/p");
        assert_eq!(p_in(scoped, r#""t": "A", "@type": "B""#), "http://a/p");
        // A later context took the term away.
        let gone = format!(r#"[{scoped}, {{"A": null}}]"#);
        assert_eq!(p_in(&gone, r#""@type": "A""#), "http://e/p");
        assert_eq!(p_in(&gone, r#""@type": "B""#), "http://b/p");
    }

    #[test]
    fn a_json_literal_is_read_with_and_without_scoped_contexts() {
        let json =
            "\"{\\\"a\\\":2,\\\"b\\\":1}\"^^<http://www.w3.org/1999/02/22-rdf-syntax-ns#JSON>";
        for context in [
            r#"{"j": "@json", "t": "@type"}"#,
            r#"{"j": "@json", "t": "@type", "A": {"@id": "http://e/A", "@context": {"x": "http://e/x"}}}"#,
        ] {
            for ty in [r#""@type": "@json""#, r#""t": "j""#] {
                let text = format!(
                    r#"{{"@context": {context}, "@id": "http://e/s",
                        "http://e/d": {{"@value": {{"b": 1, "a": 2}}, {ty}}}}}"#
                );
                assert_eq!(
                    spo(&text),
                    [(
                        "<http://e/s>".to_string(),
                        "http://e/d".to_string(),
                        json.to_string()
                    )],
                    "{text}"
                );
            }
        }
    }

    #[test]
    fn references_are_in_text_order_wherever_the_id_is() {
        let refs = |text: &'static str| -> Vec<&'static str> {
            let p = parse(text, Some(BASE), &NoNetwork::default());
            assert!(p.errors.is_empty(), "{:?}", p.errors);
            p.refs.iter().map(|r| at(text, r.span)).collect()
        };
        // Written first, as most documents have it.
        assert_eq!(
            refs(
                r#"{"@id": "http://e/s", "@type": ["http://e/A", "http://e/B"],
                     "http://e/p": {"@id": "http://e/o", "@type": "http://e/C"}}"#
            ),
            [
                "http://e/s",
                "@type",
                "http://e/A",
                "http://e/B",
                "http://e/p",
                "http://e/o",
                "@type",
                "http://e/C"
            ]
        );
        // Written last.
        assert_eq!(
            refs(
                r#"{"@type": ["http://e/A", "http://e/B"],
                     "http://e/p": {"@type": "http://e/C", "@id": "http://e/o"},
                     "@id": "http://e/s"}"#
            ),
            [
                "@type",
                "http://e/A",
                "http://e/B",
                "http://e/p",
                "@type",
                "http://e/C",
                "http://e/o",
                "http://e/s"
            ]
        );
    }

    #[test]
    fn a_list_is_one_chain_and_the_nodes_in_it_are_apart() {
        let text = r#"{"@id": "http://e/s",
            "http://e/l": {"@list": [1, {"http://e/x": 2}, {"@list": [3]}, 4]}}"#;
        let got = spo(text);
        let object = |s: &str, p: &str| {
            let mut found = got.iter().filter(|t| t.0 == s && t.1.ends_with(p));
            let o = found
                .next()
                .unwrap_or_else(|| panic!("{s} {p}: {got:?}"))
                .2
                .clone();
            assert!(found.next().is_none(), "{s} {p}: {got:?}");
            o
        };
        let nil = "<http://www.w3.org/1999/02/22-rdf-syntax-ns#nil>";
        // The cells of the list at `head` and what each holds.
        let chain = |head: String| {
            let (mut cells, mut items, mut cell) = (Vec::new(), Vec::new(), head);
            while cell != nil {
                assert!(cells.len() < 8, "the chain does not end: {got:?}");
                items.push(object(&cell, "#first"));
                let rest = object(&cell, "#rest");
                cells.push(std::mem::replace(&mut cell, rest));
            }
            (cells, items)
        };
        let (cells, items) = chain(object("<http://e/s>", "/l"));
        assert_eq!(items.len(), 4, "{got:?}");
        assert_eq!((&items[0], &items[3]), (&integer(1), &integer(4)));
        assert_eq!(object(&items[1], "/x"), integer(2));
        let (inner_cells, inner_items) = chain(items[2].clone());
        assert_eq!(inner_items, [integer(3)]);
        // Four cells, the nested node and the inner list's cell: six nodes.
        let mut nodes: Vec<&String> = cells
            .iter()
            .chain(&inner_cells)
            .chain([&items[1]])
            .collect();
        assert!(nodes.iter().all(|n| n.starts_with("_:b")), "{nodes:?}");
        nodes.sort();
        nodes.dedup();
        assert_eq!(nodes.len(), 6);
        assert_eq!(got.len(), 12, "{got:?}");
    }

    /// Node Map Generation, 6.9: one node (an `@id` in one graph) with two
    /// different `@index` values is the error "conflicting indexes", at the
    /// second value. `@index` gives no triple, so the triples stay.
    #[test]
    fn conflicting_indexes_for_one_node_are_an_error() {
        const INDEXED: &str =
            r#""@context": {"c": {"@id": "urn:c", "@container": "@index"}}, "@id": "urn:x""#;
        let conflicts = |text: &str| -> Vec<String> {
            let p = parse(text, None, &NoNetwork::default());
            for e in &p.errors {
                assert_eq!((e.code, e.severity), ("jsonld-context", Error), "{text}");
                assert!(e.message().starts_with("conflicting indexes: "), "{e:?}");
            }
            assert!(!p.triples.is_empty(), "{text}");
            p.errors
                .iter()
                .map(|e| at(text, e.span).to_string())
                .collect()
        };
        for (text, want) in [
            // The audit's document: two descriptions of one node.
            (
                r#"[{"@id":"urn:s","@index":"a","urn:p":1},{"@id":"urn:s","@index":"b","urn:p":2}]"#.to_string(),
                vec!["b"],
            ),
            // The same index again, written another way; two nodes.
            (
                r#"[{"@id":"urn:s","@index":"a","urn:p":1},{"@id":"urn:s","@index":"\u0061","urn:p":2}]"#.to_string(),
                vec![],
            ),
            (
                r#"[{"@id":"urn:s","@index":"a","urn:p":1},{"@id":"urn:t","@index":"b","urn:p":2}]"#.to_string(),
                vec![],
            ),
            // Each later value that differs from the first.
            (
                r#"[{"@id":"urn:s","@index":"a","urn:p":1},{"@id":"urn:s","@index":"b","urn:p":2},{"@id":"urn:s","@index":"a","urn:p":3},{"@id":"urn:s","@index":"c","urn:p":4}]"#.to_string(),
                vec!["b", "c"],
            ),
            // A blank node with a label is one node; without, two.
            (
                r#"[{"@id":"_:n","@index":"a","urn:p":1},{"@id":"_:n","@index":"b","urn:p":2}]"#.to_string(),
                vec!["b"],
            ),
            (
                r#"[{"@index":"a","urn:p":1},{"@index":"b","urn:p":2}]"#.to_string(),
                vec![],
            ),
            // The same `@id` in two graphs is two nodes of the node map.
            (
                r#"[{"@id":"urn:g","@graph":[{"@id":"urn:s","@index":"a","urn:p":1}]},{"@id":"urn:s","@index":"b","urn:p":2}]"#.to_string(),
                vec![],
            ),
            (
                r#"[{"@id":"urn:g","@graph":[{"@id":"urn:s","@index":"a","urn:p":1},{"@id":"urn:s","@index":"b","urn:p":2}]}]"#.to_string(),
                vec!["b"],
            ),
            // An index container gives each item its key, unless the item
            // has an `@index` (the W3C flatten test e001 is the first).
            (
                format!(r#"{{{INDEXED}, "c": {{"A": {{"@id": "urn:s"}}, "B": {{"@id": "urn:s"}}}}}}"#),
                vec!["B"],
            ),
            (
                format!(r#"{{{INDEXED}, "c": {{"A": {{"@id": "urn:s"}}, "B": {{"@id": "urn:s", "@index": "A"}}}}}}"#),
                vec![],
            ),
            (
                format!(r#"{{{INDEXED}, "c": {{"A": [{{"@id": "urn:s"}}, {{"@id": "urn:s"}}], "B": {{"@id": "urn:t"}}}}}}"#),
                vec![],
            ),
            (
                format!(r#"{{{INDEXED}, "@index": "x", "c": {{"x": {{"@id": "urn:x"}}, "y": {{"@id": "urn:x"}}}}}}"#),
                vec!["y"],
            ),
        ] {
            assert_eq!(conflicts(&text), want, "{text}");
        }
        // The errors of a document stay in the order of the text.
        let text = r#"[{"@id":"urn:s","@index":"a","@context":{"t":5},"urn:p":1},{"@id":"urn:s","@index":"b","urn:p":2},{"@context":{"u":5}}]"#;
        let p = parse(text, None, &NoNetwork::default());
        let got: Vec<_> = p.errors.iter().map(|e| at(text, e.span)).collect();
        assert_eq!(got, ["t", "b", "u"]);
    }

    /// A document of `ids` node references, each a compact IRI of its own
    /// under one namespace of 8 KiB that no other test names (`tag`), and
    /// the IRI of each.
    fn long_namespace(ids: usize, tag: &str) -> (String, Vec<String>) {
        let unique = format!(
            "{tag}{:x}{:x}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let ns = format!("http://example.org/{unique}/{}/", "n".repeat(8 * 1024));
        let refs: Vec<String> = (0..ids)
            .map(|i| format!(r#"{{"@id":"ex:{i:05}"}}"#))
            .collect();
        let text = format!(
            r#"{{"@context":{{"ex":"{ns}"}},"@id":"urn:s","urn:p":[{}]}}"#,
            refs.join(",")
        );
        (text, (0..ids).map(|i| format!("{ns}{i:05}")).collect())
    }

    /// The IRIs one parse makes are bounded by its text, as in RDF/XML and
    /// OWL: a long namespace with many short compact IRIs does not make
    /// the parse (or the interner, for good) keep a copy of the namespace
    /// per IRI past [`crate::syntax::IRI_BYTES_PER_BYTE`]. The audit's
    /// document, larger: 20,000 ids under 8 KiB.
    #[test]
    fn expanded_iris_a_parse_makes_are_bounded() {
        use crate::syntax::{IRI_BYTES_PER_BYTE, Iri, MIN_IRI_BYTES};
        let (text, iris) = long_namespace(20_000, "bounded");
        let d = parse_document(&text, None, &NoNetwork::default());
        let kept: Vec<&String> = iris.iter().filter(|i| Iri::get(i).is_some()).collect();
        let kept_bytes: usize = kept.iter().map(|i| i.len()).sum();
        let unbounded: usize = iris.iter().map(String::len).sum();
        let budget = text.len() * IRI_BYTES_PER_BYTE + MIN_IRI_BYTES;
        eprintln!(
            "text {} bytes; {} of {} IRIs kept, {kept_bytes} bytes (budget {budget}, unbounded {unbounded})",
            text.len(),
            kept.len(),
            iris.len()
        );
        assert!(kept_bytes <= budget, "{kept_bytes} > {budget}");
        assert!(!kept.is_empty() && kept.len() < iris.len());
        // One error, at the first IRI that is refused; what is refused
        // gives no triple and is no "term mapped to null".
        let p = &d.parsed;
        assert_eq!(p.triples.len(), kept.len());
        assert_eq!(
            p.errors.len(),
            1,
            "{:?}",
            &p.errors[..p.errors.len().min(3)]
        );
        assert_eq!(p.errors[0].code, "jsonld-context");
        assert!(p.errors[0].message().contains("bytes per byte of text"));
        assert_eq!(at(&text, p.errors[0].span), format!("ex:{:05}", kept.len()));
        let findings = lint::dropped(&text, &d.dropped, &d.index);
        assert_eq!(findings, []);
        // A second parse makes no more.
        let again = parse(&text, None, &NoNetwork::default());
        assert_eq!(&again, p);

        // The same under a long base: each relative `@id` resolved against
        // it is a string of the base's length.
        let (text, iris) = long_namespace(20_000, "base");
        let text = text
            .replacen(r#"{"ex":""#, r#"{"@base":""#, 1)
            .replace(r#""@id":"ex:"#, r#""@id":""#);
        let p = parse(&text, None, &NoNetwork::default());
        let kept = iris.iter().filter(|i| Iri::get(i).is_some()).count();
        assert!(kept > 0 && kept * iris[0].len() <= budget, "{kept}");
        assert_eq!((p.triples.len(), p.errors.len()), (kept, 1));
        // One relative IRI used 20,000 times is resolved once: it is one
        // IRI, far under the budget, however long the base.
        let base = format!("http://example.org/{}/", "b".repeat(300));
        let text = format!(
            r#"{{"@context":{{"@base":"{base}"}},"@id":"s","urn:p":[{}]}}"#,
            vec![r#"{"@id":"o"}"#; 20_000].join(",")
        );
        let p = parse(&text, None, &NoNetwork::default());
        assert_eq!((p.triples.len(), p.errors.len()), (20_000, 0));
    }

    /// What such a parse allocates is in proportion to its text: twice the
    /// ids, at most 2.2 times the bytes. And a document with short
    /// namespaces (the bench's people) is far under the budget: no error,
    /// every triple.
    #[test]
    fn the_iris_of_a_parse_are_made_in_proportion_to_its_text() {
        use crate::owx::timing::work::{counted, doubles};
        doubles("ids under a long namespace", 10_000, |n| {
            let (text, _) = long_namespace(n, &format!("linear{n}"));
            let (p, work) = counted(|| parse(&text, None, &NoNetwork::default()));
            assert_eq!(p.errors.len(), 1);
            work
        });
        let people = people_jsonld(30_000, "");
        let p = parse(&people, Some(BASE), &NoNetwork::default());
        assert!(p.errors.is_empty(), "{:?}", &p.errors[..1]);
        assert_eq!(p.triples.len(), 23_984);
    }

    /// An `@id` that expands to nothing gives no node, and its one drop:
    /// a term mapped to `null` (also one written as an absolute IRI, or
    /// one that is no IRI at all), and an IRI over the parse's budget.
    #[test]
    fn an_id_that_expands_to_nothing_is_no_node() {
        use DropReason::*;
        for (text, want) in [
            (
                r#"{"@context": {"urn:gone": null, "p": {"@id": "urn:p", "@type": "@vocab"}}, "@id": "urn:s", "p": "urn:gone"}"#,
                [("urn:gone", NullTerm)],
            ),
            (
                r#"{"@context": {"urn:go ne": null, "p": {"@id": "urn:p", "@type": "@vocab"}}, "@id": "urn:s", "p": "urn:go ne"}"#,
                [("urn:go ne", NullTerm)],
            ),
        ] {
            let d = parse_document(text, None, &NoNetwork::default());
            let got: Vec<_> = d
                .dropped
                .iter()
                .map(|x| (at(text, x.span), x.reason))
                .collect();
            assert_eq!(got, want, "{text}");
            assert_eq!(d.parsed.triples.len(), 0, "{text}");
        }
        // Past the budget, the refused ids are one error, and no drop.
        let (text, _) = long_namespace(2_000, "refused-id");
        let d = parse_document(&text, None, &NoNetwork::default());
        assert_eq!(d.parsed.errors.len(), 1);
        assert_eq!(d.dropped, []);
    }

    /// A property-valued index and the keys of index and language maps
    /// make no copy of an IRI per item or per key: the bytes a parse
    /// allocates do not grow with the length of the namespace, whether one
    /// map has many items or many maps have one. Past the IRI budget, a
    /// new index property is refused like any new IRI.
    #[test]
    fn index_and_language_maps_copy_no_iri_per_item() {
        use crate::owx::timing::work::counted;
        let n = 2_000;
        let context = |ns: &str, index: &str| {
            format!(
                r#""@context": {{"ex": "{ns}", "by": "ex:by", "p": {{"@id": "ex:p", "@container": "@index", "@index": "{index}"}}, "l": {{"@id": "ex:l", "@container": "@language"}}}}"#
            )
        };
        let one_map = |ns: &str| {
            let items: Vec<_> = (0..n)
                .map(|i| format!(r#""ex:k{i}": {{"@id": "urn:o{i}"}}"#))
                .collect();
            format!(
                r#"{{{}, "@id": "urn:s", "p": {{{}}}}}"#,
                context(ns, "ex:by"),
                items.join(",")
            )
        };
        let many_maps = |ns: &str| {
            let nodes: Vec<_> = (0..n)
                .map(|i| {
                    format!(r#"{{"@id": "urn:s{i}", "p": {{"ex:k{i}": {{"@id": "urn:o{i}"}}}}}}"#)
                })
                .collect();
            format!(
                r#"{{{}, "@graph": [{}]}}"#,
                context(ns, "by"),
                nodes.join(",")
            )
        };
        let languages = |ns: &str| {
            let keys: Vec<_> = (0..n).map(|i| format!(r#""ex:k{i}": "x""#)).collect();
            format!(
                r#"{{{}, "@id": "urn:s", "l": {{{}}}}}"#,
                context(ns, "by"),
                keys.join(",")
            )
        };
        let short = "http://example.org/".to_string();
        let long = format!("http://example.org/{}/", "n".repeat(8 * 1024));
        let bytes = |text: &str| {
            // A first parse interns the IRIs.
            drop(parse(text, None, &NoNetwork::default()));
            counted(|| parse(text, None, &NoNetwork::default())).1.bytes
        };
        for (what, doc) in [
            ("one index map", &one_map as &dyn Fn(&str) -> String),
            ("many index maps", &many_maps),
            ("a language map", &languages),
        ] {
            let (a, b) = (bytes(&doc(&short)), bytes(&doc(&long)));
            assert!(
                b < a + 32 * long.len() as u64,
                "{what}: {b} bytes under the long namespace, {a} under the short"
            );
        }
        // Many maps whose index property is no term: one error past the
        // budget, and no more bytes than the IRIs the budget allows (each
        // made as a string, then shared: twice their bytes).
        let terms = many_maps(&long);
        let text = terms.replacen(r#""@index": "by""#, r#""@index": "ex:by""#, 1);
        let p = parse(&text, None, &NoNetwork::default());
        assert_eq!(p.errors.len(), 1, "{:?}", p.errors.first());
        let budget =
            (text.len() * crate::syntax::IRI_BYTES_PER_BYTE + crate::syntax::MIN_IRI_BYTES) as u64;
        let (a, b) = (bytes(&terms), bytes(&text));
        assert!(
            b < a + 3 * budget,
            "{b} bytes, {a} with a term, budget {budget}"
        );
    }

    /// A term that starts with `@` but has no keyword form (`@1`) can
    /// alias `@none` in a language or index map. And a map with no key
    /// that needs the index property does not expand it: empty maps under
    /// a long namespace spend none of the IRI budget.
    #[test]
    fn index_and_language_maps_read_none_as_written() {
        let triples = |text: &str| -> Vec<String> {
            let p = parse(text, None, &NoNetwork::default());
            assert!(
                p.errors.is_empty(),
                "{}: {:?}",
                &text[..text.len().min(200)],
                p.errors
            );
            p.triples
                .iter()
                .map(|t| format!("{:?} {} {:?}", t.s, t.p, t.o))
                .collect()
        };
        let text = r#"{"@context": {"@1": "@none", "l": {"@id": "http://example.org/l", "@container": "@language"}}, "@id": "urn:s", "l": {"@1": "hello"}}"#;
        let got = triples(text);
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(
            got[0].contains("\"hello\"") && got[0].contains("lang: None"),
            "{got:?}"
        );
        let text = r#"{"@context": {"@1": "@none", "p": {"@id": "http://example.org/p", "@container": "@index", "@index": "http://example.org/by"}}, "@id": "urn:s", "p": {"@1": {"@id": "urn:o"}}}"#;
        let got = triples(text);
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(got[0].contains("http://example.org/p"), "{got:?}");
        let long = format!("http://example.org/{}/", "n".repeat(8 * 1024));
        let nodes: Vec<_> = (0..2_000)
            .map(|i| format!(r#"{{"@id": "urn:s{i}", "p": {{}}}}"#))
            .collect();
        let text = format!(
            r#"{{"@context": {{"ex": "{long}", "p": {{"@id": "urn:p", "@container": "@index", "@index": "ex:by"}}}}, "@graph": [{}]}}"#,
            nodes.join(",")
        );
        assert_eq!(triples(&text), [""; 0]);
    }

    #[test]
    fn what_json_ld_drops_is_recorded() {
        let text = r#"{
  "@context": {"ex": "http://ex.org/", "gone": null, "see": {"@id": "ex:see", "@type": "@id"}},
  "@id": "ex:a",
  "wieght": 4,
  "gone": 1,
  "@foo": 2,
  "see": "http://exa mple.org/x",
  "ex:rel": {"@id": "relative"},
  "ex:c": {"@value": "Hallo", "@language": "de_DE"},
  "ex:ok": "kept"
}"#;
        let d = parse_document(text, None, &NoNetwork::default());
        let got: Vec<_> = d
            .dropped
            .iter()
            .map(|x| (at(text, x.span), x.reason))
            .collect();
        use DropReason::*;
        assert_eq!(
            got,
            [
                ("wieght", UndefinedTerm),
                ("gone", NullTerm),
                ("@foo", KeywordLike),
                ("http://exa mple.org/x", InvalidIri),
                ("relative", RelativeIri),
                ("de_DE", InvalidLanguageTag),
            ]
        );
        assert_eq!(d.parsed.triples.len(), 1);
        assert!(d.parsed.errors.is_empty());
    }

    /// A compact IRI written with escapes is split where its colon is
    /// written: the prefix part of its form and of its index use covers the
    /// escapes, whether the same value is met first unescaped or not. An
    /// escaped colon has no local name after it as written: a full IRI,
    /// whose use keeps its prefix part (`ex`), so a prefix rename sees it.
    #[test]
    fn escaped_compact_iris_split_where_the_colon_is_written() {
        let text = r#"{"@context": {"ex": "http://ex.org/", "byType": {"@id": "ex:byType", "@container": "@type"}},
"@graph": [{"@id": "ex:a", "ex:p": 1},
{"@id": "\u0065x:b", "\u0065x:p": 2, "ex\u003ar": 3, "e\u0078:q": {"@type": "ex:\u0054"}, "byType": {"\u0065x:T": {"@id": "ex:c"}}}]}"#;
        let d = parse_document(text, Some(BASE), &NoNetwork::default());
        assert!(d.parsed.errors.is_empty(), "{:?}", d.parsed.errors);
        let mut refs: Vec<_> = d
            .parsed
            .refs
            .iter()
            .map(|r| (r.span.start, at(text, r.span), r.form))
            .collect();
        refs.sort_by_key(|r| r.0);
        let refs: Vec<_> = refs.into_iter().map(|(_, t, f)| (t, f)).collect();
        let pn = |n| Form::PName { prefix_len: n };
        assert_eq!(
            refs,
            [
                ("ex:a", pn(2)),
                ("ex:p", pn(2)),
                (r"\u0065x:b", pn(7)),
                (r"\u0065x:p", pn(7)),
                (r"ex\u003ar", Form::Iri),
                (r"e\u0078:q", pn(7)),
                ("@type", Form::A),
                (r"ex:\u0054", pn(2)),
                ("byType", Form::Iri),
                ("byType", Form::A),
                (r"\u0065x:T", pn(7)),
                ("ex:c", pn(2)),
            ]
        );
        let compact: Vec<_> = d
            .index
            .uses
            .iter()
            .filter_map(|u| match u.kind {
                UseKind::Compact { prefix_len, .. } => {
                    Some(at(text, Span::new(u.span.start, u.span.start + prefix_len)))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            compact,
            [
                "ex", "ex", r"\u0065x", r"\u0065x", "ex", r"e\u0078", "ex", r"\u0065x", "ex"
            ]
        );
    }

    #[test]
    fn relative_iris_resolve_against_the_document_and_base() {
        let text = r#"{"@context": {"@vocab": "http://v.org/"}, "@id": "b", "p": {"@id": "../c"}, "q": {"@context": {"@base": "http://other.org/x/"}, "@id": "d"}}"#;
        let p = parse(
            text,
            Some("http://ex.org/dir/a.jsonld"),
            &NoNetwork::default(),
        );
        let got = triples(text, &p);
        assert_eq!(got[0].0, "<http://ex.org/dir/b>");
        assert!(got.iter().any(|t| t.2 == "<http://ex.org/c>"));
        assert!(got.iter().any(|t| t.2 == "<http://other.org/x/d>"));
    }

    #[test]
    fn context_errors_sit_on_the_term_key_once() {
        // The fixtures of test/jsonld-fixtures.mjs.
        let text = "{\n  \"@context\": {\n    \"ex\": \"https://jsonld.example.org/def/\",\n    \"weight\": 5\n  },\n  \"@id\": \"ex:w10\",\n  \"ex:colour\": \"red\"\n}\n";
        let p = parse(text, None, &NoNetwork::default());
        assert_eq!(errors(text, &p), [("jsonld-context", "weight")]);
        assert!(
            p.errors[0]
                .message()
                .starts_with("invalid term definition: ")
        );
        let text = "{\n  \"@context\": {\n    \"a\": \"b:x\",\n    \"b\": \"a:y\"\n  },\n  \"@id\": \"https://jsonld.example.org/def/w15\",\n  \"a\": 1\n}\n";
        let p = parse(text, None, &NoNetwork::default());
        assert_eq!(p.errors.len(), 1);
        assert!(["a", "b"].contains(&at(text, p.errors[0].span)));
        // A protected term redefined in a nested node's context.
        let text = "{\n  \"@context\": {\n    \"ex\": \"https://jsonld.example.org/def/\",\n    \"label\": { \"@id\": \"http://www.w3.org/2000/01/rdf-schema#label\", \"@protected\": true }\n  },\n  \"@id\": \"ex:w16\",\n  \"ex:partOf\": {\n    \"@context\": { \"label\": \"ex:name\" },\n    \"@id\": \"ex:g16\"\n  }\n}\n";
        let p = parse(text, None, &NoNetwork::default());
        assert_eq!(errors(text, &p), [("jsonld-context", "label")]);
        assert_eq!(p.errors[0].span, Span::new(212, 217));
        // The same failing scoped context used twice is one error.
        let text = r#"{"@context": {"T": {"@id": "http://t.org/T", "@context": "http://nowhere.example/c"}}, "@graph": [{"@type": "T"}, {"@type": "T"}]}"#;
        let p = parse(text, None, &NoNetwork::default());
        assert_eq!(errors(text, &p), [("jsonld-context", "T")]);
    }

    /// The keys of `d` dropped as undefined, as written.
    fn undefined<'t>(text: &'t str, d: &Document) -> Vec<&'t str> {
        d.dropped
            .iter()
            .filter(|d| d.reason == DropReason::UndefinedTerm)
            .map(|d| at(text, d.span))
            .collect()
    }

    #[test]
    fn a_half_typed_member_of_a_term_definition_is_only_a_json_error() {
        for half in [r#""@ty""#, r#""@ty":"#, r#""@type""#, r#""x""#] {
            let text = format!(
                r#"{{"@context": {{"ex": "http://example.org/", "name": {{"@id": "ex:name", {half}}}}}, "@id": "ex:a", "name": "A"}}"#
            );
            let d = parse_document(&text, None, &NoNetwork::default());
            let codes: Vec<_> = d.parsed.errors.iter().map(|e| e.code).collect();
            assert_eq!(codes, ["json-syntax"], "{text}: {:?}", d.parsed.errors);
            assert_eq!(undefined(&text, &d), [""; 0], "{text}");
            assert_eq!(d.parsed.triples.len(), 1, "{text}");
        }
        // The same in the one definition `@type` may have.
        let text = r#"{"@context": {"@type": {"@container": "@set", "@pro"}}, "@id": "urn:a", "@type": "urn:T"}"#;
        let d = parse_document(text, None, &NoNetwork::default());
        let codes: Vec<_> = d.parsed.errors.iter().map(|e| e.code).collect();
        assert_eq!(codes, ["json-syntax"], "{:?}", d.parsed.errors);
    }

    /// A context with one wrong term definition, `new`, among right ones,
    /// and a node that uses the right ones.
    fn with_definition(new: &str) -> String {
        format!(
            r#"{{"@context": {{"ex": "http://example.org/", "name": "ex:name", "knows": {{"@id": "ex:knows", "@type": "@id"}}, {new}}}, "@id": "ex:a", "name": "A", "knows": "ex:b"}}"#
        )
    }

    /// A cycle of term definitions is one error, at the term it returns
    /// to: every term on it is left out, as if not written, and a term
    /// defined by an earlier context keeps that definition.
    #[test]
    fn a_cycle_of_terms_is_one_error_and_defines_none_of_them() {
        let predicates = |p: &Parsed| -> Vec<String> {
            let mut t: Vec<String> = p.triples.iter().map(|t| t.p.to_string()).collect();
            t.sort();
            t
        };
        for (text, want) in [
            (
                r#"{"@context": {"a": "b", "b": "a", "c": "http://example.org/c"}, "@id": "urn:s", "a": 1, "b": 2, "c": 3}"#,
                vec!["http://example.org/c"],
            ),
            (
                r#"{"@context": {"a": "b", "b": "c", "c": "a", "d": "http://example.org/d"}, "@id": "urn:s", "a": 1, "d": 4}"#,
                vec!["http://example.org/d"],
            ),
            (
                r#"{"@context": {"@vocab": "http://example.org/", "a": "b", "b": "a"}, "@id": "urn:s", "a": 1, "b": 2}"#,
                vec!["http://example.org/a", "http://example.org/b"],
            ),
            (
                r#"{"@context": [{"a": "http://example.org/"}, {"a": "a:x"}], "@id": "urn:s", "a:y": 1}"#,
                vec!["http://example.org/y"],
            ),
        ] {
            let d = parse_document(text, None, &NoNetwork::default());
            let got = errors(text, &d.parsed);
            assert_eq!(got.len(), 1, "{text}: {:?}", d.parsed.errors);
            assert_eq!(got[0].1, "a", "{text}");
            assert_eq!(predicates(&d.parsed), want, "{text}");
        }
    }

    #[test]
    fn one_bad_term_definition_leaves_the_others_defined() {
        let good = parse(
            &with_definition(r#""age": "ex:age""#),
            None,
            &NoNetwork::default(),
        );
        assert!(good.errors.is_empty(), "{:?}", good.errors);
        let triples = |p: &Parsed| -> Vec<String> {
            let mut t: Vec<String> = p
                .triples
                .iter()
                .map(|t| format!("{:?} {:?} {:?}", t.s, t.p, t.o))
                .collect();
            t.sort();
            t
        };
        for (new, at_key) in [
            (r#""age": """#, "age"),
            (r#""age": "e""#, "age"),
            (r#""age": {}"#, "age"),
            (r#""age": {"@id": ""}"#, "age"),
            (r#""age": {"@id": "ex:age", "@container": "@l"}"#, "age"),
            // A scoped context is wrong as a whole, at its term in error.
            (r#""age": {"@id": "ex:age", "@context": {"x": 5}}"#, "x"),
            (r#""age": 5"#, "age"),
            (r#""": "ex:x""#, ""),
            (r#""@id": "ex:x""#, "@id"),
        ] {
            let text = with_definition(new);
            let d = parse_document(&text, None, &NoNetwork::default());
            assert_eq!(
                errors(&text, &d.parsed),
                [("jsonld-context", at_key)],
                "{text}: {:?}",
                d.parsed.errors
            );
            assert_eq!(undefined(&text, &d), [""; 0], "{text}");
            assert_eq!(triples(&d.parsed), triples(&good), "{text}");
        }
        // A term in error before and after one that names it: one error,
        // at the term in error, and the other terms are defined.
        for text in [
            r#"{"@context": {"ex": 5, "name": "ex:name", "label": "http://example.org/label"}, "@id": "urn:a", "name": "A", "label": "L"}"#,
            r#"{"@context": {"label": "http://example.org/label", "name": "ex:name", "ex": 5}, "@id": "urn:a", "name": "A", "label": "L"}"#,
        ] {
            let d = parse_document(text, None, &NoNetwork::default());
            assert_eq!(
                errors(text, &d.parsed),
                [("jsonld-context", "ex")],
                "{text}"
            );
            assert_eq!(undefined(text, &d), [""; 0], "{text}");
            assert_eq!(d.parsed.triples.len(), 2, "{text}");
        }
        // A context of another document still fails as a whole.
        let loader = NoNetwork::default().with(
            "http://example.com/ctx",
            r#"{"@context": {"name": "http://example.org/name", "age": 5}}"#,
        );
        let text = r#"{"@context": "http://example.com/ctx", "@id": "urn:a", "name": "A"}"#;
        let d = parse_document(text, None, &loader);
        assert_eq!(
            errors(text, &d.parsed),
            [("jsonld-context", "http://example.com/ctx")]
        );
        assert_eq!(undefined(text, &d), ["name"]);
    }

    /// A context typed one character at a time, after the node that uses
    /// its terms: at every cut, a term whose definition is already
    /// complete is defined (its key is not dropped as undefined), and the
    /// only context error is at the definition being typed.
    #[test]
    fn typing_a_context_never_undefines_a_finished_term() {
        let node = r#"{"@id": "http://example.org/a", "name": "A", "knows": "ex:b", "age": 4, "label": "L", "nick": "N", "member": {"@id": "http://example.org/m"}, "@context": {"#;
        let terms = [
            ("ex", r#""ex": "http://example.org/""#),
            ("name", r#""name": "ex:name""#),
            ("knows", r#""knows": {"@id": "ex:knows", "@type": "@id"}"#),
            (
                "age",
                r#""age": {"@id": "ex:age", "@type": "http://www.w3.org/2001/XMLSchema#integer"}"#,
            ),
            (
                "label",
                r#""label": {"@id": "ex:label", "@language": "en", "@container": "@set"}"#,
            ),
            (
                "nick",
                r#""nick": {"@id": "ex:nick", "@context": {"x": "ex:x"}}"#,
            ),
            (
                "member",
                r#""member": {"@reverse": "ex:member", "@protected": true}"#,
            ),
        ];
        let mut text = node.to_string();
        // Where each term's definition ends.
        let mut ends = Vec::new();
        for (term, definition) in terms {
            ends.push((term, text.len(), text.len() + definition.len()));
            text.push_str(definition);
            text.push_str(", ");
        }
        text.truncate(text.len() - 2);
        text.push_str("}}");
        let whole = parse_document(&text, None, &NoNetwork::default());
        assert!(whole.parsed.errors.is_empty(), "{:?}", whole.parsed.errors);
        assert_eq!(whole.parsed.triples.len(), 6);
        for cut in node.len()..text.len() {
            let typed = &text[..cut];
            let d = parse_document(typed, None, &NoNetwork::default());
            let undefined = undefined(typed, &d);
            for (term, _, end) in &ends {
                assert!(
                    *end > cut || !undefined.contains(term),
                    "{term} is undefined in {typed}"
                );
            }
            // Where the definition being typed starts.
            let typing = ends.iter().find(|(_, _, end)| *end > cut);
            let typing = typing.map_or(usize::MAX, |(_, start, _)| *start);
            for e in &d.parsed.errors {
                assert!(
                    e.code == "json-syntax" || e.span.start as usize >= typing,
                    "{e:?} in {typed}"
                );
            }
        }
    }

    #[test]
    fn expansion_errors_carry_the_w3c_code() {
        let text = r#"{"@id": 5, "http://ex.org/p": {"@value": "x", "@language": "en", "@type": "http://t/"}}"#;
        let p = parse(text, None, &NoNetwork::default());
        let got: Vec<_> = p
            .errors
            .iter()
            .map(|e| {
                (
                    at(text, e.span),
                    e.message().split(':').next().unwrap(),
                    e.code,
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                ("5", "invalid @id value", "jsonld-context"),
                ("{", "invalid value object", "jsonld-context"),
            ]
        );
    }

    #[test]
    fn top_level_context_errors_are_diagnostics() {
        let text = r#"[{"@context": {"ok": "http://ex.org/"}}, {"@context": {"a": 5, "@b": "http://x/"}}, {"@context": "https://example.org/ctx"}]"#;
        let p = parse(text, Some(BASE), &NoNetwork::default());
        let got: Vec<_> = p
            .errors
            .iter()
            .map(|e| {
                (
                    e.code,
                    e.severity,
                    at(text, e.span),
                    e.message().split(':').next().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                ("jsonld-context", Error, "a", "invalid term definition"),
                // Processing went on after `"a": 5`.
                (
                    "jsonld-context",
                    Warning,
                    "@b",
                    "\"@b\" looks like a keyword, so it is ignored as a term"
                ),
                (
                    "jsonld-context",
                    Error,
                    "https://example.org/ctx",
                    "loading remote context failed"
                ),
            ]
        );
        assert!(p.errors[2].message().contains("imports.network"));
    }

    #[test]
    fn the_turtle_entry_point_leaves_jsonld_to_this_frontend() {
        let text = "{\"@id\": \"ex:a\"";
        let p = crate::syntax::parse_with_base(
            text,
            &crate::syntax::PrefixMap::default(),
            Syntax::JsonLd,
            Some(BASE),
        );
        assert_eq!(p.syntax, Syntax::JsonLd);
        assert_eq!(p.document_base.as_deref(), Some(BASE));
        assert!(p.triples.is_empty() && p.statements.is_empty() && p.tokens.is_empty());
        let errors: Vec<_> = p
            .errors
            .iter()
            .map(|e| (e.code, e.severity, e.span, e.message()))
            .collect();
        assert_eq!(
            errors,
            [(
                "syntax",
                Error,
                Span::new(0, 0),
                "JSON-LD documents are parsed by jsonld::parse"
            )]
        );

        // Turtle would report the strings and the colon; JSON only the
        // unclosed `{`.
        let p = parse(text, None, &NoNetwork::default());
        assert_eq!(p.syntax, Syntax::JsonLd);
        let errors: Vec<_> = p.errors.iter().map(|e| (e.span, e.message())).collect();
        assert_eq!(errors, [(Span::new(0, 1), "Unclosed object: expected '}'")]);
    }

    /// The parse alone, run with `cargo test --release jsonld`: the
    /// 30,000-line document of bench/jsonld-gen.mjs (people with compact
    /// IRIs, @type, @id references, typed and language-tagged values, a
    /// nested blank node and a @list) against the same data in Turtle.
    /// Prints both times; fails when JSON-LD is over 4 times as slow. The
    /// parse also builds the source index, and makes 5.5x Turtle's
    /// allocations: 2.3-2.5x Turtle's time on an arm64 Mac with mimalloc,
    /// the allocator the server ships and the lib tests use (2.6-2.7x with
    /// the system allocator; 4.26x on a Windows runner with it). The 3x
    /// budget is on open to diagnostics, in tests/jsonld_budget.rs.
    #[cfg(not(debug_assertions))]
    #[test]
    fn timing_parses_30000_lines_within_4x_of_turtle() {
        use std::fmt::Write as _;
        use std::time::{Duration, Instant};
        // The people of bench/jsonld-people.tpl, as the bench writes them
        // (tests/jsonld_budget.rs reads the same template).
        let json = people_jsonld(30_000, "");
        let n = people_count(30_000);
        let mut ttl = String::from(
            "@prefix ex: <http://example.org/> .\n@prefix foaf: <http://xmlns.com/foaf/0.1/> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n@prefix schema: <https://schema.org/> .\n@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .\n\n",
        );
        for i in 0..n {
            let (born, k1, k2, town, skill) = person_values(i, n);
            let _ = write!(
                ttl,
                "ex:p{i} a foaf:Person ;\n  foaf:name \"Person {i}\" ;\n  schema:birthDate \"19{born}-01-01\"^^xsd:date ;\n  rdfs:comment \"A longer description of person {i}\"@en ;\n  foaf:knows ex:p{k1} , ex:p{k2} ;\n  schema:address [ a schema:PostalAddress ; schema:addressLocality \"Town {town}\" ] ;\n  ex:skills ( \"rdf\" \"sparql\" \"skill-{skill}\" ) .\n\n",
            );
        }
        assert!(json.lines().count() >= 29_000, "{}", json.lines().count());
        let loader = NoNetwork::default();
        let prefixes = crate::syntax::PrefixMap::default();
        let j = parse(&json, Some(BASE), &loader);
        let t = crate::syntax::parse(&ttl, &prefixes, Syntax::Turtle);
        assert!(
            j.errors.is_empty() && t.errors.is_empty(),
            "{:?}",
            &j.errors[..1]
        );
        assert_eq!(j.triples.len(), t.triples.len());
        let time = |f: &dyn Fn()| {
            let t = Instant::now();
            f();
            t.elapsed()
        };
        // Alternated, so load from other tests running in parallel slows
        // both alike; the best of each is kept.
        let (mut jt, mut tt) = (Duration::MAX, Duration::MAX);
        for _ in 0..7 {
            jt = jt.min(time(&|| drop(parse(&json, Some(BASE), &loader))));
            tt = tt.min(time(&|| {
                drop(crate::syntax::parse(&ttl, &prefixes, Syntax::Turtle))
            }));
        }
        eprintln!(
            "JSON-LD {} lines, {} triples: {jt:?}; Turtle: {tt:?} ({:.2}x)",
            json.lines().count(),
            j.triples.len(),
            jt.as_secs_f64() / tt.as_secs_f64()
        );
        // 2.4x on a quiet machine. CI runs this alone (the `timing_` step),
        // so other tests do not load it.
        assert!(jt <= tt * 4, "JSON-LD {jt:?} vs Turtle {tt:?}");
    }

    /// Issue #217, the measuring device: what each stage of the JSON-LD
    /// parse of the 30,000-line bench document allocates, and then what a
    /// keystroke in it does besides the parse. The allocation counts are
    /// the same on every machine (the lib tests' counter,
    /// `owx::timing::work`); the times are this machine's, the best of
    /// seven, and are printed only. The stages are those of
    /// [`parse_document_with`], one after another, and they sum to the
    /// whole: that is all this asserts. Expansion builds the source index
    /// in the same walk, so the two are one stage. The last line is the
    /// most a JSON reader that borrowed its strings could save: every key,
    /// string and number of the tree allocated and freed once.
    ///
    /// Read it with `cargo test --release --lib the_stages_of -- --nocapture`.
    #[test]
    fn the_stages_of_a_30000_line_parse_are_counted() {
        use crate::analysis::{Analysis, Encoding};
        use crate::features::diagnostics::diagnostics;
        use crate::knowledge::{Knowledge, Source};
        use crate::owx::timing::work::{Work, counted};
        use std::sync::Arc;
        use std::time::{Duration, Instant};

        let text = people_jsonld(30_000, "");
        let (loader, cache) = (NoNetwork::default(), context::ContextCache::new());
        // A first parse interns the IRIs: the counts then do not depend on
        // what other tests interned.
        drop(parse_document_with(&text, Some(BASE), &loader, &cache));
        let best = |f: &mut dyn FnMut()| {
            (0..7)
                .map(|_| {
                    let start = Instant::now();
                    f();
                    start.elapsed()
                })
                .min()
                .unwrap()
        };
        let mut rows: Vec<(&str, Work, Duration)> = Vec::new();

        // The stages of `parse_document_with`, as it runs them.
        let (doc, work) = counted(|| json::parse(&text));
        rows.push(("JSON reader", work, best(&mut || drop(json::parse(&text)))));
        let root = doc.root.as_ref().expect("a root");
        let expand = || {
            let mut parsed = Parsed {
                syntax: Syntax::JsonLd,
                document_base: Some(BASE.to_string()),
                ..Parsed::default()
            };
            let mut processor = context::Processor::with_cache(&loader, &cache);
            let mut expanded = expand::expand(&text, root, Some(BASE), &mut processor);
            parsed.errors.append(&mut expanded.errors);
            let left_out = processor.take_errors();
            parsed
                .errors
                .extend(left_out.iter().map(context::ContextError::to_syntax_error));
            parsed.errors.extend(processor.take_warnings());
            (parsed, expanded)
        };
        let ((mut parsed, mut expanded), work) = counted(expand);
        rows.push((
            "expansion and source index",
            work,
            best(&mut || drop(expand())),
        ));
        let mut dropped = std::mem::take(&mut expanded.dropped);
        let ((), work) = counted(|| to_rdf::to_rdf(&expanded.items, &mut parsed, &mut dropped));
        let time = best(&mut || {
            let (mut parsed, mut dropped) = (Parsed::default(), Vec::new());
            to_rdf::to_rdf(&expanded.items, &mut parsed, &mut dropped);
        });
        rows.push(("RDF conversion", work, time));
        let mut used_terms = std::mem::take(&mut expanded.used_terms);
        let ((), work) = counted(|| {
            let mut seen = rustc_hash::FxHashSet::default();
            parsed
                .errors
                .retain(|e| seen.insert((e.span, e.message().to_string())));
            parsed.errors.sort_by_key(|e| (e.span.start, e.span.end));
            dropped.sort_unstable_by_key(|d| (d.span.start, d.span.end, d.reason));
            dropped.dedup();
            used_terms.sort_unstable_by_key(|u| (u.span.start, u.span.end));
            used_terms.dedup();
        });
        rows.push(("sorting what is recorded", work, Duration::ZERO));
        let (whole, whole_work) =
            counted(|| parse_document_with(&text, Some(BASE), &loader, &cache));
        let whole_time =
            best(&mut || drop(parse_document_with(&text, Some(BASE), &loader, &cache)));
        assert_eq!(whole.parsed.triples.len(), parsed.triples.len());
        let sum = |f: fn(&Work) -> u64| rows.iter().map(|(_, w, _)| f(w)).sum::<u64>();
        assert_eq!(
            (sum(|w| w.allocations), sum(|w| w.bytes)),
            (whole_work.allocations, whole_work.bytes),
            "{rows:?}"
        );
        rows.push((
            "the parse (jsonld::parse_document_with)",
            whole_work,
            whole_time,
        ));

        // A keystroke: the analysis (the parse, the lines, the facts), the
        // workspace's knowledge, the diagnostics; over the analysis of the
        // text before the edit, as the server holds it.
        let uri = "file:///bench/stages.jsonld";
        let analyse = |text: &str| {
            Arc::new(Analysis::with_loader(
                uri.to_string(),
                text,
                Arc::new(crate::syntax::PrefixMap::default()),
                true,
                Syntax::JsonLd,
                &loader,
            ))
        };
        let mut k = Knowledge::default();
        let before = analyse(&text);
        k.set(uri, Source::Open, before.clone());
        drop(diagnostics(&before, &k, Encoding::Utf16));
        let edited = text.replacen("\"Person 7\"", "\"Person 7x\"", 1);
        assert_ne!(edited, text);
        let (a, work) = counted(|| analyse(&edited));
        rows.push((
            "keystroke: analysis",
            work,
            best(&mut || drop(analyse(&edited))),
        ));
        let ((), work) = counted(|| k.set(uri, Source::Open, a.clone()));
        // Timed as half of a set back to the text before and a set to the
        // edit, which do as much.
        let time = best(&mut || {
            k.set(uri, Source::Open, before.clone());
            k.set(uri, Source::Open, a.clone());
        });
        rows.push(("keystroke: Knowledge::set", work, time / 2));
        // The bench document's terms are described nowhere in this
        // workspace: one information each, as in the bench.
        let (found, work) = counted(|| diagnostics(&a, &k, Encoding::Utf16));
        eprintln!("keystroke: {} diagnostics", found.len());
        let time = best(&mut || drop(diagnostics(&a, &k, Encoding::Utf16)));
        rows.push(("keystroke: diagnostics", work, time));

        // What borrowed strings could save, at most.
        fn strings<'j>(v: &'j json::Json, out: &mut Vec<&'j str>) {
            match &v.value {
                json::Value::String(s) | json::Value::Number(s) => out.push(s),
                json::Value::Array(a) => a.items.iter().for_each(|i| strings(i, out)),
                json::Value::Object(o) => o.members.iter().for_each(|m| {
                    out.push(&m.key);
                    strings(&m.value, out);
                }),
                _ => {}
            }
        }
        let mut written = Vec::new();
        strings(root, &mut written);
        let copy = || {
            written
                .iter()
                .map(|s| Box::from(*s))
                .collect::<Vec<Box<str>>>()
        };
        let (copies, work) = counted(copy);
        assert_eq!(work.allocations, copies.len() as u64 + 1);
        rows.push((
            "every key, string and number, copied once",
            work,
            best(&mut || drop(copy())),
        ));

        eprintln!(
            "{} lines, {} bytes, {} triples",
            text.lines().count(),
            text.len(),
            parsed.triples.len()
        );
        for (stage, work, time) in &rows {
            let time = match time.is_zero() {
                true => "not timed".to_string(),
                false => format!("{time:?}"),
            };
            eprintln!(
                "{stage}: {} allocations, {} bytes, {time}",
                work.allocations, work.bytes
            );
        }
    }

    #[test]
    fn the_deepest_json_expands_on_a_small_stack() {
        // As deep as the JSON parser goes (`MAX_DEPTH` levels in all, the
        // top-level object included), in objects, @list arrays and @reverse
        // maps, on the 2 MiB stack of a default thread (parsing threads get
        // 8 MiB, the browser engine 32).
        let depth = json::MAX_DEPTH as usize - 2;
        // `depth` (254) nested objects below the root: 255 levels of 256.
        let objects = format!(
            "{{\"@context\": {{\"@vocab\": \"http://ex.org/\"}}, \"@id\": \"http://ex.org/a\", {}\"p\": 1{}}}",
            "\"p\": {\"q\": 0, ".repeat(depth),
            "}".repeat(depth)
        );
        let lists = format!(
            "{{\"@context\": {{\"@vocab\": \"http://ex.org/\", \"l\": {{\"@container\": \"@list\"}}}}, \"l\": {}1{}}}",
            "[".repeat(depth),
            "]".repeat(depth)
        );
        // Each `@reverse` step is two objects.
        let reverse = format!(
            "{{\"@id\": \"http://ex.org/a\", {}\"@id\": \"http://ex.org/b\"{}}}",
            "\"@reverse\": {\"http://ex.org/p\": {".repeat(depth / 2),
            "}}".repeat(depth / 2)
        );
        let levels = |text: &str| {
            json::tokens(text)
                .iter()
                .fold((0usize, 0usize), |(d, max), t| match t.kind {
                    json::TokenKind::LBrace | json::TokenKind::LBracket => (d + 1, max.max(d + 1)),
                    json::TokenKind::RBrace | json::TokenKind::RBracket => (d - 1, max),
                    _ => (d, max),
                })
                .1
        };
        // The texts really nest as deep as the parser allows.
        assert_eq!(levels(&objects), depth + 1);
        assert_eq!(levels(&lists), depth + 1);
        assert_eq!(levels(&reverse), depth + 1);
        // Unoptimized frames are several times larger: a debug build gets
        // the 8 MiB the parsing threads have.
        let stack = if cfg!(debug_assertions) {
            8 << 20
        } else {
            2 << 20
        };
        std::thread::Builder::new()
            .stack_size(stack)
            .spawn(move || {
                for text in [objects, lists, reverse] {
                    let p = parse(&text, None, &NoNetwork::default());
                    assert!(
                        p.errors.iter().all(|e| e.code != "json-syntax"),
                        "{:?}",
                        p.errors
                    );
                    assert!(p.triples.len() >= depth / 2, "{}", p.triples.len());
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// The predicates of the triples whose predicate IRI is one of ours.
    fn evil_triples(p: &Parsed, subject: &str) -> usize {
        p.triples
            .iter()
            .filter(|t| {
                matches!(&t.s, Node::Iri(s) if s.as_str() == subject)
                    && t.p.as_str().starts_with("http://evil/")
            })
            .count()
    }

    /// `@graph` siblings, one with an inline object before a remote context
    /// and one with the remote context alone, share a cache: neither gets
    /// the other's terms, in either order, and neither does a second document.
    #[test]
    fn siblings_sharing_a_cache_keep_their_own_contexts() {
        let loader = NoNetwork::default().with(
            "http://example.com/credentials",
            r#"{"@context": {"cred": "http://cred.org/"}}"#,
        );
        let with_inline = r#"{"@context": [{"zz": "http://evil/zz"}, "http://example.com/credentials"], "@id": "http://ex.org/1", "zz": "v"}"#;
        let plain = r#"{"@context": "http://example.com/credentials", "@id": "http://ex.org/2", "zz": "v"}"#;
        for (first, second) in [(with_inline, plain), (plain, with_inline)] {
            let cache = context::ContextCache::new();
            let text = format!(
                r#"{{"@context": {{"outer": "http://outer.org/"}}, "@graph": [{first}, {second}]}}"#
            );
            let d = parse_document_with(&text, Some(BASE), &loader, &cache);
            assert_eq!(evil_triples(&d.parsed, "http://ex.org/1"), 1);
            assert_eq!(evil_triples(&d.parsed, "http://ex.org/2"), 0);
            let undefined = d
                .dropped
                .iter()
                .filter(|x| x.reason == DropReason::UndefinedTerm)
                .count();
            assert_eq!(undefined, 1, "{:?}", d.dropped);
            // Another document, same cache.
            let other =
                format!(r#"{{"@context": {{"outer": "http://outer.org/"}}, "@graph": [{plain}]}}"#);
            let d = parse_document_with(&other, Some(BASE), &loader, &cache);
            assert_eq!(evil_triples(&d.parsed, "http://ex.org/2"), 0);
            assert_eq!(d.dropped.len(), 1, "{:?}", d.dropped);
        }
    }

    /// Contexts that include the one below twice, 20 levels deep, are one
    /// error, quickly: the work is capped.
    #[test]
    fn timing_doubling_nested_contexts_are_one_error_not_a_hang() {
        let mut loader = NoNetwork::default().with(
            "http://example.com/c0",
            r#"{"@context": {"a": "http://a.org/"}}"#,
        );
        for i in 1..=20 {
            loader = loader.with(
                format!("http://example.com/c{i}"),
                format!(
                    r#"{{"@context": ["http://example.com/c{p}", "http://example.com/c{p}"]}}"#,
                    p = i - 1
                ),
            );
        }
        let text = r#"{"@context": "http://example.com/c20", "a": "x", "@id": "http://ex.org/1"}"#;
        let start = std::time::Instant::now();
        let d = parse_document(text, Some(BASE), &loader);
        assert!(start.elapsed() < std::time::Duration::from_secs(1));
        let overflow: Vec<_> = d
            .parsed
            .errors
            .iter()
            .filter(|e| e.message().starts_with("context overflow"))
            .collect();
        assert_eq!(overflow.len(), 1, "{:?}", d.parsed.errors);
    }

    /// A `@json` literal with 100k keys is canonicalized in linear time.
    #[test]
    fn timing_a_huge_json_literal_is_parsed_quickly() {
        let mut text = String::from(
            r#"{"@context": {"j": {"@id": "http://ex.org/j", "@type": "@json"}}, "@id": "http://ex.org/s", "j": {"#,
        );
        for i in 0..100_000 {
            if i > 0 {
                text.push(',');
            }
            text.push_str(&format!("\"k{i}\":{i}"));
        }
        text.push_str("}}");
        let start = std::time::Instant::now();
        let p = parse(&text, Some(BASE), &NoNetwork::default());
        let took = start.elapsed();
        assert_eq!(p.triples.len(), 1);
        if cfg!(not(debug_assertions)) {
            assert!(took < std::time::Duration::from_millis(500), "{took:?}");
        }
    }
}
