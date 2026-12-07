//! IRI hygiene lint: `incompatible-entity-types`, an IRI typed as two kinds
//! of entity that may not share one. It is off until `lint.enable` lists it
//! ([`OPT_IN`]).
//!
//! It reads the types the document gives each IRI and the types every
//! workspace document gives it, so one file can clash with another.

use crate::analysis::{Analysis, Encoding};
use crate::features::curation::prefixes_of;
use crate::features::diagnostics::Found;
use crate::knowledge::Knowledge;
use crate::syntax::names::shorten;
use crate::syntax::{Iri, PrefixMap, Role, Span};
use lsp_types::{Diagnostic, DiagnosticSeverity};
use rustc_hash::FxHashMap;
use std::sync::OnceLock;

pub(crate) const INCOMPATIBLE_ENTITY_TYPES: &str = "incompatible-entity-types";

/// The checks that are off until `lint.enable` lists them.
pub(crate) const OPT_IN: &[&str] = &[INCOMPATIBLE_ENTITY_TYPES];

/// What an entity's type makes it. Property kinds share one bucket: an
/// object and datatype property pun is not a clash of entity kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Bucket {
    Concept,
    Scheme,
    Class,
    Individual,
    Property,
}

impl Bucket {
    /// Every kind, in the order the derived `Ord` gives.
    const ALL: [Bucket; 5] = [
        Bucket::Concept,
        Bucket::Scheme,
        Bucket::Class,
        Bucket::Individual,
        Bucket::Property,
    ];

    fn name(self) -> &'static str {
        match self {
            Bucket::Concept => "concept",
            Bucket::Scheme => "scheme",
            Bucket::Class => "class",
            Bucket::Individual => "individual",
            Bucket::Property => "property",
        }
    }

    /// The two kinds SKOS and OWL define a pun for: a concept that is also
    /// a class, and a class that is also an individual.
    fn is_allowed_pun(kinds: &[Bucket]) -> bool {
        kinds == [Bucket::Concept, Bucket::Class] || kinds == [Bucket::Class, Bucket::Individual]
    }
}

struct Vocab {
    /// Type to bucket, for the incompatible-types check.
    buckets: Vec<(Iri, Bucket)>,
}

fn vocab() -> &'static Vocab {
    static V: OnceLock<Vocab> = OnceLock::new();
    V.get_or_init(|| {
        let i = Iri::intern;
        let skos = |l: &str| i(&format!("http://www.w3.org/2004/02/skos/core#{l}"));
        let owl = |l: &str| i(&format!("http://www.w3.org/2002/07/owl#{l}"));
        let rdfs = |l: &str| i(&format!("http://www.w3.org/2000/01/rdf-schema#{l}"));
        let rdf = |l: &str| i(&format!("http://www.w3.org/1999/02/22-rdf-syntax-ns#{l}"));
        Vocab {
            buckets: vec![
                (skos("Concept"), Bucket::Concept),
                (skos("ConceptScheme"), Bucket::Scheme),
                (owl("Class"), Bucket::Class),
                (rdfs("Class"), Bucket::Class),
                (owl("NamedIndividual"), Bucket::Individual),
                (owl("ObjectProperty"), Bucket::Property),
                (owl("DatatypeProperty"), Bucket::Property),
                (owl("AnnotationProperty"), Bucket::Property),
                (rdf("Property"), Bucket::Property),
            ],
        }
    })
}

/// The IRI hygiene diagnostics of `a`: `incompatible-entity-types`.
pub(crate) fn diagnostics(a: &Analysis, k: &Knowledge, enc: Encoding) -> Vec<Diagnostic> {
    let mut c = Hygiene {
        a,
        spans: None,
        names: None,
    };
    let mut out = Vec::new();
    c.incompatible_types(k, &mut out);
    out.into_iter().map(|f| f.into_diagnostic(a, enc)).collect()
}

/// Where each subject is first written, to put a finding on it.
pub(crate) fn subject_spans(a: &Analysis) -> FxHashMap<Iri, Span> {
    let mut spans = FxHashMap::default();
    for r in a.parsed.refs.iter().filter(|r| r.role == Role::Subject) {
        spans.entry(r.iri).or_insert(r.span);
    }
    spans
}

struct Hygiene<'a> {
    a: &'a Analysis,
    /// Where each subject is first written, read when a finding needs one.
    spans: Option<FxHashMap<Iri, Span>>,
    /// The prefixes messages write IRIs with, read on first use.
    names: Option<PrefixMap>,
}

impl Hygiene<'_> {
    fn name(&mut self, iri: &str) -> String {
        let a = self.a;
        let prefixes = self.names.get_or_insert_with(|| prefixes_of(a));
        shorten(iri, prefixes).unwrap_or_else(|| format!("<{iri}>"))
    }

    fn span(&mut self, s: Iri) -> Span {
        let a = self.a;
        let spans = self.spans.get_or_insert_with(|| subject_spans(a));
        spans.get(&s).copied().unwrap_or_default()
    }

    fn warning(span: Span, code: &str, message: String) -> Found {
        Found::new(span, DiagnosticSeverity::WARNING, code, message)
    }

    /// `incompatible-entity-types`: an IRI typed as two kinds of entity
    /// that are not a concept and a class, or a class and an individual.
    /// The types come from every workspace document, so one file can clash
    /// with another.
    ///
    /// This runs on every keystroke, over every subject of the document, so
    /// it reads the types the analysis already holds and keeps the kinds in
    /// a bit set: only a clash, which is rare, allocates.
    fn incompatible_types(&mut self, k: &Knowledge, out: &mut Vec<Found>) {
        let v = vocab();
        let mut clashes: Vec<(Iri, Vec<Bucket>)> = Vec::new();
        for (s, own) in self.a.types.iter() {
            let mut seen = 0u8;
            let mut add = |t: &Iri| {
                if let Some((_, b)) = v.buckets.iter().find(|(ty, _)| ty == t) {
                    seen |= 1 << (*b as u8);
                }
            };
            own.iter().for_each(&mut add);
            k.for_each_type(s, |t| add(&t));
            if seen.count_ones() < 2 {
                continue;
            }
            let kinds: Vec<Bucket> = Bucket::ALL
                .into_iter()
                .filter(|b| seen & (1 << (*b as u8)) != 0)
                .collect();
            if !Bucket::is_allowed_pun(&kinds) {
                clashes.push((*s, kinds));
            }
        }
        // The map has no order; findings go in the order the subjects are first written.
        let mut clashes: Vec<(Span, Iri, Vec<Bucket>)> = clashes
            .into_iter()
            .map(|(s, kinds)| (self.span(s), s, kinds))
            .collect();
        clashes.sort_by_key(|(span, ..)| span.start);
        for (span, s, kinds) in clashes {
            let names: Vec<&str> = kinds.iter().map(|b| b.name()).collect();
            let message = format!(
                "{} is declared as {}; only a concept and a class, or a class and an individual, may share an IRI",
                self.name(&s),
                names.join(", ")
            );
            out.push(Self::warning(span, INCOMPATIBLE_ENTITY_TYPES, message));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lsp_types::NumberOrString;
    use std::sync::Arc;

    const PREFIXES: &str = "@prefix skos: <http://www.w3.org/2004/02/skos/core#> .\n@prefix owl: <http://www.w3.org/2002/07/owl#> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n@prefix ex: <http://example.org/> .\n";

    /// The (code, text covered) of every finding of `body`, sorted.
    fn found(body: &str) -> Vec<(String, String)> {
        let text = format!("{PREFIXES}{body}");
        let a = Analysis::new("file:///x/a.ttl".to_string(), &text, Arc::default(), true);
        let mut all: Vec<(String, String)> =
            diagnostics(&a, &Knowledge::default(), Encoding::Utf16)
                .into_iter()
                .map(|d| {
                    let Some(NumberOrString::String(code)) = d.code else {
                        panic!("no code")
                    };
                    let at = |p| a.offset(Encoding::Utf16, p).unwrap() as usize;
                    (code, text[at(d.range.start)..at(d.range.end)].to_string())
                })
                .collect();
        all.sort();
        all
    }

    fn codes(body: &str) -> Vec<String> {
        found(body).into_iter().map(|(c, _)| c).collect()
    }

    fn only(code: &str, at: &str) -> Vec<(String, String)> {
        vec![(code.to_string(), at.to_string())]
    }

    #[test]
    fn a_concept_that_is_also_a_property_is_incompatible() {
        let f = found("ex:a a skos:Concept, owl:ObjectProperty .\n");
        assert_eq!(f, only(INCOMPATIBLE_ENTITY_TYPES, "ex:a"));
    }

    #[test]
    fn the_two_puns_and_property_kinds_are_allowed() {
        assert!(codes("ex:a a skos:Concept, owl:Class .\n").is_empty());
        assert!(codes("ex:a a owl:Class, owl:NamedIndividual .\n").is_empty());
        assert!(codes("ex:a a owl:ObjectProperty, owl:DatatypeProperty .\n").is_empty());
        assert!(codes("ex:a a owl:Class, rdfs:Class .\n").is_empty());
    }

    #[test]
    fn a_concept_class_and_individual_is_incompatible() {
        let f = found("ex:a a skos:Concept, owl:Class, owl:NamedIndividual .\n");
        assert_eq!(f, only(INCOMPATIBLE_ENTITY_TYPES, "ex:a"));
    }

    #[test]
    fn the_message_names_the_kinds() {
        let text = format!("{PREFIXES}ex:a a skos:ConceptScheme, owl:ObjectProperty .\n");
        let a = Analysis::new("file:///x/a.ttl".to_string(), &text, Arc::default(), true);
        let d = diagnostics(&a, &Knowledge::default(), Encoding::Utf16);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].severity, Some(DiagnosticSeverity::WARNING));
        assert_eq!(
            d[0].message,
            "ex:a is declared as scheme, property; only a concept and a class, or a class and an individual, may share an IRI"
        );
    }

    #[test]
    fn a_clash_with_another_documents_types_is_reported() {
        let mut ws = crate::workspace::Workspace::new(Vec::new(), Default::default());
        ws.open_doc(
            "file:///w/b.ttl".into(),
            format!("{PREFIXES}ex:a a owl:ObjectProperty .\n"),
            1,
        );
        ws.open_doc(
            "file:///w/a.ttl".into(),
            format!("{PREFIXES}ex:a a skos:Concept .\n"),
            1,
        );
        let a = ws.analysis("file:///w/a.ttl").unwrap();
        let d = diagnostics(&a, ws.knowledge(), Encoding::Utf16);
        assert_eq!(d.len(), 1, "{d:?}");
        assert!(
            d[0].message
                .starts_with("ex:a is declared as concept, property")
        );
    }

    #[test]
    fn a_document_with_no_typed_entity_gives_nothing() {
        assert!(codes("ex:a ex:p ex:b .\n").is_empty());
    }

    #[test]
    fn the_types_check_is_off_until_lint_enable_lists_it() {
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
}
