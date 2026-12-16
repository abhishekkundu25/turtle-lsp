//! SHACL shape lint: mistakes in the shapes themselves, found as you type
//! from the document's triples and the workspace knowledge index.
//!
//! Parameter scopes follow the SHACL Core syntax rules: node shapes cannot
//! have `sh:path`, `sh:minCount`, `sh:maxCount`, `sh:uniqueLang`,
//! `sh:lessThan`, `sh:lessThanOrEquals` or `sh:qualifiedValueShape`. The spec
//! restricts no parameter to node shapes (targets and `sh:closed` are allowed
//! on property shapes), so property shapes are only checked for `sh:path`.
//!
//! "Known nowhere" (classes, datatypes, shapes) is judged only for IRIs in an
//! own namespace of the workspace: an IRI from an ontology that is referenced
//! but not loaded stays quiet, and so does a well-known vocabulary, where
//! unknown-term already reports typos.

use crate::analysis::Analysis;
use crate::features::curation::prefixes_of;
use crate::features::hover::short;
use crate::knowledge::{DocId, Knowledge, namespace_of};
use crate::rdf::Graph;
use crate::shacl::{Shape, ShapeKind, Shapes, model, vocab};
use crate::syntax::{Iri, Node, PrefixMap, RDF, Span, Triple, XSD};
use crate::vocab::{TermKind, VOCABS};
use rustc_hash::{FxHashMap, FxHashSet};
use std::borrow::Cow;

mod sparql;

/// Codes that depend on the whole workspace (see [`super::diagnostics::needs_index`]).
pub(crate) const NEEDS_INDEX: &[&str] = &[
    // An IRI shape's sh:path may live in a file the index has not read yet.
    "shacl-missing-path",
    "shacl-misplaced",
    "shacl-unknown-class",
    "shacl-bad-datatype",
    "shacl-dangling-shape",
    // sh:prefixes may be declared in a file the index has not read yet.
    sparql::PREFIX,
];

pub(crate) struct Finding {
    pub(crate) span: Span,
    pub(crate) error: bool,
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

const RDF_DATATYPES: [&str; 5] = ["langString", "HTML", "XMLLiteral", "JSON", "dirLangString"];
/// Well-known classes that are often mistaken for datatypes.
const NOT_DATATYPES: [&str; 2] = [
    "http://www.w3.org/2000/01/rdf-schema#Literal",
    "http://www.w3.org/2000/01/rdf-schema#Resource",
];

/// Whether "described nowhere" means something for `iri`: its namespace is
/// one the workspace describes (see [`Knowledge::is_project_namespace`]), not
/// one it only references, such as an ontology that is not loaded. Never
/// a well-known vocabulary: unknown-term covers typos there.
fn judged(k: &Knowledge, iri: &str) -> bool {
    k.is_project_namespace(namespace_of(iri))
}

struct Ctx<'a> {
    a: &'a Analysis,
    k: &'a Knowledge,
    prefixes: Option<PrefixMap>,
    out: Vec<Finding>,
    /// The IRI subjects with `sh:path` of each document asked about: read
    /// once.
    with_path: FxHashMap<DocId, FxHashSet<Iri>>,
}

impl Ctx<'_> {
    /// An IRI shape whose `sh:path` some source states: for the validator,
    /// which reads them all, a property shape.
    fn path_elsewhere(&mut self, node: Option<Iri>) -> bool {
        let Some(iri) = node else {
            return false;
        };
        let path = vocab::get().path;
        self.k.descriptions(&iri).iter().any(|d| {
            let subjects = self.with_path.entry(d.doc).or_insert_with(|| {
                let with_path = d.analysis.parsed.triples.iter().filter(|t| t.p == path);
                with_path
                    .filter_map(|t| match &t.s {
                        Node::Iri(s) => Some(*s),
                        _ => None,
                    })
                    .collect()
            });
            subjects.contains(&iri)
        })
    }

    fn name(&mut self, iri: &str) -> String {
        let a = self.a;
        short(iri, self.prefixes.get_or_insert_with(|| prefixes_of(a)))
    }
    fn push(&mut self, span: Span, error: bool, code: &'static str, message: String) {
        self.out.push(Finding {
            span,
            error,
            code,
            message,
        });
    }
}

/// The triples the shape model reads: all of the document's. A triple with
/// an undeclared prefix ([`Triple::unresolved`]) still counts here, as the
/// author wrote it (`sh:path foaf:name` before `foaf:` is declared), while
/// [`Graph::new`] leaves it out of the graph that validation reads; such a
/// document's triples are copied with the flag cleared.
fn model_triples(triples: &[Triple]) -> Cow<'_, [Triple]> {
    if !triples.iter().any(|t| t.unresolved) {
        return Cow::Borrowed(triples);
    }
    Cow::Owned(
        triples
            .iter()
            .map(|t| Triple {
                unresolved: false,
                ..t.clone()
            })
            .collect(),
    )
}

/// Whether `triples` can hold a shape or a SHACL parameter: a predicate in
/// the SHACL namespace, or a type there.
fn mentions_shacl(triples: &[Triple]) -> bool {
    let rdf_type = vocab::get().rdf_type;
    let shacl = |i: &Iri| i.starts_with(crate::shacl::SH);
    triples
        .iter()
        .any(|t| shacl(&t.p) || matches!(&t.o, Node::Iri(o) if t.p == rdf_type && shacl(o)))
}

pub(crate) fn lint(a: &Analysis, k: &Knowledge) -> Vec<Finding> {
    let triples = &a.parsed.triples;
    if !mentions_shacl(triples) {
        return Vec::new();
    }
    let all = model_triples(triples);
    let g = Graph::new(&[&*all]);
    let shapes = Shapes::new(&g);
    if shapes.shapes.is_empty() && !triples.iter().any(|t| t.p.starts_with(crate::shacl::SH)) {
        return Vec::new();
    }
    // The document triple a graph triple number stands for.
    let doc = |n: u32| &triples[g.origin(n).1 as usize];
    let v = vocab::get();
    let mut cx = Ctx {
        a,
        k,
        prefixes: None,
        out: Vec::new(),
        with_path: FxHashMap::default(),
    };

    // Shape structure: missing paths and parameters a node shape cannot have.
    let node_only_not: [Iri; 6] = [
        v.min_count,
        v.max_count,
        v.unique_lang,
        v.less_than,
        v.less_than_or_equals,
        v.qualified_value_shape,
    ];
    for s in &shapes.shapes {
        if s.typed_node_shape
            && let Some((_, i)) = &s.path
        {
            cx.push(
                doc(*i).p_span,
                false,
                "shacl-misplaced",
                "A sh:NodeShape cannot have sh:path; make it a sh:PropertyShape".into(),
            );
        }
        match s.kind {
            ShapeKind::Property if s.path.is_none() && !cx.path_elsewhere(g.as_iri(s.node)) => {
                let span = shape_span(a, &g, s);
                cx.push(
                    span,
                    true,
                    "shacl-missing-path",
                    "Property shape has no sh:path".into(),
                );
            }
            // With its path in another file it is a property shape.
            ShapeKind::Node
                if (s.typed_node_shape || s.via_node || !s.targets.is_empty())
                    && !cx.path_elsewhere(g.as_iri(s.node)) =>
            {
                // Each copy written: removing one leaves the others.
                for (i, _) in g.out(s.node) {
                    let t = doc(i);
                    if node_only_not.contains(&t.p) {
                        let name = cx.name(&t.p);
                        cx.push(
                            t.p_span,
                            false,
                            "shacl-misplaced",
                            format!(
                                "{name} applies to property shapes only; this is a node shape (no sh:path)"
                            ),
                        );
                    }
                }
            }
            _ => {}
        }
    }

    // Parameter values.
    let mut class_known: FxHashMap<Iri, bool> = FxHashMap::default();
    // Per subject (an IRI or a blank node).
    let mut counts: FxHashMap<&Node, [Option<(i64, u32)>; 4]> = FxHashMap::default();
    let count_preds = [
        v.min_count,
        v.max_count,
        v.qualified_min_count,
        v.qualified_max_count,
    ];
    for (i, t) in triples.iter().enumerate() {
        if !t.p.starts_with(crate::shacl::SH) {
            continue;
        }
        if let Some(slot) = count_preds.iter().position(|&p| p == t.p) {
            if let (Node::Literal { value, .. }, Node::Iri(_) | Node::Blank(_)) = (&t.o, &t.s)
                && let Ok(n) = value.trim().trim_start_matches('+').parse::<i64>()
            {
                if n < 0 {
                    let name = cx.name(&t.p);
                    cx.push(
                        t.o_span,
                        true,
                        "shacl-count-conflict",
                        format!("{name} must not be negative"),
                    );
                }
                counts.entry(&t.s).or_default()[slot].get_or_insert((n, i as u32));
            }
            continue;
        }
        let Node::Iri(o) = &t.o else {
            // sh:and / sh:or / sh:xone members.
            if t.p == v.and || t.p == v.or || t.p == v.xone {
                let head = g.node(0, &t.o);
                for m in head.map(|h| model::list(&g, h)).unwrap_or_default() {
                    let mt = doc(m);
                    if let Node::Iri(o) = &mt.o {
                        dangling(&mut cx, *o, mt.o_span);
                    }
                }
            }
            continue;
        };
        let o = *o;
        if t.p == v.target_class || t.p == v.class {
            if !judged(k, &o) {
                continue;
            }
            let known = *class_known.entry(o).or_insert_with(|| is_known_class(k, o));
            if !known {
                let name = cx.name(&o);
                let pred = cx.name(&t.p);
                cx.push(
                    t.o_span,
                    false,
                    "shacl-unknown-class",
                    format!("{pred} {name}: no class by that name is known in the workspace"),
                );
            }
        } else if t.p == v.datatype {
            if !is_datatype(k, o) {
                let name = cx.name(&o);
                cx.push(
                    t.o_span,
                    false,
                    "shacl-bad-datatype",
                    format!(
                        "{name} is not an XSD or RDF datatype, nor declared as an rdfs:Datatype"
                    ),
                );
            }
        } else if t.p == v.node
            || t.p == v.property
            || t.p == v.qualified_value_shape
            || t.p == v.not
        {
            dangling(&mut cx, o, t.o_span);
        }
    }

    let mut conflicts: Vec<_> = counts.into_values().collect();
    conflicts.sort_by_key(|c| c.iter().flatten().map(|x| x.1).min());
    for c in conflicts {
        for (lo, hi) in [(0, 1), (2, 3)] {
            if let (Some((min, _)), Some((max, j))) = (c[lo], c[hi])
                && min > max
                && max >= 0
            {
                let t = &triples[j as usize];
                let (lo_name, hi_name) = (cx.name(&count_preds[lo]), cx.name(&t.p));
                cx.push(
                    t.o_span,
                    true,
                    "shacl-count-conflict",
                    format!("{hi_name} {max} is less than {lo_name} {min}"),
                );
            }
        }
    }

    sparql::lint(a, k, &mut cx.out);

    cx.out.sort_by_key(|f| (f.span.start, f.span.end));
    cx.out
}

/// Where to report a property shape: its subject when it has an IRI, the
/// opening `[` of an inline shape, else its type.
fn shape_span(a: &Analysis, g: &Graph, s: &Shape) -> Span {
    let triples = &a.parsed.triples;
    let doc = |n: u32| &triples[g.origin(n).1 as usize];
    if let Some(i) = g.as_iri(s.node)
        && let Some(span) = a.defs.get(&i).and_then(|d| d.first())
    {
        return *span;
    }
    if let Some(i) = s.via_property {
        let o = doc(i).o_span;
        return if a.text.as_bytes().get(o.start as usize) == Some(&b'[') {
            Span::new(o.start, o.start + 1)
        } else {
            o
        };
    }
    let own = || g.out(s.node).map(|(n, _)| doc(n));
    own()
        .find(|t| t.p == vocab::get().rdf_type)
        .or_else(|| own().next())
        .map_or_else(Span::default, |t| t.o_span)
}

/// Known as a class: typed as one (or a node shape, an implicit class
/// target), an end of an `rdfs:subClassOf` link, or with instances. A
/// sub-property link makes no class.
fn is_known_class(k: &Knowledge, iri: Iri) -> bool {
    let v = vocab::get();
    k.types(&iri)
        .iter()
        .any(|t| *t == v.rdfs_class || *t == v.owl_class || *t == v.node_shape)
        || k.in_class_hierarchy(&iri)
        || !k.instances(&iri).is_empty()
}

fn is_datatype(k: &Knowledge, iri: Iri) -> bool {
    if iri.starts_with(XSD) {
        return true;
    }
    if let Some(local) = iri.strip_prefix(RDF) {
        // Unknown rdf: terms are already reported as unknown-term.
        return RDF_DATATYPES.contains(&local)
            || VOCABS
                .lookup(&iri)
                .is_some_and(|(v, l)| v.term(l).is_none());
    }
    if let Some((voc, local)) = VOCABS.lookup(&iri) {
        return match voc.term(local) {
            None => true,
            Some(t) => t.kind == TermKind::Class && !NOT_DATATYPES.contains(&&*iri),
        };
    }
    !judged(k, &iri) || k.types(&iri).contains(&vocab::get().rdfs_datatype)
}

fn dangling(cx: &mut Ctx, iri: Iri, span: Span) {
    if !judged(cx.k, &iri) || cx.k.is_described(&iri) {
        return;
    }
    let name = cx.name(&iri);
    cx.push(
        span,
        false,
        "shacl-dangling-shape",
        format!("Shape {name} is not described anywhere in the workspace"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::knowledge::Source;
    use std::sync::Arc;

    /// A misplaced parameter written two times is marked at each copy:
    /// removing one leaves the other.
    #[test]
    fn a_misplaced_parameter_written_two_times_is_marked_twice() {
        let text = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n@prefix ex: <http://example.com/> .\n\
                    ex:S a sh:NodeShape ; sh:minCount 1 .\n\
                    ex:S sh:minCount 1 .\n";
        let a = Arc::new(Analysis::new(
            "file:///w/shapes.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            true,
        ));
        let mut k = Knowledge::default();
        k.set("file:///w/shapes.ttl", Source::Open, a.clone());
        let lines: Vec<usize> = lint(&a, &k)
            .into_iter()
            .filter(|f| f.code == "shacl-misplaced")
            .map(|f| text[..f.span.start as usize].lines().count())
            .collect();
        assert_eq!(lines, [3, 4]);
    }

    /// b2-T5-7: for each property shape without a path, every triple of
    /// each file that describes it was read, this file too: N shapes read
    /// N times N triples (8,000, 16,000 and 32,000 shapes: 41, 141 and
    /// 531 ms). Each file is read once: twice the shapes take at most 2.2
    /// times the time plus 5 ms, the best of three runs each.
    #[test]
    fn timing_the_shape_lint_reads_a_file_once_for_its_shapes() {
        let run = |n: usize| {
            let mut text = String::from(
                "@prefix sh: <http://www.w3.org/ns/shacl#> .\n@prefix ex: <http://example.com/> .\n",
            );
            for i in 0..n {
                text.push_str(&format!("ex:s{i} a sh:PropertyShape .\n"));
            }
            let a = Arc::new(Analysis::new(
                "file:///w/shapes.ttl".into(),
                &text,
                Arc::new(PrefixMap::default()),
                true,
            ));
            let mut k = Knowledge::default();
            k.set("file:///w/shapes.ttl", Source::Open, a.clone());
            let mut best = f64::MAX;
            for _ in 0..3 {
                let start = std::time::Instant::now();
                let found = lint(&a, &k);
                best = best.min(start.elapsed().as_secs_f64());
                assert_eq!(found.len(), n);
                assert!(found.iter().all(|f| f.code == "shacl-missing-path"));
            }
            best
        };
        let (small, large) = (run(8_000), run(16_000));
        assert!(
            large <= 2.2 * small + 0.005,
            "8,000 shapes {small:.4} s, 16,000 shapes {large:.4} s"
        );
    }

    /// The class of S7-7, the lint and the validator agree: the statements
    /// of each shape fixture, and of shapes written in two statements,
    /// split over two files in 40 ways. Where the lint calls a shape a node
    /// shape, the shape model of both files has no `sh:path` for it.
    #[test]
    fn a_node_shape_for_the_lint_has_no_path_for_the_validator() {
        const SPLIT: &str = "t10:PS sh:targetNode t10:x ; sh:minCount 1 .\n\
             t10:PS sh:path t10:name .\n\
             t10:NS a sh:NodeShape ; sh:maxCount 2 .\n\
             t10:NS sh:targetNode t10:y .\n\
             t10:VS sh:lessThan t10:q .\n\
             t10:Ref sh:node t10:VS .\n\
             t10:VS sh:path t10:p2 .\n\
             t10:Typed a sh:NodeShape ; sh:uniqueLang true .\n\
             t10:Typed sh:path t10:p3 .\n";
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("test/fixtures");
        let read = |f: &str| std::fs::read_to_string(root.join(f)).unwrap();
        let mut project = PrefixMap::default();
        let declared = read("project/prefixes.ttl");
        for p in crate::syntax::parse(
            &declared,
            &PrefixMap::default(),
            crate::syntax::Syntax::Turtle,
        )
        .prefixes
        {
            project.insert(p.name, p.iri.to_string());
        }
        let project = Arc::new(project);
        let analysis = |uri: &str, text: &str| {
            Arc::new(Analysis::new(uri.into(), text, project.clone(), true))
        };
        // xorshift64: the same splits on every run.
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        let mut coin = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state & 1 == 0
        };
        let (mut node_shapes, mut split_apart) = (0, 0);
        for fixture in [
            "shacl/vocab.ttl",
            "project/shapes/asset-shapes.ttl",
            "nested-prefixes/shapes/person-shape.ttl",
        ] {
            let text = format!(
                "@prefix sh: <http://www.w3.org/ns/shacl#> .\n@prefix t10: <http://example.com/t10/> .\n{}\n{SPLIT}",
                read(fixture)
            );
            let whole = analysis("file:///w/whole.ttl", &text);
            assert!(whole.parsed.errors.is_empty(), "{fixture}");
            let head: String = text
                .lines()
                .filter(|l| l.starts_with("@prefix"))
                .map(|l| format!("{l}\n"))
                .collect();
            let statements: Vec<&str> = whole
                .parsed
                .statements
                .iter()
                .map(|st| &text[st.span.start as usize..st.span.end as usize])
                .collect();
            for _ in 0..40 {
                let mut halves = [head.clone(), head.clone()];
                for st in &statements {
                    let half = &mut halves[usize::from(coin())];
                    half.push_str(st);
                    half.push_str(if st.ends_with('.') { "\n" } else { " .\n" });
                }
                let docs = [
                    analysis("file:///w/a.ttl", &halves[0]),
                    analysis("file:///w/b.ttl", &halves[1]),
                ];
                let mut k = Knowledge::default();
                for d in &docs {
                    assert!(
                        d.parsed.errors.is_empty(),
                        "{fixture}: {:?}",
                        d.parsed.errors
                    );
                    k.set(&d.uri, Source::Disk, d.clone());
                }
                let g = Graph::new(&[&docs[0].parsed.triples, &docs[1].parsed.triples]);
                let both = Shapes::new(&g);
                let has_path = |iri: Iri| {
                    let shape = g.iri(iri).and_then(|n| both.get(n));
                    shape.is_some_and(|s| s.path.is_some())
                };
                let ps = Iri::intern("http://example.com/t10/PS");
                let apart = docs.iter().all(|d| d.defs.contains_key(&ps));
                split_apart += usize::from(apart);
                for d in &docs {
                    for f in lint(d, &k) {
                        if f.code != "shacl-misplaced" || !f.message.contains("node shape") {
                            continue;
                        }
                        let stated = d.parsed.triples.iter().find(|t| t.p_span == f.span);
                        let Some(Node::Iri(subject)) = stated.map(|t| &t.s) else {
                            continue;
                        };
                        node_shapes += 1;
                        assert!(!has_path(*subject), "{fixture}: {subject}\n{}", d.text);
                    }
                }
            }
        }
        // Both happened: a node shape was marked, and a shape had its path
        // in the other file.
        assert!(
            node_shapes >= 40 && split_apart >= 20,
            "{node_shapes} {split_apart}"
        );
    }

    /// A path that contains itself expanded without end as the lint built
    /// the shape model, on the main thread. It is read as an invalid path,
    /// which validation reports on the `sh:path`; the lint has nothing to
    /// say about the shape.
    #[test]
    fn a_cyclic_path_is_read_at_once() {
        let text = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n@prefix ex: <http://example.com/> .\n\
                    ex:S sh:targetNode ex:x ; sh:property [ sh:path _:a ; sh:minCount 1 ] .\n\
                    _:a sh:alternativePath ( _:a _:a ) .\n";
        let a = Arc::new(Analysis::new(
            "file:///w/shapes.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            true,
        ));
        let mut k = Knowledge::default();
        k.set("file:///w/shapes.ttl", Source::Open, a.clone());
        let found: Vec<&str> = lint(&a, &k).iter().map(|f| f.code).collect();
        assert!(found.is_empty(), "{found:?}");
    }

    /// Triples with an undeclared prefix still count in the shape model, as
    /// they did when the lint read the parse directly: `nope:S` is a node
    /// shape, `sh:path nope:p` makes `ex:T` a property shape, and the list
    /// cell holding `nope:A` still leads to `ex:Gone`.
    #[test]
    fn undeclared_prefixes_still_count() {
        let text = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n@prefix ex: <http://example.com/> .\n\
                    nope:S a sh:NodeShape ; sh:minCount 1 ; sh:property [ sh:minCount 1 ] .\n\
                    ex:T a sh:NodeShape ; sh:path nope:p ; sh:minCount 1 .\n\
                    ex:U sh:or ( nope:A ex:Gone ) .\n\
                    ex:V sh:targetNode ex:U .\n";
        let a = Arc::new(Analysis::new(
            "file:///w/shapes.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            true,
        ));
        let mut k = Knowledge::default();
        k.set("file:///w/shapes.ttl", Source::Open, a.clone());
        let found: Vec<_> = lint(&a, &k)
            .into_iter()
            .map(|f| {
                (
                    f.code,
                    f.error,
                    &text[f.span.start as usize..f.span.end as usize],
                    f.message,
                )
            })
            .collect();
        assert_eq!(
            found,
            [
                (
                    "shacl-misplaced",
                    false,
                    "sh:minCount",
                    "sh:minCount applies to property shapes only; this is a node shape (no sh:path)"
                        .to_owned()
                ),
                (
                    "shacl-missing-path",
                    true,
                    "[",
                    "Property shape has no sh:path".to_owned()
                ),
                (
                    "shacl-misplaced",
                    false,
                    "sh:path",
                    "A sh:NodeShape cannot have sh:path; make it a sh:PropertyShape".to_owned()
                ),
                (
                    "shacl-dangling-shape",
                    false,
                    "ex:Gone",
                    "Shape ex:Gone is not described anywhere in the workspace".to_owned()
                ),
            ]
        );
    }

    /// B1/S7/B1-S7-8: a lint message in a JSON-LD shapes file names IRIs
    /// with the prefixes the file writes.
    #[test]
    fn a_jsonld_shapes_file_is_named_with_its_prefixes() {
        let text = r#"{
  "@context": { "sh": "http://www.w3.org/ns/shacl#", "ex": "http://example.org/",
    "rdfs": "http://www.w3.org/2000/01/rdf-schema#", "owl": "http://www.w3.org/2002/07/owl#",
    "sh:path": {"@type": "@id"}, "sh:targetClass": {"@type": "@id"},
    "sh:class": {"@type": "@id"}, "rdfs:subClassOf": {"@type": "@id"} },
  "@graph": [
    { "@id": "ex:C", "@type": "owl:Class", "rdfs:subClassOf": "ex:C" },
    { "@id": "ex:S", "@type": "sh:NodeShape", "sh:targetClass": "ex:C",
      "sh:property": { "sh:path": "ex:p", "sh:class": "ex:Missing" } },
    { "@id": "ex:a", "@type": "ex:C", "ex:p": {"@id": "ex:x"} }
  ]
}"#;
        let a = Arc::new(Analysis::new(
            "file:///w/shapes.jsonld".into(),
            text,
            Arc::new(PrefixMap::default()),
            true,
        ));
        let mut k = Knowledge::default();
        k.set("file:///w/shapes.jsonld", Source::Open, a.clone());
        let messages: Vec<String> = lint(&a, &k)
            .into_iter()
            .filter(|f| f.code == "shacl-unknown-class")
            .map(|f| f.message)
            .collect();
        assert!(
            !messages.is_empty()
                && messages
                    .iter()
                    .all(|m| m.contains("ex:Missing") && !m.contains('<')),
            "{messages:?}"
        );
    }

    /// `sh:class` and `sh:targetClass` name a class: a term in a
    /// sub-property link, at either end, is no class, and a term in a
    /// sub-class link, at either end, is one.
    #[test]
    fn a_sub_property_is_no_known_class() {
        let text = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
                    @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
                    @prefix ex: <http://example.com/> .\n\
                    ex:p rdfs:subPropertyOf ex:q .\n\
                    ex:Sub rdfs:subClassOf ex:Super .\n\
                    ex:S a sh:NodeShape ; sh:targetClass ex:p ;\n\
                      sh:property [ sh:path ex:p ; sh:class ex:q ] ,\n\
                        [ sh:path ex:p ; sh:class ex:Nothing ] ,\n\
                        [ sh:path ex:p ; sh:class ex:Sub ] ,\n\
                        [ sh:path ex:p ; sh:class ex:Super ] .\n";
        let a = Arc::new(Analysis::new(
            "file:///w/shapes.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            true,
        ));
        let mut k = Knowledge::default();
        k.set("file:///w/shapes.ttl", Source::Open, a.clone());
        let unknown: Vec<&str> = lint(&a, &k)
            .into_iter()
            .filter(|f| f.code == "shacl-unknown-class")
            .map(|f| &text[f.span.start as usize..f.span.end as usize])
            .collect();
        assert_eq!(unknown, ["ex:p", "ex:q", "ex:Nothing"]);
    }
}
