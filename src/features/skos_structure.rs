//! SKOS structure lints: mistakes in how a document's concepts are
//! arranged, which the syntax does not catch.
//!
//! `skos-label-overlap` is on by default: SKOS rule S13 makes
//! `skos:prefLabel`, `skos:altLabel` and `skos:hiddenLabel` pairwise
//! disjoint, so one text that is two of them for a concept is a mistake.
//! `skos-broader-cycle` and `skos-orphan-concept` are off until
//! `lint.enable` lists them ([`OPT_IN`]): a cycle is allowed by SKOS, and a
//! concept with no place in a hierarchy is a house-style choice.
//!
//! The checks read the statements of the document. `skos-orphan-concept`
//! also looks at the other workspace documents that mention the concept,
//! so a concept placed in another file is not reported.

use crate::analysis::{Analysis, Encoding};
use crate::features::curation::prefixes_of;
use crate::features::diagnostics::Found;
use crate::knowledge::Knowledge;
use crate::syntax::names::shorten;
use crate::syntax::{Iri, Node, PrefixMap, Role, Span};
use lsp_types::{Diagnostic, DiagnosticSeverity};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::OnceLock;

pub(crate) const SKOS_LABEL_OVERLAP: &str = "skos-label-overlap";
pub(crate) const SKOS_BROADER_CYCLE: &str = "skos-broader-cycle";
pub(crate) const SKOS_ORPHAN_CONCEPT: &str = "skos-orphan-concept";

/// The checks that are off until `lint.enable` lists them.
pub(crate) const OPT_IN: &[&str] = &[SKOS_BROADER_CYCLE, SKOS_ORPHAN_CONCEPT];

const SKOS: &str = "http://www.w3.org/2004/02/skos/core#";
const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";

/// The SKOS terms the checks read.
struct Vocab {
    rdf_type: Iri,
    concept: Iri,
    /// The three label properties, strongest first: a finding is reported
    /// on the weaker one of two that overlap.
    labels: [Iri; 3],
    broader: Iri,
    narrower: Iri,
    broader_transitive: Iri,
    narrower_transitive: Iri,
    top_concept_of: Iri,
    has_top_concept: Iri,
}

fn vocab() -> &'static Vocab {
    static V: OnceLock<Vocab> = OnceLock::new();
    V.get_or_init(|| {
        let skos = |l: &str| Iri::intern(&format!("{SKOS}{l}"));
        Vocab {
            rdf_type: Iri::intern(RDF_TYPE),
            concept: skos("Concept"),
            labels: [skos("prefLabel"), skos("altLabel"), skos("hiddenLabel")],
            broader: skos("broader"),
            narrower: skos("narrower"),
            broader_transitive: skos("broaderTransitive"),
            narrower_transitive: skos("narrowerTransitive"),
            top_concept_of: skos("topConceptOf"),
            has_top_concept: skos("hasTopConcept"),
        }
    })
}

/// The SKOS structure diagnostics of `a`.
pub(crate) fn diagnostics(a: &Analysis, k: &Knowledge, enc: Encoding) -> Vec<Diagnostic> {
    let v = vocab();
    // Nothing to read in a document that never names SKOS.
    let names_skos = |t: &crate::syntax::Triple| {
        (t.p == v.rdf_type && t.o == Node::Iri(v.concept))
            || v.labels.contains(&t.p)
            || is_hierarchy(v, t.p)
    };
    if !a.parsed.triples.iter().any(names_skos) {
        return Vec::new();
    }
    let mut c = Structure { a, names: None };
    let mut out = Vec::new();
    c.label_overlap(&mut out);
    c.broader_cycles(&mut out);
    c.orphans(k, &mut out);
    out.into_iter().map(|f| f.into_diagnostic(a, enc)).collect()
}

/// Whether `p` places a concept in a hierarchy or a scheme.
fn is_hierarchy(v: &Vocab, p: Iri) -> bool {
    [
        v.broader,
        v.narrower,
        v.broader_transitive,
        v.narrower_transitive,
        v.top_concept_of,
        v.has_top_concept,
    ]
    .contains(&p)
}

struct Structure<'a> {
    a: &'a Analysis,
    /// The prefixes messages write IRIs with, read on first use.
    names: Option<PrefixMap>,
}

impl Structure<'_> {
    /// `iri` as the document can write it: a prefixed name, else `<iri>`.
    fn name(&mut self, iri: &str) -> String {
        let a = self.a;
        let prefixes = self.names.get_or_insert_with(|| prefixes_of(a));
        shorten(iri, prefixes).unwrap_or_else(|| format!("<{iri}>"))
    }

    fn warning(span: Span, code: &str, message: String) -> Found {
        Found::new(span, DiagnosticSeverity::WARNING, code, message)
    }

    /// `skos-label-overlap`: one text, in one language, given to a concept
    /// as two of the three label properties. Reported on the weaker one.
    fn label_overlap(&mut self, out: &mut Vec<Found>) {
        let v = vocab();
        // (subject, language, text) -> the strongest property that gave it.
        let mut strongest: FxHashMap<(Iri, Option<Iri>, &str), usize> = FxHashMap::default();
        let mut given: Vec<(Iri, Option<Iri>, &str, usize, Span)> = Vec::new();
        for t in &self.a.parsed.triples {
            let Some(rank) = v.labels.iter().position(|p| *p == t.p) else {
                continue;
            };
            let (Node::Iri(s), Node::Literal { value, lang, .. }) = (&t.s, &t.o) else {
                continue;
            };
            let slot = strongest.entry((*s, *lang, value)).or_insert(rank);
            *slot = (*slot).min(rank);
            given.push((*s, *lang, value, rank, t.o_span));
        }
        let mut seen: FxHashSet<(Span, usize)> = FxHashSet::default();
        for (s, lang, value, rank, span) in given {
            let first = strongest[&(s, lang, value)];
            if rank == first || !seen.insert((span, rank)) {
                continue;
            }
            let (subject, weak, strong) = (
                self.name(&s),
                self.name(&v.labels[rank]),
                self.name(&v.labels[first]),
            );
            let message = format!("{subject} has \"{value}\" as both {strong} and {weak}");
            out.push(Self::warning(span, SKOS_LABEL_OVERLAP, message));
        }
    }

    /// `skos-broader-cycle`: a `skos:broader` (or `skos:narrower`, read the
    /// other way round) statement on a loop, so a concept is its own
    /// ancestor. Reported on every statement of the loop.
    fn broader_cycles(&mut self, out: &mut Vec<Found>) {
        let v = vocab();
        // child -> parent, with the statement that says it.
        let mut edges: Vec<(Iri, Iri, Span)> = Vec::new();
        for t in &self.a.parsed.triples {
            let Node::Iri(s) = &t.s else { continue };
            let Node::Iri(o) = &t.o else { continue };
            if t.p == v.broader || t.p == v.broader_transitive {
                edges.push((*s, *o, t.p_span));
            } else if t.p == v.narrower || t.p == v.narrower_transitive {
                edges.push((*o, *s, t.p_span));
            }
        }
        if edges.is_empty() {
            return;
        }
        let component = components(&edges);
        for (child, parent, span) in edges {
            if component[&child] != component[&parent] {
                continue;
            }
            let message = if child == parent {
                format!("{} is broader than itself", self.name(&child))
            } else {
                format!(
                    "{} and {} are each other's ancestors: skos:broader forms a cycle",
                    self.name(&child),
                    self.name(&parent)
                )
            };
            out.push(Self::warning(span, SKOS_BROADER_CYCLE, message));
        }
    }

    /// `skos-orphan-concept`: a concept typed `skos:Concept` here that no
    /// document of the workspace places in a hierarchy or a scheme.
    fn orphans(&mut self, k: &Knowledge, out: &mut Vec<Found>) {
        let v = vocab();
        let a = self.a;
        let spans: FxHashMap<Iri, Span> = a
            .parsed
            .refs
            .iter()
            .filter(|r| r.role == Role::Subject)
            .fold(FxHashMap::default(), |mut m, r| {
                m.entry(r.iri).or_insert(r.span);
                m
            });
        let mut seen: FxHashSet<Iri> = FxHashSet::default();
        for t in &a.parsed.triples {
            let Node::Iri(s) = &t.s else { continue };
            if t.p != v.rdf_type || t.o != Node::Iri(v.concept) || !seen.insert(*s) {
                continue;
            }
            let placed = |d: &Analysis| {
                d.parsed
                    .triples
                    .iter()
                    .any(|t| is_hierarchy(v, t.p) && (t.s == Node::Iri(*s) || t.o == Node::Iri(*s)))
            };
            if placed(a) || k.docs_referencing(s).any(|(_, _, d)| placed(d)) {
                continue;
            }
            let span = spans.get(s).copied().unwrap_or(t.p_span);
            let message = format!(
                "{} has no broader or narrower concept and is in no scheme as a top concept",
                self.name(s)
            );
            out.push(Self::warning(span, SKOS_ORPHAN_CONCEPT, message));
        }
    }
}

/// The strongly connected component of every node of `edges` (child to
/// parent): two nodes are in one when each reaches the other, so a
/// statement is on a loop when its two ends are. Iterative, as a chain of
/// a hundred thousand concepts must not overflow the stack.
fn components(edges: &[(Iri, Iri, Span)]) -> FxHashMap<Iri, usize> {
    let mut index: FxHashMap<Iri, usize> = FxHashMap::default();
    let mut nodes: Vec<Iri> = Vec::new();
    for (c, p, _) in edges {
        for n in [c, p] {
            index.entry(*n).or_insert_with(|| {
                nodes.push(*n);
                nodes.len() - 1
            });
        }
    }
    let mut next: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for (c, p, _) in edges {
        next[index[c]].push(index[p]);
    }
    let mut state = Tarjan {
        next: &next,
        order: vec![usize::MAX; nodes.len()],
        low: vec![0; nodes.len()],
        on_stack: vec![false; nodes.len()],
        stack: Vec::new(),
        found: vec![usize::MAX; nodes.len()],
        counter: 0,
        count: 0,
    };
    for n in 0..nodes.len() {
        if state.order[n] == usize::MAX {
            state.run(n);
        }
    }
    nodes
        .into_iter()
        .enumerate()
        .map(|(i, n)| (n, state.found[i]))
        .collect()
}

struct Tarjan<'a> {
    next: &'a [Vec<usize>],
    order: Vec<usize>,
    low: Vec<usize>,
    on_stack: Vec<bool>,
    stack: Vec<usize>,
    /// The component of each node, once its component is complete.
    found: Vec<usize>,
    counter: usize,
    count: usize,
}

impl Tarjan<'_> {
    fn run(&mut self, root: usize) {
        // (node, how many of its edges are done)
        let mut work = vec![(root, 0usize)];
        self.enter(root);
        while let Some(&(n, done)) = work.last() {
            if let Some(&m) = self.next[n].get(done) {
                work.last_mut().expect("just read").1 += 1;
                if self.order[m] == usize::MAX {
                    self.enter(m);
                    work.push((m, 0));
                } else if self.on_stack[m] {
                    self.low[n] = self.low[n].min(self.order[m]);
                }
                continue;
            }
            work.pop();
            if let Some(&(parent, _)) = work.last() {
                self.low[parent] = self.low[parent].min(self.low[n]);
            }
            if self.low[n] == self.order[n] {
                while let Some(m) = self.stack.pop() {
                    self.on_stack[m] = false;
                    self.found[m] = self.count;
                    if m == n {
                        break;
                    }
                }
                self.count += 1;
            }
        }
    }

    fn enter(&mut self, n: usize) {
        self.order[n] = self.counter;
        self.low[n] = self.counter;
        self.counter += 1;
        self.stack.push(n);
        self.on_stack[n] = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lsp_types::NumberOrString;
    use std::sync::Arc;

    const PREFIXES: &str = "@prefix skos: <http://www.w3.org/2004/02/skos/core#> .\n@prefix ex: <http://example.org/> .\n";

    /// The (code, text covered) of every SKOS structure finding of `body`.
    fn found(body: &str) -> Vec<(String, String)> {
        let text = format!("{PREFIXES}{body}");
        let a = Analysis::new("file:///x/a.ttl".to_string(), &text, Arc::default(), true);
        let k = Knowledge::default();
        let mut all: Vec<(String, String)> = diagnostics(&a, &k, Encoding::Utf16)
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

    #[test]
    fn a_text_that_is_pref_and_alt_label_is_reported_on_the_alt_label() {
        let text =
            format!("{PREFIXES}ex:a skos:prefLabel \"Pump\"@en ; skos:altLabel \"Pump\"@en .\n");
        let a = Analysis::new("file:///x/a.ttl".to_string(), &text, Arc::default(), true);
        let d = diagnostics(&a, &Knowledge::default(), Encoding::Utf16);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].severity, Some(DiagnosticSeverity::WARNING));
        // On the second text, the one after skos:altLabel.
        let altlabel = text.find("skos:altLabel").unwrap();
        let second = text[altlabel..].find("\"Pump\"").unwrap() + altlabel;
        assert_eq!(d[0].range.start.line, 2);
        assert_eq!(
            d[0].range.start.character as usize,
            second
                - text
                    .rfind('\n')
                    .map_or(0, |_| text[..second].rfind('\n').unwrap() + 1)
        );
        assert_eq!(
            d[0].message,
            "ex:a has \"Pump\" as both skos:prefLabel and skos:altLabel"
        );
    }

    #[test]
    fn alt_and_hidden_label_overlap_is_reported_on_the_hidden_one() {
        let f = found("ex:a skos:altLabel \"Pump\" ; skos:hiddenLabel \"Pump\" .\n");
        assert_eq!(
            f,
            [(SKOS_LABEL_OVERLAP.to_string(), "\"Pump\"".to_string())]
        );
    }

    #[test]
    fn labels_that_differ_in_text_language_or_concept_do_not_overlap() {
        assert!(
            codes("ex:a skos:prefLabel \"Pump\"@en ; skos:altLabel \"Pumps\"@en .\n").is_empty()
        );
        assert!(
            codes("ex:a skos:prefLabel \"Pump\"@en ; skos:altLabel \"Pump\"@fr .\n").is_empty()
        );
        assert!(
            codes("ex:a skos:prefLabel \"Pump\" .\nex:b skos:altLabel \"Pump\" .\n").is_empty()
        );
        assert!(codes("ex:a skos:altLabel \"Pump\", \"Pump\" .\n").is_empty());
    }

    #[test]
    fn a_broader_cycle_is_reported_on_each_statement_of_the_loop() {
        let f = found(
            "ex:a skos:broader ex:b .\nex:b skos:broader ex:c .\nex:c skos:broader ex:a .\nex:d skos:broader ex:a .\n",
        );
        assert_eq!(
            f,
            [
                (SKOS_BROADER_CYCLE.to_string(), "skos:broader".to_string()),
                (SKOS_BROADER_CYCLE.to_string(), "skos:broader".to_string()),
                (SKOS_BROADER_CYCLE.to_string(), "skos:broader".to_string()),
            ]
        );
    }

    #[test]
    fn narrower_closes_a_loop_the_other_way_round() {
        let f = codes("ex:a skos:broader ex:b .\nex:a skos:narrower ex:b .\n");
        assert_eq!(f, [SKOS_BROADER_CYCLE, SKOS_BROADER_CYCLE]);
    }

    #[test]
    fn a_concept_broader_than_itself_has_its_own_message() {
        let text = format!("{PREFIXES}ex:a skos:broader ex:a .\n");
        let a = Analysis::new("file:///x/a.ttl".to_string(), &text, Arc::default(), true);
        let d = diagnostics(&a, &Knowledge::default(), Encoding::Utf16);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].message, "ex:a is broader than itself");
    }

    #[test]
    fn a_tree_and_a_diamond_are_not_cycles() {
        assert!(codes("ex:a skos:broader ex:b, ex:c .\nex:b skos:broader ex:d .\nex:c skos:broader ex:d .\n").is_empty());
    }

    #[test]
    fn a_long_chain_does_not_overflow_the_stack() {
        let mut body = String::new();
        for i in 0..20_000 {
            body += &format!("ex:c{i} skos:broader ex:c{} .\n", i + 1);
        }
        assert!(codes(&body).is_empty());
        body += "ex:c20000 skos:broader ex:c0 .\n";
        assert_eq!(codes(&body).len(), 20_001);
    }

    #[test]
    fn a_concept_with_no_place_is_an_orphan_and_one_with_a_place_is_not() {
        let f = found(
            "ex:a a skos:Concept .\nex:b a skos:Concept ; skos:broader ex:c .\nex:c a skos:Concept ; skos:topConceptOf ex:s .\nex:d a skos:Concept .\nex:s skos:hasTopConcept ex:d .\nex:e a skos:Concept .\nex:f skos:narrower ex:e .\n",
        );
        assert_eq!(f, [(SKOS_ORPHAN_CONCEPT.to_string(), "ex:a".to_string())]);
    }

    #[test]
    fn something_that_is_not_a_concept_is_never_an_orphan() {
        assert!(codes("ex:a a skos:ConceptScheme .\nex:b skos:prefLabel \"B\" .\n").is_empty());
    }

    #[test]
    fn a_document_with_no_skos_gives_nothing() {
        assert!(codes("ex:a ex:p ex:b .\n").is_empty());
    }

    #[test]
    fn only_the_label_check_is_on_until_lint_enable_lists_the_others() {
        use crate::settings::Settings;
        let off = Settings::default();
        assert!(off.lint_on(SKOS_LABEL_OVERLAP));
        assert!(!off.lint_on(SKOS_BROADER_CYCLE));
        assert!(!off.lint_on(SKOS_ORPHAN_CONCEPT));
        let on = Settings {
            lint_enable: OPT_IN.iter().map(|c| c.to_string()).collect(),
            lint_ignore: vec![SKOS_LABEL_OVERLAP.to_string()],
            ..Settings::default()
        };
        assert!(on.lint_on(SKOS_BROADER_CYCLE));
        assert!(on.lint_on(SKOS_ORPHAN_CONCEPT));
        assert!(!on.lint_on(SKOS_LABEL_OVERLAP), "lint.ignore wins");
    }
}
