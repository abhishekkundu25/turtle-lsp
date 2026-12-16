//! The rename oracle for Turtle, TriG, SPARQL, RDF/XML and the OWL syntaxes:
//! each case sends a rename to the server over a workspace of files, applies
//! the answer and reads every file's graph again (`tests/support/rename.rs`).
//! The expected graphs are written here as N-Quads lines, not computed by
//! the code under test. The JSON-LD cases are in
//! `tests/rename_oracle_jsonld.rs`.

#[path = "support/rename.rs"]
mod rename;

use rename::{Outcome, Place, Workspace};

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

// ---- ticket 15: the rename oracle over a workspace of every syntax ----

const ONTO: &str = "http://example.org/onto#";

/// One small graph in the eight RDF syntaxes (`prefixes.ttl` gives `ex:`,
/// `owl:` and `sh:`; a JSON-LD file reads a `file:` context, another uses
/// `@vocab`), a SHACL shape with a query, and two queries.
fn every_syntax() -> Vec<(&'static str, String)> {
    let files = [
        (
            "prefixes.ttl",
            "@prefix ex: <http://example.org/onto#> .\n@prefix owl: <http://www.w3.org/2002/07/owl#> .\n@prefix sh: <http://www.w3.org/ns/shacl#> .\n",
        ),
        (
            "a.ttl",
            "@prefix l: <http://example.org/onto#> .\nl:Pump a owl:Class .\nex:flow a owl:DatatypeProperty .\nex:p1 a l:Pump ; ex:flow \"3\"^^ex:litres .\n<#p2> a l:Pump ; ex:flow \"8\"^^ex:litres .\n",
        ),
        (
            "b.trig",
            "ex:g { ex:p3 a ex:Pump ; ex:flow \"4\"^^ex:litres . }\n",
        ),
        (
            "c.nt",
            "<http://example.org/onto#p4> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <http://example.org/onto#Pump> .\n<http://example.org/onto#p4> <http://example.org/onto#flow> \"5\"^^<http://example.org/onto#litres> .\n",
        ),
        (
            "d.nq",
            "<http://example.org/onto#p5> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <http://example.org/onto#Pump> <http://example.org/onto#g2> .\n",
        ),
        (
            "ctx.jsonld",
            r#"{"@context":{"ex":"http://example.org/onto#","Pump":"ex:Pump","flow":{"@id":"ex:flow","@type":"ex:litres"}}}"#,
        ),
        (
            "e.jsonld",
            r#"{"@context":"ctx.jsonld","@id":"ex:p6","@type":"Pump","flow":"6"}"#,
        ),
        // A term by `@vocab`, with a value type: a rename of `flow` to
        // `rate` would give the type to the other node's `rate` (b2-T1-8).
        (
            "k.jsonld",
            r#"{"@context":{"@vocab":"http://example.org/onto#","flow":{"@type":"@id"}},"@graph":[{"@id":"http://example.org/onto#k1","flow":"http://example.org/onto#x"},{"@id":"http://example.org/onto#k2","rate":"y"}]}"#,
        ),
        (
            "f.rdf",
            "<?xml version=\"1.0\"?>\n<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:ex=\"http://example.org/onto#\">\n  <ex:Pump rdf:about=\"http://example.org/onto#p7\">\n    <ex:flow rdf:datatype=\"http://example.org/onto#litres\">7</ex:flow>\n  </ex:Pump>\n</rdf:RDF>\n",
        ),
        (
            "g.ofn",
            "Prefix(ex:=<http://example.org/onto#>)\nOntology(<http://example.org/onto>\nDeclaration(Class(ex:Pump))\nClassAssertion(ex:Pump ex:p8)\nDataPropertyAssertion(ex:flow ex:p8 \"8\"^^ex:litres)\n)\n",
        ),
        (
            "h.owx",
            "<?xml version=\"1.0\"?>\n<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\" ontologyIRI=\"http://example.org/onto2\">\n<Prefix name=\"ex\" IRI=\"http://example.org/onto#\"/>\n<Declaration><Class abbreviatedIRI=\"ex:Pump\"/></Declaration>\n<ClassAssertion><Class abbreviatedIRI=\"ex:Pump\"/><NamedIndividual abbreviatedIRI=\"ex:p9\"/></ClassAssertion>\n<DataPropertyAssertion><DataProperty abbreviatedIRI=\"ex:flow\"/><NamedIndividual abbreviatedIRI=\"ex:p9\"/><Literal datatypeIRI=\"http://example.org/onto#litres\">9</Literal></DataPropertyAssertion>\n</Ontology>\n",
        ),
        (
            "shapes.ttl",
            "ex:P sh:declare [ sh:prefix \"ex\" ; sh:namespace \"http://example.org/onto#\" ] .\nex:S a sh:NodeShape ; sh:targetClass ex:Pump ;\n  sh:sparql [ sh:prefixes ex:P ; sh:select \"SELECT $this WHERE { $this ex:flow ?v . FILTER (?v < 0) }\" ] .\n",
        ),
        ("q1.rq", "SELECT ?p WHERE { ?p a ex:Pump ; ex:flow ?f }\n"),
        (
            "q2.rq",
            "PREFIX o: <http://example.org/onto#>\nSELECT ?x WHERE { ?x o:flow ?v . FILTER (?v > 1) }\n",
        ),
    ];
    files.iter().map(|(n, t)| (*n, t.to_string())).collect()
}

/// What a target's rename does to the graphs: its IRI (as the graph lines
/// write it, `ROOT` for the folder) reads as the new one, or nothing.
#[derive(Clone, Copy)]
enum Effect<'a> {
    Term(&'a str),
    Same,
}

/// A row of the table: a target, where a rename of it starts, the name it
/// is renamed back with, and the new names, each with the IRI it gives a
/// term (`None` for the others) and whether it clashes with a name in use.
struct Row<'a> {
    what: &'a str,
    effect: Effect<'a>,
    back: &'a str,
    /// The file, the text the rename starts in and how far into it, and
    /// the name to rename back with when it is not the row's.
    starts: &'a [(&'a str, &'a str, usize, Option<&'a str>)],
    names: &'a [(&'a str, Option<&'a str>, bool)],
}

/// A SHACL query as the IRIs it names: each prefixed name written as the
/// IRI it reads with the prefixes the shapes declare (`ex:`), every other
/// token as written. A rename writes a query's names in their own form.
fn query_terms(query: &str) -> String {
    use turtle_lsp::sparql::lexer::{TokenKind, tokenize};
    let token = |t: &turtle_lsp::sparql::lexer::Token| {
        let text = &query[t.span.start as usize..t.span.end as usize];
        match (t.kind, text.strip_prefix("ex:")) {
            (TokenKind::PName, Some(local)) => format!("<{ONTO}{local}>"),
            _ => text.to_string(),
        }
    };
    tokenize(query)
        .iter()
        .map(token)
        .collect::<Vec<_>>()
        .join(" ")
}

/// The graph lines of every RDF file with every blank node one label (a
/// rename moves lines, and with them the numbers of the labels), and each
/// SHACL query as the IRIs it names ([`query_terms`]).
fn graphs_of(w: &Workspace) -> std::collections::BTreeMap<String, Vec<String>> {
    let mut graphs = w.graphs();
    for lines in graphs.values_mut() {
        for line in lines.iter_mut() {
            const SELECT: &str = "<http://www.w3.org/ns/shacl#select> \"";
            if let Some(i) = line.find(SELECT).map(|i| i + SELECT.len())
                && let Some(j) = line.rfind("\" .")
            {
                *line = format!("{}{}{}", &line[..i], query_terms(&line[i..j]), &line[j..]);
            }
            let mut out = String::new();
            let mut rest = line.as_str();
            while let Some(i) = rest.find("_:b") {
                out.push_str(&rest[..i + 3]);
                rest = rest[i + 3..].trim_start_matches(|c: char| c.is_ascii_digit());
            }
            out.push_str(rest);
            *line = out;
        }
        lines.sort();
    }
    graphs
}

/// Ticket 15: every row of the table, from every place it starts, to
/// every new name, keeps the five properties of a rename: an edit gives
/// every document the graph it had under the effect, with no new error;
/// a refusal changes no file (the harness checks); renaming back from the
/// same place gives the first texts; the prepared name sent back changes
/// no graph (the harness checks); and the references after are those
/// before, moved by the edits. The outcomes are counted per syntax, and
/// each RDF syntax has a file that an edit reached and the graph check
/// read.
#[test]
fn every_rename_in_a_workspace_of_every_syntax_keeps_the_graph() {
    let onto = |l: &str| format!("{ONTO}{l}");
    let (pump, flow, litres) = (onto("Pump"), onto("flow"), onto("litres"));
    let engine = onto("Engine");
    let motor = onto("Motor");
    let rate = onto("rate");
    let volume = onto("volume");
    let units = onto("units");
    let rows = [
        Row {
            what: "a class",
            effect: Effect::Term(&pump),
            back: "<http://example.org/onto#Pump>",
            starts: &[
                ("a.ttl", "l:Pump", 3, None),
                ("b.trig", "ex:Pump", 3, None),
                ("c.nt", "onto#Pump>", 6, None),
                ("d.nq", "onto#Pump>", 6, None),
                ("f.rdf", "ex:Pump", 4, None),
                ("g.ofn", "ex:Pump))", 4, None),
                ("h.owx", "ex:Pump\"/></Declaration", 4, None),
                ("shapes.ttl", "ex:Pump ;", 4, None),
                ("q1.rq", "ex:Pump", 4, None),
            ],
            names: &[
                ("ex:Engine", Some(&engine), false),
                ("<http://example.org/onto#Motor>", Some(&motor), false),
                (
                    "<http://other.example/Pump>",
                    Some("http://other.example/Pump"),
                    false,
                ),
                ("ex:flow", Some(&flow), true),
            ],
        },
        Row {
            what: "a property",
            effect: Effect::Term(&flow),
            back: "<http://example.org/onto#flow>",
            starts: &[
                ("a.ttl", "ex:flow a", 4, None),
                ("b.trig", "ex:flow", 4, None),
                ("c.nt", "onto#flow>", 6, None),
                ("f.rdf", "ex:flow rdf", 4, None),
                ("g.ofn", "ex:flow ex:p8", 4, None),
                ("h.owx", "ex:flow\"", 4, None),
                ("q1.rq", "ex:flow", 4, None),
                ("q2.rq", "o:flow", 3, None),
                ("shapes.ttl", "ex:flow ?v", 4, None),
            ],
            names: &[
                ("ex:rate", Some(&rate), false),
                ("<http://example.org/onto#volume>", Some(&volume), false),
                ("ex:Pump", Some(&pump), true),
            ],
        },
        Row {
            what: "a datatype",
            effect: Effect::Term(&litres),
            back: "<http://example.org/onto#litres>",
            starts: &[
                ("a.ttl", "ex:litres", 4, None),
                ("b.trig", "ex:litres", 4, None),
                ("g.ofn", "ex:litres", 4, None),
            ],
            names: &[("ex:units", Some(&units), false)],
        },
        Row {
            what: "an individual with a relative IRI",
            effect: Effect::Term("ROOT/a.ttl#p2"),
            back: "<#p2>",
            starts: &[("a.ttl", "<#p2>", 3, None)],
            names: &[
                ("p2b", Some("ROOT/a.ttl#p2b"), false),
                ("<#p22>", Some("ROOT/a.ttl#p22"), false),
                (
                    "<http://other.example/p2>",
                    Some("http://other.example/p2"),
                    false,
                ),
            ],
        },
        Row {
            what: "a shared prefix",
            effect: Effect::Same,
            back: "ex",
            starts: &[
                ("prefixes.ttl", "ex:", 1, None),
                ("b.trig", "ex:g", 1, None),
                ("shapes.ttl", "ex:P", 1, None),
                ("q1.rq", "ex:Pump", 1, None),
            ],
            names: &[("eg", None, false), ("owl", None, true), ("l", None, true)],
        },
        Row {
            what: "a local prefix",
            effect: Effect::Same,
            back: "l",
            starts: &[
                ("a.ttl", "l:Pump", 0, None),
                ("q2.rq", "o:flow", 0, Some("o")),
            ],
            names: &[("loc", None, false), ("ex", None, true)],
        },
        Row {
            what: "a JSON-LD term",
            effect: Effect::Same,
            back: "Pump",
            starts: &[
                ("e.jsonld", "\"Pump\"", 2, None),
                ("ctx.jsonld", "\"Pump\"", 2, None),
            ],
            names: &[("Machine", None, false), ("flow", None, true)],
        },
        Row {
            what: "a SPARQL variable",
            effect: Effect::Same,
            back: "p",
            starts: &[("q1.rq", "?p", 1, None), ("q2.rq", "?x", 1, Some("x"))],
            names: &[("pump", None, false), ("v", None, true)],
        },
    ];
    let files = every_syntax();
    let files: Vec<(&str, &str)> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let syntax = |name: &str| name.rsplit('.').next().unwrap().to_string();
    let mut counts: std::collections::BTreeMap<String, (usize, usize)> = Default::default();
    let mut checked: std::collections::BTreeSet<String> = Default::default();
    let mut case = 0;
    for row in &rows {
        for &(file, needle, delta, back) in row.starts {
            for &(new_name, new_iri, clash) in row.names {
                case += 1;
                let what = format!("{} from {file} to {new_name}", row.what);
                let mut w = Workspace::new(&format!("every-{case}"), &files);
                let texts = w.texts();
                let graphs = graphs_of(&w);
                let start: Place = w.place(file, needle, delta);
                let references = w.references(&start);
                let outcome = w.rename_at(&start, new_name);
                let count = counts.entry(syntax(file)).or_default();
                let changed = match outcome {
                    Outcome::Refused(message) => {
                        eprintln!("REFUSED {what}: {message}");
                        count.1 += 1;
                        assert_eq!(w.texts(), texts, "{what}: a refusal changed a file");
                        continue;
                    }
                    Outcome::Edited(changed) => changed,
                };
                count.0 += 1;
                // 1: every graph as before under the effect, no new error.
                let mut expected = graphs.clone();
                if let (Effect::Term(old), Some(new)) = (row.effect, new_iri) {
                    let (old, new) = (format!("<{old}>"), format!("<{new}>"));
                    for lines in expected.values_mut() {
                        for line in lines.iter_mut() {
                            *line = line.replace(&old, &new);
                        }
                        lines.sort();
                    }
                }
                let after = graphs_of(&w);
                for (name, lines) in &expected {
                    assert_eq!(&after[name], lines, "{what}: the graph of {name}");
                }
                checked.extend(changed.iter().map(|n| syntax(n)));
                if clash {
                    continue;
                }
                // 5: the references list what the rename edits, and after
                // it are those before, moved by the edits.
                let outside = w.edits_outside(&references);
                assert!(
                    outside.is_empty(),
                    "{what}: edits no reference lists: {outside:?}"
                );
                let moved = w.moved_place(&start);
                assert_eq!(
                    w.references(&moved),
                    w.moved_references(&references),
                    "{what}: the references"
                );
                // 3: back from the same place, the first texts.
                w.rename_at(&moved, back.unwrap_or(row.back))
                    .edited(&format!("{what}, back"));
                assert_eq!(w.texts(), texts, "{what}: renamed back");
            }
        }
    }
    eprintln!("renames by the syntax they start in (edited, refused): {counts:?}");
    eprintln!("syntaxes an edit reached: {checked:?}");
    for ext in ["ttl", "trig", "nt", "nq", "jsonld", "rdf", "ofn", "owx"] {
        assert!(checked.contains(ext), "no edit reached a .{ext} file");
    }
}

/// Ticket 15, the scaling the budgets name: a term rename that edits two
/// files costs what those files cost, not what the files beside them do:
/// with twice the unrelated files, no more than about twice the time.
#[test]
fn timing_a_term_rename_scales_with_the_files_it_edits() {
    let seconds = |n: usize| {
        // An @base in every file: a valid file beside the rename is not
        // read again for the names a syntax error may hide.
        let head = "@base <http://example.org/> .\n@prefix ex: <http://example.org/> .\n";
        let mut files = vec![
            ("a.ttl".to_string(), format!("{head}ex:old a ex:C .\n")),
            ("b.ttl".to_string(), format!("{head}ex:s ex:p ex:old .\n")),
        ];
        let body: String = (0..50)
            .map(|i| format!("ex:s{i} ex:p ex:o{i} .\n"))
            .collect();
        files.extend((0..n).map(|i| (format!("u{i}.ttl"), format!("{head}{body}"))));
        let files: Vec<(&str, &str)> = files
            .iter()
            .map(|(n, t)| (n.as_str(), t.as_str()))
            .collect();
        let mut w = Workspace::new(&format!("scaling-{n}"), &files);
        w.open("a.ttl");
        let place = w.place("a.ttl", "ex:old", 4);
        let params = serde_json::json!({
            "textDocument": {"uri": w.uri("a.ttl")},
            "position": {"line": place.line, "character": place.character},
            "newName": "ex:new",
        });
        let mut best = f64::MAX;
        for _ in 0..5 {
            let t = std::time::Instant::now();
            let answer = w.ask("textDocument/rename", params.clone()).unwrap();
            best = best.min(t.elapsed().as_secs_f64());
            assert_eq!(answer["changes"].as_object().map(|c| c.len()), Some(2));
        }
        best
    };
    let (small, large) = (seconds(100), seconds(200));
    assert!(
        large <= 2.2 * small + 0.002,
        "beside 100 files {small:.4} s, beside 200 {large:.4} s"
    );
}

/// Review finding 1: a document that says an IRI with no text for it (a
/// JSON-LD `@type`, a native number, a SPARQL `a`, a Turtle collection or
/// reified triple) cannot follow a rename of that IRI: the rename is
/// refused, naming that document, and no file changes.
#[test]
fn a_document_that_says_the_iri_with_no_text_refuses_the_rename() {
    let head = "@prefix ex: <http://example.org/> .\n@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .\n@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .\n";
    let cases: [(&str, &str, &str, &str); 9] = [
        (
            "ex:s ex:n \"1\"^^xsd:integer .",
            "xsd:integer",
            "q.rq",
            "SELECT * WHERE { ?s ?p 42 }\n",
        ),
        (
            "ex:s ex:n \"1\"^^xsd:integer .",
            "xsd:integer",
            "d.jsonld",
            r#"{"@id":"http://example.org/d","http://example.org/n":42}"#,
        ),
        (
            "ex:s rdf:type ex:C .",
            "rdf:type",
            "d.jsonld",
            r#"{"@id":"http://example.org/d","@type":"http://example.org/C"}"#,
        ),
        (
            "ex:s rdf:type ex:C .",
            "rdf:type",
            "q.rq",
            "SELECT * WHERE { ?s a <http://example.org/C> }\n",
        ),
        (
            "ex:s rdf:first ex:o .",
            "rdf:first",
            "b.ttl",
            "@prefix ex: <http://example.org/> .\nex:t ex:p ( ex:o ) .\n",
        ),
        (
            "ex:x rdf:reifies <<( ex:s ex:p ex:o )>> .",
            "rdf:reifies",
            "b.ttl",
            "@prefix ex: <http://example.org/> .\n<< ex:s ex:p ex:o >> ex:q ex:r .\n",
        ),
        (
            "ex:s ex:p rdf:nil .",
            "rdf:nil",
            "b.ttl",
            "@prefix ex: <http://example.org/> .\n() ex:p ex:o .\n",
        ),
        (
            "ex:s rdf:first ex:o .",
            "rdf:first",
            "q.rq",
            "SELECT * WHERE { ?s <http://example.org/p> ( ?x ) }\n",
        ),
        (
            "ex:x rdf:reifies <<( ex:s ex:p ex:o )>> .",
            "rdf:reifies",
            "q.rq",
            "SELECT * WHERE { << ?s ?p ?o >> <http://example.org/q> ?r }\n",
        ),
    ];
    let mut wrong = Vec::new();
    for (i, (written, needle, other, text)) in cases.into_iter().enumerate() {
        let a = format!("{head}{written}\n");
        let mut w = Workspace::new(&format!("textless-{i}"), &[("a.ttl", &a), (other, text)]);
        match w.rename("a.ttl", needle, 5, "ex:renamed") {
            Outcome::Refused(message) if message.contains(other) => {}
            outcome => wrong.push(format!("{needle} in {other}: {outcome:?}")),
        }
    }
    assert!(wrong.is_empty(), "not refused: {wrong:#?}");
}

/// Review finding 4: a query keeps the form of each renamed use, as an
/// RDF document does: a relative IRI stays relative to the query's base,
/// a prefixed name keeps its own prefix.
#[test]
fn a_query_keeps_the_written_form_of_a_renamed_use() {
    let a = "@prefix ex: <http://example.org/> .\nex:A ex:p ex:B .\n";
    let q = "BASE <http://example.org/>\nPREFIX o: <http://example.org/>\nPREFIX zz: <http://example.org/>\nSELECT * WHERE { <A> zz:p ?x }\n";
    let mut w = Workspace::new("query-form", &[("a.ttl", a), ("q.rq", q)]);
    w.rename("a.ttl", "ex:A", 3, "ex:C")
        .edited("a relative IRI in a query");
    assert_eq!(w.text("q.rq"), q.replace("<A>", "<C>"));
    w.rename("a.ttl", "ex:p", 3, "ex:q")
        .edited("a prefixed name in a query");
    assert_eq!(
        w.text("q.rq"),
        q.replace("<A>", "<C>").replace("zz:p", "zz:q")
    );
}

/// Review finding 7: a relative IRI reads with the `@base` in force where
/// it is written, not the last one of the file: renamed under the first
/// of two bases, it stays relative to that base, and the new name typed
/// as a relative IRI there reads with it too.
#[test]
fn a_relative_iri_reads_with_the_base_in_force_there() {
    let text =
        "@base <http://a.example/> .\n<x> a <C> .\n@base <http://b.example/> .\n<y> a <C> .\n";
    let mut w = Workspace::new("base-in-force", &[("a.ttl", text)]);
    w.rename("a.ttl", "<x>", 1, "z")
        .edited("under the first base");
    assert_eq!(w.text("a.ttl"), text.replace("<x>", "<z>"));
    w.rename("a.ttl", "<z>", 1, "<x>")
        .edited("a relative new name");
    assert_eq!(w.text("a.ttl"), text);
}

/// Re-check 2: each BASE of a query reads against the one before it, as
/// the evaluator reads them: under `BASE <sub/>` after
/// `BASE <http://example.org/>`, `<A>` is `http://example.org/sub/A`, and
/// renamed it stays relative.
#[test]
fn a_query_base_reads_against_the_base_before_it() {
    let a = "<http://example.org/sub/A> <urn:p> 1 .\n";
    let u = "BASE <http://example.org/>\nBASE <sub/>\nINSERT DATA { <A> <urn:p> 1 }\n";
    let mut w = Workspace::new("query-bases", &[("a.ttl", a), ("u.ru", u)]);
    w.rename("a.ttl", "sub/A>", 4, "B")
        .edited("a relative IRI under two bases");
    assert_eq!(w.text("u.ru"), u.replace("<A>", "<B>"));
}

/// Re-check 5: a JSON-LD map whose `@index` gives the property `rdf:value`
/// says that IRI at the map, with its text in the definition: a rename
/// of it edits the definition (in the document's context, or in a context
/// file), and the graph reads the new property.
#[test]
fn a_json_ld_index_property_of_the_rdf_vocabulary_is_renamed_in_its_definition() {
    let a = "@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .\n<urn:s> rdf:value 1 .\n";
    let own = r#"{"@context":{"@version":1.1,"rdf":"http://www.w3.org/1999/02/22-rdf-syntax-ns#","items":{"@id":"urn:items","@container":"@index","@index":"rdf:value"}},"@id":"urn:box","items":{"first":{"@id":"urn:item1"}}}"#;
    let ctx = r#"{"@context":{"@version":1.1,"rdf":"http://www.w3.org/1999/02/22-rdf-syntax-ns#","items":{"@id":"urn:items","@container":"@index","@index":"rdf:value"}}}"#;
    let user = r#"{"@context":"ctx.jsonld","@id":"urn:box","items":{"first":{"@id":"urn:item1"}}}"#;
    for (i, files) in [
        vec![("a.ttl", a), ("d.jsonld", own)],
        vec![("a.ttl", a), ("ctx.jsonld", ctx), ("d.jsonld", user)],
    ]
    .into_iter()
    .enumerate()
    {
        let mut w = Workspace::new(&format!("index-rdf-{i}"), &files);
        let outcome = w.rename("a.ttl", "rdf:value", 5, "<urn:rank>");
        assert!(matches!(&outcome, Outcome::Edited(_)), "{i}: {outcome:?}");
        w.assert_graph(
            "d.jsonld",
            &[
                "<urn:box> <urn:items> <urn:item1> .",
                "<urn:item1> <urn:rank> \"first\" .",
            ],
        );
    }
}
