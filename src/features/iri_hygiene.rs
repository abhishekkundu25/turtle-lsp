//! IRI hygiene lint: `incompatible-entity-types`, an IRI typed as two kinds
//! of entity that the specifications make disjoint. It is off until
//! `lint.enable` lists it ([`OPT_IN`]).
//!
//! Only the pairs the specifications forbid are reported
//! ([`crate::knowledge::GROUPS`]): a concept, a scheme and a collection
//! (SKOS S9 and S37); an object, a datatype and an annotation property
//! (OWL 2 DL §5.8.2); an `owl:Class` and an `rdfs:Datatype`. Punning (a class
//! that is also an individual, a concept that is also a class) and
//! `owl:NamedIndividual` beside any SKOS type are allowed.
//!
//! The types come from this document and from every other workspace document
//! (open or on disk, not an imported ontology), so one file can clash with
//! another. A document is told only when it states one of the clashing types
//! itself, and the finding names the other documents that state the ones it
//! clashes with (`relatedInformation`).

use crate::analysis::{Analysis, Encoding};
use crate::features::curation::prefixes_of;
use crate::features::diagnostics::{Found, subject_spans};
use crate::features::navigation;
use crate::knowledge::{GROUPS, Knowledge, clashing, kind_of, kinds_in, kinds_of};
use crate::shacl::vocab;
use crate::syntax::names::shorten;
use crate::syntax::{Iri, Node, Role, Span};
use lsp_types::{Diagnostic, DiagnosticRelatedInformation, DiagnosticSeverity, Location};
use rustc_hash::FxHashMap;

pub(crate) const INCOMPATIBLE_ENTITY_TYPES: &str = "incompatible-entity-types";

/// The checks that are off until `lint.enable` lists them.
pub(crate) const OPT_IN: &[&str] = &[INCOMPATIBLE_ENTITY_TYPES];

/// The most other documents a finding names.
const MAX_RELATED: usize = 3;

/// An IRI of the document typed as kinds that may not share one.
struct Clash {
    subject: Iri,
    /// The kinds that clash with another kind, from every document.
    kinds: u8,
    /// The kinds of `kinds` this document states.
    own: u8,
    span: Span,
}

/// The `incompatible-entity-types` diagnostics of `a`, in the order its
/// subjects are first written.
pub(crate) fn diagnostics(a: &Analysis, k: &Knowledge, enc: Encoding) -> Vec<Diagnostic> {
    let mut clashes = clashes(a, k);
    // The map of types has no order; a tie, which a subject written only
    // as an object can make, goes by IRI.
    clashes.sort_by(|x, y| (x.span.start, &*x.subject).cmp(&(y.span.start, &*y.subject)));
    let mut prefixes = None;
    clashes
        .into_iter()
        .map(|c| {
            let p = prefixes.get_or_insert_with(|| prefixes_of(a));
            let name = shorten(&c.subject, p).unwrap_or_else(|| format!("<{}>", c.subject));
            let message = message(&name, c.kinds);
            let mut found = Found::new(
                c.span,
                DiagnosticSeverity::WARNING,
                INCOMPATIBLE_ENTITY_TYPES,
                message,
            );
            found.diagnostic.related_information = related(a, k, &c, &name, enc);
            found.into_diagnostic(a, enc)
        })
        .collect()
}

/// The subjects of `a` that clash, wherever the clashing types are stated,
/// and that `a` states one of them for.
///
/// This runs on every keystroke once enabled, over every subject of the
/// document, so it reads the types the analysis already holds and keeps the
/// kinds in a bit set: only a clash, which is rare, allocates or scans.
fn clashes(a: &Analysis, k: &Knowledge) -> Vec<Clash> {
    let mut spans: Option<FxHashMap<Iri, Span>> = None;
    let mut out = Vec::new();
    for (s, types) in a.types.iter() {
        let own = kinds_of(types);
        if own == 0 {
            continue;
        }
        let mut all = own;
        k.workspace_types(s, |uri, _, ty| {
            if uri != a.uri
                && let Some(kind) = kind_of(ty)
            {
                all |= kind.bit();
            }
        });
        let kinds = clashing(all);
        if own & kinds == 0 {
            continue;
        }
        let written = spans.get_or_insert_with(|| subject_spans(a)).get(s);
        // A subject that is never written as one (JSON-LD `@reverse` on
        // `rdf:type`): the type statement, as `skos-orphan-concept` does.
        let span = written
            .copied()
            .or_else(|| typed_at(a, *s, own & kinds))
            .unwrap_or_default();
        out.push(Clash {
            subject: *s,
            kinds,
            own: own & kinds,
            span,
        });
    }
    out
}

/// Where `a` first types `s` as one of the kinds of `kinds`.
fn typed_at(a: &Analysis, s: Iri, kinds: u8) -> Option<Span> {
    let rdf_type = vocab::get().rdf_type;
    a.parsed
        .triples
        .iter()
        .find(|t| {
            t.p == rdf_type
                && t.s == Node::Iri(s)
                && matches!(&t.o, Node::Iri(o) if kind_of(*o).is_some_and(|k| kinds & k.bit() != 0))
        })
        .map(|t| t.p_span)
}

/// The type names of the kinds of `set`, written as a list.
fn type_names(set: u8) -> String {
    let names: Vec<&str> = kinds_in(set).map(|k| k.type_name()).collect();
    match names.split_last() {
        Some((last, [])) => (*last).to_string(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

fn message(name: &str, kinds: u8) -> String {
    let mut sources: Vec<&str> = Vec::new();
    for g in GROUPS.iter().filter(|g| kinds & g.kinds != 0) {
        if !sources.contains(&g.source) {
            sources.push(g.source);
        }
    }
    let verb = if sources.len() > 1 { "make" } else { "makes" };
    format!(
        "{name} is typed {}, which {} {verb} disjoint",
        type_names(kinds),
        sources.join(" and ")
    )
}

/// The other workspace documents (at most [`MAX_RELATED`], by URI) that type
/// the subject of `c` as a kind that clashes with what `a` states of it.
fn related(
    a: &Analysis,
    k: &Knowledge,
    c: &Clash,
    name: &str,
    enc: Encoding,
) -> Option<Vec<DiagnosticRelatedInformation>> {
    let mut docs: Vec<(&str, &Analysis, u8)> = Vec::new();
    k.workspace_types(&c.subject, |uri, d, ty| {
        let Some(kind) = kind_of(ty) else { return };
        if uri == a.uri {
            return;
        }
        match docs.iter_mut().find(|(u, ..)| *u == uri) {
            Some(doc) => doc.2 |= kind.bit(),
            None => docs.push((uri, d, kind.bit())),
        }
    });
    docs.sort_by_key(|(uri, ..)| *uri);
    let related: Vec<DiagnosticRelatedInformation> = docs
        .into_iter()
        .filter_map(|(uri, d, kinds)| {
            let clashing_here = clashing(c.own | kinds) & kinds;
            if clashing_here == 0 {
                return None;
            }
            let span = d
                .parsed
                .refs
                .iter()
                .find(|r| r.role == Role::Subject && r.iri == c.subject)
                .map(|r| r.span)
                .unwrap_or_default();
            Some(DiagnosticRelatedInformation {
                location: Location {
                    uri: navigation::uri(uri)?,
                    range: d.range(enc, span),
                },
                message: format!("{name} is typed {} here", type_names(clashing_here)),
            })
        })
        .take(MAX_RELATED)
        .collect();
    (!related.is_empty()).then_some(related)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::Syntax;
    use crate::workspace::Workspace;
    use lsp_types::NumberOrString;
    use std::sync::Arc;

    const PREFIXES: &str = "@prefix skos: <http://www.w3.org/2004/02/skos/core#> .\n@prefix owl: <http://www.w3.org/2002/07/owl#> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n@prefix ex: <http://example.org/> .\n";

    fn analysis(uri: &str, body: &str) -> Analysis {
        let text = format!("{PREFIXES}{body}");
        Analysis::new(uri.to_string(), &text, Arc::default(), true)
    }

    /// The (text covered, message) of every finding of `body`, with no other document.
    fn found(body: &str) -> Vec<(String, String)> {
        let text = format!("{PREFIXES}{body}");
        let a = analysis("file:///x/a.ttl", body);
        diagnostics(&a, &Knowledge::default(), Encoding::Utf16)
            .into_iter()
            .map(|d| {
                let at = |p| a.offset(Encoding::Utf16, p).unwrap() as usize;
                (
                    text[at(d.range.start)..at(d.range.end)].to_string(),
                    d.message,
                )
            })
            .collect()
    }

    fn types_of(body: &str) -> usize {
        found(body).len()
    }

    /// The types of every pair the specifications make disjoint, with a
    /// subtype of `owl:ObjectProperty` among them.
    const DISJOINT: &[(&str, &str)] = &[
        ("skos:Concept", "skos:ConceptScheme"),
        ("skos:Collection", "skos:Concept"),
        ("skos:Collection", "skos:ConceptScheme"),
        ("skos:OrderedCollection", "skos:Concept"),
        ("owl:ObjectProperty", "owl:DatatypeProperty"),
        ("owl:ObjectProperty", "owl:AnnotationProperty"),
        ("owl:DatatypeProperty", "owl:AnnotationProperty"),
        ("owl:TransitiveProperty", "owl:DatatypeProperty"),
        ("owl:SymmetricProperty", "owl:AnnotationProperty"),
        ("owl:InverseFunctionalProperty", "owl:DatatypeProperty"),
        ("owl:Class", "rdfs:Datatype"),
    ];

    /// Pairs that pun, that the specifications allow, or that they do not speak of.
    const ALLOWED: &[(&str, &str)] = &[
        ("skos:Concept", "owl:Class"),
        ("owl:Class", "owl:NamedIndividual"),
        // Protégé types every individual it saves owl:NamedIndividual too.
        ("skos:Concept", "owl:NamedIndividual"),
        ("skos:ConceptScheme", "owl:NamedIndividual"),
        ("skos:Collection", "owl:NamedIndividual"),
        ("owl:ObjectProperty", "owl:TransitiveProperty"),
        ("owl:ObjectProperty", "owl:SymmetricProperty"),
        ("owl:ObjectProperty", "owl:FunctionalProperty"),
        ("owl:DatatypeProperty", "owl:FunctionalProperty"),
        ("owl:Class", "rdfs:Class"),
        ("rdfs:Class", "rdfs:Datatype"),
        ("rdf:Property", "owl:ObjectProperty"),
        ("skos:Concept", "owl:ObjectProperty"),
        ("owl:Class", "owl:ObjectProperty"),
        ("skos:ConceptScheme", "owl:Class"),
        ("skos:Concept", "ex:Thing"),
    ];

    #[test]
    fn every_pair_the_specifications_make_disjoint_is_reported_once_on_the_subject() {
        for (x, y) in DISJOINT {
            for body in [
                format!("ex:a a {x}, {y} .\n"),
                format!("ex:a a {y}, {x} .\n"),
            ] {
                let f = found(&body);
                assert_eq!(f.len(), 1, "{body}: {f:?}");
                assert_eq!(f[0].0, "ex:a", "{body}");
            }
        }
    }

    #[test]
    fn what_the_specifications_allow_is_not_reported() {
        for (x, y) in ALLOWED {
            let body = format!("ex:a a {x}, {y} .\n");
            assert_eq!(types_of(&body), 0, "{body}");
        }
        // ODRL and Protégé: a concept typed as a class and as an individual.
        assert_eq!(
            types_of("ex:a a skos:Concept, owl:Class, owl:NamedIndividual .\n"),
            0
        );
    }

    #[test]
    fn a_pair_is_reported_whichever_statements_state_it() {
        assert_eq!(
            types_of("ex:a a skos:Concept .\nex:a a skos:ConceptScheme .\n"),
            1
        );
        assert_eq!(
            types_of("ex:a a skos:Concept .\nex:b ex:p ex:c .\nex:a a skos:ConceptScheme .\n"),
            1
        );
    }

    #[test]
    fn each_subject_that_clashes_is_reported_in_the_order_it_is_written() {
        let f = found(
            "ex:b a skos:Concept, skos:ConceptScheme .\nex:c a owl:Class .\nex:a a owl:ObjectProperty, owl:DatatypeProperty .\n",
        );
        let at: Vec<&str> = f.iter().map(|(at, _)| at.as_str()).collect();
        assert_eq!(at, ["ex:b", "ex:a"]);
    }

    #[test]
    fn the_message_names_the_types_and_the_specification() {
        assert_eq!(
            found("ex:a a skos:Concept, skos:ConceptScheme .\n")[0].1,
            "ex:a is typed skos:Concept and skos:ConceptScheme, which SKOS makes disjoint"
        );
        assert_eq!(
            found("ex:a a owl:ObjectProperty, owl:DatatypeProperty .\n")[0].1,
            "ex:a is typed owl:ObjectProperty and owl:DatatypeProperty, which OWL 2 DL makes disjoint"
        );
        assert_eq!(
            found("ex:a a owl:Class, rdfs:Datatype .\n")[0].1,
            "ex:a is typed owl:Class and rdfs:Datatype, which OWL 2 DL makes disjoint"
        );
        assert_eq!(
            found("ex:a a skos:Concept, skos:ConceptScheme, skos:Collection .\n")[0].1,
            "ex:a is typed skos:Concept, skos:ConceptScheme and skos:Collection, which SKOS makes disjoint"
        );
        // Two groups at once, each a clash of its own.
        assert_eq!(
            found("ex:a a skos:Concept, skos:ConceptScheme, owl:ObjectProperty, owl:DatatypeProperty .\n")[0].1,
            "ex:a is typed skos:Concept, skos:ConceptScheme, owl:ObjectProperty and owl:DatatypeProperty, which SKOS and OWL 2 DL make disjoint"
        );
    }

    #[test]
    fn a_clash_is_a_warning_with_the_code_of_the_check() {
        let a = analysis(
            "file:///x/a.ttl",
            "ex:a a skos:Concept, skos:ConceptScheme .\n",
        );
        let d = diagnostics(&a, &Knowledge::default(), Encoding::Utf16);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].severity, Some(DiagnosticSeverity::WARNING));
        assert_eq!(
            d[0].code,
            Some(NumberOrString::String(
                INCOMPATIBLE_ENTITY_TYPES.to_string()
            ))
        );
        assert_eq!(d[0].related_information, None);
    }

    #[test]
    fn a_document_with_no_typed_entity_gives_nothing() {
        assert_eq!(types_of("ex:a ex:p ex:b .\n"), 0);
        assert_eq!(types_of("ex:a a ex:Thing, ex:Other .\n"), 0);
    }

    #[test]
    fn the_check_is_off_until_lint_enable_lists_it() {
        use crate::settings::Settings;
        assert!(!Settings::default().lint_on(INCOMPATIBLE_ENTITY_TYPES));
        let on = Settings {
            lint_enable: vec![INCOMPATIBLE_ENTITY_TYPES.to_string()],
            ..Settings::default()
        };
        assert!(on.lint_on(INCOMPATIBLE_ENTITY_TYPES));
        let ignored = Settings {
            lint_ignore: vec![INCOMPATIBLE_ENTITY_TYPES.to_string()],
            ..on
        };
        assert!(
            !ignored.lint_on(INCOMPATIBLE_ENTITY_TYPES),
            "lint.ignore wins"
        );
    }

    // ---- across documents ----

    fn workspace(files: &[(&str, &str)]) -> Workspace {
        let mut ws = Workspace::new(Vec::new(), Default::default());
        for (uri, body) in files {
            ws.open_doc((*uri).into(), format!("{PREFIXES}{body}"), 1);
        }
        ws
    }

    fn diagnose(ws: &mut Workspace, uri: &str) -> Vec<Diagnostic> {
        let a = ws.analysis(uri).unwrap();
        diagnostics(&a, ws.knowledge(), Encoding::Utf16)
    }

    #[test]
    fn a_clash_with_another_documents_types_is_reported_in_both_and_names_the_other() {
        let mut ws = workspace(&[
            ("file:///w/a.ttl", "ex:a a skos:Concept .\n"),
            (
                "file:///w/b.ttl",
                "ex:p ex:q ex:r .\nex:a a skos:ConceptScheme .\n",
            ),
        ]);
        let in_a = diagnose(&mut ws, "file:///w/a.ttl");
        assert_eq!(in_a.len(), 1, "{in_a:?}");
        assert_eq!(
            in_a[0].message,
            "ex:a is typed skos:Concept and skos:ConceptScheme, which SKOS makes disjoint"
        );
        let related = in_a[0].related_information.as_ref().unwrap();
        assert_eq!(related.len(), 1);
        assert_eq!(related[0].location.uri.as_str(), "file:///w/b.ttl");
        // Line 4 of the file: after the four prefix lines and ex:p ex:q ex:r .
        assert_eq!(related[0].location.range.start.line, 5);
        assert_eq!(related[0].location.range.start.character, 0);
        assert_eq!(related[0].message, "ex:a is typed skos:ConceptScheme here");
        let in_b = diagnose(&mut ws, "file:///w/b.ttl");
        assert_eq!(in_b.len(), 1, "{in_b:?}");
        let back = in_b[0].related_information.as_ref().unwrap();
        assert_eq!(back[0].location.uri.as_str(), "file:///w/a.ttl");
        assert_eq!(back[0].message, "ex:a is typed skos:Concept here");
    }

    #[test]
    fn a_document_that_states_none_of_the_clashing_types_is_not_told() {
        let mut ws = workspace(&[
            ("file:///w/a.ttl", "ex:a a skos:Concept .\n"),
            ("file:///w/b.ttl", "ex:a a skos:ConceptScheme .\n"),
            ("file:///w/c.ttl", "ex:a a ex:Thing .\n"),
            ("file:///w/d.ttl", "ex:a ex:p ex:b .\n"),
        ]);
        assert_eq!(diagnose(&mut ws, "file:///w/a.ttl").len(), 1);
        assert_eq!(diagnose(&mut ws, "file:///w/b.ttl").len(), 1);
        assert_eq!(diagnose(&mut ws, "file:///w/c.ttl"), []);
        assert_eq!(diagnose(&mut ws, "file:///w/d.ttl"), []);
    }

    #[test]
    fn only_the_documents_whose_types_clash_are_named_and_at_most_three() {
        let mut ws = workspace(&[
            ("file:///w/a.ttl", "ex:a a skos:Concept .\n"),
            // The same type as a.ttl: no clash between them.
            ("file:///w/b.ttl", "ex:a a skos:Concept .\n"),
            ("file:///w/c.ttl", "ex:a a skos:ConceptScheme .\n"),
            ("file:///w/d.ttl", "ex:a a skos:Collection .\n"),
            ("file:///w/e.ttl", "ex:a a skos:ConceptScheme .\n"),
            ("file:///w/f.ttl", "ex:a a skos:Collection .\n"),
            // Another group altogether.
            ("file:///w/g.ttl", "ex:a a owl:ObjectProperty .\n"),
        ]);
        let in_a = diagnose(&mut ws, "file:///w/a.ttl");
        let related = in_a[0].related_information.as_ref().unwrap();
        let uris: Vec<&str> = related.iter().map(|r| r.location.uri.as_str()).collect();
        assert_eq!(
            uris,
            ["file:///w/c.ttl", "file:///w/d.ttl", "file:///w/e.ttl"]
        );
        // Every kind of every document counts for the message, not for the names.
        assert_eq!(
            in_a[0].message,
            "ex:a is typed skos:Concept, skos:ConceptScheme and skos:Collection, which SKOS makes disjoint"
        );
        // b.ttl states the same type as a.ttl, and is told as well.
        assert_eq!(diagnose(&mut ws, "file:///w/b.ttl").len(), 1);
    }

    #[test]
    fn the_same_types_in_two_documents_are_not_a_clash() {
        let mut ws = workspace(&[
            ("file:///w/a.ttl", "ex:a a skos:Concept .\n"),
            ("file:///w/b.ttl", "ex:a a skos:Concept, owl:Class .\n"),
        ]);
        assert_eq!(diagnose(&mut ws, "file:///w/a.ttl"), []);
        assert_eq!(diagnose(&mut ws, "file:///w/b.ttl"), []);
    }

    // ---- a subject that is never written as one ----

    fn jsonld(text: &str) -> Analysis {
        Analysis::with_syntax(
            "file:///x/a.jsonld".to_string(),
            text,
            Arc::default(),
            false,
            Syntax::JsonLd,
        )
    }

    /// `@reverse` on `rdf:type` types its members without writing them as subjects.
    const REVERSED: &str = r#"{"@context":{"ex":"http://example.org/","skos":"http://www.w3.org/2004/02/skos/core#"},"@graph":[{"@id":"skos:Concept","@reverse":{"@type":"@id","http://www.w3.org/1999/02/22-rdf-syntax-ns#type":[{"@id":"ex:b"},{"@id":"ex:a"}]}},{"@id":"skos:ConceptScheme","@reverse":{"http://www.w3.org/1999/02/22-rdf-syntax-ns#type":[{"@id":"ex:b"},{"@id":"ex:a"}]}}]}"#;

    #[test]
    fn a_subject_never_written_as_one_is_reported_on_a_type_statement_not_at_the_start() {
        let a = jsonld(REVERSED);
        // The precondition: neither subject is written as one.
        let written = subject_spans(&a);
        assert!(!written.contains_key(&Iri::intern("http://example.org/a")));
        assert!(!written.contains_key(&Iri::intern("http://example.org/b")));
        let d = diagnostics(&a, &Knowledge::default(), Encoding::Utf16);
        assert_eq!(d.len(), 2, "{d:?}");
        let rdf_type = vocab::get().rdf_type;
        let types: Vec<Span> = a
            .parsed
            .triples
            .iter()
            .filter(|t| t.p == rdf_type)
            .map(|t| t.p_span)
            .collect();
        for finding in &d {
            let start = a.offset(Encoding::Utf16, finding.range.start).unwrap();
            assert!(
                types.iter().any(|s| s.start == start),
                "{start} is not the start of a type statement of {types:?}"
            );
        }
    }

    #[test]
    fn findings_that_share_a_span_are_in_the_order_of_their_iris() {
        let a = jsonld(REVERSED);
        let d = diagnostics(&a, &Knowledge::default(), Encoding::Utf16);
        assert_eq!(d.len(), 2, "{d:?}");
        assert_eq!(d[0].range, d[1].range, "the two share a span");
        assert!(d[0].message.starts_with("ex:a "), "{d:?}");
        assert!(d[1].message.starts_with("ex:b "), "{d:?}");
    }
}
