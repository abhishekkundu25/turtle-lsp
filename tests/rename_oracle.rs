//! The rename oracle for Turtle, TriG, SPARQL, RDF/XML and the OWL syntaxes:
//! each case sends a rename to the server over a workspace of files, applies
//! the answer and reads every file's graph again (`tests/support/rename.rs`).
//! The expected graphs are written here as N-Quads lines, not computed by
//! the code under test. The JSON-LD cases are in
//! `tests/rename_oracle_jsonld.rs`.

#[path = "support/rename.rs"]
mod rename;

use rename::{Outcome, Workspace};

#[test]
fn a_term_rename_across_two_files_keeps_both_graphs() {
    let mut w = Workspace::new(
        "two-files",
        &[
            (
                "a.ttl",
                "@prefix ex: <http://example.org/> .\nex:old a ex:Thing ; ex:knows [ ex:name \"A\" ] .\n",
            ),
            (
                "sub/b.ttl",
                "@prefix e: <http://example.org/> .\n<#me> e:knows e:old , <http://example.org/old> .\n",
            ),
        ],
    );
    // `sub/b.ttl` stays closed: the rename reaches the file on disk.
    let outcome = w.rename("a.ttl", "ex:old", 4, "ex:new");
    assert_eq!(
        outcome,
        Outcome::Edited(vec!["a.ttl".into(), "sub/b.ttl".into()])
    );
    w.assert_graph(
        "a.ttl",
        &[
            "<http://example.org/new> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <http://example.org/Thing> .",
            "<http://example.org/new> <http://example.org/knows> _:b0 .",
            "_:b0 <http://example.org/name> \"A\" .",
        ],
    );
    w.assert_graph(
        "sub/b.ttl",
        &["<ROOT/sub/b.ttl#me> <http://example.org/knows> <http://example.org/new> ."],
    );
    assert_eq!(
        w.text("sub/b.ttl"),
        "@prefix e: <http://example.org/> .\n<#me> e:knows e:new , <http://example.org/new> .\n"
    );
    // And back: the first texts, byte for byte.
    let back = w.rename("a.ttl", "ex:new", 4, "ex:old");
    assert_eq!(
        back,
        Outcome::Edited(vec!["a.ttl".into(), "sub/b.ttl".into()])
    );
    assert!(w.text("a.ttl").contains("ex:old a ex:Thing"));
    assert!(
        w.text("sub/b.ttl")
            .contains("e:old , <http://example.org/old>")
    );
}

const RDF_TYPE: &str = "<http://www.w3.org/1999/02/22-rdf-syntax-ns#type>";
const OWL_CLASS: &str = "<http://www.w3.org/2002/07/owl#Class>";

/// The message of a refusal names `file` and a line.
#[track_caller]
fn names_file_and_line(message: &str, file: &str) {
    assert!(
        message.contains(file) && message.contains(": line "),
        "the refusal names no file and line: {message}"
    );
}

/// S5b-3: a broken Functional file blocks a rename only of an IRI one of
/// its names may write. Its keywords, and the words of its comments and
/// strings, write none.
#[test]
fn a_broken_functional_file_blocks_only_the_names_it_may_write() {
    let broken = "Prefix(:=<http://other.example/o#>)\nOntology(<http://other.example/o>\n\
         # the pump station\nDeclaration(Class(:A))\nSubClassOf(:A )\n)\n";
    let mut w = Workspace::new(
        "ofn-words",
        &[
            (
                "data.ttl",
                "@prefix ex: <http://example.org/> .\nex:Ontology a ex:Thing .\nex:pump a ex:Thing .\n",
            ),
            ("broken.ofn", broken),
        ],
    );
    let thing = format!("{RDF_TYPE} <http://example.org/Thing> .");
    for (old, new) in [("Ontology", "Onto2"), ("pump", "pump2")] {
        let outcome = w.rename("data.ttl", &format!("ex:{old}"), 4, new);
        assert_eq!(outcome.edited(old), ["data.ttl"]);
    }
    w.assert_graph(
        "data.ttl",
        &[
            &format!("<http://example.org/Onto2> {thing}"),
            &format!("<http://example.org/pump2> {thing}"),
        ],
    );
    assert_eq!(w.text("broken.ofn"), broken);
    // A name the broken file writes is not renamed around it.
    let mut w = Workspace::new(
        "ofn-names",
        &[
            ("data.ttl", "<http://other.example/o#A> a <urn:Thing> .\n"),
            ("broken.ofn", broken),
        ],
    );
    let message = w
        .rename("data.ttl", "o#A", 1, "B")
        .refusal("a name of the broken file");
    names_file_and_line(&message, "broken.ofn");
}

/// A3-2: the reader of OWL/XML joins the text of an `<IRI>` across a
/// comment. In an axiom it dropped for an error no use is recorded: the
/// rename is refused, not done around the file.
#[test]
fn a_use_in_a_broken_owl_xml_axiom_refuses_the_rename() {
    let ontology = |body: &str| {
        format!(
            "<?xml version=\"1.0\"?>\n<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\">\n{body}\n</Ontology>\n"
        )
    };
    let broken = ontology(
        "<AnnotationAssertion><AnnotationProperty IRI=\"urn:p\"/><IRI>urn:Wid<!--c-->get</IRI></AnnotationAssertion>",
    );
    let ttl = format!("<urn:Widget> a {OWL_CLASS} .\n");
    let mut w = Workspace::new("owx-joined", &[("data.ttl", &ttl), ("broken.owx", &broken)]);
    let outcome = w.rename("data.ttl", "urn:Widget", 5, "urn:Gadget");
    names_file_and_line(&outcome.refusal("a use in pieces"), "broken.owx");
    // The same broken axiom about another IRI blocks nothing.
    let other = broken.replace("urn:Wid<!--c-->get", "urn:Oth<!--c-->er");
    let mut w = Workspace::new(
        "owx-joined-other",
        &[("data.ttl", &ttl), ("broken.owx", &other)],
    );
    let outcome = w.rename("data.ttl", "urn:Widget", 5, "urn:Gadget");
    assert_eq!(outcome.edited("no use in the broken file"), ["data.ttl"]);
    w.assert_graph(
        "data.ttl",
        &[&format!("<urn:Gadget> {RDF_TYPE} {OWL_CLASS} .")],
    );
}

/// A3-14: a prefix declared with a relative IRI, under `xml:base`. The
/// abbreviated IRI of a broken axiom is a use that only the resolved
/// namespace shows.
#[test]
fn a_use_under_a_relative_owl_xml_prefix_refuses_the_rename() {
    let owx = |local: &str| {
        format!(
            "<?xml version=\"1.0\"?>\n<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\" xml:base=\"http://example.org/\">\n\
             <Prefix name=\"GO\" IRI=\"GO_\"/>\n<SubClassOf><Class abbreviatedIRI=\"GO:{local}\"/></SubClassOf>\n</Ontology>\n"
        )
    };
    let ttl = format!("<http://example.org/GO_0001> a {OWL_CLASS} .\n");
    let mut w = Workspace::new(
        "owx-relative",
        &[("data.ttl", &ttl), ("broken.owx", &owx("0001"))],
    );
    let message = w
        .rename("data.ttl", "GO_0001", 1, "<http://example.org/GO_0009>")
        .refusal("a use under a relative prefix");
    names_file_and_line(&message, "broken.owx");
    let mut w = Workspace::new(
        "owx-relative-other",
        &[("data.ttl", &ttl), ("broken.owx", &owx("0002"))],
    );
    let outcome = w.rename("data.ttl", "GO_0001", 1, "<http://example.org/GO_0009>");
    assert_eq!(outcome.edited("no use in the broken file"), ["data.ttl"]);
    w.assert_graph(
        "data.ttl",
        &[&format!(
            "<http://example.org/GO_0009> {RDF_TYPE} {OWL_CLASS} ."
        )],
    );
}

/// A1-12: a query keeps `<http://example.org/a/../b>` and
/// `<http://example.org/b>` apart, so a rename of one leaves the other, and
/// the query answers after it as before, with the new IRI for the old.
#[test]
fn two_iris_a_query_keeps_apart_are_renamed_apart() {
    let query = "BASE <http://example.org/>\nSELECT ?v WHERE { VALUES ?v { <http://example.org/a/../b> <http://example.org/b> } }\n";
    let mut w = Workspace::new(
        "dot-segments",
        &[("q.rq", query), ("data.ttl", "<urn:s> <urn:p> 1 .\n")],
    );
    assert_eq!(
        w.query("q.rq"),
        ["<http://example.org/a/../b>", "<http://example.org/b>"]
    );
    let outcome = w.rename("q.rq", "a/../b", 1, "<urn:new>");
    assert_eq!(outcome.edited("the IRI with dot segments"), ["q.rq"]);
    assert_eq!(
        w.text("q.rq"),
        query.replace("<http://example.org/a/../b>", "<urn:new>")
    );
    assert_eq!(w.query("q.rq"), ["<urn:new>", "<http://example.org/b>"]);
}

/// A1-04: the `?x` that only the `MINUS` of a `SELECT *` subquery names is
/// the subquery's own variable: renaming the outer `?x` leaves it.
#[test]
fn a_variable_private_to_a_subquery_keeps_its_name() {
    let query = "SELECT ?x WHERE { VALUES ?x { 1 } { SELECT * WHERE { VALUES ?y { 2 } MINUS { ?x <urn:p> ?y } } } }\n";
    let mut w = Workspace::new("minus-variable", &[("q.rq", query)]);
    let rows = w.query("q.rq");
    let outcome = w.rename("q.rq", "?x", 1, "outer");
    assert_eq!(outcome.edited("the outer variable"), ["q.rq"]);
    assert_eq!(
        w.text("q.rq"),
        "SELECT ?outer WHERE { VALUES ?outer { 1 } { SELECT * WHERE { VALUES ?y { 2 } MINUS { ?x <urn:p> ?y } } } }\n"
    );
    assert_eq!(w.query("q.rq"), rows);
}

const RDF_NS: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";

/// b2-T1-10: a broken RDF/XML file that spells the IRI through an entity
/// of its DOCTYPE, where the grammar read no use: the rename is refused,
/// not done in the Turtle file alone.
#[test]
fn a_broken_rdfxml_file_that_builds_the_name_with_an_entity_refuses_the_rename() {
    let rdf = |value: &str| {
        format!(
            "<!DOCTYPE rdf:RDF [<!ENTITY last \"o\">]>\n<rdf:RDF xmlns:rdf=\"{RDF_NS}\"><rdf:Description rdf:ab'out=\"{value}\"/></rdf:RDF>\n"
        )
    };
    let ttl = "<urn:Foo> a <urn:Class> .\n";
    for value in ["urn:Fo&last;", "urn:Fo&#00000000111;"] {
        let mut w = Workspace::new("rdfxml-entity", &[("a.ttl", ttl), ("b.rdf", &rdf(value))]);
        let outcome = w.rename("a.ttl", "urn:Foo", 3, "Bar");
        names_file_and_line(&outcome.refusal(value), "b.rdf");
    }
    // The same broken file about another IRI blocks nothing.
    let mut w = Workspace::new(
        "rdfxml-entity-other",
        &[("a.ttl", ttl), ("b.rdf", &rdf("urn:Other"))],
    );
    assert_eq!(
        w.rename("a.ttl", "urn:Foo", 3, "Bar").edited("no use"),
        ["a.ttl"]
    );
    w.assert_graph("a.ttl", &[&format!("<urn:Bar> {RDF_TYPE} <urn:Class> .")]);
}

/// A2-13: an `<!ATTLIST …>` shown in a comment declares nothing, and the
/// file is renamed with the others.
#[test]
fn an_attlist_example_in_a_comment_blocks_no_rename() {
    let rdf = format!(
        "<?xml version=\"1.0\"?>\n<!-- no default: <!ATTLIST ex:p rdf:type CDATA \"urn:Foo\"> -->\n<rdf:RDF xmlns:rdf=\"{RDF_NS}\"><rdf:Description rdf:about=\"urn:Foo\"/><rdf:Description rdf:about=\"urn:s\"><rdf:type rdf:resource=\"urn:Foo\"/></rdf:Description></rdf:RDF>\n"
    );
    let mut w = Workspace::new(
        "rdfxml-attlist",
        &[("a.ttl", "<urn:Foo> a <urn:Class> .\n"), ("b.rdf", &rdf)],
    );
    let outcome = w.rename("a.ttl", "urn:Foo", 3, "Bar");
    assert_eq!(
        outcome.edited("an ATTLIST in a comment"),
        ["a.ttl", "b.rdf"]
    );
    w.assert_graph("b.rdf", &[&format!("<urn:s> {RDF_TYPE} <urn:Bar> .")]);
    w.assert_graph("a.ttl", &[&format!("<urn:Bar> {RDF_TYPE} <urn:Class> .")]);
}

/// B1/S8/B2: a statement that error recovery skipped records no use, but
/// its names are the term's all the same: every one of them is renamed,
/// prefixed names and full IRIs, and the graph the file gives is the one
/// before with the new name.
#[test]
fn a_use_in_a_skipped_statement_is_renamed() {
    let head = "@prefix ex: <http://example.org/> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n";
    let a = format!("{head}ex:Pump a ex:Class .\n");
    let b = format!(
        "{head}ex:Big rdfs:subClassOf ex:Pump .\nex:x ex:p ex:o ,, ex:Pump ; rdfs:seeAlso <http://example.org/Pump> .\nex:y a ex:Pump .\n"
    );
    let mut w = Workspace::new("skipped", &[("a.ttl", &a), ("b.ttl", &b)]);
    let mut expected: Vec<String> = (w.graph("b.ttl").iter())
        .map(|l| l.replace("Pump", "Motor"))
        .collect();
    expected.sort();
    let outcome = w.rename("a.ttl", "ex:Pump", 3, "Motor");
    assert_eq!(
        outcome.edited("uses in a skipped statement"),
        ["a.ttl", "b.ttl"]
    );
    let text = w.text("b.ttl");
    assert!(!text.contains("Pump"), "a use is left:\n{text}");
    assert_eq!(text, b.replace("Pump", "Motor"));
    let mut got = w.graph("b.ttl");
    got.sort();
    assert_eq!(got, expected);
}

/// B1/S8/B3: the query of a shape in a closed file names the term only in
/// its string: the rename reaches it, and the query reads the new IRI.
#[test]
fn a_query_of_a_closed_shapes_file_is_renamed() {
    let shapes = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n@prefix ex: <http://example.org/> .\nex:P sh:declare [ sh:prefix \"ex\" ; sh:namespace \"http://example.org/\" ] .\nex:S sh:sparql [ sh:prefixes ex:P ; sh:select \"SELECT $this WHERE { $this ex:price ?v }\" ] .\n";
    let mut w = Workspace::new(
        "closed-shapes",
        &[
            (
                "a.ttl",
                "@prefix ex: <http://example.org/> .\nex:a ex:price 1 .\n",
            ),
            ("shapes.ttl", shapes),
        ],
    );
    let outcome = w.rename("a.ttl", "ex:price", 3, "cost");
    assert_eq!(outcome.edited("a use in a query"), ["a.ttl", "shapes.ttl"]);
    assert_eq!(w.text("shapes.ttl"), shapes.replace("ex:price", "ex:cost"));
}

/// A1/A4/A4-06: y.ttl writes `b:` from the settings and no `a:`. Renaming
/// the shared `a:` of prefixes.ttl to `b` would make y.ttl read
/// prefixes.ttl's namespace: refused, naming y.ttl, and every graph stays.
#[test]
fn a_shared_prefix_is_not_renamed_to_a_name_another_served_file_uses() {
    let files = [
        ("prefixes.ttl", "@prefix a: <http://a.example/> .\n"),
        ("x.ttl", "a:s a:p a:o .\n"),
        ("y.ttl", "b:s b:p b:o .\n"),
    ];
    let settings = serde_json::json!({ "prefixes": { "b": "http://settings.example/" } });
    let mut w = Workspace::with_settings("served-taken", &files, settings);
    let before = w.graphs();
    let message = w
        .rename("prefixes.ttl", "a:", 1, "b")
        .refusal("a used name");
    assert!(
        message.contains("prefix 'b:' is already used in") && message.contains("y.ttl"),
        "{message}"
    );
    assert_eq!(w.graphs(), before);
    // The same name back is no change.
    assert_eq!(
        w.rename("prefixes.ttl", "a:", 1, "a"),
        Outcome::Edited(vec![])
    );
}

/// B1/S8/B1: `<#a>` names an IRI relative to the file's URL. Renamed, it
/// stays relative: the file never takes the path it has on this machine,
/// and a rename back gives the first text. A new IRI outside that base is
/// refused, not written in full.
#[test]
fn a_relative_iri_stays_relative() {
    let text = "<#a> <#p> <other.ttl#b> .\n";
    let mut w = Workspace::new("relative", &[("a.ttl", text)]);
    let outcome = w.rename("a.ttl", "<#a>", 2, "new");
    assert_eq!(outcome.edited("a relative IRI"), ["a.ttl"]);
    assert_eq!(w.text("a.ttl"), "<#new> <#p> <other.ttl#b> .\n");
    w.assert_graph(
        "a.ttl",
        &["<ROOT/a.ttl#new> <ROOT/a.ttl#p> <ROOT/other.ttl#b> ."],
    );
    let outcome = w.rename("a.ttl", "<other.ttl#b>", 11, "c");
    assert_eq!(outcome.edited("a relative IRI"), ["a.ttl"]);
    assert_eq!(w.text("a.ttl"), "<#new> <#p> <other.ttl#c> .\n");
    w.rename("a.ttl", "<#new>", 2, "a").edited("back");
    w.rename("a.ttl", "<other.ttl#c>", 11, "b").edited("back");
    assert_eq!(w.text("a.ttl"), text);
    // A relative new name, as prepareRename shows the use, is read where
    // the use is.
    w.rename("a.ttl", "<#a>", 2, "<#x>")
        .edited("a relative new name");
    assert_eq!(w.text("a.ttl"), "<#x> <#p> <other.ttl#b> .\n");
    w.rename("a.ttl", "<#x>", 2, "<#a>").edited("back");
    let message = w
        .rename("a.ttl", "<#a>", 2, "http://example.org/x")
        .refusal("outside the base");
    names_file_and_line(&message, "a.ttl");
}

/// A1/S6/S6-5: in OWL/XML with no `xml:base`, `IRI="#A"` is read against
/// the file's URL and stays relative to it.
#[test]
fn a_relative_owl_xml_iri_without_xml_base_stays_relative() {
    let owx = "<?xml version=\"1.0\"?>\n<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\" ontologyIRI=\"http://example.org/o\">\n<Declaration><Class IRI=\"#A\"/></Declaration>\n</Ontology>\n";
    let mut w = Workspace::new("relative-owx", &[("o.owx", owx)]);
    let outcome = w.rename("o.owx", "#A", 1, "Z");
    assert_eq!(outcome.edited("a relative OWL/XML IRI"), ["o.owx"]);
    assert_eq!(w.text("o.owx"), owx.replace("\"#A\"", "\"#Z\""));
    w.rename("o.owx", "#Z", 1, "A").edited("back");
    assert_eq!(w.text("o.owx"), owx);
}

/// A1/A1/A1-05: in an update, `ex:` of the first operation is declared
/// nowhere, and the second declares its own. A rename at the first one
/// renames the first operation's names; the second's stay.
#[test]
fn an_undeclared_prefix_of_an_update_is_renamed_where_it_is_undeclared() {
    let update =
        "INSERT DATA { ex:a ex:p 1 } ;\nPREFIX ex: <urn:x:>\nINSERT DATA { ex:b ex:p 2 }\n";
    let mut w = Workspace::new("undeclared-prefix", &[("u.ru", update)]);
    let outcome = w.rename("u.ru", "ex:a", 1, "local");
    assert_eq!(outcome.edited("an undeclared prefix"), ["u.ru"]);
    assert_eq!(
        w.text("u.ru"),
        "INSERT DATA { local:a local:p 1 } ;\nPREFIX ex: <urn:x:>\nINSERT DATA { ex:b ex:p 2 }\n"
    );
}
