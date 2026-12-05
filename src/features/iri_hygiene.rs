//! IRI hygiene lints: how the IRIs of a vocabulary's own entities are
//! written and typed, which the syntax does not catch.
//!
//! `incompatible-entity-types` is on by default: one IRI cannot be a
//! concept and a property at once. `non-http-iri`, `inconsistent-separator`
//! and `iri-outside-ontology-base` are off until `lint.enable` lists them
//! ([`OPT_IN`]): they ask a vocabulary to follow one naming habit.
//!
//! An entity is a subject typed `skos:Concept`, `owl:Class`, `rdfs:Class`,
//! `owl:NamedIndividual`, `owl:ObjectProperty` or `owl:DatatypeProperty`.
//! The terms of the well-known vocabularies (RDF, RDFS, OWL, SKOS, XSD,
//! Dublin Core, FOAF, schema.org, PROV, VoID, VANN) are not the author's
//! own, so the three naming checks leave them alone. The naming checks read
//! the document; `incompatible-entity-types` reads the types every
//! workspace document gives the IRI.

use crate::analysis::{Analysis, Encoding};
use crate::features::curation::prefixes_of;
use crate::features::diagnostics::Found;
use crate::knowledge::Knowledge;
use crate::syntax::names::shorten;
use crate::syntax::{Iri, Node, PrefixMap, Role, Span};
use lsp_types::{Diagnostic, DiagnosticSeverity};
use rustc_hash::FxHashMap;
use std::sync::OnceLock;

pub(crate) const NON_HTTP_IRI: &str = "non-http-iri";
pub(crate) const INCONSISTENT_SEPARATOR: &str = "inconsistent-separator";
pub(crate) const IRI_OUTSIDE_ONTOLOGY_BASE: &str = "iri-outside-ontology-base";
pub(crate) const INCOMPATIBLE_ENTITY_TYPES: &str = "incompatible-entity-types";

/// The checks that are off until `lint.enable` lists them.
pub(crate) const OPT_IN: &[&str] = &[
    NON_HTTP_IRI,
    INCONSISTENT_SEPARATOR,
    IRI_OUTSIDE_ONTOLOGY_BASE,
];

/// The namespaces of vocabularies that are not the author's own.
const EXTERNAL: &[&str] = &[
    "http://www.w3.org/1999/02/22-rdf-syntax-ns#",
    "http://www.w3.org/2000/01/rdf-schema#",
    "http://www.w3.org/2002/07/owl#",
    "http://www.w3.org/2004/02/skos/core#",
    "http://www.w3.org/2001/XMLSchema#",
    "http://purl.org/dc/elements/1.1/",
    "http://purl.org/dc/terms/",
    "http://xmlns.com/foaf/0.1/",
    "http://schema.org/",
    "https://schema.org/",
    "http://www.w3.org/ns/prov#",
    "http://rdfs.org/ns/void#",
    "http://purl.org/vocab/vann/",
];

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
    rdf_type: Iri,
    /// Type to bucket, for the incompatible-types check.
    buckets: Vec<(Iri, Bucket)>,
    /// The types of an entity inside the vocabulary.
    leaves: Vec<Iri>,
    /// The types of what declares the vocabulary: its base IRIs.
    anchors: [Iri; 2],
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
            rdf_type: rdf("type"),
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
            leaves: vec![
                skos("Concept"),
                owl("Class"),
                owl("NamedIndividual"),
                owl("ObjectProperty"),
                owl("DatatypeProperty"),
                rdfs("Class"),
            ],
            anchors: [owl("Ontology"), skos("ConceptScheme")],
        }
    })
}

/// The IRI hygiene diagnostics of `a`: `incompatible-entity-types`, and the
/// three naming checks when `naming` (they are off by default, so they are
/// not computed unless asked for: this runs on every keystroke).
pub(crate) fn diagnostics(
    a: &Analysis,
    k: &Knowledge,
    enc: Encoding,
    naming: bool,
) -> Vec<Diagnostic> {
    let mut c = Hygiene {
        a,
        spans: None,
        names: None,
    };
    let mut out = Vec::new();
    if naming {
        let v = vocab();
        let typed = typed_subjects(a, v);
        let entities: Vec<Iri> = typed
            .iter()
            .filter(|(_, types)| types.iter().any(|t| v.leaves.contains(t)))
            .map(|(s, _)| *s)
            .filter(|s| !is_external(s))
            .collect();
        c.non_http(&entities, &mut out);
        c.separators(&entities, &mut out);
        c.base(&entities, &typed, &mut out);
    }
    c.incompatible_types(k, &mut out);
    out.into_iter().map(|f| f.into_diagnostic(a, enc)).collect()
}

/// Each subject of the document with the types the document gives it, in
/// the order they are first written.
fn typed_subjects(a: &Analysis, v: &Vocab) -> Vec<(Iri, Vec<Iri>)> {
    let mut at: FxHashMap<Iri, usize> = FxHashMap::default();
    let mut out: Vec<(Iri, Vec<Iri>)> = Vec::new();
    for t in &a.parsed.triples {
        let (Node::Iri(s), Node::Iri(ty)) = (&t.s, &t.o) else {
            continue;
        };
        if t.p != v.rdf_type {
            continue;
        }
        let slot = *at.entry(*s).or_insert_with(|| {
            out.push((*s, Vec::new()));
            out.len() - 1
        });
        if !out[slot].1.contains(ty) {
            out[slot].1.push(*ty);
        }
    }
    out
}

/// Where each subject is first written, to put a finding on it.
pub(crate) fn subject_spans(a: &Analysis) -> FxHashMap<Iri, Span> {
    let mut spans = FxHashMap::default();
    for r in a.parsed.refs.iter().filter(|r| r.role == Role::Subject) {
        spans.entry(r.iri).or_insert(r.span);
    }
    spans
}

fn is_external(iri: &str) -> bool {
    EXTERNAL.iter().any(|ns| iri.starts_with(ns))
}

/// `iri` is `base` or lies under it: `base#x` or `base/x`, ignoring a
/// trailing `#` or `/` on `base`.
fn under(iri: &str, base: &str) -> bool {
    let base = base.trim_end_matches(['#', '/']);
    iri == base
        || iri
            .strip_prefix(base)
            .is_some_and(|rest| rest.starts_with(['#', '/']))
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

    /// `non-http-iri`: an entity whose IRI is not `http://` or `https://`.
    fn non_http(&mut self, entities: &[Iri], out: &mut Vec<Found>) {
        for s in entities {
            if !(s.starts_with("http://") || s.starts_with("https://")) {
                let message = format!("{} does not use an http or https IRI", self.name(s));
                out.push(Self::warning(self.span(*s), NON_HTTP_IRI, message));
            }
        }
    }

    /// `inconsistent-separator`: some entities are written `base#name` and
    /// some `base/name`. The less common habit is reported; a tie reports
    /// the `#` ones.
    fn separators(&mut self, entities: &[Iri], out: &mut Vec<Found>) {
        let (hash, slash): (Vec<Iri>, Vec<Iri>) = entities
            .iter()
            .filter(|s| s.contains('#') || s.contains('/'))
            .partition(|s| s.contains('#'));
        if hash.is_empty() || slash.is_empty() {
            return;
        }
        let (minority, own, other) = if hash.len() <= slash.len() {
            (hash, '#', '/')
        } else {
            (slash, '/', '#')
        };
        for s in minority {
            let message = format!(
                "{} uses '{own}' to separate its name, but most entities use '{other}'",
                self.name(&s)
            );
            out.push(Self::warning(self.span(s), INCONSISTENT_SEPARATOR, message));
        }
    }

    /// `iri-outside-ontology-base`: the document declares an `owl:Ontology`
    /// or `skos:ConceptScheme`, and an entity's IRI is under none of them.
    fn base(&mut self, entities: &[Iri], typed: &[(Iri, Vec<Iri>)], out: &mut Vec<Found>) {
        let v = vocab();
        let bases: Vec<Iri> = typed
            .iter()
            .filter(|(_, types)| types.iter().any(|t| v.anchors.contains(t)))
            .map(|(s, _)| *s)
            .collect();
        if bases.is_empty() {
            return;
        }
        for s in entities.iter().filter(|s| !bases.contains(s)) {
            if !bases.iter().any(|b| under(s, b)) {
                let message = format!(
                    "{} is not under the IRI of any ontology or concept scheme declared in this file",
                    self.name(s)
                );
                out.push(Self::warning(
                    self.span(*s),
                    IRI_OUTSIDE_ONTOLOGY_BASE,
                    message,
                ));
            }
        }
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
            diagnostics(&a, &Knowledge::default(), Encoding::Utf16, true)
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
    fn an_entity_with_a_non_http_iri_is_reported_on_the_entity() {
        let f = found(
            "<urn:x:a> a owl:Class .\n<https://example.org/b> a owl:Class .\n<http://example.org/c> a owl:Class .\n",
        );
        assert_eq!(f, only(NON_HTTP_IRI, "<urn:x:a>"));
    }

    #[test]
    fn a_well_known_vocabulary_term_is_not_the_authors_entity() {
        assert!(
            codes("<urn:x:a> a owl:Class .\nowl:Thing a owl:Class .\nskos:Concept a owl:Class .\n")
                .iter()
                .all(|c| c == NON_HTTP_IRI)
        );
        assert_eq!(codes("skos:Concept a owl:Class .\n"), Vec::<String>::new());
    }

    #[test]
    fn the_less_common_separator_is_reported() {
        let f = found(
            "<http://e.org/v#a> a owl:Class .\n<http://e.org/b> a owl:Class .\n<http://e.org/c> a owl:Class .\n",
        );
        assert_eq!(f, only(INCONSISTENT_SEPARATOR, "<http://e.org/v#a>"));
        let g = found(
            "<http://e.org/v#a> a owl:Class .\n<http://e.org/v#b> a owl:Class .\n<http://e.org/c> a owl:Class .\n",
        );
        assert_eq!(g, only(INCONSISTENT_SEPARATOR, "<http://e.org/c>"));
    }

    #[test]
    fn a_tie_reports_the_hash_ones() {
        let f = found("<http://e.org/v#a> a owl:Class .\n<http://e.org/b> a owl:Class .\n");
        assert_eq!(f, only(INCONSISTENT_SEPARATOR, "<http://e.org/v#a>"));
    }

    #[test]
    fn one_separator_is_not_inconsistent() {
        assert!(
            codes("<http://e.org/v#a> a owl:Class .\n<http://e.org/v#b> a owl:Class .\n")
                .is_empty()
        );
        assert!(codes("<http://e.org/a> a owl:Class .\n").is_empty());
    }

    #[test]
    fn an_entity_outside_every_declared_base_is_reported() {
        let body = "<http://e.org/onto> a owl:Ontology .\n<http://e.org/onto#in> a owl:Class .\n<http://e.org/onto/in> a owl:Class .\n<http://other.org/out> a owl:Class .\n";
        assert_eq!(
            found(body),
            [
                (
                    INCONSISTENT_SEPARATOR.to_string(),
                    "<http://e.org/onto#in>".to_string()
                ),
                (
                    IRI_OUTSIDE_ONTOLOGY_BASE.to_string(),
                    "<http://other.org/out>".to_string()
                ),
            ]
        );
    }

    #[test]
    fn a_trailing_separator_on_the_base_is_ignored() {
        let body = "<http://e.org/onto#> a owl:Ontology .\n<http://e.org/onto#in> a owl:Class .\n<http://e.org/onto> a owl:Class .\n";
        assert!(!codes(body).contains(&IRI_OUTSIDE_ONTOLOGY_BASE.to_string()));
        let lookalike =
            "<http://e.org/onto> a owl:Ontology .\n<http://e.org/onto2#in> a owl:Class .\n";
        assert_eq!(
            found(lookalike),
            only(IRI_OUTSIDE_ONTOLOGY_BASE, "<http://e.org/onto2#in>")
        );
    }

    #[test]
    fn without_a_declared_base_nothing_is_outside_it() {
        assert!(codes("<http://other.org/out> a owl:Class .\n").is_empty());
    }

    #[test]
    fn a_scheme_is_a_base_too() {
        let body = "<http://e.org/s> a skos:ConceptScheme .\n<http://e.org/s/c> a skos:Concept .\n";
        assert!(codes(body).is_empty());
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
        let d = diagnostics(&a, &Knowledge::default(), Encoding::Utf16, false);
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
        let d = diagnostics(&a, ws.knowledge(), Encoding::Utf16, false);
        assert_eq!(d.len(), 1, "{d:?}");
        assert!(
            d[0].message
                .starts_with("ex:a is declared as concept, property")
        );
    }

    /// A concept whose IRI is not http and that is also a property: one
    /// finding of each kind, so which ones ran shows in the codes.
    const MIXED: &str = "<urn:x:a> a skos:Concept, owl:ObjectProperty .\n";

    fn codes_with(naming: bool) -> Vec<String> {
        let text = format!("{PREFIXES}{MIXED}");
        let a = Analysis::new("file:///x/a.ttl".to_string(), &text, Arc::default(), true);
        let mut codes: Vec<String> =
            diagnostics(&a, &Knowledge::default(), Encoding::Utf16, naming)
                .into_iter()
                .filter_map(|d| match d.code {
                    Some(NumberOrString::String(code)) => Some(code),
                    _ => None,
                })
                .collect();
        codes.sort();
        codes
    }

    #[test]
    fn the_naming_checks_are_not_computed_unless_asked_for() {
        assert_eq!(codes_with(false), [INCOMPATIBLE_ENTITY_TYPES]);
    }

    #[test]
    fn the_naming_checks_run_when_asked_for_beside_the_types_check() {
        assert_eq!(codes_with(true), [INCOMPATIBLE_ENTITY_TYPES, NON_HTTP_IRI]);
    }

    #[test]
    fn a_document_with_no_typed_entity_gives_nothing() {
        assert!(codes("ex:a ex:p ex:b .\n").is_empty());
    }

    #[test]
    fn only_the_types_check_is_on_until_lint_enable_lists_the_others() {
        use crate::settings::Settings;
        let off = Settings::default();
        assert!(off.lint_on(INCOMPATIBLE_ENTITY_TYPES));
        for c in OPT_IN {
            assert!(!off.lint_on(c), "{c}");
        }
        let on = Settings {
            lint_enable: OPT_IN.iter().map(|c| c.to_string()).collect(),
            lint_ignore: vec![INCOMPATIBLE_ENTITY_TYPES.to_string()],
            ..Settings::default()
        };
        for c in OPT_IN {
            assert!(on.lint_on(c), "{c}");
        }
        assert!(!on.lint_on(INCOMPATIBLE_ENTITY_TYPES), "lint.ignore wins");
    }
}
