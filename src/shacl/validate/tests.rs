use super::meter::POLL_EVERY;
use super::scope::{READ_CAP, WALK_CAP};
use super::*;
use crate::syntax::{PrefixMap, Syntax, parse};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

/// The time since the first call, for the SPARQL time limit.
fn now() -> Duration {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    START.elapsed()
}

fn results(body: &str) -> usize {
    let p = parse(
        &format!(
            "@prefix sh: <http://www.w3.org/ns/shacl#> .\n@prefix ex: <http://example.com/> .\n@prefix owl: <http://www.w3.org/2002/07/owl#> .\n{body}"
        ),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    let g = Graph::new(&[&p.triples]);
    validate_report(&g, &|| false, None, |_| true, now)
        .unwrap()
        .results
        .len()
}

/// Finding the targets among a few nodes is the same as finding them in
/// the whole graph and keeping those nodes: for class targets (with
/// subclasses), the two `sh:targetSubjectsOf`/`ObjectsOf` forms and a
/// node target, with the graph read as an overlay over a shared base.
#[test]
fn targets_among_some_nodes_are_those_of_the_whole_graph_that_are_among_them() {
    let head = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n@prefix ex: <http://example.com/> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n";
    let mut shared = format!(
        "{head}ex:S1 sh:targetClass ex:C ; sh:property [ sh:path ex:name ; sh:minCount 1 ] .\n\
             ex:S2 sh:targetSubjectsOf ex:knows ; sh:property [ sh:path ex:age ; sh:minCount 1 ] .\n\
             ex:S3 sh:targetObjectsOf ex:knows ; sh:property [ sh:path ex:age ; sh:minCount 1 ] .\n\
             ex:S4 sh:targetNode ex:n0 , ex:n1 ; sh:property [ sh:path ex:id ; sh:minCount 1 ] .\n\
             ex:D rdfs:subClassOf ex:C .\n"
    );
    for i in 0..200 {
        let class = if i % 3 == 0 { "ex:D" } else { "ex:C" };
        shared.push_str(&format!(
            "ex:n{i} a {class} ; ex:knows ex:n{} .\n",
            (i + 1) % 200
        ));
    }
    let data = format!(
        "{head}ex:n3 ex:note 1 .\nex:n4 ex:knows ex:new .\nex:n6 a ex:C .\nex:fresh a ex:D ; ex:knows ex:n9 .\nex:other ex:p ex:n0 .\n"
    );
    let shared = parse(&shared, &PrefixMap::default(), Syntax::Turtle);
    let data = parse(&data, &PrefixMap::default(), Syntax::Turtle);
    let base = Arc::new(Graph::new(&[&shared.triples]));
    let over = Graph::overlay(&base, &data.triples);
    let mut mine: Vec<Id> = over.added().flat_map(|(_, t)| [t.s, t.o]).collect();
    mine.sort_unstable();
    mine.dedup();
    let describe = |g: &Graph, r: &Report| {
        let mut v: Vec<String> = r
            .results
            .iter()
            .map(|r| {
                format!(
                    "{:?} {:?} {:?} {}",
                    g.term(r.focus),
                    r.path,
                    r.value.map(|v| g.term(v)),
                    r.component
                )
            })
            .collect();
        v.sort();
        v
    };
    let mut whole = validate_report(&over, &|| false, None, |_| true, now).unwrap();
    whole
        .results
        .retain(|r| mine.binary_search(&r.focus).is_ok());
    let among = validate_report(&over, &|| false, Some(&mine), |_| true, now).unwrap();
    assert!(!whole.results.is_empty());
    assert_eq!(describe(&over, &whole), describe(&over, &among));
    assert_eq!(among.failures.len(), whole.failures.len());
    // More than the dataset's nodes: the shared ones are all of them.
    let all = validate_report(&over, &|| false, None, |_| true, now).unwrap();
    assert!(all.results.len() > among.results.len());
}

/// The public `among` is exact on a graph built whole (`Graph::new`, the one
/// a library caller can build): only those nodes are focus nodes, and the
/// class target looks only at them. 0.22.0 validated every focus node here.
#[test]
fn the_public_among_validates_exactly_those_nodes() {
    let mut text = format!(
        "{HEAD}ex:S sh:targetClass ex:P ; sh:property [ sh:path ex:p ; sh:class ex:C ] .\nex:b a ex:P ; ex:p ex:x .\n"
    );
    for i in 0..200 {
        text.push_str(&format!("ex:n{i} a ex:P ; ex:p ex:x .\n"));
    }
    let p = parse(&text, &PrefixMap::default(), Syntax::Turtle);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let g = Graph::new(&[&p.triples]);
    let id = |name: &str| {
        g.iri(Iri::intern(&format!("http://example.com/{name}")))
            .unwrap()
    };
    let (x, b) = (id("x"), id("b"));
    let focus = |r: &Report| r.results.iter().map(|r| r.focus).collect::<Vec<Id>>();
    // ex:x is no ex:P: no focus node, though ex:b's shape reads it.
    let exact = validate_report(&g, &|| false, Some(&[x]), |_| true, now).unwrap();
    assert!(exact.results.is_empty(), "{:?}", exact.results);
    // ex:b alone: its result, none of the 200 others', and one node looked at.
    let before = TARGETS_LOOKED_AT.with(|c| c.get());
    let only_b = validate_report(&g, &|| false, Some(&[b]), |_| true, now).unwrap();
    assert_eq!(TARGETS_LOOKED_AT.with(|c| c.get()) - before, 1);
    assert_eq!(focus(&only_b), [b]);
    assert!(only_b.reached_from.is_empty());
    // None: all 201.
    let all = validate_report(&g, &|| false, None, |_| true, now).unwrap();
    assert_eq!(all.results.len(), 201);
}

/// On a dataset read over a shared graph the public `among` stays exact too;
/// the dataset scope ([`validate_dataset`]) is the one that walks back from
/// `ex:x` to `ex:b`, whose `ex:p` value is not an `ex:C`.
#[test]
fn the_dataset_scope_is_not_the_public_among() {
    let shared = parse(
        &format!(
            "{HEAD}ex:S sh:targetClass ex:P ; sh:property [ sh:path ex:p ; sh:class ex:C ] .\nex:b a ex:P ; ex:p ex:x .\n"
        ),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    let data = parse(
        &format!("{HEAD}ex:x ex:note 1 ."),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    let base = Arc::new(Graph::new(&[&shared.triples]));
    let over = Graph::overlay(&base, &data.triples);
    let x = over.iri(Iri::intern("http://example.com/x")).unwrap();
    let b = over.iri(Iri::intern("http://example.com/b")).unwrap();
    let exact = validate_report(&over, &|| false, Some(&[x]), |_| true, now).unwrap();
    assert!(exact.results.is_empty(), "{:?}", exact.results);
    let dataset = validate_dataset(&over, None, &|| false, &[x], None, |_| true, now).unwrap();
    let focus: Vec<Id> = dataset.results.iter().map(|r| r.focus).collect();
    assert_eq!(focus, [b]);
}

/// A nested property shape reports on the value it reaches: with `among`
/// holding only the root's focus node, the result names its child, and it
/// is kept.
#[test]
fn a_nested_result_with_among_names_the_child() {
    let p = parse(
        &format!(
            "{HEAD}ex:S sh:targetNode ex:a ; sh:property [ sh:path ex:child ; sh:property [ sh:path ex:email ; sh:minCount 1 ] ] .\nex:a ex:child ex:b .\n"
        ),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let g = Graph::new(&[&p.triples]);
    let a = g.iri(Iri::intern("http://example.com/a")).unwrap();
    let b = g.iri(Iri::intern("http://example.com/b")).unwrap();
    let r = validate_report(&g, &|| false, Some(&[a]), |_| true, now).unwrap();
    let focus: Vec<Id> = r.results.iter().map(|r| r.focus).collect();
    assert_eq!(focus, [b]);
}

/// The results `dataset` adds to `shared` read as an overlay on it: as
/// found with the dataset's nodes as `among`, and as found validating the
/// whole overlay, each less the results of the shared graph alone.
fn dataset_results(shared: &str, dataset: &str) -> (Vec<String>, Vec<String>) {
    let shared = parse(
        &format!("{HEAD}{shared}"),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    let data = parse(
        &format!("{HEAD}{dataset}"),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    assert!(shared.errors.is_empty() && data.errors.is_empty());
    let base = Arc::new(Graph::new(&[&shared.triples]));
    let over = Graph::overlay(&base, &data.triples);
    let mut mine: Vec<Id> = over.added().flat_map(|(_, t)| [t.s, t.o]).collect();
    mine.sort_unstable();
    mine.dedup();
    let lines = |g: &Graph, among: Option<&[Id]>| -> Vec<String> {
        let r = match among {
            Some(among) => validate_dataset(g, None, &|| false, among, None, |_| true, now),
            None => validate_report(g, &|| false, None, |_| true, now),
        }
        .unwrap();
        let mut v: Vec<String> = r
            .results
            .iter()
            .map(|r| {
                format!(
                    "{:?} {:?} {:?} {}",
                    g.term(r.focus),
                    r.path,
                    r.value.map(|v| g.term(v)),
                    r.component
                )
            })
            .collect();
        v.sort();
        v
    };
    let before = lines(&base, None);
    let new = |all: Vec<String>| -> Vec<String> {
        all.into_iter().filter(|r| !before.contains(r)).collect()
    };
    (new(lines(&over, Some(&mine))), new(lines(&over, None)))
}

/// A7-2: whatever a shape reads, the results a dataset adds on shared
/// focus nodes are found among the dataset's nodes too.
#[test]
fn a_dataset_finds_the_results_it_adds_on_shared_nodes() {
    const SUB: &str = "<http://www.w3.org/2000/01/rdf-schema#subClassOf>";
    let team =
        "ex:alice ex:manager ex:bob .\nex:bob ex:manager ex:carol .\nex:alice a ex:Employee .\n";
    let cases = [
        // A sequence path.
        (
            "ex:S sh:targetNode ex:alice ; sh:property [ sh:path ( ex:manager ex:email ) ; sh:maxCount 0 ] .",
            "ex:bob ex:email \"b\" .",
        ),
        // An inverse step.
        (
            "ex:S sh:targetNode ex:bob ; sh:property [ sh:path ( [ sh:inversePath ex:manager ] ex:email ) ; sh:maxCount 0 ] .",
            "ex:alice ex:email \"a\" .",
        ),
        // A nested node shape.
        (
            "ex:S sh:targetNode ex:alice ; sh:property [ sh:path ex:manager ; sh:node ex:T ] .\nex:T sh:property [ sh:path ex:email ; sh:maxCount 0 ] .",
            "ex:bob ex:email \"b\" .",
        ),
        // A property shape in a property shape, two levels down.
        (
            "ex:S sh:targetNode ex:alice ; sh:property [ sh:path ex:manager ; sh:property [ sh:path ex:manager ; sh:property [ sh:path ex:email ; sh:maxCount 0 ] ] ] .",
            "ex:carol ex:email \"c\" .",
        ),
        // A value's type, read under sh:not.
        (
            "ex:S sh:targetNode ex:alice ; sh:property [ sh:path ex:manager ; sh:not [ sh:class ex:Temp ] ] .",
            "ex:bob a ex:Temp .",
        ),
        // A SPARQL constraint.
        (
            "ex:S sh:targetNode ex:alice ; sh:sparql [ sh:select \"SELECT $this WHERE { $this <http://example.com/manager>/<http://example.com/manager> ?m . ?m <http://example.com/email> ?e }\" ] .",
            "ex:carol ex:email \"c\" .",
        ),
        // A closure path.
        (
            "ex:S sh:targetNode ex:alice ; sh:property [ sh:path ( [ sh:oneOrMorePath ex:manager ] ex:email ) ; sh:maxCount 0 ] .",
            "ex:carol ex:email \"c\" .",
        ),
        // A shape the dataset adds.
        (
            "",
            "ex:S sh:targetClass ex:Employee ; sh:property [ sh:path ex:email ; sh:minCount 1 ] .",
        ),
        // A subclass the dataset adds, of a target class and of sh:class.
        (
            "ex:S sh:targetClass ex:Person ; sh:property [ sh:path ex:email ; sh:minCount 1 ] .",
            &format!("ex:Employee {SUB} ex:Person ."),
        ),
        (
            "ex:S sh:targetNode ex:alice ; sh:not [ sh:class ex:Person ] .",
            &format!("ex:Employee {SUB} ex:Person ."),
        ),
    ];
    for (shapes, dataset) in cases {
        let (among, all) = dataset_results(&format!("{shapes}\n{team}"), dataset);
        assert!(!all.is_empty(), "{shapes}");
        assert_eq!(among, all, "{shapes}");
    }
}

/// Past its cap the walk back from the dataset's nodes stops, and the
/// shape is validated on every focus node.
#[test]
fn a_walk_past_its_cap_validates_every_focus_node() {
    let mut shared = String::from(
        "ex:S sh:targetClass ex:P ; sh:property [ sh:path ( ex:manager ex:email ) ; sh:maxCount 0 ] .\n",
    );
    for i in 0..(WALK_CAP + 10) {
        shared.push_str(&format!("ex:e{i} a ex:P ; ex:manager ex:boss .\n"));
    }
    let (among, all) = dataset_results(&shared, "ex:boss ex:email \"b\" .");
    assert_eq!(all.len(), WALK_CAP + 10);
    assert_eq!(among, all);
}

/// A shared graph with `n` instances of `ex:C` and a shape whose
/// `sh:class ex:C` reads one step from its focus node, and a dataset that
/// mentions `ex:C`: the walk back from it reads `ex:C`'s `n` rows.
fn class_with_instances(n: usize) -> (crate::syntax::Parsed, crate::syntax::Parsed) {
    let mut shared = String::from(
        "ex:S sh:targetClass ex:P ; sh:property [ sh:path ex:p ; sh:class ex:C ] .\nex:a a ex:P ; ex:p ex:i0 .\n",
    );
    for i in 0..n {
        shared.push_str(&format!("ex:i{i} a ex:C .\n"));
    }
    let parsed = |text: &str| {
        let p = parse(
            &format!("{HEAD}{text}"),
            &PrefixMap::default(),
            Syntax::Turtle,
        );
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        p
    };
    (parsed(&shared), parsed("ex:C ex:note 1 ."))
}

/// The nodes `g`'s own triples mention.
fn mentioned(g: &Graph) -> Vec<Id> {
    let mut mine: Vec<Id> = g.added().flat_map(|(_, t)| [t.s, t.o]).collect();
    mine.sort_unstable();
    mine.dedup();
    mine
}

/// A dataset's results and failures as text, sorted.
fn described(g: &Graph, r: &Report) -> (Vec<String>, Vec<String>) {
    let name = |id: Id| format!("{:?}", g.term(id));
    let mut results: Vec<String> = r
        .results
        .iter()
        .map(|x| format!("{} {:?} {}", name(x.focus), x.value.map(name), x.component))
        .collect();
    results.sort();
    let mut failures: Vec<String> = r.failures.iter().map(|f| f.message.clone()).collect();
    failures.sort();
    (results, failures)
}

/// S7-12: a dataset's results with the shared graph's compiled shapes are
/// those of a compile of the shared graph and the dataset, whatever the
/// dataset adds. Each row but the first adds something that changes the
/// shapes: with the shared compile forced on it, its results differ.
#[test]
fn a_reused_compile_gives_the_results_of_a_full_compile() {
    const LIMIT: &str = "ex:Limit a sh:ConstraintComponent ; sh:parameter [ sh:path ex:limit ] ; sh:validator [ sh:ask \"ASK { FILTER ($value < $limit) }\" ] .\n";
    const K: &str = "ex:K a <http://www.w3.org/2000/01/rdf-schema#Class> ; sh:property [ sh:path ex:p ; sh:minCount 1 ] .\nex:x a ex:K .\n";
    let rows: Vec<(&str, String, String)> = vec![
        (
            "no shape triple",
            "ex:S sh:targetClass ex:C ; sh:property [ sh:path ex:p ; sh:minCount 1 ] .\n".into(),
            "ex:a a ex:C .".into(),
        ),
        ("a sh:NodeShape", K.into(), "ex:K a sh:NodeShape .".into()),
        (
            "a sh:ConstraintComponent",
            "ex:Limit sh:parameter [ sh:path ex:limit ] ; sh:validator [ sh:ask \"ASK { FILTER ($value < $limit) }\" ] .\nex:S sh:targetNode 5 ; ex:limit 3 .\n".into(),
            "ex:Limit a sh:ConstraintComponent .".into(),
        ),
        (
            "a subclass of sh:NodeShape",
            format!("ex:Kind <http://www.w3.org/2000/01/rdf-schema#subClassOf> sh:NodeShape .\n{K}"),
            "ex:K a ex:Kind .".into(),
        ),
        (
            "rdfs:subClassOf",
            format!("ex:K a ex:Kind .\n{K}"),
            "ex:Kind <http://www.w3.org/2000/01/rdf-schema#subClassOf> sh:NodeShape .".into(),
        ),
        (
            "a second parameter value",
            format!("{LIMIT}ex:S sh:targetNode 5 ; ex:limit 10 .\n"),
            "ex:S ex:limit 3 .".into(),
        ),
        (
            "a value of a shape without triples",
            format!("{LIMIT}ex:S sh:targetNode 5 ; sh:node ex:T .\n"),
            "ex:T ex:limit 3 .".into(),
        ),
        (
            "owl:imports of prefixes",
            "ex:S sh:targetNode ex:x ; sh:sparql [ sh:prefixes ex:P ; sh:select \"SELECT $this WHERE { $this foo:p ?o }\" ] .\nex:Q sh:declare [ sh:prefix \"foo\" ; sh:namespace \"http://example.com/\" ] .\nex:x ex:p 1 .\n".into(),
            "ex:P <http://www.w3.org/2002/07/owl#imports> ex:Q .".into(),
        ),
        (
            "an IRI list",
            "ex:S sh:targetNode ex:x ; sh:in ex:L .\n".into(),
            "ex:L <http://www.w3.org/1999/02/22-rdf-syntax-ns#first> ex:x ; <http://www.w3.org/1999/02/22-rdf-syntax-ns#rest> <http://www.w3.org/1999/02/22-rdf-syntax-ns#nil> .".into(),
        ),
    ];
    for (row, shared, data) in rows {
        let doc = |text: &str| {
            let p = parse(
                &format!("{HEAD}{text}"),
                &PrefixMap::default(),
                Syntax::Turtle,
            );
            assert!(p.errors.is_empty(), "{row}: {:?}", p.errors);
            p
        };
        let (shared, data) = (doc(&shared), doc(&data));
        let base = Arc::new(Graph::new(&[&shared.triples]));
        let over = Graph::overlay(&base, &data.triples);
        let among = mentioned(&over);
        let compiled = compile(&base);
        let reused = validate_dataset(
            &over,
            Some(&compiled),
            &|| false,
            &among,
            None,
            |_| true,
            now,
        )
        .unwrap();
        let full = validate_dataset(&over, None, &|| false, &among, None, |_| true, now).unwrap();
        assert_eq!(described(&over, &reused), described(&over, &full), "{row}");
        let stale = report_known(
            &over,
            &compiled,
            Arc::new(|| false),
            Focus::Dataset(Added::new(&over, &compiled, &among)),
            MIN_BATCH,
            Budget::default(),
            None,
            |_| true,
            now,
        )
        .unwrap();
        let changes = described(&over, &stale) != described(&over, &full);
        assert_eq!(
            changes,
            row != "no shape triple",
            "{row}: {:?}",
            described(&over, &full)
        );
    }
}

/// The walk back from a dataset's nodes polls the cancel check: a cancel
/// stops it within a poll's rows, not at the end of a node's rows.
#[test]
fn a_cancel_stops_the_walk_back_from_a_dataset() {
    let (shared, data) = class_with_instances(100_000);
    let base = Arc::new(Graph::new(&[&shared.triples]));
    let over = Graph::overlay(&base, &data.triples);
    ROWS_WALKED.set(0);
    let report = validate_dataset(
        &over,
        None,
        &|| true,
        &mentioned(&over),
        None,
        |_| true,
        now,
    );
    let read = ROWS_WALKED.get();
    assert!(read <= POLL_EVERY as usize, "{read} rows read");
    assert!(report.is_none());
}

/// Past the rows the walks of one dataset may read, the shape is validated
/// on every focus node: also the shared one the walk would not reach. A
/// second shape with a different path does not start another walk once
/// `READ_CAP` is reached.
#[test]
fn a_walk_past_its_rows_validates_every_focus_node() {
    let (mut shared, data) = class_with_instances(READ_CAP + 10);
    let extra = parse(
        &format!(
            "{HEAD}ex:S2 sh:targetClass ex:P ; sh:property ex:PS2 .\nex:PS2 sh:path ex:q ; sh:class ex:C .\nex:b a ex:P ; ex:p ex:nope .\n"
        ),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    shared.triples.extend(extra.triples);
    let base = Arc::new(Graph::new(&[&shared.triples]));
    let over = Graph::overlay(&base, &data.triples);
    ROWS_WALKED.set(0);
    let r = validate_dataset(
        &over,
        None,
        &|| false,
        &mentioned(&over),
        None,
        |_| true,
        now,
    )
    .unwrap();
    assert!(ROWS_WALKED.get() <= READ_CAP + 1, "{}", ROWS_WALKED.get());
    let focus: Vec<_> = r.results.iter().map(|r| over.term(r.focus)).collect();
    assert_eq!(
        focus,
        [over.term(over.iri(Iri::intern("http://example.com/b")).unwrap())]
    );
}

/// The walk back polls the cancel check per frontier node, not only per
/// row read: frontier nodes with no rows in the walked direction still
/// stop on cancel.
#[test]
fn a_cancel_stops_the_walk_on_rowless_frontier_nodes() {
    let n = POLL_EVERY as usize + 500;
    let mut shared = String::from(
        "ex:S sh:targetClass ex:P ; sh:property [ sh:path [ sh:inversePath ex:p ] ; sh:class ex:C ] .\n",
    );
    let mut data = String::new();
    for i in 0..n {
        shared.push_str(&format!("ex:tag ex:has ex:o{i} .\n"));
        data.push_str(&format!("ex:x ex:q ex:o{i} .\n"));
    }
    let parsed = |text: &str| {
        let p = parse(
            &format!("{HEAD}{text}"),
            &PrefixMap::default(),
            Syntax::Turtle,
        );
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        p
    };
    let shared = parsed(&shared);
    let data = parsed(&data);
    let base = Arc::new(Graph::new(&[&shared.triples]));
    let over = Graph::overlay(&base, &data.triples);
    ROWS_WALKED.set(0);
    let report = validate_dataset(
        &over,
        None,
        &|| true,
        &mentioned(&over),
        None,
        |_| true,
        now,
    );
    assert!(report.is_none());
    assert_eq!(ROWS_WALKED.get(), 0, "stopped before reaching ex:x's rows");
}

#[test]
fn owl_class_is_an_implicit_target() {
    assert_eq!(
        results(
            "ex:C a owl:Class , sh:NodeShape ; sh:property [ sh:path ex:p ; sh:minCount 1 ] .\nex:a a ex:C ."
        ),
        1
    );
}

const RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";

/// A4-02: a shape is a SHACL instance of `sh:NodeShape`, so typed with a
/// subclass of it too. ex:C was no shape at all.
#[test]
fn a_subclass_of_node_shape_is_an_implicit_class_target() {
    assert_eq!(
        results(&format!(
            "ex:Kind <{RDFS}subClassOf> sh:NodeShape .\nex:C a <{RDFS}Class> , ex:Kind ; sh:nodeKind sh:Literal .\nex:x a ex:C ."
        )),
        1
    );
}

/// S7-3: a class with a target of its own is no implicit class target
/// unless it is typed as a shape: only ex:bob is a focus node.
#[test]
fn an_untyped_class_with_a_target_has_no_implicit_class_target() {
    let (found, _) = named(
        "ex:Person a <http://www.w3.org/2002/07/owl#Class> ; sh:targetNode ex:bob ; sh:property [ sh:path ex:name ; sh:minCount 1 ] .\nex:bob ex:age 3 .\nex:alice a ex:Person .",
    );
    assert_eq!(found, ["bob None MinCountConstraintComponent"]);
}

/// The class of A4-02 and S7-3: a shape that is a class targets its
/// instances if and only if it is typed as a shape, directly or through
/// `rdfs:subClassOf`, of either shape class.
#[test]
fn the_implicit_class_target_needs_a_typed_shape_that_is_a_class() {
    let sub = format!("<{RDFS}subClassOf>");
    for (types, declared, implicit) in [
        ("sh:NodeShape", "", true),
        ("sh:PropertyShape", "", true),
        (
            "ex:Kind",
            "ex:Kind SUB ex:Mid . ex:Mid SUB sh:NodeShape .",
            true,
        ),
        ("ex:Kind", "ex:Kind SUB sh:PropertyShape .", true),
        // Not typed as a shape: a superclass of sh:NodeShape, nothing.
        ("ex:Kind", "sh:NodeShape SUB ex:Kind .", false),
        ("ex:Kind", "", false),
    ] {
        let declared = declared.replace("SUB", &sub);
        for (class, is_class) in [
            (format!("<{RDFS}Class>"), true),
            ("<http://www.w3.org/2002/07/owl#Class>".to_string(), true),
            ("ex:NoClass".to_string(), false),
        ] {
            // The explicit target keeps it a shape and a root in every row.
            let body = format!(
                "{declared}\nex:C a {types} , {class} ; sh:targetNode ex:t ; sh:path ex:p ; sh:minCount 1 .\nex:i a ex:C ."
            );
            let (found, failures) = named(&body);
            assert!(failures.is_empty(), "{failures:?}");
            let mut expected = vec!["t None MinCountConstraintComponent"];
            if implicit && is_class {
                expected.insert(0, "i None MinCountConstraintComponent");
            }
            assert_eq!(found, expected, "{body}");
        }
    }
}

#[test]
fn pattern_flags() {
    let t = |pattern: &str, flags: &str, value: &str| {
        results(&format!(
            "ex:S sh:targetNode {value} ; sh:pattern {pattern:?} ; sh:flags {flags:?} ."
        ))
    };
    assert_eq!(t("^a b$", "x", "\"ab\""), 0);
    assert_eq!(t("[ ]", "x", "\"a b\""), 0);
    assert_eq!(t("a.c", "q", "\"abc\""), 1);
    assert_eq!(t("a.c", "q", "\"a.c\""), 0);
    assert_eq!(t("^ABC$", "i", "\"abc\""), 0);
    // A pattern that does not compile is ignored.
    assert_eq!(t("(", "", "\"x\""), 0);
}

/// A1/S7/S7-8: a class subtraction, and `&&` in a class, read as XSD
/// reads them, not as the `regex` crate's set operators.
#[test]
fn xsd_class_subtraction_and_set_characters_read_as_xsd_reads_them() {
    let t = |pattern: &str, value: &str| {
        results(&format!(
            "ex:S sh:targetNode {value:?} ; sh:pattern {pattern:?} ."
        ))
    };
    assert_eq!(t("^[a-z-[aeiou]]+$", "abc"), 1);
    assert_eq!(t("^[a-z-[aeiou]]+$", "bcd"), 0);
    assert_eq!(t("^[a&&b]$", "&"), 0);
}

/// The class of A1/S7/S7-8: XSD character classes, each with a value it
/// matches and one it does not.
#[test]
fn xsd_character_classes_match_as_xsd_says() {
    // (pattern, flags, a match, not a match)
    let table = [
        ("^[a-z-[aeiou]]+$", "", "bcd", "abc"),
        ("^[a-z-[a-y-[e]]]+$", "", "ze", "zb"),
        ("^[\\p{L}-[a-z]]$", "", "Q", "q"),
        ("^[-a]+$", "", "-a-", "b"),
        ("^[a-]+$", "", "a-", "b"),
        ("^[a&&b]+$", "", "a&b", "c"),
        ("^[a&b]$", "", "&", "c"),
        ("^[a~~b]+$", "", "~a", "c"),
        ("^[+\\--]+$", "", "+-", "a"),
        // An escaped `-` starts a range: `-` to `9`.
        ("^[\\--9]$", "", "0", "a"),
        ("^[\\--9]+$", "", "-./", "a"),
        ("^[a-c-[b]]{2}$", "i", "AC", "ab"),
        ("^[a-z -[b]]+$", "x", "a c", "b"),
        ("^ [ab] + $", "x", "abab", "a b"),
        ("[a-z-[b]]", "q", "[a-z-[b]]", "a"),
    ];
    for (pattern, flags, yes, no) in table {
        let t = |value: &str| {
            results(&format!(
                "ex:S sh:targetNode {value:?} ; sh:pattern {pattern:?} ; sh:flags {flags:?} ."
            ))
        };
        assert_eq!((t(yes), t(no)), (0, 1), "{pattern} {flags}");
    }
}

#[test]
fn recursion_and_cancellation() {
    let body = "ex:S sh:targetNode ex:a ; sh:node ex:S ; sh:property [ sh:path ex:p ; sh:node ex:S ] .\nex:a ex:p ex:a .";
    assert_eq!(results(body), 0);
    let p = parse(
        &format!(
            "@prefix sh: <http://www.w3.org/ns/shacl#> .\n@prefix ex: <http://example.com/> .\n{body}"
        ),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    let g = Graph::new(&[&p.triples]);
    assert!(validate_report(&g, &|| true, None, |_| true, now).is_none());
}

const HEAD: &str =
    "@prefix sh: <http://www.w3.org/ns/shacl#> .\n@prefix ex: <http://example.com/> .\n";

/// The roots as the validator found them before it read the shape
/// model: the subjects of each target predicate, then of each shape
/// type, as the graph's lookups list them.
fn roots_by_lookup(g: &Graph) -> Vec<Id> {
    let v = vocab::get();
    let mut roots = Vec::new();
    for k in root_kinds() {
        if k == v.node_shape || k == v.property_shape {
            roots.extend(g.iri(k).into_iter().flat_map(|c| g.subjects(v.rdf_type, c)));
        } else {
            roots.extend(g.with_p(k).map(|t| t.s));
        }
    }
    dedup(&mut roots);
    roots
}

/// Validation visits the shapes in the order it did when it looked
/// them up in the graph: by target kind, then by the index order of
/// the triples, an overlay's own before the base's.
#[test]
fn roots_come_in_the_order_the_graph_lists_them() {
    let doc = |body: &str| {
        parse(
            &format!("{HEAD}{body}"),
            &PrefixMap::default(),
            Syntax::Turtle,
        )
    };
    let base = doc("ex:B a sh:PropertyShape ; sh:path ex:p .\n\
             ex:A sh:targetNode ex:x .\n\
             ex:C a sh:NodeShape ; sh:targetClass ex:K .\n\
             ex:D sh:target [ sh:select \"SELECT ?this {}\" ] ; sh:targetNode ex:y .\n\
             ex:A sh:targetClass ex:L .\n\
             ex:E sh:targetObjectsOf ex:p ; a sh:NodeShape .\n\
             ex:H a sh:targetClass , sh:PropertyShape .\n");
    let over = doc("ex:F sh:targetNode ex:z .\n\
             ex:A sh:targetSubjectsOf ex:q .\n\
             ex:G a sh:NodeShape .\n\
             ex:B sh:targetNode ex:w .\n");
    let order = |g: &Graph| {
        let model = Shapes::new(g);
        let found: Vec<Id> = roots(g, &model).iter().map(|s| s.node).collect();
        assert_eq!(found, roots_by_lookup(g));
        found.len()
    };
    assert_eq!(order(&Graph::new(&[&base.triples])), 6);
    assert_eq!(order(&Graph::new(&[&base.triples, &over.triples])), 8);
    let shared = Arc::new(Graph::new(&[&base.triples]));
    assert_eq!(order(&Graph::overlay(&shared, &over.triples)), 8);
}

fn report(
    body: &str,
    cancelled: impl Fn() -> bool + Send + Sync + Clone + 'static,
) -> Option<(usize, Vec<String>, usize)> {
    let p = parse(
        &format!("{HEAD}{body}"),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let g = Graph::new(&[&p.triples]);
    let r = validate_report(&g, &cancelled, None, |_| true, now)?;
    let messages = r
        .results
        .iter()
        .flat_map(|x| x.computed_messages.iter().map(|m| m.0.clone()))
        .collect();
    Some((r.results.len(), messages, r.failures.len()))
}

const RULE: &str = "ex:S sh:targetClass ex:C ; sh:sparql [ sh:message \"{$this} has {?value}\" ; sh:prefixes ex:P ; sh:select \"SELECT $this ?value WHERE { $this ex:p ?value . FILTER (?value > 1) }\" ] .\nex:P sh:declare [ sh:prefix \"ex\" ; sh:namespace \"http://example.com/\" ] .\n";

#[test]
fn sparql_constraint_with_message_template() {
    let (n, messages, failures) = report(
        &format!("{RULE}ex:a a ex:C ; ex:p 1 , 2 .\nex:b a ex:C ; ex:p 3 ."),
        &|| false,
    )
    .unwrap();
    assert_eq!((n, failures), (2, 0));
    assert!(
        messages.contains(&"http://example.com/a has 2".to_string()),
        "{messages:?}"
    );
}

/// S7-5: a SPARQL constraint without `sh:message` takes the shape's.
#[test]
fn a_sparql_constraint_without_a_message_uses_the_shapes() {
    let body = "ex:S sh:targetNode ex:x ; sh:message \"The shape's own message\" ; sh:sparql [ sh:select \"SELECT $this WHERE { $this <http://example.com/p> ?o }\" ] .\nex:x ex:p 1 .";
    let (n, messages, failures) = report(body, || false).unwrap();
    assert_eq!((n, failures), (1, 0));
    assert_eq!(messages, ["The shape's own message"]);
}

/// B1-S7-6: a component's own `sh:message` is used when its validator
/// has none.
#[test]
fn a_component_message_is_used_when_its_validator_has_none() {
    let body = "ex:MaxLen a sh:ConstraintComponent ; sh:message \"component message\" ; sh:parameter [ sh:path ex:maxLen ] ; sh:validator [ a sh:SPARQLAskValidator ; sh:ask \"ASK { FILTER (STRLEN(STR($value)) <= $maxLen) }\" ] .\nex:S sh:targetNode ex:a ; sh:property [ sh:path ex:name ; ex:maxLen 3 ] .\nex:a ex:name \"abcdefgh\" .";
    let (n, messages, failures) = report(body, || false).unwrap();
    assert_eq!((n, failures), (1, 0));
    assert_eq!(messages, ["component message"]);
}

/// Decision 10-A (SHACL 2.1.5, 5.1, 6.3): a result's messages are the
/// shape's, else the constraint's or the validator's, else the
/// component's; with none, there are none.
#[test]
fn result_messages_come_from_the_shape_then_the_validator_then_the_component() {
    let say = |on: bool, text: &str| {
        if on {
            format!(" sh:message \"{text}\" ;")
        } else {
            String::new()
        }
    };
    for bits in 0..8 {
        let (shape, validator, comp) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
        let body = format!(
            "ex:Odd a sh:ConstraintComponent ;{} sh:parameter [ sh:path ex:odd ] ; sh:validator [{} sh:ask \"ASK {{ FILTER ($odd != $value) }}\" ] .\nex:S sh:targetNode 1 ;{} ex:odd 1 .",
            say(comp, "component"),
            say(validator, "validator"),
            say(shape, "shape"),
        );
        let expected: Vec<&str> = [
            (shape, "shape"),
            (validator, "validator"),
            (comp, "component"),
        ]
        .into_iter()
        .find(|t| t.0)
        .map(|t| t.1)
        .into_iter()
        .collect();
        let (n, messages, failures) = report(&body, || false).unwrap();
        assert_eq!((n, failures), (1, 0), "{body}");
        assert_eq!(messages, expected, "{body}");
    }
    for bits in 0..4 {
        let (shape, constraint) = (bits & 1 != 0, bits & 2 != 0);
        let body = format!(
            "ex:S sh:targetNode ex:x ;{} sh:sparql [{} sh:select \"SELECT $this WHERE {{ }}\" ] .",
            say(shape, "shape"),
            say(constraint, "constraint"),
        );
        let expected: Vec<&str> = [(shape, "shape"), (constraint, "constraint")]
            .into_iter()
            .find(|t| t.0)
            .map(|t| t.1)
            .into_iter()
            .collect();
        let (n, messages, failures) = report(&body, || false).unwrap();
        assert_eq!((n, failures), (1, 0), "{body}");
        assert_eq!(messages, expected, "{body}");
    }
}

/// A1/S7/S7-4: `?PATH` is the path as `$PATH` is, and `$PATH` inside a
/// string of the query is text.
#[test]
fn path_variable_has_either_sigil_and_strings_keep_their_text() {
    let (n, messages, failures) = report(
        "ex:S sh:targetNode ex:a ; sh:property [ sh:path ex:p ; sh:sparql [ sh:message \"q {?value}\" ; sh:select \"SELECT $this ?value WHERE { $this ?PATH ?value . FILTER(?value > 1) }\" ] ] .\n\
         ex:a ex:p 1, 2 ; ex:other 3 .",
        &|| false,
    )
    .unwrap();
    assert_eq!((n, failures, messages), (1, 0, vec!["q 2".to_string()]));
    let (n, _, failures) = report(
        "ex:S sh:targetNode ex:x ; sh:property [ sh:path ex:p ; sh:sparql [ sh:select 'SELECT $this ?value WHERE { $this $PATH ?value . FILTER (?value = \"$PATH\") }' ] ] .\n\
         ex:x ex:p \"$PATH\" .",
        &|| false,
    )
    .unwrap();
    assert_eq!((n, failures), (1, 0));
    // A PATH outside the predicate position is the path's text there: the
    // query does not parse, a failure.
    let (n, _, failures) = report(
        "ex:S sh:targetNode ex:a ; sh:property [ sh:path ex:p ; sh:sparql [ sh:select \"SELECT $this ?PATH WHERE { $this ?PATH ?o }\" ] ] .\nex:a ex:p 1 .",
        &|| false,
    )
    .unwrap();
    assert_eq!((n, failures), (0, 1));
}

/// Issue #165: a SPARQL constraint reads the data graph as a set, so a
/// triple two documents have (or one has two times) counts once.
#[test]
fn a_sparql_constraint_counts_a_triple_two_documents_have_once() {
    let doc = |body: &str| {
        let p = parse(
            &format!("{HEAD}{body}"),
            &PrefixMap::default(),
            Syntax::Turtle,
        );
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        p
    };
    let shapes = doc(
        "ex:S sh:targetNode ex:a ; sh:sparql [ sh:select \"SELECT $this WHERE { $this <http://example.com/p> ?o } GROUP BY $this HAVING (COUNT(*) > 1)\" ] .",
    );
    let data = doc("ex:a ex:p ex:b .\nex:a ex:p ex:b .");
    let count = |docs: &[&[crate::syntax::Triple]]| {
        let g = Graph::new(docs);
        validate_report(&g, &|| false, None, |_| true, now)
            .unwrap()
            .results
            .len()
    };
    assert_eq!(count(&[&shapes.triples, &data.triples]), 0);
    assert_eq!(count(&[&shapes.triples, &data.triples, &data.triples]), 0);
    let two = doc("ex:a ex:p ex:b , ex:c .");
    assert_eq!(count(&[&shapes.triples, &two.triples]), 1);
}

/// The results of `shapes` over `data` read as two documents, the data
/// in both: their focus nodes, values and paths, one line each.
fn results_twice(shapes: &str, data: &str) -> Vec<String> {
    let doc = |body: &str| {
        let p = parse(
            &format!("{HEAD}{body}"),
            &PrefixMap::default(),
            Syntax::Turtle,
        );
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        p
    };
    let (s, d) = (doc(shapes), doc(data));
    let g = Graph::new(&[&s.triples, &d.triples, &d.triples]);
    let r = validate_report(&g, &|| false, None, |_| true, now).unwrap();
    let mut out: Vec<String> = r
        .results
        .iter()
        .map(|x| {
            format!(
                "{:?} {:?} {:?} {}",
                x.focus,
                x.value,
                x.path,
                x.messages.len()
            )
        })
        .collect();
    out.sort();
    out
}

/// A data triple two documents have is one value: `sh:equals`,
/// `sh:lessThan` and `sh:closed` give one result for it, and a message
/// two documents have is one message.
#[test]
fn a_triple_two_documents_have_gives_one_result() {
    let one = |shapes: &str, data: &str| {
        let r = results_twice(shapes, data);
        assert_eq!(r.len(), 1, "{shapes}\n{r:#?}");
        r
    };
    one(
        "ex:S sh:targetNode ex:a ; sh:property [ sh:path ex:p ; sh:equals ex:q ] .",
        "ex:a ex:q 0 .",
    );
    one(
        "ex:S sh:targetNode ex:a ; sh:property [ sh:path ex:p ; sh:lessThan ex:q ] .",
        "ex:a ex:p 1 ; ex:q 0 .",
    );
    one(
        "ex:S sh:targetNode ex:a ; sh:closed true ; sh:property [ sh:path ex:p ] .",
        "ex:a ex:p 1 ; ex:bad 0 .",
    );
    let r = one(
        "ex:S sh:targetNode ex:a ; sh:nodeKind sh:Literal ; sh:message \"bad\" .",
        "ex:S sh:message \"bad\" .",
    );
    assert!(r[0].ends_with(" 1"), "one message: {r:?}");
}

#[test]
fn deactivated_sparql_constraint() {
    let body = "ex:S sh:targetNode ex:a ; sh:sparql [ sh:deactivated true ; sh:select \"SELECT $this WHERE { }\" ] .";
    assert_eq!(report(body, || false).unwrap().0, 0);
}

#[test]
fn sparql_target() {
    let body = "ex:S sh:target [ a sh:SPARQLTarget ; sh:select \"SELECT ?this WHERE { ?this <http://example.com/p> 1 }\" ] ; sh:sparql [ sh:select \"SELECT $this WHERE { }\" ] .\nex:a ex:p 1 .\nex:b ex:p 2 .";
    assert_eq!(report(body, || false).unwrap().0, 1);
}

/// A4-01: a component with one parameter checks every value of it,
/// whatever their order.
#[test]
fn a_component_checks_every_value_of_its_parameter() {
    let limit = "ex:Limit a sh:ConstraintComponent ; sh:parameter [ sh:path ex:limit ] ; sh:validator [ a sh:SPARQLAskValidator ; sh:ask \"ASK { FILTER ($value < $limit) }\" ] .\n";
    for values in ["10, 3", "3, 10"] {
        let body = format!("{limit}ex:S sh:targetNode 5 ; ex:limit {values} .");
        assert_eq!(report(&body, || false).unwrap().0, 1, "{values}");
    }
}

/// A1/A4/A4-10: a SPARQL target row whose `?this` the data graph does not
/// hold is a failure, not a node dropped in silence; once the data holds
/// the node, it is validated.
#[test]
fn a_target_absent_from_the_data_is_not_dropped_silently() {
    let shape = "ex:S sh:target [ a sh:SPARQLTarget ; sh:select \"SELECT ?this WHERE { BIND(<urn:missing> AS ?this) }\" ] ; sh:nodeKind sh:Literal .\n";
    assert_eq!(counts(shape), (0, 1));
    assert_eq!(
        counts(&format!("{shape}<urn:x> <urn:p> <urn:missing> .")),
        (1, 0)
    );
}

/// A1/S7/S7-14: a `sh:target` whose node has no query of its own (a
/// SPARQL target type) is a failure on the `sh:target` triple.
#[test]
fn a_target_without_a_query_is_a_failure() {
    let body = "ex:TaggedTarget a sh:SPARQLTargetType ;\n  sh:parameter [ sh:path ex:tag ] ;\n  sh:select \"SELECT ?this WHERE { ?this <http://example.com/tagged> $tag }\" .\n\
        ex:S a sh:NodeShape ; sh:target [ a ex:TaggedTarget ; ex:tag true ] ;\n  sh:property [ sh:path ex:name ; sh:minCount 1 ] .\n\
        ex:d1 ex:tagged true .\n";
    let r = bounded(body, Budget::default(), || false).unwrap();
    assert_eq!(r.results.len(), 0);
    assert_eq!(r.failures.len(), 1, "{:?}", r.failures);
    let v = vocab::get();
    let p = parse(
        &format!("{HEAD}{body}"),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    let g = Graph::new(&[&p.triples]);
    let t = g.triple_at(r.failures[0].triple.expect("on a triple"));
    assert_eq!(t.p, v.target);
}

#[test]
fn malformed_and_forbidden_queries_are_failures() {
    for q in [
        "SELECT $this WHERE { $this undeclared:p ?o }",
        "SELECT $this WHERE { VALUES ?x { 1 } }",
    ] {
        let body = format!("ex:S sh:targetNode ex:a ; sh:sparql [ sh:select {q:?} ] .");
        assert_eq!(report(&body, || false).unwrap().2, 1, "{q}");
    }
}

/// The results and failures of `body`, with no budget or cancel stop.
fn counts(body: &str) -> (usize, usize) {
    let r = bounded(body, Budget::default(), || false).unwrap();
    (r.results.len(), r.failures.len())
}

/// Shapes `ex:I` whose check on `ex:x` has no answer: a `?failure` row, a
/// query that does not prepare, a run-time query error, an ill-formed
/// path and a pattern the regex engine does not take.
const UNKNOWN_SHAPES: [&str; 5] = [
    "ex:I sh:sparql [ sh:select \"SELECT $this ?failure WHERE { BIND(true AS ?failure) }\" ] .",
    "ex:I sh:sparql [ sh:select \"SELECT $this WHERE { $this undeclared:p ?o }\" ] .",
    "ex:I sh:sparql [ sh:select \"SELECT $this WHERE { BIND(<http://example.com/f>(1) AS ?x) FILTER (?x) }\" ] .",
    "ex:I sh:path ( ) ; sh:minCount 1 .",
    "ex:I sh:pattern \"^\\\\i$\" .",
];

/// A nested check that failed has no answer: `sh:not` over it reports
/// the failure, never a violation, and the unknown answer is not kept for
/// a second shape that asks again.
#[test]
fn a_failed_nested_check_is_unknown_not_conforming() {
    for inner in UNKNOWN_SHAPES {
        let body = format!("ex:S sh:targetNode ex:x ; sh:not ex:I .\n{inner}");
        assert_eq!(counts(&body), (0, 1), "{inner}");
        let twice = format!(
            "ex:S1 sh:targetNode ex:x ; sh:node ex:I .\nex:S2 sh:targetNode ex:x ; sh:not ex:I .\n{inner}"
        );
        assert_eq!(counts(&twice), (0, 1), "{inner}");
        // Two levels down, through a shape that is itself complete.
        let deep =
            format!("ex:S sh:targetNode ex:x ; sh:not ex:Mid .\nex:Mid sh:node ex:I .\n{inner}");
        assert_eq!(counts(&deep), (0, 1), "{inner}");
        let property = format!(
            "ex:S sh:targetNode ex:x ; sh:not ex:Mid .\nex:Mid sh:property [ sh:path ex:p ; sh:node ex:I ] .\nex:x ex:p ex:x .\n{inner}"
        );
        assert_eq!(counts(&property), (0, 1), "{inner}");
    }
}

/// A nested check that asks only whether there is a result does not stop
/// at a `?failure` row that leaves a second row unread: the shape's later
/// constraint still runs, and its violation is a known answer. (SPARQL
/// constraints run after the core ones, so the later one is SPARQL too.)
#[test]
fn a_failure_row_in_a_nested_check_does_not_hide_a_later_violation() {
    let inner = "ex:I sh:sparql [ sh:select \"SELECT $this ?failure WHERE { { BIND(true AS ?failure) } UNION { BIND(false AS ?failure) } } ORDER BY DESC(?failure)\" ] .\nex:I sh:sparql [ sh:select \"SELECT $this WHERE { }\" ] .";
    // The second constraint is violated, so ex:I is, and sh:node ex:I is.
    let body = format!("ex:S sh:targetNode ex:x ; sh:node ex:I .\n{inner}");
    assert_eq!(counts(&body), (1, 1));
}

/// A1/A4/A4-04: only the boolean true in `?failure` is a failure; a row
/// with any other `?failure` is a result.
#[test]
fn a_string_true_in_failure_is_a_result_not_a_failure() {
    let row = |failure: &str| {
        counts(&format!(
            "ex:S sh:targetNode ex:x ; sh:sparql [ sh:select 'SELECT $this ?failure WHERE {{ BIND({failure} AS ?failure) }}' ] ."
        ))
    };
    assert_eq!(row("\"true\""), (1, 0));
    // (binding, (results, failures))
    for (failure, expected) in [
        ("true", (0, 1)),
        ("\"true\"", (1, 0)),
        ("\"1\"^^<http://www.w3.org/2001/XMLSchema#boolean>", (0, 1)),
        (
            "\"true\"^^<http://www.w3.org/2001/XMLSchema#boolean>",
            (0, 1),
        ),
        ("false", (1, 0)),
        ("1", (1, 0)),
        ("<urn:true>", (1, 0)),
    ] {
        assert_eq!(row(failure), expected, "{failure}");
    }
}

/// A `?failure` row in a nested SPARQL check does not use up the sink's
/// room of 1: a violation row later in the same query is still read and
/// settles the verdict as Violates, matching a batched run.
#[test]
fn a_failure_row_in_a_nested_sparql_check_does_not_hide_its_own_violation() {
    let inner = "ex:I sh:sparql [ sh:select \"SELECT $this ?failure WHERE { { BIND(true AS ?failure) } UNION { BIND(false AS ?failure) } } ORDER BY DESC(?failure)\" ] .";
    let body = format!("ex:S sh:targetNode ex:x ; sh:node ex:I .\n{inner}");
    assert_eq!(counts(&body), (1, 1));
}

/// At the top level, a `?failure` row does not use up room in the result
/// budget: violations past the cap still fill the sink and set `capped`.
#[test]
fn a_failure_row_in_a_top_level_sparql_check_does_not_hide_the_cap() {
    let body = "\
ex:S sh:targetNode ex:x ; sh:sparql [ sh:select \"SELECT $this ?value ?failure WHERE { { BIND(true AS ?failure) } UNION { $this <http://example.com/p> ?value . BIND(false AS ?failure) } } ORDER BY DESC(?failure)\" ] .
ex:x ex:p ex:v1 , ex:v2 , ex:v3 , ex:v4 .
";
    let budget = Budget {
        results: 3,
        ..Budget::default()
    };
    let r = bounded(body, budget, || false).unwrap();
    assert_eq!((r.results.len(), r.capped, r.failures.len()), (3, true, 1));
    // Exactly 3 violations after a `?failure` row: all kept, not capped.
    let exact = "\
ex:S sh:targetNode ex:x ; sh:sparql [ sh:select \"SELECT $this ?value ?failure WHERE { { BIND(true AS ?failure) } UNION { $this <http://example.com/p> ?value . BIND(false AS ?failure) } } ORDER BY DESC(?failure)\" ] .
ex:x ex:p ex:v1 , ex:v2 , ex:v3 .
";
    let r = bounded(exact, budget, || false).unwrap();
    assert_eq!((r.results.len(), r.capped, r.failures.len()), (3, false, 1));
}

/// Known results from the shared graph do not use up a dataset's SPARQL
/// row room: new violations in the dataset past them are kept, and still
/// cap once new violations exceed the limit.
#[test]
fn known_sparql_results_do_not_use_up_a_datasets_row_room() {
    let shared = parse(
        &format!(
            "{HEAD}ex:S a sh:NodeShape ; sh:targetNode ex:a ; sh:sparql [ sh:select \"SELECT $this ?value WHERE {{ $this <http://example.com/p> ?value }} ORDER BY ?value\" ] .\nex:a ex:p ex:v1 , ex:v2 , ex:v3 .\n"
        ),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    assert!(shared.errors.is_empty(), "{:?}", shared.errors);
    let data = parse(
        &format!("{HEAD}ex:a ex:p ex:v4 , ex:v5 .\n"),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    assert!(data.errors.is_empty(), "{:?}", data.errors);
    let base = Arc::new(Graph::new(&[&shared.triples]));
    let over = Graph::overlay(&base, &data.triples);
    RESULT_CAP.set(Some(3));
    let base_report = validate_report(&base, &|| false, None, |_| true, now).unwrap();
    assert_eq!((base_report.results.len(), base_report.capped), (3, false));
    let known_values: FxHashSet<Option<Id>> = base_report.results.iter().map(|r| r.value).collect();
    let known = |r: &ValidationResult| known_values.contains(&r.value);
    let ds = validate_dataset(
        &over,
        None,
        &|| false,
        &mentioned(&over),
        Some(&known),
        |_| true,
        now,
    )
    .unwrap();
    // Past the cap on new violations, `capped` is set.
    let more_data = parse(
        &format!("{HEAD}ex:a ex:p ex:v4 , ex:v5 , ex:v6 , ex:v7 .\n"),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    assert!(more_data.errors.is_empty(), "{:?}", more_data.errors);
    let over_more = Graph::overlay(&base, &more_data.triples);
    let ds_capped = validate_dataset(
        &over_more,
        None,
        &|| false,
        &mentioned(&over_more),
        Some(&known),
        |_| true,
        now,
    )
    .unwrap();
    RESULT_CAP.set(None);
    assert!(!ds.capped);
    let mut got: Vec<_> = ds
        .results
        .iter()
        .map(|r| over.as_iri(r.value.unwrap()).unwrap().as_str())
        .collect();
    got.sort_unstable();
    assert_eq!(got, ["http://example.com/v4", "http://example.com/v5"]);
    assert_eq!((ds_capped.results.len(), ds_capped.capped), (3, true));
}

/// A SPARQL query that yields only skipped (`?failure`) rows spends steps
/// and stops at the step budget rather than reading without limit.
#[test]
fn skipped_sparql_rows_spend_steps() {
    let mut body = String::from(
        "ex:S sh:targetNode ex:x ; sh:sparql [ sh:select \"SELECT $this (true AS ?failure) WHERE { $this <http://example.com/p> ?v }\" ] .\n",
    );
    for i in 0..500 {
        body.push_str(&format!("ex:x ex:p {i} .\n"));
    }
    let budget = Budget {
        steps: 50,
        results: 3,
        ..Budget::default()
    };
    let r = bounded(&body, budget, || false).unwrap();
    assert!(cut_by_steps(&r), "{:?}", r.failures);
}

/// The logical constraints read an unknown answer three ways: it settles
/// nothing alone, but a known member can settle them.
#[test]
fn logical_constraints_use_three_valued_logic() {
    let [inner, ..] = UNKNOWN_SHAPES;
    // ex:T conforms, ex:F does not.
    let shapes = format!("ex:T sh:nodeKind sh:IRI .\nex:F sh:nodeKind sh:Literal .\n{inner}\n");
    let on_x =
        |constraint: &str| counts(&format!("{shapes}ex:S sh:targetNode ex:x ; {constraint} ."));
    for (constraint, results) in [
        ("sh:node ex:I", 0),
        ("sh:and ( ex:I ex:T )", 0),
        ("sh:and ( ex:I ex:F )", 1),
        ("sh:or ( ex:I ex:F )", 0),
        ("sh:or ( ex:I ex:T )", 0),
        ("sh:xone ( ex:I ex:T )", 0),
        ("sh:xone ( ex:I ex:T ex:T )", 1),
        ("sh:not ex:I", 0),
    ] {
        assert_eq!(on_x(constraint), (results, 1), "{constraint}");
    }
    // A settled answer is known: sh:not over it is a true violation.
    assert_eq!(on_x("sh:not [ sh:or ( ex:I ex:T ) ]"), (1, 1));
    assert_eq!(on_x("sh:not [ sh:and ( ex:I ex:F ) ]"), (0, 1));
    // Qualified counts: ex:x has three values; one is unknown.
    let qualified = |count: &str| {
        counts(&format!(
            "{shapes}ex:V sh:or ( [ sh:hasValue ex:a ] [ sh:hasValue ex:b ] [ sh:and ( [ sh:hasValue ex:c ] ex:I ) ] ) .\nex:S sh:targetNode ex:x ; sh:property [ sh:path ex:p ; sh:qualifiedValueShape ex:V ; {count} ] .\nex:x ex:p ex:a , ex:b , ex:c ."
        ))
    };
    for (count, results) in [
        ("sh:qualifiedMinCount 2", 0),
        ("sh:qualifiedMinCount 3", 0),
        ("sh:qualifiedMinCount 4", 1),
        ("sh:qualifiedMaxCount 3", 0),
        ("sh:qualifiedMaxCount 2", 0),
        ("sh:qualifiedMaxCount 1", 1),
    ] {
        assert_eq!(qualified(count), (results, 1), "{count}");
    }
}

/// B1-S7-2: a list parameter whose value is not an RDF list was read as
/// the empty list, so every value was a violation. It is a failure on the
/// parameter's triple (`sh:in "a" , "b"` is two parameters). The empty
/// list is a list.
#[test]
fn a_list_parameter_that_is_not_a_list_is_a_failure() {
    assert_eq!(
        found(
            "ex:S sh:targetNode ex:a ; sh:property [ sh:path ex:lang ; sh:languageIn \"en\" ] , [ sh:path ex:in ; sh:in \"a\" , \"b\" ] , [ sh:path ex:or ; sh:or ex:A ] .\nex:A sh:nodeKind sh:IRI .\nex:a ex:lang \"hello\"@en ; ex:in \"a\" ; ex:or ex:x ."
        ),
        (0, vec![FailureKind::Constraint; 4])
    );
    // A list that does not end, and one that goes round.
    const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
    for open in [
        format!("_:l <{RDF}first> 1 ."),
        format!("_:l <{RDF}first> 1 ; <{RDF}rest> _:l ."),
    ] {
        assert_eq!(
            found(&format!(
                "ex:S sh:targetNode ex:a ; sh:property [ sh:path ex:p ; sh:in _:l ] .\nex:a ex:p 1 .\n{open}"
            )),
            (0, vec![FailureKind::Constraint]),
            "{open}"
        );
    }
    assert_eq!(
        found(
            "ex:S sh:targetNode ex:a ; sh:property [ sh:path ex:p ; sh:in ( ) ] .\nex:a ex:p 1 , 2 ."
        ),
        (2, vec![])
    );
    // sh:ignoredProperties that is no list allowed nothing: rdf:type was
    // a violation of sh:closed.
    assert_eq!(
        found(&format!(
            "ex:S sh:targetNode ex:a ; sh:closed true ; sh:ignoredProperties <{RDF}type> .\nex:a a ex:T ."
        )),
        (0, vec![FailureKind::Constraint])
    );
}

/// A7-8: a pattern the regex engine does not take is a failure, not a
/// check left out.
#[test]
fn a_pattern_that_does_not_compile_is_a_failure() {
    let r = bounded(
        "ex:S sh:targetNode ex:x ; sh:pattern \"^\\\\i$\" ; sh:nodeKind sh:Literal .",
        Budget::default(),
        || false,
    )
    .unwrap();
    // The other constraints still run.
    assert_eq!(r.results.len(), 1, "{:?}", r.results);
    assert_eq!(r.failures.len(), 1, "{:?}", r.failures);
    assert_eq!(r.failures[0].kind, FailureKind::Constraint);
    assert!(r.failures[0].triple.is_some());
}

/// S7-2: a Core component that the graph declares again with a validator
/// (as `shacl.ttl` with DASH does) is checked once, by the validator's own
/// code.
#[test]
fn a_core_component_declared_with_a_validator_reports_once() {
    let body = "sh:ClassConstraintComponent a sh:ConstraintComponent ; sh:parameter sh:ClassConstraintComponent-class ; sh:validator ex:hasClass .\nsh:ClassConstraintComponent-class sh:path sh:class .\nex:hasClass a sh:SPARQLAskValidator ; sh:message \"Value does not have class {$class}\" ; sh:ask \"ASK { $value <http://www.w3.org/1999/02/22-rdf-syntax-ns#type>/<http://www.w3.org/2000/01/rdf-schema#subClassOf>* $class }\" .\nex:S a sh:NodeShape ; sh:targetNode ex:x ; sh:property [ sh:path ex:p ; sh:class ex:C ] .\nex:x ex:p ex:y .";
    let (n, messages, failures) = report(body, || false).unwrap();
    assert_eq!((n, failures), (1, 0), "{messages:?}");
}

/// The results of `body`, and the kind of each failure.
fn found(body: &str) -> (usize, Vec<FailureKind>) {
    let r = bounded(body, Budget::default(), || false).unwrap();
    (r.results.len(), r.failures.iter().map(|f| f.kind).collect())
}

/// A4-11: a count is an `xsd:integer`. `-0` is zero and a count past
/// `u64::MAX` is more than any number of values; neither turns the
/// constraint off. One that is no integer, or negative, is a failure on
/// its triple.
#[test]
fn counts_are_read_as_xsd_integers() {
    let on_p = |count: &str| {
        found(&format!(
            "ex:S sh:targetNode ex:x ; sh:path ex:p ; {count} .\nex:x ex:p 1 ."
        ))
    };
    assert_eq!(on_p("sh:maxCount -0"), (1, vec![]));
    assert_eq!(on_p("sh:maxCount +1"), (0, vec![]));
    assert_eq!(on_p("sh:minCount 18446744073709551616"), (1, vec![]));
    // Past i128 too.
    assert_eq!(
        on_p("sh:minCount 1000000000000000000000000000000000000000000"),
        (1, vec![])
    );
    for not_a_count in [
        "sh:maxCount 1.0",
        "sh:minCount -1",
        "sh:minCount \"many\"",
        "sh:maxLength 1e0",
        "sh:qualifiedValueShape [ sh:nodeKind sh:IRI ] ; sh:qualifiedMinCount 1.5",
    ] {
        assert_eq!(
            on_p(not_a_count),
            (0, vec![FailureKind::Constraint]),
            "{not_a_count}"
        );
    }
    let r = bounded(
        "ex:S sh:targetNode ex:x ; sh:path ex:p ; sh:maxCount 1.0 .",
        Budget::default(),
        || false,
    )
    .unwrap();
    assert!(r.failures[0].triple.is_some());
    assert!(
        r.failures[0].message.starts_with("sh:maxCount "),
        "{}",
        r.failures[0].message
    );
}

/// B1-S7-3: a parameter whose value is of the wrong kind is a failure on
/// its triple; the constraint did vanish without a word.
#[test]
fn a_parameter_of_the_wrong_kind_is_a_failure() {
    let wrong = [
        "sh:nodeKind sh:NodeShape",
        "sh:datatype \"xsd:integer\"",
        "sh:equals \"ex:q\"",
        "sh:lessThan \"ex:q\"",
        "sh:uniqueLang \"true\"",
        "sh:minLength \"five\"",
        "sh:closed \"true\"",
        // Neon review item 7: list members and the qualified parameters.
        "sh:and ( \"bad\" )",
        "sh:or ( ex:T \"bad\" )",
        "sh:xone ( \"bad\" )",
        "sh:qualifiedValueShape \"bad\" ; sh:qualifiedMinCount 1",
        "sh:qualifiedValueShape ex:T ; sh:qualifiedMinCount 0 ; sh:qualifiedValueShapesDisjoint \"true\"",
    ];
    let shapes: Vec<String> = wrong
        .iter()
        .enumerate()
        .map(|(i, w)| format!("[ sh:path ex:p{i} ; {w} ]"))
        .collect();
    let body = format!(
        "ex:S sh:targetNode ex:a ; sh:property {} .\nex:a ex:p0 1 .",
        shapes.join(" , ")
    );
    assert_eq!(found(&body), (0, vec![FailureKind::Constraint; 12]));
    // "Nothing to check" is not a failure.
    assert_eq!(
        found(
            "ex:S sh:targetNode ex:a ; sh:closed false ; sh:property [ sh:path ex:p ; sh:uniqueLang false ] .\nex:a ex:p 1 ; ex:q 2 ."
        ),
        (0, vec![])
    );
}

/// A value of the wrong kind for parameter `p`: `None` where every term
/// is a value. A new parameter does not compile until it has a row here.
fn wrong_kind(p: Param) -> Option<&'static str> {
    use Param::*;
    match p {
        Class | Datatype | Equals | Disjoint | LessThan | LessThanOrEquals => Some("\"ex:q\""),
        NodeKind => Some("sh:NodeShape"),
        MinCount | MaxCount | MinLength | MaxLength => Some("1.5"),
        MinExclusive | MinInclusive | MaxExclusive | MaxInclusive | Pattern => Some("ex:v"),
        LanguageIn | And | Or | Xone | In => Some("ex:v"),
        UniqueLang | Closed => Some("\"true\""),
        Not | Node | Property => Some("\"ex:T\""),
        HasValue => None,
    }
}

/// `p`'s form of path, written so that it is no path. A new form does not
/// compile until it has a row here.
fn malformed_path(p: &Path) -> &'static str {
    match p {
        Path::Predicate(_) => "\"p\"",
        Path::Inverse(_) => "[ sh:inversePath \"p\" ]",
        Path::Sequence(_) => "( ex:p )",
        Path::Alternative(_) => "[ sh:alternativePath ex:p ]",
        Path::ZeroOrMore(_) => "[ sh:zeroOrMorePath ( ) ]",
        Path::OneOrMore(_) => "[ sh:oneOrMorePath 1 ]",
        Path::ZeroOrOne(_) => "[ sh:zeroOrOnePath [ ] ]",
        Path::Invalid => "[ sh:inversePath ex:p ; sh:zeroOrOnePath ex:p ]",
    }
}

/// The class of A4-11, B1-S7-2, B1-S7-3 and A4-03: every Core parameter
/// and every form of path, with a value it cannot have, is one failure and
/// no result. None is dropped, and none is read as another constraint.
#[test]
fn malformed_shape_parameters_are_failures_not_results() {
    const DATA: &str = "ex:a ex:p 1 , \"x\"@en , \"y\"@en , ex:b ; ex:q 0 .";
    let on_p = |param: &str| {
        found(&format!(
            "ex:S sh:targetNode ex:a ; sh:property [ sh:path ex:p ; {param} ] .\n{DATA}"
        ))
    };
    for (name, param) in vocab::PARAMS {
        match wrong_kind(param) {
            Some(wrong) => assert_eq!(
                on_p(&format!("sh:{name} {wrong}")),
                (0, vec![FailureKind::Constraint]),
                "sh:{name} {wrong}"
            ),
            None => {
                for any in ["ex:b", "1", "[ ]"] {
                    let (_, failures) = on_p(&format!("sh:{name} {any}"));
                    assert!(failures.is_empty(), "sh:{name} {any}");
                }
            }
        }
    }
    let p = || Box::new(Path::Predicate(vocab::get().path));
    for form in [
        *p(),
        Path::Inverse(p()),
        Path::Sequence(vec![]),
        Path::Alternative(vec![]),
        Path::ZeroOrMore(p()),
        Path::OneOrMore(p()),
        Path::ZeroOrOne(p()),
        Path::Invalid,
    ] {
        let path = malformed_path(&form);
        assert_eq!(
            found(&format!(
                "ex:S sh:targetNode ex:a ; sh:property [ sh:path {path} ; sh:minCount 9 ] .\n{DATA}"
            )),
            (0, vec![FailureKind::Path]),
            "sh:path {path}"
        );
    }
}

/// Two paths joined with nothing in common: minutes of work, stopped at
/// the time limit once, not once per focus node.
#[test]
fn timing_a_slow_sparql_constraint_stops_at_the_time_limit() {
    let mut body = "ex:S sh:targetClass ex:C ; sh:sparql [ sh:prefixes ex:P ; sh:select \"SELECT $this WHERE { ?a ex:next* ?b . ?c ex:next* ?d . FILTER (STRLEN(CONCAT(STR(?a), STR(?d))) < 0) }\" ] .\nex:P sh:declare [ sh:prefix \"ex\" ; sh:namespace \"http://example.com/\" ] .\n".to_string();
    for i in 0..400 {
        body.push_str(&format!("ex:n{i} ex:next ex:n{} .\n", i + 1));
    }
    for i in 0..20 {
        body.push_str(&format!("ex:n{i} a ex:C .\n"));
    }
    let p = parse(
        &format!("{HEAD}{body}"),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    let g = Graph::new(&[&p.triples]);
    let start = std::time::Instant::now();
    let r = validate_report(&g, &|| false, None, |_| true, now).unwrap();
    let messages: Vec<&str> = r.failures.iter().map(|f| f.message.as_str()).collect();
    assert_eq!(messages, [sparql::TIMED_OUT]);
    assert!(
        start.elapsed() < std::time::Duration::from_secs(2),
        "{:?}",
        start.elapsed()
    );
}

/// One reifier `~` per pattern past the widest join planned: planning
/// checks no clock and ran for minutes (chaos seed 34063671672, 74505).
#[test]
fn timing_a_join_too_wide_to_plan_is_a_failure() {
    let reifiers = "~".repeat(crate::sparql::spargebra_input::MAX_JOIN_WIDTH);
    let body = format!(
        "ex:S sh:targetNode ex:a ; sh:sparql [ sh:select \"SELECT $this WHERE {{ $this ?p ?o {reifiers} }}\" ] .\nex:a ex:p 1 .\n"
    );
    let p = parse(
        &format!("{HEAD}{body}"),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    let g = Graph::new(&[&p.triples]);
    let start = std::time::Instant::now();
    let r = validate_report(&g, &|| false, None, |_| true, now).unwrap();
    let messages: Vec<&str> = r.failures.iter().map(|f| f.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "the query is too complex: it joins 71 patterns or path steps at once (the most allowed is 70)"
        ]
    );
    assert!(
        start.elapsed() < std::time::Duration::from_millis(500),
        "{:?}",
        start.elapsed()
    );
}

/// A SPARQL target query that hits the time limit leaves the next one
/// to run.
#[test]
fn a_slow_sparql_target_leaves_the_next_one() {
    let mut body = "ex:S1 sh:target [ a sh:SPARQLTarget ; sh:prefixes ex:P ; sh:select \"SELECT ?this WHERE { ?this ex:next* ?b . ?c ex:next* ?d . FILTER (STRLEN(CONCAT(STR(?b), STR(?d))) < 0) }\" ] ; sh:property [ sh:path ex:q ; sh:minCount 1 ] .\nex:S2 sh:target [ a sh:SPARQLTarget ; sh:prefixes ex:P ; sh:select \"SELECT ?this WHERE { ?this ex:p 1 }\" ] ; sh:property [ sh:path ex:q ; sh:minCount 1 ] .\nex:P sh:declare [ sh:prefix \"ex\" ; sh:namespace \"http://example.com/\" ] .\nex:a ex:p 1 .\n".to_string();
    for i in 0..400 {
        body.push_str(&format!("ex:n{i} ex:next ex:n{} .\n", i + 1));
    }
    let (n, _, failures) = report(&body, || false).unwrap();
    assert_eq!((n, failures), (1, 1));
}

/// Slow for 40 focus nodes at once, fast for each alone: the batch
/// that hits the time limit leaves the focus nodes to run one by one.
#[test]
fn a_slow_batch_runs_one_by_one() {
    let mut body = "ex:S sh:targetClass ex:C ; sh:sparql [ sh:prefixes ex:P ; sh:select \"SELECT DISTINCT $this WHERE { $this ex:next* ?b . ?b ex:next* ?c . FILTER (STRLEN(CONCAT(STR($this), STR(?c))) > 0) }\" ] .\nex:P sh:declare [ sh:prefix \"ex\" ; sh:namespace \"http://example.com/\" ] .\n".to_string();
    for i in 0..40 {
        body.push_str(&format!("ex:h{i} a ex:C ; ex:next ex:c{i}x0 .\n"));
        for j in 0..60 {
            body.push_str(&format!("ex:c{i}x{j} ex:next ex:c{i}x{} .\n", j + 1));
        }
    }
    let (n, _, failures) = report(&body, || false).unwrap();
    assert_eq!((n, failures), (40, 0));
}

#[test]
fn cancelled_between_queries() {
    // Allow the poll before the focus node, stop at the one before the query.
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    let cancelled = move || counted.fetch_add(1, Ordering::Relaxed) >= 1;
    let body = format!("{RULE}ex:a a ex:C ; ex:p 2 .");
    assert!(report(&body, cancelled).is_none());
    assert_eq!(calls.load(Ordering::Relaxed), 2);
}

/// Blank focus nodes are pre-bound like IRIs: in triple patterns, in
/// expressions, in EXISTS and as GROUP BY keys.
#[test]
fn sparql_on_blank_focus_nodes() {
    let q = |sel: &str| {
        format!(
            "ex:S sh:targetClass ex:C ; sh:sparql [ sh:prefixes ex:P ; sh:select \"{sel}\" ] .\nex:P sh:declare [ sh:prefix \"ex\" ; sh:namespace \"http://example.com/\" ] .\n[] a ex:C ; ex:p 2 .\n[] a ex:C ; ex:p 0 .\nex:i a ex:C ; ex:p 5 .\n"
        )
    };
    let n = |sel: &str| report(&q(sel), || false).unwrap();
    assert_eq!(
        n("SELECT $this ?value WHERE { $this ex:p ?value . FILTER (?value > 1) }").0,
        2
    );
    assert_eq!(n("SELECT $this WHERE { FILTER (isBlank($this)) }").0, 2);
    assert_eq!(
        n("SELECT $this WHERE { ?x ex:p 2 . FILTER (sameTerm(?x, $this)) }").0,
        1
    );
    assert_eq!(
        n("SELECT $this WHERE { FILTER NOT EXISTS { $this ex:p 0 } }").0,
        2
    );
    assert_eq!(
        n("SELECT $this (COUNT(*) AS ?n) WHERE { $this ex:p ?v } GROUP BY $this").0,
        3
    );
    assert_eq!(
        n("SELECT $this ?n WHERE { { SELECT (COUNT(?v) AS ?n) WHERE { $this ex:q ?v } } }").2,
        1
    );
    assert_eq!(n("SELECT $this ?n WHERE { { SELECT $this (COUNT(?v) AS ?n) WHERE { $this ex:q ?v } GROUP BY $this } }").0, 0);
}

/// A NOT EXISTS over a subclass closure, the shape of a type check.
#[test]
fn sparql_not_exists_over_subclasses() {
    let body = "ex:S sh:targetClass ex:Thing ; sh:sparql [ sh:prefixes ex:P ; sh:select \"SELECT $this ?value WHERE { $this ex:kind ?value . FILTER NOT EXISTS { $this a/<http://www.w3.org/2000/01/rdf-schema#subClassOf>* ?value } }\" ] .\nex:P sh:declare [ sh:prefix \"ex\" ; sh:namespace \"http://example.com/\" ] .\nex:B <http://www.w3.org/2000/01/rdf-schema#subClassOf> ex:A .\nex:x a ex:Thing , ex:B ; ex:kind ex:A .\nex:y a ex:Thing ; ex:kind ex:A .\n[] a ex:Thing , ex:B ; ex:kind ex:A , ex:B , ex:Thing , ex:Z .";
    assert_eq!(report(body, || false).unwrap().0, 2);
}

/// Queries cover the forms batching joins into (filters, OPTIONAL,
/// UNION, EXISTS, GROUP BY, subqueries, blank focus nodes) and ones
/// that run one by one (LIMIT).
#[test]
fn batched_sparql_matches_one_by_one() {
    let mut data = String::new();
    for i in 0..30 {
        data.push_str(&format!(
            "ex:n{i} a ex:C ; ex:p {} ; ex:q ex:n{} .\n[] a ex:C ; ex:p {} ; ex:q ex:n{i} .\n",
            i % 4,
            (i + 1) % 30,
            i % 3
        ));
    }
    for sel in [
        "SELECT $this ?value WHERE { $this ex:p ?value . FILTER (?value > 1) }",
        "SELECT $this WHERE { FILTER (isBlank($this)) }",
        "SELECT $this WHERE { ?x ex:p 2 . FILTER (sameTerm(?x, $this)) }",
        "SELECT $this WHERE { FILTER NOT EXISTS { $this ex:p 0 } }",
        "SELECT $this (COUNT(*) AS ?n) WHERE { $this ex:p ?v } GROUP BY $this",
        "SELECT $this ?n WHERE { { SELECT $this (COUNT(?v) AS ?n) WHERE { ?v ex:q $this } GROUP BY $this } }",
        "SELECT $this ?value WHERE { ?value ex:p 1 OPTIONAL { $this ex:q ?value } }",
        "SELECT $this ?value WHERE { $this ex:q ?value } LIMIT 1",
        "SELECT $this ?value WHERE { { SELECT $this ?value WHERE { ?value ex:q $this } LIMIT 3 } }",
        "SELECT $this ?value WHERE { { $this ex:p ?value } UNION { ?value ex:q $this } FILTER (?value != 3) }",
        "SELECT DISTINCT $this ?value WHERE { $this ex:q/ex:p ?value . FILTER EXISTS { ?y ex:q $this } }",
        "SELECT $this ?value WHERE { { ?value ex:p ?w FILTER (sameTerm(?value, $this)) } UNION { $this ex:p ?value } }",
        "SELECT $this ?value WHERE { $this ex:p ?value OPTIONAL { ?z ex:q $this FILTER (?value > 1) } FILTER (!BOUND(?z)) }",
        "SELECT $this WHERE { $currentShape sh:targetClass ?c . $this a ?c . FILTER NOT EXISTS { $this ex:q ?z . ?z ex:p 3 } }",
    ] {
        let p = parse(
            &format!(
                "{HEAD}ex:S sh:targetClass ex:C ; sh:sparql [ sh:prefixes ex:P ; sh:message \"{{?value}}\" ; sh:select \"{sel}\" ] .\nex:P sh:declare [ sh:prefix \"ex\" ; sh:namespace \"http://example.com/\" ] , [ sh:prefix \"sh\" ; sh:namespace \"http://www.w3.org/ns/shacl#\" ] .\n{data}"
            ),
            &PrefixMap::default(),
            Syntax::Turtle,
        );
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        let g = Graph::new(&[&p.triples]);
        let run = |min_batch| {
            let r = report_over(
                &g,
                Arc::new(|| false),
                None,
                min_batch,
                Budget::default(),
                |_| true,
                now,
            )
            .unwrap();
            let mut out: Vec<String> = r.results.iter().map(|x| format!("{x:?}")).collect();
            out.extend(r.failures.iter().map(|x| format!("{x:?}")));
            out.sort();
            out
        };
        let one_by_one = run(usize::MAX);
        assert!(!one_by_one.is_empty(), "{sel}");
        assert_eq!(run(1), one_by_one, "{sel}");
    }
}

/// Few focus nodes in a large graph run one by one: batched, this query
/// starts from the patterns over the whole graph (50x slower).
#[test]
fn few_focus_nodes_in_a_large_graph_run_one_by_one() {
    let mut data = String::new();
    for i in 0..20 {
        data.push_str(&format!("ex:n{i} a ex:C ; ex:p ex:v{i} .\n"));
    }
    for i in 0..100_000 {
        data.push_str(&format!(
            "ex:o{i} ex:q ex:v{} ; ex:r {} .\n",
            i % 5000,
            i % 7
        ));
    }
    let sel = "SELECT $this ?value WHERE { ?value ex:q ?v . ?value ex:r ?r . $this ex:p ?v }";
    let p = parse(
        &format!(
            "{HEAD}ex:S sh:targetClass ex:C ; sh:sparql [ sh:prefixes ex:P ; sh:select \"{sel}\" ] .\nex:P sh:declare [ sh:prefix \"ex\" ; sh:namespace \"http://example.com/\" ] .\n{data}"
        ),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    let g = Graph::new(&[&p.triples]);
    assert!(sparse(20, g.len()), "20 focus nodes in {} triples", g.len());
    assert!(!sparse(300, g.len()));
    let run = |min_batch| {
        report_over(
            &g,
            Arc::new(|| false),
            None,
            min_batch,
            Budget::default(),
            |_| true,
            now,
        )
        .unwrap()
        .results
        .len()
    };
    assert_eq!(run(1), run(usize::MAX));
    assert_eq!(run(1), 400);
}

/// One SPARQL constraint on 10,000 focus nodes (run with --nocapture
/// for the time).
#[test]
fn timing_sparql_on_ten_thousand_focus_nodes() {
    let mut body = RULE.to_string();
    for i in 0..10_000 {
        body.push_str(&format!("ex:n{i} a ex:C ; ex:p {} .\n", i % 3));
    }
    let start = std::time::Instant::now();
    let (n, _, failures) = report(&body, || false).unwrap();
    let took = start.elapsed();
    println!("10,000 focus nodes, one SPARQL constraint: {took:?}");
    assert_eq!((n, failures), (3333, 0));
    if !cfg!(debug_assertions) {
        // About 30 ms when the query runs once for all focus nodes.
        assert!(took.as_secs_f64() < 0.5, "{took:?}");
    }
}

// Bounds and fail-closed validation.

/// A `Report` for `body` after `HEAD`, within `budget`, cancelled by `cancel`.
fn bounded(
    body: &str,
    budget: Budget,
    cancel: impl Fn() -> bool + Send + Sync + 'static,
) -> Option<Report> {
    let p = parse(
        &format!("{HEAD}{body}"),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let g = Graph::new(&[&p.triples]);
    report_over(&g, Arc::new(cancel), None, MIN_BATCH, budget, |_| true, now)
}

/// `ex:n0 ex:next ex:n1 ...` over `n` nodes, the first `typed` of them
/// (spread evenly) in `ex:C`.
fn chain(n: usize, typed: usize) -> String {
    let mut data = String::new();
    for i in 0..n {
        data.push_str(&format!("ex:n{i} ex:next ex:n{} .\n", i + 1));
    }
    for k in 0..typed {
        data.push_str(&format!("ex:n{} a ex:C .\n", k * (n / typed)));
    }
    data
}

const STAR: &str = "ex:S sh:targetClass ex:C ; sh:property [ sh:path [ sh:zeroOrMorePath ex:next ] ; sh:maxCount 5 ] .\n";

#[test]
fn timing_a_closure_over_a_20k_chain_is_fast() {
    let start = std::time::Instant::now();
    let r = bounded(
        &format!("{STAR}{}", chain(20_000, 50)),
        Budget::default(),
        || false,
    )
    .unwrap();
    assert_eq!((r.results.len(), r.failures.len()), (50, 0));
    if !cfg!(debug_assertions) {
        assert!(start.elapsed().as_secs_f64() < 1.0, "{:?}", start.elapsed());
    }
}

/// Every node of a chain asks for its own closure: 200 million values
/// in all. The step budget ends that with a failure, quickly.
#[test]
fn timing_a_closure_from_every_node_of_a_20k_chain_stops_at_the_step_budget() {
    let start = std::time::Instant::now();
    let r = bounded(
        &format!("{STAR}{}", chain(20_000, 20_000)),
        Budget::default(),
        || false,
    )
    .unwrap();
    let cut: Vec<&Failure> = r
        .failures
        .iter()
        .filter(|f| f.kind == FailureKind::Cut)
        .collect();
    assert_eq!(cut.len(), 1, "{:?}", r.failures);
    assert!(cut[0].message.contains("steps"), "{}", cut[0].message);
    if !cfg!(debug_assertions) {
        // Seconds without the budget ends (minutes without it) on a quiet
        // machine well under one; tests run side by side.
        assert!(start.elapsed().as_secs_f64() < 5.0, "{:?}", start.elapsed());
    }
}

#[test]
fn nested_closures_merge() {
    let path = |body: &str| {
        let p = parse(
            &format!("{HEAD}ex:S sh:path {body} ."),
            &PrefixMap::default(),
            Syntax::Turtle,
        );
        let g = Graph::new(&[&p.triples]);
        let t = g.with_p(sh("path")).next().unwrap();
        parse_path(&g, t.o)
    };
    let leaf = Path::Predicate(Iri::intern("http://example.com/p"));
    let star = Path::ZeroOrMore(Box::new(leaf.clone()));
    let plus = Path::OneOrMore(Box::new(leaf.clone()));
    let opt = Path::ZeroOrOne(Box::new(leaf.clone()));
    let nest = |outer: &str, inner: &str| path(&format!("[ sh:{outer} [ sh:{inner} ex:p ] ]"));
    assert_eq!(nest("zeroOrMorePath", "zeroOrMorePath"), star);
    assert_eq!(nest("zeroOrMorePath", "oneOrMorePath"), star);
    assert_eq!(nest("zeroOrMorePath", "zeroOrOnePath"), star);
    assert_eq!(nest("oneOrMorePath", "zeroOrMorePath"), star);
    assert_eq!(nest("oneOrMorePath", "zeroOrOnePath"), star);
    assert_eq!(nest("zeroOrOnePath", "oneOrMorePath"), star);
    assert_eq!(nest("zeroOrOnePath", "zeroOrMorePath"), star);
    assert_eq!(nest("oneOrMorePath", "oneOrMorePath"), plus);
    assert_eq!(nest("zeroOrOnePath", "zeroOrOnePath"), opt);
    // Not merged when something sits between.
    assert_eq!(
        path("[ sh:zeroOrMorePath ( [ sh:zeroOrMorePath ex:p ] ex:p ) ]"),
        Path::ZeroOrMore(Box::new(Path::Sequence(vec![star, leaf])))
    );
}

/// Closures nested through sequences cannot be merged; evaluated per
/// node each time they cost the graph's size to the nesting's power
/// (four levels over 300 triples took 17 s).
#[test]
fn timing_four_nested_closures_over_300_triples_finish() {
    let mut data = String::new();
    for i in 0..100 {
        data.push_str(&format!(
            "ex:n{i} ex:a ex:n{} ; ex:b ex:n{} ; ex:c ex:n{} .\n",
            (i + 1) % 100,
            (i + 3) % 100,
            (i + 7) % 100
        ));
    }
    data.push_str("ex:n0 a ex:C .\nex:n1 a ex:C .\n");
    let path = "[ sh:zeroOrMorePath ( [ sh:zeroOrMorePath ( [ sh:zeroOrMorePath ( [ sh:zeroOrMorePath ex:a ] ex:b ) ] ex:c ) ] ex:a ) ]";
    let start = std::time::Instant::now();
    let r = bounded(
        &format!(
            "ex:S sh:targetClass ex:C ; sh:property [ sh:path {path} ; sh:minCount 1 ] .\n{data}"
        ),
        Budget::default(),
        || false,
    )
    .unwrap();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert!(start.elapsed().as_secs_f64() < 5.0, "{:?}", start.elapsed());
}

#[test]
fn cancelling_stops_inside_one_focus_node() {
    // One focus node, a 100,000-node chain: the only poll between focus
    // nodes is the one before it.
    let body = format!(
        "ex:S sh:targetNode ex:n0 ; sh:property [ sh:path [ sh:zeroOrMorePath ex:next ] ; sh:maxCount 5 ] .\n{}",
        chain(100_000, 0)
    );
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    let cancel = move || counted.fetch_add(1, Ordering::Relaxed) >= 2;
    assert!(bounded(&body, Budget::default(), cancel).is_none());
    // Stopped after a few polls, not after the 100,000 steps.
    assert!(calls.load(Ordering::Relaxed) < 10);
    // And finished when not cancelled.
    let r = bounded(&body, Budget::default(), || false).unwrap();
    assert_eq!(r.results.len(), 1);
}

#[test]
fn timing_equals_over_large_value_sets_is_linear() {
    let mut data =
        String::from("ex:S sh:targetNode ex:x ; sh:property [ sh:path ex:a ; sh:equals ex:b ] .\n");
    for i in 0..30_000 {
        data.push_str(&format!("ex:x ex:a {i} ; ex:b {} .\n", i + 1));
    }
    let start = std::time::Instant::now();
    let r = bounded(&data, Budget::default(), || false).unwrap();
    // 0 is only in a, 30000 only in b.
    assert_eq!(r.results.len(), 2);
    if !cfg!(debug_assertions) {
        assert!(start.elapsed().as_secs_f64() < 1.0, "{:?}", start.elapsed());
    }
}

/// `n` property shapes under one node shape, each with its own qualified
/// value shape and `sh:qualifiedValueShapesDisjoint true`: each has the
/// other `n - 1` as siblings.
fn disjoint_siblings(n: usize) -> String {
    let mut body = String::from("ex:S sh:targetNode ex:x .\n");
    for k in 0..n {
        body.push_str(&format!(
            "ex:S sh:property ex:P{k} .\nex:P{k} sh:path ex:p{k} ; sh:qualifiedValueShape ex:Q{k} ; sh:qualifiedMinCount 0 ; sh:qualifiedValueShapesDisjoint true .\nex:Q{k} sh:nodeKind sh:IRI .\n"
        ));
    }
    body
}

/// The median times of `small` and `large`: one run of each to warm up,
/// then seven rounds that alternate them, so that the one run first in
/// the process gets no head start on a loaded machine, and one fast or
/// slow round does not decide.
pub(crate) fn median_alternating(small: &mut dyn FnMut(), large: &mut dyn FnMut()) -> (f64, f64) {
    let time = |f: &mut dyn FnMut()| {
        let start = Instant::now();
        f();
        start.elapsed().as_secs_f64()
    };
    time(small);
    time(large);
    let (mut s, mut l): (Vec<f64>, Vec<f64>) = (0..7).map(|_| (time(small), time(large))).unzip();
    s.sort_by(f64::total_cmp);
    l.sort_by(f64::total_cmp);
    (s[3], l[3])
}

/// A4-12: the siblings were found again for each child, with a scan of a
/// growing list: cubic in the children (base, best of three with the
/// parse: 0.137 s for 1,600 children, 0.851 s for 3,200). Now twice the
/// children take at most 2.2 times the time plus 5 ms (median of seven
/// rounds);
/// N = 80,000, as 1,600 take about 2 ms.
#[test]
fn timing_disjoint_qualified_siblings_compile_in_linear_time() {
    let graph = |n: usize| {
        let p = parse(
            &format!("{HEAD}{}", disjoint_siblings(n)),
            &PrefixMap::default(),
            Syntax::Turtle,
        );
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        p
    };
    let (small, large) = (graph(80_000), graph(160_000));
    let (small, large) = (Graph::new(&[&small.triples]), Graph::new(&[&large.triples]));
    let validate = |g: &Graph| {
        let r = report_over(
            g,
            Arc::new(|| false),
            None,
            MIN_BATCH,
            Budget::default(),
            |_| true,
            now,
        )
        .unwrap();
        assert_eq!((r.results.len(), r.failures.len()), (0, 0));
    };
    let (n, two_n) = median_alternating(&mut || validate(&small), &mut || validate(&large));
    assert!(n >= 0.02, "{n}");
    assert!(two_n <= 2.2 * n + 0.005, "{n} {two_n}");
}

/// A child of two parents has the qualified value shapes of both as
/// siblings: ex:a conforms to ex:QA (a sibling through ex:A), ex:b to
/// ex:QB (through ex:B), so neither counts for ex:P under either root.
#[test]
fn a_qualified_child_of_two_parents_has_the_siblings_of_both() {
    let shapes = "ex:A sh:targetNode ex:x ; sh:property ex:P , ex:PA .\nex:B sh:targetNode ex:x ; sh:property ex:P , ex:PB .\nex:P sh:path ex:p ; sh:qualifiedValueShape ex:QP ; sh:qualifiedMinCount 1 ; sh:qualifiedValueShapesDisjoint true .\nex:PA sh:path ex:p ; sh:qualifiedValueShape ex:QA .\nex:QP sh:nodeKind sh:IRI .\nex:QA sh:hasValue ex:a .\nex:QB sh:hasValue ex:b .\nex:x ex:p ex:a , ex:b .\n";
    let (found, failures) = named(&format!(
        "{shapes}ex:PB sh:path ex:p ; sh:qualifiedValueShape ex:QB ."
    ));
    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(found, ["x None QualifiedMinCountConstraintComponent"; 2]);
    // Without ex:QB as a sibling, ex:b counts.
    let (found, _) = named(&format!("{shapes}ex:PB sh:path ex:p ."));
    assert!(found.is_empty(), "{found:?}");
}

/// A SELECT whose solutions are every pair of triples: 25 million over
/// 5,000. It used to collect them all (11.7 GB) before the cap.
#[test]
fn timing_a_cartesian_select_stops_at_the_result_budget() {
    let mut data = String::from(
        "ex:S sh:targetNode ex:x ; sh:sparql [ sh:select \"SELECT $this ?value WHERE { ?a ?p ?o . ?value ?q ?r }\" ] .\n",
    );
    for i in 0..5_000 {
        data.push_str(&format!("ex:s{i} ex:p {i} .\n"));
    }
    let start = std::time::Instant::now();
    let r = bounded(&data, Budget::default(), || false).unwrap();
    assert_eq!(r.results.len(), Budget::default().results);
    assert!(r.capped);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert!(start.elapsed().as_secs_f64() < 5.0, "{:?}", start.elapsed());
    // A smaller budget, kept exactly (the cap is not the batch size).
    let budget = Budget {
        results: 100,
        ..Budget::default()
    };
    let r = bounded(&data, budget, || false).unwrap();
    assert_eq!((r.results.len(), r.capped), (100, true));
}

/// A SELECT that sorts every pair of triples keeps them all in memory
/// before it gives one: 160,000 over 400, more than it may keep (100,000
/// in tests). It stops with a failure.
#[test]
fn a_query_that_keeps_too_many_solutions_is_a_failure() {
    let mut data = String::from(
        "ex:S sh:targetNode ex:x ; sh:sparql [ sh:select \"SELECT $this ?value WHERE { ?a ?p ?o . ?value ?q ?r } ORDER BY ?a ?value\" ] .\n",
    );
    for i in 0..400 {
        data.push_str(&format!("ex:s{i} ex:p {i} .\n"));
    }
    let r = bounded(&data, Budget::default(), || false).unwrap();
    assert_eq!(r.results.len(), 0);
    assert_eq!(r.failures.len(), 1, "{:?}", r.failures);
    assert_eq!(r.failures[0].kind, FailureKind::Query);
    assert!(
        r.failures[0].message.contains("in memory"),
        "{}",
        r.failures[0].message
    );
    // Then it fails at once, as one that took its time limit does: two
    // focus nodes read the clock as often as one.
    static CLOCK_READS: AtomicUsize = AtomicUsize::new(0);
    fn counted_now() -> Duration {
        CLOCK_READS.fetch_add(1, Ordering::Relaxed);
        now()
    }
    let reads = |targets: &str| {
        let body = data.replace("sh:targetNode ex:x", &format!("sh:targetNode {targets}"));
        let p = parse(
            &format!("{HEAD}{body}"),
            &PrefixMap::default(),
            Syntax::Turtle,
        );
        let g = Graph::new(&[&p.triples]);
        CLOCK_READS.store(0, Ordering::Relaxed);
        let r = report_over(
            &g,
            Arc::new(|| false),
            None,
            MIN_BATCH,
            Budget::default(),
            |_| true,
            counted_now,
        )
        .unwrap();
        assert_eq!(r.failures.len(), 1, "{:?}", r.failures);
        CLOCK_READS.load(Ordering::Relaxed)
    };
    assert_eq!(reads("ex:x , ex:y"), reads("ex:x"));
}

#[test]
fn core_results_stop_at_the_budget_too() {
    let mut data =
        String::from("ex:S sh:targetClass ex:C ; sh:property [ sh:path ex:p ; sh:minCount 1 ] .\n");
    for i in 0..500 {
        data.push_str(&format!("ex:n{i} a ex:C .\n"));
    }
    let budget = Budget {
        results: 10,
        ..Budget::default()
    };
    let r = bounded(&data, budget, || false).unwrap();
    assert_eq!((r.results.len(), r.capped), (10, true));
    // Exactly at the budget is not over it.
    let r = bounded(
        &data,
        Budget {
            results: 500,
            ..budget
        },
        || false,
    )
    .unwrap();
    assert_eq!((r.results.len(), r.capped), (500, false));
}

/// `sh:lessThan` compares every value with every other: 9 million
/// failing pairs here. It stops at the result budget, not after making a
/// result for each pair.
#[test]
fn less_than_stops_at_the_result_budget() {
    let mut data = String::from(
        "ex:S sh:targetNode ex:x ; sh:property [ sh:path ex:a ; sh:lessThan ex:b ] .\n",
    );
    for i in 0..3_000 {
        data.push_str(&format!("ex:x ex:a {} ; ex:b {i} .\n", i + 3_000));
    }
    let budget = Budget {
        results: 10,
        ..Budget::default()
    };
    RESULTS_MADE.with(|c| c.set(0));
    let r = bounded(&data, budget, || false).unwrap();
    assert_eq!((r.results.len(), r.capped), (10, true));
    assert!(
        RESULTS_MADE.with(|c| c.get()) <= 11,
        "{}",
        RESULTS_MADE.with(|c| c.get())
    );
}

/// Values per row of [`large`].
const MANY: usize = 20_000;

/// `each(i)` for every `i` below [`MANY`].
fn lines(each: impl Fn(usize) -> String) -> String {
    (0..MANY).map(each).collect()
}

/// `param` on a property shape over the many values of one focus node.
fn on_values(param: &str, data: String) -> String {
    format!(
        "ex:S sh:targetNode ex:x ; sh:property [ sh:path ex:p ; {param} ] .\nex:T sh:nodeKind sh:Literal .\nex:U sh:nodeKind sh:IRI .\n{data}"
    )
}

/// `param` on a property shape over many focus nodes with the value 0 each.
fn on_focus_nodes(param: &str) -> String {
    format!(
        "ex:S sh:targetClass ex:C ; sh:property [ sh:path ex:p ; {param} ] .\n{}",
        lines(|i| format!("ex:f{i} a ex:C ; ex:p 0 .\n"))
    )
}

const XSD_INTEGER: &str = "<http://www.w3.org/2001/XMLSchema#integer>";

/// How a row of [`large`] is metered.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Meter {
    /// Linear in its values: polled, never cut by the step budget.
    Poll,
    /// Its work can exceed its values: it spends steps.
    Charge,
}

/// An input that gives constraint `c` work in proportion to [`MANY`], all
/// of it conforming, and how that work is metered. A new constraint does
/// not compile until it has a row here.
fn large(c: &C) -> (Meter, String) {
    use Meter::{Charge, Poll};
    let ints = || lines(|i| format!("ex:x ex:p {i} .\n"));
    match c {
        C::Class(_) => (
            Poll,
            on_values(
                "sh:class ex:C",
                lines(|i| format!("ex:x ex:p ex:v{i} .\nex:v{i} a ex:C .\n")),
            ),
        ),
        C::Datatype(_) => (
            Poll,
            on_values(&format!("sh:datatype {XSD_INTEGER}"), ints()),
        ),
        C::NodeKind(_) => (Poll, on_values("sh:nodeKind sh:Literal", ints())),
        C::MinCount(_) => (Poll, on_focus_nodes("sh:minCount 1")),
        C::MaxCount(_) => (Poll, on_focus_nodes("sh:maxCount 1")),
        C::Range(..) => (Poll, on_values("sh:minInclusive 0", ints())),
        C::MinLength(_) => (
            Poll,
            on_values(
                "sh:minLength 1",
                lines(|i| format!("ex:x ex:p \"s{i}\" .\n")),
            ),
        ),
        C::MaxLength(_) => (
            Poll,
            on_values(
                "sh:maxLength 10",
                lines(|i| format!("ex:x ex:p \"s{i}\" .\n")),
            ),
        ),
        C::Pattern(_) => (
            Poll,
            on_values(
                "sh:pattern \"^s\"",
                lines(|i| format!("ex:x ex:p \"s{i}\" .\n")),
            ),
        ),
        C::LanguageIn(_) => (
            Poll,
            on_values(
                "sh:languageIn ( \"en\" )",
                lines(|i| format!("ex:x ex:p \"s{i}\"@en .\n")),
            ),
        ),
        C::UniqueLang => (
            Charge,
            on_values(
                "sh:uniqueLang true",
                lines(|i| format!("ex:x ex:p \"s\"@en-x-a{i} .\n")),
            ),
        ),
        C::Equals(_) => (
            Poll,
            on_values(
                "sh:equals ex:q",
                lines(|i| format!("ex:x ex:p {i} ; ex:q {i} .\n")),
            ),
        ),
        C::Disjoint(_) => (Poll, on_values("sh:disjoint ex:q", ints())),
        C::LessThan(..) => (
            Charge,
            on_values(
                "sh:lessThan ex:q",
                format!("{}ex:x ex:q 1000000 .\n", ints()),
            ),
        ),
        C::Not(_) => (Poll, on_values("sh:not ex:U", ints())),
        C::And(_) => (Poll, on_values("sh:and ( ex:T )", ints())),
        C::Or(_) => (Poll, on_values("sh:or ( ex:T )", ints())),
        C::Xone(_) => (Poll, on_values("sh:xone ( ex:T )", ints())),
        C::Node(_) => (Poll, on_values("sh:node ex:T", ints())),
        C::Property(_) => (
            Poll,
            on_values("sh:property [ sh:path ex:r ; sh:maxCount 1 ]", ints()),
        ),
        C::Qualified { .. } => (
            Poll,
            on_values(
                "sh:qualifiedValueShape ex:T ; sh:qualifiedMinCount 0",
                ints(),
            ),
        ),
        C::Closed(_) => (
            Charge,
            format!(
                "ex:S sh:targetNode ex:x ; sh:closed true ; sh:ignoredProperties ( ex:p ) .\n{}",
                ints()
            ),
        ),
        C::HasValue(_) => (Poll, on_focus_nodes("sh:hasValue 0")),
        C::In(_) => (
            Poll,
            on_values(&format!("sh:in ( {} )", lines(|i| format!("{i} "))), ints()),
        ),
        C::Sparql(_) => (
            Poll,
            on_values(
                "sh:sparql [ sh:select \"SELECT $this WHERE { $this <http://example.com/p> ?v . FILTER (?v < 0) }\" ]",
                ints(),
            ),
        ),
    }
}

/// One of each constraint, by kind (the arms of [`large`]).
const CATALOG: &str = "ex:K a sh:NodeShape ; sh:class ex:C ; sh:datatype ex:d ; sh:nodeKind sh:Literal ; sh:minInclusive 0 ; sh:minLength 1 ; sh:maxLength 1 ; sh:pattern \"a\" ; sh:languageIn ( \"en\" ) ; sh:equals ex:q ; sh:disjoint ex:q ; sh:not ex:T ; sh:and ( ex:T ) ; sh:or ( ex:T ) ; sh:xone ( ex:T ) ; sh:node ex:T ; sh:property ex:P ; sh:closed true ; sh:hasValue 1 ; sh:in ( 1 ) ; sh:sparql [ sh:select \"SELECT $this WHERE { $this ?p ?o }\" ] .\nex:P sh:path ex:p ; sh:minCount 1 ; sh:maxCount 1 ; sh:uniqueLang true ; sh:lessThan ex:q ; sh:qualifiedValueShape ex:T ; sh:qualifiedMinCount 1 .\nex:T sh:nodeKind sh:IRI .\n";

/// The kinds of [`C`]: the arms of [`large`].
const CONSTRAINT_KINDS: usize = 25;

/// Every constraint, on a large input with a small budget, ends capped,
/// cut by the step budget or cancelled at the second poll: none loops over
/// its values without the meter. Not cancelled, a row that only polls
/// finishes (a large valid input is not cut short) and one that charges
/// is cut.
#[test]
fn every_constraint_loop_is_metered() {
    let p = parse(
        &format!("{HEAD}{CATALOG}"),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let g = Graph::new(&[&p.triples]);
    let model = Shapes::new(&g);
    let mut comp = Compiler {
        g: &g,
        model: &model,
        shapes: Vec::new(),
        index: FxHashMap::default(),
        pending: Vec::new(),
        components: components(&g),
        failures: Vec::new(),
        qualified: FxHashMap::default(),
    };
    for s in roots(&g, &model) {
        comp.shape(s.node);
    }
    comp.build_pending();
    let mut kinds = FxHashSet::default();
    let mut rows = Vec::new();
    for (c, _) in comp.shapes.iter().flat_map(|s| &s.constraints) {
        if kinds.insert(std::mem::discriminant(c)) {
            let (meter, body) = large(c);
            rows.push((c.component(), meter, body));
        }
    }
    assert_eq!(kinds.len(), CONSTRAINT_KINDS);
    let budget = Budget {
        steps: 10_000,
        results: 3,
        ..Budget::default()
    };
    let mut unmetered = Vec::new();
    for (component, meter, body) in rows {
        let polls = Arc::new(AtomicUsize::new(0));
        let counted = polls.clone();
        let cancel = move || counted.fetch_add(1, Ordering::Relaxed) + 1 >= 2;
        let ended = match bounded(&body, budget, cancel) {
            None => "cancelled",
            Some(r) if r.capped => "capped",
            Some(r) if cut_by_steps(&r) => "cut",
            Some(r) => {
                assert!(r.results.is_empty(), "{component}: {:?}", r.results);
                "finished"
            }
        };
        let polls = polls.load(Ordering::Relaxed);
        if ended == "finished" || polls > 2 {
            unmetered.push(format!("{component}: {ended} after {polls} polls"));
        }
        let r = bounded(&body, budget, || false).unwrap();
        if cut_by_steps(&r) != (meter == Meter::Charge) || r.capped {
            unmetered.push(format!("{component}: {meter:?} row, {:?}", r.failures));
        }
    }
    assert!(unmetered.is_empty(), "{unmetered:#?}");
}

/// A chain of 2,000 classes with an instance of each, checked against the
/// top one: the walk up from each instance's class cached the whole chain
/// above it (2 million nodes). The subclasses of the class asked for are
/// found once.
#[test]
fn a_class_hierarchy_is_walked_once_per_class_asked_for() {
    let n = 2_000;
    let mut data = String::from("ex:S sh:targetClass ex:C0 ; sh:class ex:C0 .\n");
    for i in 0..n {
        data.push_str(&format!("ex:i{i} a ex:C{i} .\n"));
        if i > 0 {
            data.push_str(&format!(
                "ex:C{i} <http://www.w3.org/2000/01/rdf-schema#subClassOf> ex:C{} .\n",
                i - 1
            ));
        }
    }
    CLASS_NODES_WALKED.with(|c| c.set(0));
    let r = bounded(&data, Budget::default(), || false).unwrap();
    assert_eq!((r.results.len(), r.failures.len()), (0, 0));
    let walked = CLASS_NODES_WALKED.with(|c| c.get());
    assert!(walked <= 3 * n, "{walked}");
}

/// A query running for good, stopped by the job being superseded rather
/// than by its time limit (200 ms in tests).
#[test]
fn timing_a_superseded_run_stops_inside_one_long_query() {
    let mut body = "ex:S sh:targetNode ex:n0 ; sh:sparql [ sh:prefixes ex:P ; sh:select \"SELECT $this WHERE { ?a ex:next* ?b . ?c ex:next* ?d . FILTER (STRLEN(CONCAT(STR(?a), STR(?d))) < 0) }\" ] .\nex:P sh:declare [ sh:prefix \"ex\" ; sh:namespace \"http://example.com/\" ] .\n".to_string();
    body.push_str(&chain(400, 0));
    let began = std::time::Instant::now();
    let cancel = move || began.elapsed() > std::time::Duration::from_millis(20);
    let r = bounded(&body, Budget::default(), cancel);
    assert!(r.is_none());
    assert!(
        began.elapsed() < sparql::TIME_LIMIT,
        "{:?} is not before the time limit",
        began.elapsed()
    );
}

/// What a sh:not over 100 values says with `steps` of path budget: each
/// value has three nodes along `ex:next*`, so none conforms to ex:T
/// (sh:maxCount 1) and none is a sh:not violation.
fn not_over_values(steps: u64) -> Report {
    let mut data = String::from(
        "ex:S sh:targetNode ex:x ; sh:property [ sh:path ex:p ; sh:not ex:T ] .\nex:T sh:path [ sh:zeroOrMorePath ex:next ] ; sh:maxCount 1 .\n",
    );
    for i in 0..100 {
        data.push_str(&format!(
            "ex:x ex:p ex:v{i} .\nex:v{i} ex:next ex:w{i} .\nex:w{i} ex:next ex:z{i} .\n"
        ));
    }
    let budget = Budget {
        steps,
        ..Budget::default()
    };
    bounded(&data, budget, || false).unwrap()
}

fn cut_by_steps(r: &Report) -> bool {
    r.failures
        .iter()
        .any(|f| f.kind == FailureKind::Cut && f.message.contains("steps"))
}

/// A root focus node used up its shape checks.
fn cut_by_checks(r: &Report) -> bool {
    r.failures
        .iter()
        .any(|f| f.kind == FailureKind::Cut && f.message.contains("shape checks"))
}

/// The values not checked once the step budget ran out conformed to
/// ex:T as far as sh:not could tell: a false violation for each.
#[test]
fn a_sh_not_cut_by_the_step_budget_reports_no_false_violation() {
    let whole = not_over_values(Budget::default().steps);
    assert_eq!((whole.results.len(), whole.failures.len()), (0, 0));
    let cut = not_over_values(50);
    assert!(cut.results.is_empty(), "{:?}", cut.results);
    assert!(cut_by_steps(&cut), "{:?}", cut.failures);
}

/// A sequence path whose `ex:next*` the step budget cut short reached no
/// `ex:q`: a false sh:minCount violation.
#[test]
fn a_path_cut_by_the_step_budget_reports_no_false_min_count() {
    let data = format!(
        "ex:S sh:targetNode ex:x ; sh:property [ sh:path ( [ sh:zeroOrMorePath ex:next ] ex:q ) ; sh:minCount 1 ] .\nex:x ex:next ex:n0 .\nex:n200 ex:q 1 .\n{}",
        chain(200, 0)
    );
    let run = |steps| {
        let budget = Budget {
            steps,
            ..Budget::default()
        };
        bounded(&data, budget, || false).unwrap()
    };
    let whole = run(Budget::default().steps);
    assert_eq!((whole.results.len(), whole.failures.len()), (0, 0));
    let cut = run(50);
    assert!(cut.results.is_empty(), "{:?}", cut.results);
    assert!(cut_by_steps(&cut), "{:?}", cut.failures);
}

/// The results of focus nodes checked before the budget ran out stay.
#[test]
fn results_before_the_step_budget_ran_out_are_kept() {
    let mut data = String::from(
        "ex:S sh:targetClass ex:C ; sh:property [ sh:path [ sh:zeroOrMorePath ex:next ] ; sh:maxCount 1 ] .\n",
    );
    for i in 0..100 {
        data.push_str(&format!(
            "ex:v{i} a ex:C ; ex:next ex:w{i} .\nex:w{i} ex:next ex:z{i} .\n"
        ));
    }
    let budget = Budget {
        steps: 50,
        ..Budget::default()
    };
    let r = bounded(&data, budget, || false).unwrap();
    assert!(cut_by_steps(&r), "{:?}", r.failures);
    // About two steps per focus node: some finished, each a true result.
    assert!((5..100).contains(&r.results.len()), "{}", r.results.len());
}

/// `n` instances of ex:C, each valid against a shape with 45 property
/// shapes, then ex:d against a second shape it violates once.
fn many_valid(n: usize) -> String {
    let mut data = String::from("ex:S sh:targetClass ex:C .\n");
    for k in 0..45 {
        data.push_str(&format!(
            "ex:S sh:property [ sh:path ex:p{k} ; sh:maxCount 1 ] .\n"
        ));
    }
    data.push_str("ex:T sh:targetClass ex:D ; sh:property [ sh:path ex:q ; sh:minCount 1 ] .\nex:d a ex:D .\n");
    for i in 0..n {
        data.push_str(&format!("ex:i{i} a ex:C ; ex:p0 {i} .\n"));
    }
    data
}

/// 46,000 shape checks, each linear work: no step budget cuts them, and
/// the shape after them is validated.
#[test]
fn a_large_valid_input_is_not_cut_by_the_step_budget() {
    let budget = Budget {
        steps: 10_000,
        ..Budget::default()
    };
    let r = bounded(&many_valid(1_000), budget, || false).unwrap();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(r.results.len(), 1);
}

/// A root focus node that uses up its shape checks is cut, with a failure
/// on its root shape; the shapes after it are validated.
#[test]
fn an_exhausted_root_stops_only_itself() {
    let mut body = String::from("ex:S0 sh:targetNode ex:x ; sh:not ex:S1 .\n");
    for i in 1..3_000 {
        let j = i + 1;
        body.push_str(&format!(
            "ex:S{i} sh:property ex:S{j} , ex:T{j} .\nex:T{i} sh:property ex:S{j} , ex:T{j} .\n"
        ));
    }
    body.push_str("ex:Z sh:targetNode ex:y ; sh:property [ sh:path ex:q ; sh:minCount 1 ] .\n");
    let budget = Budget {
        steps: 100_000,
        checks: 100_000,
        ..Budget::default()
    };
    let p = parse(
        &format!("{HEAD}{body}"),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    let g = Graph::new(&[&p.triples]);
    let r = report_over(
        &g,
        Arc::new(|| false),
        None,
        MIN_BATCH,
        budget,
        |_| true,
        now,
    )
    .unwrap();
    let name = |id: Id| match g.term(id) {
        Term::Iri(i) => i.as_str().trim_start_matches("http://example.com/"),
        _ => "_",
    };
    let found: Vec<(&str, &str)> = r
        .results
        .iter()
        .map(|v| (name(v.focus), v.component.as_str()))
        .collect();
    let min_count = format!("{}MinCountConstraintComponent", crate::shacl::SH);
    assert_eq!(found, [("y", min_count.as_str())]);
    // The ladder also passes the depth limit on the way.
    let cut: Vec<&str> = r
        .failures
        .iter()
        .filter(|f| f.kind == FailureKind::Cut && f.message.contains("shape checks"))
        .map(|f| name(f.node))
        .collect();
    assert_eq!(cut, ["S0"], "{:?}", r.failures);
}

/// Shape checks grow with the focus nodes, not faster: 45 property shapes
/// on N = 64,000 and 2N instances, `t(2N) <= 2.2 t(N)` with 5 ms for noise,
/// the median of seven alternating rounds of the validation (base: linear
/// too, but cut at 40 million checks for the whole validation, about
/// 870,000 instances).
#[test]
fn timing_shape_checks_over_many_focus_nodes_are_linear() {
    let graph = |n: usize| {
        let p = parse(
            &format!("{HEAD}{}", many_valid(n)),
            &PrefixMap::default(),
            Syntax::Turtle,
        );
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        p
    };
    let (small, large) = (graph(64_000), graph(128_000));
    let (small, large) = (Graph::new(&[&small.triples]), Graph::new(&[&large.triples]));
    let validate = |g: &Graph| {
        let r = report_over(
            g,
            Arc::new(|| false),
            None,
            MIN_BATCH,
            Budget::default(),
            |_| true,
            now,
        )
        .unwrap();
        assert_eq!((r.results.len(), r.failures.len()), (1, 0));
    };
    let (n, two_n) = median_alternating(&mut || validate(&small), &mut || validate(&large));
    assert!(n >= 0.02, "{n}");
    assert!(two_n <= 2.2 * n + 0.005, "{n} {two_n}");
}

/// A shape that checks itself through sh:node asks for its SPARQL check
/// first from inside another check, where one result is enough. That
/// ask used to size the batch for every focus node to one solution: too
/// many, so the check ran once per focus node.
#[test]
fn a_nested_check_runs_first_and_the_batch_still_serves_every_focus_node() {
    let mut body = format!(
        "{}ex:S sh:property [ sh:path ex:knows ; sh:node ex:S ] .\nex:n0 ex:knows ex:n1 .\n",
        RULE
    );
    for i in 0..50 {
        body.push_str(&format!("ex:n{i} a ex:C ; ex:p 2 .\n"));
    }
    let p = parse(
        &format!("{HEAD}{body}"),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let g = Graph::new(&[&p.triples]);
    QUERIES_RUN.with(|c| c.set((0, 0)));
    let r = report_over(
        &g,
        Arc::new(|| false),
        None,
        1,
        Budget::default(),
        |_| true,
        now,
    )
    .unwrap();
    // A result per focus node, and n0's sh:node one for n1.
    assert_eq!((r.results.len(), r.failures.len()), (51, 0));
    // One batch; n1 runs once on its own, its rows taken by the nested check.
    assert_eq!(QUERIES_RUN.with(|c| c.get()), (1, 1));
}

/// 100 nodes in a chain, all in `ex:C`; every one but n50 has `ex:ok`.
fn deep_chain(targets: &str) -> String {
    let mut data = format!(
        "ex:S sh:targetNode {targets} ; sh:property [ sh:path ex:ok ; sh:minCount 1 ] ; sh:property [ sh:path ex:next ; sh:node ex:S ] .\n"
    );
    for i in 0..100 {
        data.push_str(&format!("ex:n{i} ex:next ex:n{} .\n", i + 1));
        if i != 50 {
            data.push_str(&format!("ex:n{i} ex:ok true .\n"));
        }
    }
    data
}

/// The results of `body` as "focus value component", sorted, and its
/// failures.
fn named(body: &str) -> (Vec<String>, Vec<Failure>) {
    let p = parse(
        &format!("{HEAD}{body}"),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let g = Graph::new(&[&p.triples]);
    let r = report_over(
        &g,
        Arc::new(|| false),
        None,
        MIN_BATCH,
        Budget::default(),
        |_| true,
        now,
    )
    .unwrap();
    let name = |id: Id| match g.term(id) {
        Term::Iri(i) => i
            .as_str()
            .trim_start_matches("http://example.com/")
            .to_string(),
        _ => "_".into(),
    };
    let mut found: Vec<String> = r
        .results
        .iter()
        .map(|x| {
            let component = x
                .component
                .as_str()
                .trim_start_matches(crate::shacl::SH)
                .to_string();
            format!("{} {:?} {component}", name(x.focus), x.value.map(name))
        })
        .collect();
    found.sort();
    (found, r.failures)
}

/// Past 64 nested shapes a check is cut short. It used to count as
/// conforming, silently and for good: the answer for a node depended on
/// which nodes were checked before it.
#[test]
fn the_depth_limit_is_reported_and_never_cached() {
    let run = |targets: &str| named(&deep_chain(targets));
    let at20 = |found: &[String]| -> Vec<String> {
        found
            .iter()
            .filter(|f| f.starts_with("n20 "))
            .cloned()
            .collect()
    };
    // n20 reaches the missing ex:ok of n50 in 30 hops, within the limit:
    // its sh:node violation is real.
    let (alone, failures) = run("ex:n20");
    assert!(failures.is_empty(), "{failures:?}");
    assert!(
        alone.contains(&"n20 Some(\"n21\") NodeConstraintComponent".to_string()),
        "{alone:?}"
    );
    // n0 is 50 hops away: cut, reported. What the cut left unfinished
    // was not remembered, so n20 gets the same answer as alone.
    let (forward, failures) = run("ex:n0 , ex:n20");
    assert_eq!(at20(&forward), at20(&alone));
    assert!(
        failures
            .iter()
            .any(|f| f.kind == FailureKind::Cut && f.message.contains("64")),
        "{failures:?}"
    );
    assert!(!forward.iter().any(|f| f.starts_with("n0 ")), "{forward:?}");
    // The other way round n0 reuses what n20 settled and sees further:
    // a true result, never a false one.
    let (backward, _) = run("ex:n20 , ex:n0");
    assert!(forward.iter().all(|f| backward.contains(f)), "{backward:?}");
}

/// The shapes and data of the audit's `rec1`, a statement a line: ex:A
/// and ex:B refer to each other, ex:x fails ex:A for want of a name, and
/// ex:C asks ex:B about ex:y.
const REC1: [&str; 9] = [
    "ex:A sh:targetNode ex:x .",
    "ex:A sh:property ex:Ap .",
    "ex:Ap sh:path ex:p ; sh:node ex:B .",
    "ex:A sh:property [ sh:path ex:name ; sh:minCount 1 ] .",
    "ex:C sh:targetNode ex:y .",
    "ex:C sh:node ex:B .",
    "ex:B sh:property [ sh:path ex:q ; sh:node ex:A ] .",
    "ex:x ex:p ex:y .",
    "ex:y ex:q ex:x .",
];

/// S7-1: ex:B's answer for ex:y, found while ex:x was assumed to conform
/// to ex:A, was kept when ex:x then failed, so ex:C read a stale "conforms"
/// when ex:A came first: 1 result, and 3 with ex:C first. ex:x has no
/// name, so ex:y fails ex:B, whoever asks and whenever.
#[test]
fn recursive_shapes_give_the_same_results_in_any_order() {
    let a_first = REC1.join("\n");
    let mut lines = REC1;
    lines.rotate_left(4);
    let c_first = lines.join("\n");
    let expected = [
        "x None MinCountConstraintComponent",
        "x Some(\"y\") NodeConstraintComponent",
        "y Some(\"y\") NodeConstraintComponent",
    ];
    for body in [a_first, c_first] {
        let (found, failures) = named(&body);
        assert_eq!(found, expected, "{body}");
        assert!(failures.is_empty(), "{failures:?}");
    }
}

/// Only a check that rested on a recursive reference, or that ran while a
/// provisional answer was logged, has answers to settle: 46,000 checks
/// of a shape graph without recursion settle none, and `rec1` does.
#[test]
fn a_shape_graph_without_recursion_settles_nothing() {
    let settled = |body: &str| {
        SETTLED.with(|c| c.set(0));
        bounded(body, Budget::default(), || false).unwrap();
        SETTLED.with(|c| c.get())
    };
    assert_eq!(settled(&many_valid(1_000)), 0);
    assert!(settled(&REC1.join("\n")) > 0);
}

/// `n` persons in a ring, each with a name and three friends, under a
/// shape that asks every friend to be a person too; then an organisation
/// with no name.
fn ring(n: usize) -> String {
    let mut body = String::from(
        "ex:PersonShape sh:targetClass ex:Person ; sh:property [ sh:path ex:name ; sh:minCount 1 ] , [ sh:path ex:knows ; sh:node ex:PersonShape ] .\nex:OrgShape sh:targetNode ex:o1 ; sh:property [ sh:path ex:name ; sh:minCount 1 ] .\n",
    );
    for i in 0..n {
        let (a, b, c) = ((i + 1) % n, (i * 7 + 3) % n, (i * 13 + 5) % n);
        body.push_str(&format!(
            "ex:p{i} a ex:Person ; ex:name \"P{i}\" ; ex:knows ex:p{a} , ex:p{b} , ex:p{c} .\n"
        ));
    }
    body
}

/// B1-S7-1: past the depth limit every nested answer is unknown and none
/// was kept, so 600 persons who know each other repeated the same walks
/// until the 40 million steps were gone, and the shape after them was not
/// validated. Each root focus node now makes a few hundred shape
/// checks: an allowance of 20,000 is not cut, by checks or by steps.
#[test]
fn a_recursive_shape_over_cyclic_data_does_not_exhaust_the_budget() {
    let budget = Budget {
        checks: 20_000,
        ..Budget::default()
    };
    let r = bounded(&ring(600), budget, || false).unwrap();
    assert_eq!(r.results.len(), 1, "{:?}", r.results);
    assert!(!cut_by_steps(&r) && !cut_by_checks(&r), "{:?}", r.failures);
}

/// Shapes that refer to each other, with data: (name, one statement a
/// line). A contradiction (ex:x conforms to ex:N when it does not conform
/// to ex:M, which asks for ex:N) has no right answer: it is not in the
/// list, and its results do depend on the order.
fn recursive_inputs() -> Vec<(&'static str, Vec<String>)> {
    // ex:D reads ex:B's answer for ex:y from inside the check of ex:x
    // against ex:A, where it is provisional.
    let mut read_inside: Vec<String> = REC1.iter().map(|l| l.to_string()).collect();
    read_inside.extend(
        [
            "ex:A sh:property [ sh:path ex:r ; sh:node ex:D ] .",
            "ex:D sh:property [ sh:path ex:s ; sh:node ex:B ] .",
            "ex:E sh:targetNode ex:w ; sh:node ex:D .",
            "ex:x ex:r ex:w .",
            "ex:w ex:s ex:y .",
        ]
        .map(String::from),
    );
    // ex:A is checked through sh:property, so its results are ex:R's: it
    // is relied on and fails below the root check.
    let below_the_root: Vec<String> = [
        "ex:R sh:targetNode ex:x .",
        "ex:R sh:property ex:A .",
        "ex:A sh:property [ sh:path ex:p ; sh:node ex:B ] .",
        "ex:A sh:property [ sh:path ex:name ; sh:minCount 1 ] .",
        "ex:B sh:property [ sh:path ex:q ; sh:node ex:A ] .",
        "ex:C sh:targetNode ex:y .",
        "ex:C sh:node ex:B .",
        "ex:x ex:p ex:y .",
        "ex:y ex:q ex:x .",
    ]
    .map(String::from)
    .to_vec();
    // A chain short enough for the depth limit whichever constraint comes
    // first; ex:n12 has no ex:ok.
    let mut chain: Vec<String> = vec![
        "ex:S sh:targetNode ex:n0 , ex:n5 , ex:n11 , ex:n20 , ex:n25 .".into(),
        "ex:S sh:property [ sh:path ex:ok ; sh:minCount 1 ] .".into(),
        "ex:S sh:property [ sh:path ex:next ; sh:node ex:S ] .".into(),
        "ex:n28 ex:ok true .".into(),
    ];
    for i in 0..28 {
        chain.push(format!("ex:n{i} ex:next ex:n{} .", i + 1));
        if i != 12 {
            chain.push(format!("ex:n{i} ex:ok true ."));
        }
    }
    // A ring short enough for the depth limit; three persons have no name.
    let mut persons: Vec<String> = vec![
        "ex:PersonShape sh:targetClass ex:Person .".into(),
        "ex:PersonShape sh:property [ sh:path ex:name ; sh:minCount 1 ] .".into(),
        "ex:PersonShape sh:property [ sh:path ex:knows ; sh:node ex:PersonShape ] .".into(),
    ];
    for i in 0..20 {
        persons.push(format!("ex:p{i} a ex:Person ."));
        persons.push(format!(
            "ex:p{i} ex:knows ex:p{} .",
            (i + 1) % 10 + 10 * (i / 10)
        ));
        if i % 4 == 1 {
            persons.push(format!("ex:p{i} ex:knows ex:p{} .", (i * 7 + 3) % 20));
        }
        if ![3, 4, 13].contains(&i) {
            persons.push(format!("ex:p{i} ex:name \"P{i}\" ."));
        }
    }
    vec![
        ("rec1", REC1.map(String::from).to_vec()),
        ("read inside", read_inside),
        ("below the root", below_the_root),
        ("chain", chain),
        ("ring", persons),
    ]
}

/// The class of S7-1: the statements of a graph with shapes that refer to
/// each other, in 50 orders, give the same results. The order of the
/// statements is the order of the root shapes, of a shape's constraints
/// and of a node's values.
#[test]
fn recursive_results_do_not_depend_on_statement_order() {
    for (input, lines) in recursive_inputs() {
        let (expected, failures) = named(&lines.join("\n"));
        assert!(failures.is_empty(), "{input}: {failures:?}");
        assert!(!expected.is_empty(), "{input}");
        // xorshift64: the same orders on every run.
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = |below: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % below as u64) as usize
        };
        for seed in 0..50 {
            let mut shuffled = lines.clone();
            for i in (1..shuffled.len()).rev() {
                shuffled.swap(i, next(i + 1));
            }
            let (found, failures) = named(&shuffled.join("\n"));
            assert!(failures.is_empty(), "{input} {seed}: {failures:?}");
            assert_eq!(
                found,
                expected,
                "{input}, order {seed}:\n{}",
                shuffled.join("\n")
            );
        }
    }
}

/// Inputs with more than one shape, for the order oracle: those of
/// [`recursive_inputs`], and one each for malformed parameters (01), shape
/// typing (02), custom components (03), qualified siblings (04), SPARQL
/// rows (19), the logical constraints and `sh:closed`.
fn order_inputs() -> Vec<(&'static str, String)> {
    const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
    const RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";
    const OWL: &str = "http://www.w3.org/2002/07/owl#";
    let mut inputs: Vec<(&'static str, String)> = recursive_inputs()
        .into_iter()
        .map(|(name, lines)| (name, lines.join("\n")))
        .collect();
    inputs.extend([
        (
            "malformed parameters",
            "ex:S sh:targetNode ex:x ; sh:in \"a\" ; sh:datatype \"xsd:integer\" ; sh:nodeKind sh:Literal .\n\
             ex:T sh:targetNode ex:x ; sh:property [ sh:path ( ex:p ) ; sh:minCount 1 ] , [ sh:path ex:q ; sh:maxCount -0 ] , [ sh:path ex:q ; sh:minCount 2 , 3 ] .\n\
             ex:x ex:q 1 , 2 ."
                .to_string(),
        ),
        (
            "shape typing",
            format!(
                "ex:Kind <{RDFS}subClassOf> sh:NodeShape .\n\
                 ex:K a <{RDFS}Class> , ex:Kind ; sh:property [ sh:path ex:p ; sh:minCount 1 ] .\n\
                 ex:L a <{OWL}Class> ; sh:targetNode ex:y ; sh:nodeKind sh:Literal .\n\
                 ex:M sh:targetClass ex:K ; sh:property [ sh:path ex:q ; sh:maxCount 0 ] .\n\
                 ex:x a ex:K ; ex:q 1 .\nex:z a ex:L ."
            ),
        ),
        (
            "custom components",
            "ex:Limit a sh:ConstraintComponent ; sh:message \"component\" ; sh:parameter [ sh:path ex:limit ] ; sh:validator [ sh:ask \"ASK { FILTER ($value < $limit) }\" ] .\n\
             ex:S sh:targetNode 5 , 8 ; ex:limit 10 , 3 , 7 .\n\
             ex:T sh:targetNode 5 ; sh:message \"shape\" ; ex:limit 6 , 4 .\n\
             sh:ClassConstraintComponent a sh:ConstraintComponent ; sh:parameter [ sh:path sh:class ] ; sh:validator [ sh:ask \"ASK { FILTER (false) }\" ] .\n\
             ex:U sh:targetNode ex:x ; sh:class ex:C , ex:D .\nex:x a ex:C ."
                .to_string(),
        ),
        (
            "qualified siblings",
            "ex:A sh:targetNode ex:x ; sh:property ex:P , ex:PA .\n\
             ex:B sh:targetNode ex:x ; sh:property ex:P , ex:PB .\n\
             ex:P sh:path ex:p ; sh:qualifiedValueShape ex:QP ; sh:qualifiedMinCount 1 ; sh:qualifiedMaxCount 1 ; sh:qualifiedValueShapesDisjoint true .\n\
             ex:PA sh:path ex:p ; sh:qualifiedValueShape ex:QA ; sh:qualifiedMinCount 1 .\n\
             ex:PB sh:path ex:p ; sh:qualifiedValueShape ex:QB .\n\
             ex:QP sh:nodeKind sh:IRI .\nex:QA sh:hasValue ex:a .\nex:QB sh:hasValue ex:b .\n\
             ex:x ex:p ex:a , ex:b , ex:c , ex:d ."
                .to_string(),
        ),
        (
            "SPARQL rows",
            "ex:S sh:targetNode ex:a , ex:b ; sh:sparql [ sh:select \"SELECT $this ?value WHERE { $this <http://example.com/p> ?value . FILTER (?value > 1) }\" ] , [ sh:message \"has q\" ; sh:select \"SELECT $this WHERE { $this <http://example.com/q> ?o }\" ] .\n\
             ex:a ex:p 1 , 2 , 3 ; ex:q 1 .\nex:b ex:p 5 ."
                .to_string(),
        ),
        (
            "logical constraints",
            "ex:S sh:targetNode ex:a , ex:b ; sh:or ( ex:T1 ex:T2 ) ; sh:xone ( ex:T1 ex:T3 ) ; sh:and ( ex:T2 ex:T3 ) ; sh:not ex:T4 .\n\
             ex:T1 sh:nodeKind sh:Literal .\nex:T2 sh:property [ sh:path ex:p ; sh:minCount 1 ] .\n\
             ex:T3 sh:class ex:C .\nex:T4 sh:hasValue ex:b .\nex:a a ex:C ; ex:p 1 .\nex:b ex:p 2 ."
                .to_string(),
        ),
        (
            "a retry that needs a retry (review 1)",
            "ex:Root sh:targetNode ex:x ; sh:property ex:P1 , ex:P2 .\n\
             ex:P1 sh:targetNode ex:x ; sh:path ex:a ; sh:node ex:P1 , ex:Root .\n\
             ex:P2 sh:path ex:b ; sh:minCount 2 .\n\
             ex:x ex:a ex:x ; ex:b ex:x ."
                .to_string(),
        ),
        (
            "a withdrawn failure is no reason to check again (re-check 1)",
            "ex:Root a sh:PropertyShape ; sh:targetNode ex:x ; sh:path ex:p ; sh:property ex:P .\n\
             ex:P a sh:PropertyShape ; sh:path ex:p ; sh:property ex:Root ; sh:node ex:P ; sh:class ex:Missing .\n\
             ex:x ex:p ex:x ."
                .to_string(),
        ),
        (
            "an answer that rested on an outer frame (review 2)",
            "ex:Root sh:targetNode ex:x ; sh:property ex:P ; sh:class ex:Missing .\n\
             ex:P sh:path ex:p ; sh:node ex:P ; sh:not ex:Root .\n\
             ex:C sh:targetNode ex:x ; sh:node ex:P .\n\
             ex:x ex:p ex:x ."
                .to_string(),
        ),
        (
            "closed",
            format!(
                "ex:S sh:targetNode ex:a , ex:b ; sh:closed true ; sh:ignoredProperties ( <{RDF}type> ) ; sh:property [ sh:path ex:p ] .\n\
                 ex:T sh:targetNode ex:a ; sh:property [ sh:path ex:r ; sh:maxCount 1 ] .\n\
                 ex:a ex:p 1 ; ex:q 2 ; ex:r 3 , 4 ; a ex:C .\nex:b ex:q 5 ."
            ),
        ),
    ]);
    inputs
}

/// `text` (after [`HEAD`]) as one triple a line, every IRI in full and
/// every blank node by its number: the order of the lines is the order of
/// the statements and of the values of each parameter.
fn one_triple_a_line(text: &str) -> Vec<String> {
    let p = parse(
        &format!("{HEAD}{text}"),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    assert!(p.errors.is_empty(), "{text}: {:?}", p.errors);
    let node = |n: &crate::syntax::Node| match n {
        crate::syntax::Node::Iri(i) => format!("<{}>", i.as_str()),
        crate::syntax::Node::Blank(b) => format!("_:b{}", b.0),
        crate::syntax::Node::Literal {
            value,
            datatype,
            lang,
            dir,
        } => {
            assert!(dir.is_none());
            crate::syntax::strings::literal(
                value,
                datatype.as_str(),
                lang.map(|l| l.as_str()),
                None,
                &mut |d| format!("<{d}>"),
            )
        }
        crate::syntax::Node::Triple(_) => unreachable!("no triple terms here"),
    };
    p.triples
        .iter()
        .map(|t| format!("{} <{}> {} .", node(&t.s), t.p.as_str(), node(&t.o)))
        .collect()
}

/// What the order may not change: the results (focus node, path, value,
/// component, messages) and the failures, sorted; a blank node is `_`, as
/// its number follows the order.
fn order_view(body: &str) -> (Vec<String>, Vec<String>) {
    let p = parse(
        &format!("{HEAD}{body}"),
        &PrefixMap::default(),
        Syntax::Turtle,
    );
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let g = Graph::new(&[&p.triples]);
    let r = bounded_graph(&g);
    let term = |id: Id| match g.term(id) {
        Term::Blank(_) => "_".to_string(),
        t => format!("{t:?}"),
    };
    let mut results: Vec<String> = r
        .results
        .iter()
        .map(|x| {
            let mut messages: Vec<String> = x
                .computed_messages
                .iter()
                .map(|m| m.0.clone())
                .chain(x.messages.iter().map(|&m| term(m)))
                .collect();
            messages.sort();
            format!(
                "{} {:?} {:?} {} {messages:?}",
                term(x.focus),
                x.path,
                x.value.map(term),
                x.component
            )
        })
        .collect();
    results.sort();
    let mut failures: Vec<String> = r
        .failures
        .iter()
        .map(|f| format!("{:?} {}", f.kind, f.message))
        .collect();
    failures.sort();
    (results, failures)
}

/// The report of `g` with the default budget.
fn bounded_graph(g: &Graph) -> Report {
    report_over(
        g,
        Arc::new(|| false),
        None,
        MIN_BATCH,
        Budget::default(),
        |_| true,
        now,
    )
    .unwrap()
}

/// `lines` in the order seed `seed` gives (xorshift64, the same on every
/// run).
fn shuffled(lines: &[String], seed: u64) -> Vec<String> {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut out = lines.to_vec();
    for i in (1..out.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        out.swap(i, (state % (i as u64 + 1)) as usize);
    }
    out
}

/// The order oracle (tickets 01 to 05): every input with more than one
/// shape, one triple a line, gives the same results and failures in 20
/// seeded orders of its statements and of the values of each parameter.
/// `SHACL_SHUFFLE_SEED` replays one seed.
#[test]
fn results_do_not_depend_on_the_order_of_statements_or_values() {
    let seeds: Vec<u64> = match std::env::var("SHACL_SHUFFLE_SEED") {
        Ok(s) => vec![s.parse().expect("SHACL_SHUFFLE_SEED is a number")],
        Err(_) => (1..=20).collect(),
    };
    for (input, text) in order_inputs() {
        let lines = one_triple_a_line(&text);
        let expected = order_view(&lines.join("\n"));
        assert!(!expected.0.is_empty(), "{input}: no result to compare");
        for &seed in &seeds {
            let order = shuffled(&lines, seed);
            assert_eq!(
                order_view(&order.join("\n")),
                expected,
                "{input}: replay with SHACL_SHUFFLE_SEED={seed}\n{}",
                order.join("\n")
            );
        }
    }
}

/// Neon review item 3: an answer that was unknown while an outer check
/// was taken to conform is not kept once that check fails. ex:S on ex:y
/// is unknown in the first pass (ex:Back rests on ex:R, and ex:Inc has a
/// pattern the engine does not take); ex:R fails on sh:class, so in the
/// second pass ex:Back, and with it ex:S, does not conform.
#[test]
fn an_unknown_answer_that_rested_on_a_failed_check_is_asked_again() {
    let (found, failures) = named(
        "ex:R sh:targetNode ex:x ; sh:property [ sh:path ex:p ; sh:node ex:S ] ; sh:class ex:Missing .\n\
         ex:S sh:and ( ex:Back ex:Inc ) .\n\
         ex:Back sh:property [ sh:path ex:q ; sh:node ex:R ] .\n\
         ex:Inc sh:pattern \"(\" .\n\
         ex:x ex:p ex:y .\nex:y ex:q ex:x .",
    );
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert_eq!(
        found,
        [
            "x Some(\"x\") ClassConstraintComponent",
            "x Some(\"y\") NodeConstraintComponent"
        ]
    );
}

/// Neon re-check 1: ex:P's failure rested on ex:Root, which then failed
/// and withdrew it; checked directly through sh:property, the next pass
/// was the same, and the passes went on until the check allowance ran
/// out, with a false cut and no results. A pass that learns nothing new
/// is the last.
#[test]
fn a_withdrawn_failure_is_no_reason_to_check_again() {
    let budget = Budget {
        checks: 10_000,
        ..Budget::default()
    };
    let r = bounded(
        "ex:Root a sh:PropertyShape ; sh:targetNode ex:x ; sh:path ex:p ; sh:property ex:P .\n\
         ex:P a sh:PropertyShape ; sh:path ex:p ; sh:property ex:Root ; sh:node ex:P ; sh:class ex:Missing .\n\
         ex:x ex:p ex:x .",
        budget,
        || false,
    )
    .unwrap();
    assert!(!cut_by_checks(&r) && !cut_by_steps(&r), "{:?}", r.failures);
    assert!(!r.results.is_empty());
}

/// ex:x against `sh:not ex:S1`, where ex:S1 to ex:S2999 and ex:T1 to
/// ex:T2999 are a ladder of `rung` (`sh:node` or `sh:property`): ex:Si and
/// ex:Ti each have both ex:Si+1 and ex:Ti+1 as its value. No path step is
/// ever taken. The checks double with every level, unless an answer is
/// kept for each shape.
fn ladder(
    rung: &str,
    budget: Budget,
    cancel: impl Fn() -> bool + Send + Sync + 'static,
) -> Option<Report> {
    let mut body = String::from("ex:S0 sh:targetNode ex:x ; sh:not ex:S1 .\n");
    for i in 1..3_000 {
        let j = i + 1;
        body.push_str(&format!(
            "ex:S{i} {rung} ex:S{j} , ex:T{j} .\nex:T{i} {rung} ex:S{j} , ex:T{j} .\n"
        ));
    }
    bounded(&body, budget, cancel)
}

/// A `sh:property` ladder checks its shapes directly and keeps no answer:
/// its checks are polled.
#[test]
fn cancelling_stops_inside_shape_checks() {
    let polls = Arc::new(AtomicUsize::new(0));
    let counted = polls.clone();
    // The poll before the focus node, two more, then the fourth stops.
    let cancel = move || counted.fetch_add(1, Ordering::Relaxed) >= 3;
    assert!(ladder("sh:property", Budget::default(), cancel).is_none());
    assert_eq!(polls.load(Ordering::Relaxed), 4);
}

#[test]
fn shape_checks_stop_at_the_allowance_of_the_focus_node() {
    let polls = Arc::new(AtomicUsize::new(0));
    let counted = polls.clone();
    let cancel = move || {
        counted.fetch_add(1, Ordering::Relaxed);
        false
    };
    let budget = Budget {
        checks: 100_000,
        ..Budget::default()
    };
    let r = ladder("sh:property", budget, cancel).unwrap();
    // sh:not over a check the allowance cut short would say ex:x conforms
    // to ex:S1: a false violation.
    assert!(r.results.is_empty(), "{:?}", r.results);
    assert!(cut_by_checks(&r), "{:?}", r.failures);
    // The poll before the focus node, then one per POLL_EVERY checks and
    // values looked at (one value a check) up to the allowance: no check
    // ran past it.
    assert_eq!(
        polls.load(Ordering::Relaxed) as u64,
        1 + 2 * budget.checks / POLL_EVERY
    );
}

/// A `sh:node` ladder asks whether ex:x conforms, and past the depth limit
/// no answer was kept: the checks doubled with every level until the step
/// budget ended the validation. The unknown answer is kept for the focus
/// node, so each shape down to the limit is checked once.
#[test]
fn a_node_ladder_ends_at_the_depth_limit_not_at_the_step_budget() {
    let budget = Budget {
        steps: 1_000,
        ..Budget::default()
    };
    let r = ladder("sh:node", budget, || false).unwrap();
    // sh:not over a check the depth limit cut short says nothing.
    assert!(r.results.is_empty(), "{:?}", r.results);
    assert!(!cut_by_steps(&r), "{:?}", r.failures);
    assert!(
        r.failures
            .iter()
            .all(|f| f.kind == FailureKind::Cut && f.message.contains("64")),
        "{:?}",
        r.failures
    );
    assert!(!r.failures.is_empty());
}

#[test]
fn a_target_may_use_minus() {
    let body = "ex:S sh:target [ a sh:SPARQLTarget ; sh:select \"SELECT ?this WHERE { ?this <http://example.com/p> ?o MINUS { ?this <http://example.com/skip> ?x } }\" ] ; sh:property [ sh:path ex:q ; sh:minCount 1 ] .\nex:a ex:p 1 .\nex:b ex:p 1 ; ex:skip 1 .";
    let (n, _, failures) = report(body, || false).unwrap();
    assert_eq!((n, failures), (1, 0));
    // A constraint may not.
    let body = "ex:S sh:targetNode ex:a ; sh:sparql [ sh:select \"SELECT $this WHERE { $this ?p ?o MINUS { $this ?p 1 } }\" ] .";
    assert_eq!(report(body, || false).unwrap().2, 1);
}

/// Chain of `n` nested `sh:inversePath` steps ending at `ex:p`, as flat
/// triples (a nested blank node syntax would be as deep as the path).
fn long_path(n: usize) -> String {
    let mut body = String::from(
        "ex:S sh:targetNode ex:a ; sh:property [ sh:path _:b0 ; sh:minCount 1 ] .\nex:b ex:p ex:a .\n",
    );
    for i in 0..n {
        body.push_str(&format!("_:b{i} sh:inversePath _:b{} .\n", i + 1));
    }
    // n + 1 inverses in all.
    body.push_str(&format!("_:b{n} sh:inversePath ex:p .\n"));
    body
}

/// A path that contains itself expanded without end before validation
/// started. It is a failure on the shape's `sh:path`.
#[test]
fn a_cyclic_path_is_a_failure_that_says_so() {
    let r = bounded(
        "ex:S sh:targetNode ex:a ; sh:property [ sh:path _:a ; sh:minCount 1 ] .\n_:a sh:alternativePath ( _:a _:a ) .",
        Budget::default(),
        || false,
    )
    .unwrap();
    assert_eq!(r.results.len(), 0);
    assert_eq!(r.failures.len(), 1, "{:?}", r.failures);
    assert_eq!(r.failures[0].kind, FailureKind::Path);
    assert!(r.failures[0].triple.is_some());
    assert!(
        r.failures[0].message.contains("too large"),
        "{}",
        r.failures[0].message
    );
}

/// A4-03: a sequence of one member, a list that does not end and a path
/// node with two operators were each read as some other path, whose
/// missing values were a violation of the data. Each is a failure on the
/// shape's `sh:path`.
#[test]
fn a_malformed_path_is_a_failure_not_a_violation() {
    const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
    for path in [
        "sh:path ( ex:p )".to_string(),
        format!(
            "sh:path _:a .\n_:a <{RDF}first> ex:p ; <{RDF}rest> _:b .\n_:b <{RDF}first> ex:q ; <{RDF}rest> _:a .\nex:S sh:maxCount 9"
        ),
        "sh:path [ sh:inversePath ex:p ; sh:zeroOrMorePath ex:p ]".to_string(),
        "sh:path [ sh:alternativePath ( ex:p ) ]".to_string(),
        "sh:path [ sh:alternativePath ex:p ]".to_string(),
        "sh:path [ sh:inversePath ex:p , ex:q ]".to_string(),
    ] {
        assert_eq!(
            found(&format!(
                "ex:S sh:targetNode ex:x ; sh:minCount 1 ; {path} ."
            )),
            (0, vec![FailureKind::Path]),
            "{path}"
        );
    }
}

#[test]
fn timing_a_path_too_deep_to_read_is_a_failure_not_a_skip() {
    // 11 steps validate: an odd number of inverses reaches b, backwards
    // along ex:p.
    let r = bounded(&long_path(10), Budget::default(), || false).unwrap();
    assert_eq!(
        (r.results.len(), r.failures.len()),
        (0, 0),
        "{:?}",
        r.failures
    );
    // The same with the value missing is a violation.
    let missing = long_path(10).replace("ex:b ex:p ex:a .", "");
    let r = bounded(&missing, Budget::default(), || false).unwrap();
    assert_eq!((r.results.len(), r.failures.len()), (1, 0));
    // 20,000 steps cannot be read: reported on the shape's sh:path.
    let start = std::time::Instant::now();
    let r = bounded(&long_path(20_000), Budget::default(), || false).unwrap();
    assert_eq!(r.results.len(), 0);
    assert_eq!(r.failures.len(), 1, "{:?}", r.failures);
    assert_eq!(r.failures[0].kind, FailureKind::Path);
    assert!(r.failures[0].triple.is_some());
    assert!(start.elapsed().as_secs_f64() < 5.0);
    // A path that is not a path at all is the same.
    let r = bounded(
        "ex:S sh:targetNode ex:a ; sh:property [ sh:path ( ) ; sh:minCount 1 ] .",
        Budget::default(),
        || false,
    )
    .unwrap();
    assert_eq!(r.failures.len(), 1);
    // Deactivated: skipped by choice.
    let r = bounded(
        "ex:S sh:targetNode ex:a ; sh:property [ sh:path ( ) ; sh:deactivated true ] .",
        Budget::default(),
        || false,
    )
    .unwrap();
    assert!(r.failures.is_empty());
}
