//! The rename oracle for JSON-LD: each case sends a rename to the server
//! over a workspace of files, applies the answer and reads every file's
//! graph again (`tests/support/rename.rs`). The expected graphs are written
//! here as N-Quads lines, not computed by the code under test. A rename
//! that the server refuses must name the file and the line, and change no
//! file; one it makes must give the graph the case expects.

#[path = "support/rename.rs"]
mod rename;

use rename::{Outcome, Workspace, below};
use serde_json::{Value, json};

const RDF_TYPE: &str = "<http://www.w3.org/1999/02/22-rdf-syntax-ns#type>";

/// The params of a request at `delta` into the first `needle` of the
/// one-line file `name`.
fn at(w: &Workspace, name: &str, needle: &str, delta: usize) -> Value {
    let text = w.text(name);
    assert!(!text.trim_end().contains('\n'), "{name} is one line");
    let i = text
        .find(needle)
        .unwrap_or_else(|| panic!("{needle:?} is not in {name}"));
    json!({"textDocument": {"uri": w.uri(name)}, "position": {"line": 0, "character": i + delta}})
}

/// The rename gave `outcome`: an edit must leave each file of `after` with
/// its graph there; a refusal must name `file` and a line (the harness has
/// checked that no file changed). Whether it was refused.
#[track_caller]
fn kept_or_refused(w: &Workspace, outcome: Outcome, file: &str, after: &[(&str, &[&str])]) -> bool {
    match outcome {
        Outcome::Edited(_) => {
            for (name, graph) in after {
                w.assert_graph(name, graph);
            }
            false
        }
        Outcome::Refused(message) => {
            assert!(
                message.contains(file) && message.contains(": line "),
                "the refusal names no file and line: {message}"
            );
            true
        }
    }
}

/// b2-T1-8: with the definition's key renamed, the key `new` of another
/// node would take the term's `@type: @id`, and its literal would become a
/// resource.
#[test]
fn an_iri_rename_that_captures_another_objects_key_is_refused() {
    let mut w = Workspace::new(
        "capture-key",
        &[
            (
                "d.jsonld",
                r#"{"@context":{"@vocab":"urn:","old":{"@type":"@id"}},"@graph":[{"@id":"urn:a","old":"urn:x"},{"@id":"urn:b","new":"urn:y"}]}"#,
            ),
            ("v.ttl", "<urn:old> a <urn:Property> .\n"),
        ],
    );
    w.assert_graph(
        "d.jsonld",
        &[
            "<urn:a> <urn:old> <urn:x> .",
            "<urn:b> <urn:new> \"urn:y\" .",
        ],
    );
    let outcome = w.rename("v.ttl", "urn:old", 1, "urn:new");
    let property = format!("<urn:new> {RDF_TYPE} <urn:Property> .");
    kept_or_refused(
        &w,
        outcome,
        "d.jsonld",
        &[
            (
                "d.jsonld",
                &[
                    "<urn:a> <urn:new> <urn:x> .",
                    "<urn:b> <urn:new> \"urn:y\" .",
                ],
            ),
            ("v.ttl", &[&property]),
        ],
    );
}

/// b2-T1-9: a new IRI that ends in `/` makes the simple term `p` a prefix,
/// and `p:foreign` starts to read through it.
#[test]
fn an_iri_rename_that_makes_a_term_a_prefix_is_refused() {
    let mut w = Workspace::new(
        "term-to-prefix",
        &[
            (
                "d.jsonld",
                r#"{"@context":{"p":"urn:old"},"@id":"urn:a","p":1,"p:foreign":2}"#,
            ),
            ("v.ttl", "<urn:old> a <urn:Property> .\n"),
        ],
    );
    let integer = "^^<http://www.w3.org/2001/XMLSchema#integer>";
    let foreign = format!("<urn:a> <p:foreign> \"2\"{integer} .");
    w.assert_graph(
        "d.jsonld",
        &[&format!("<urn:a> <urn:old> \"1\"{integer} ."), &foreign],
    );
    let outcome = w.rename("v.ttl", "urn:old", 1, "http://example.org/new/");
    kept_or_refused(
        &w,
        outcome,
        "d.jsonld",
        &[(
            "d.jsonld",
            &[
                &format!("<urn:a> <http://example.org/new/> \"1\"{integer} ."),
                &foreign,
            ],
        )],
    );
}

/// b2-T1-2: type-scoped contexts apply in the order of the type terms'
/// spelling, so renaming `A` to `Z` lets `B`'s context win for `p`.
#[test]
fn a_type_term_rename_that_reorders_scoped_contexts_is_refused() {
    let text = r#"{"@context":{"A":{"@id":"urn:A","@context":{"p":"urn:first"}},"B":{"@id":"urn:B","@context":{"p":"urn:second"}}},"@id":"urn:s","@type":["A","B"],"p":"hi"}"#;
    let mut w = Workspace::new("type-order", &[("d.jsonld", text)]);
    let graph = [
        format!("<urn:s> {RDF_TYPE} <urn:A> ."),
        format!("<urn:s> {RDF_TYPE} <urn:B> ."),
        "<urn:s> <urn:second> \"hi\" .".to_string(),
    ];
    let graph: Vec<&str> = graph.iter().map(String::as_str).collect();
    w.assert_graph("d.jsonld", &graph);
    let outcome = w.rename("d.jsonld", "\"A\"", 1, "Z");
    kept_or_refused(&w, outcome, "d.jsonld", &[("d.jsonld", &graph)]);
}

/// S3-N1: a protected term that two equal contexts define. Renaming a term
/// of its scoped context in one copy only is a protected term redefinition,
/// and the document has no triples.
#[test]
fn a_protected_term_rename_never_breaks_the_document() {
    let context = r#"{"@version": 1.1, "@protected": true, "ex": "http://example.org/",
      "child": {"@id": "ex:child", "@context": {"name": "ex:name"}}}"#;
    let text = format!(
        "{{\n  \"@context\": [\n    {context},\n    {context}\n  ],\n  \"@id\": \"ex:a\",\n  \"child\": {{\"@id\": \"ex:b\", \"name\": \"B\"}}\n}}\n"
    );
    let mut w = Workspace::new("protected-twice", &[("d.jsonld", &text)]);
    let graph = [
        "<http://example.org/a> <http://example.org/child> <http://example.org/b> .",
        "<http://example.org/b> <http://example.org/name> \"B\" .",
    ];
    w.assert_graph("d.jsonld", &graph);
    let outcome = w.rename("d.jsonld", "\"name\": \"B\"", 3, "label");
    kept_or_refused(&w, outcome, "d.jsonld", &[("d.jsonld", &graph)]);
}

/// b2-T1-14: prepareRename showed the relative spelling of an `@id`
/// (`people/A`), which rename read as a local name after `…/people/`: sent
/// back unchanged, it doubled the directory in every file. The prepared
/// name reads back as the same IRI, from each file that writes it.
#[test]
fn the_prepared_name_sent_back_is_a_no_op() {
    let files = [
        (
            "one.jsonld",
            r#"{"@context":{"@base":"http://example.org/"},"@id":"people/A","urn:p":"x"}"#,
        ),
        ("two.ttl", "<http://example.org/people/A> <urn:p> 1 .\n"),
        (
            "three.ttl",
            "@base <http://example.org/> .\n<people/A> <urn:p> 2 .\n",
        ),
        (
            "query.rq",
            "BASE <http://example.org/>\nSELECT * { <people/A> ?p ?o }\n",
        ),
    ];
    let mut w = Workspace::new("prepared-name", &files);
    let graphs = |w: &Workspace| ["one.jsonld", "two.ttl", "three.ttl"].map(|n| w.graph(n));
    let before = graphs(&w);
    assert_eq!(before[0], ["<http://example.org/people/A> <urn:p> \"x\" ."]);
    for name in ["one.jsonld", "three.ttl", "query.rq"] {
        let shown = w.prepare(name, "people/A", 7).unwrap().expect(name);
        let texts = w.texts();
        let outcome = w.rename(name, "people/A", 7, &shown);
        let changed = outcome.edited(&format!("{name}: the prepared name {shown:?}"));
        assert_eq!(
            changed,
            Vec::<String>::new(),
            "{name}: renaming to {shown:?}"
        );
        assert_eq!(w.texts(), texts, "{name}: after renaming to {shown:?}");
        assert_eq!(graphs(&w), before, "{name}: after renaming to {shown:?}");
    }
}

/// b2-T1-1: a JSON-LD literal takes datatype `urn:t` from its term's
/// `@type`, with no reference of its own: the document is visited all the
/// same, and the rename is refused there, or the graph after reads
/// `urn:u` in every file.
#[test]
fn a_datatype_from_a_coercion_is_seen() {
    let mut w = Workspace::new(
        "coerced-datatype",
        &[
            (
                "d.jsonld",
                r#"{"@context":{"p":{"@id":"urn:p","@type":"urn:t"}},"@id":"urn:s","p":"hi"}"#,
            ),
            ("v.ttl", "<urn:t> a <urn:Datatype> .\n"),
        ],
    );
    w.assert_graph("d.jsonld", &["<urn:s> <urn:p> \"hi\"^^<urn:t> ."]);
    match w.rename("v.ttl", "urn:t", 1, "urn:u") {
        Outcome::Refused(message) => assert!(message.contains("d.jsonld"), "{message}"),
        Outcome::Edited(_) => {
            w.assert_graph("d.jsonld", &["<urn:s> <urn:p> \"hi\"^^<urn:u> ."]);
            w.assert_graph("v.ttl", &[&format!("<urn:u> {RDF_TYPE} <urn:Datatype> .")]);
        }
    }
}

/// A1/S3/S3-06 (A1/A2/A2-05, B1/S3/S3-K3): a key of a language, index, id,
/// type or graph map that is an alias of `@none` is a use of the alias.
#[test]
fn an_alias_of_none_is_renamed_as_a_map_key() {
    let doc = r#"{
  "@context": {
    "@version": 1.1,
    "none": "@none",
    "label": {"@id": "http://example.org/label", "@container": "@language"},
    "by": {"@id": "http://example.org/by", "@container": "@index", "@index": "http://example.org/role"},
    "note": {"@id": "http://example.org/note", "@container": "@index"},
    "things": {"@id": "http://example.org/things", "@container": "@id"},
    "kinds": {"@id": "http://example.org/kinds", "@container": "@type"},
    "input": {"@id": "http://example.org/input", "@container": ["@graph", "@id"]}
  },
  "@id": "http://example.org/a",
  "label": {"none": "plain", "en": "english"},
  "by": {"none": {"@id": "http://example.org/x"}, "k": {"@id": "http://example.org/y"}},
  "note": {"none": "n"},
  "things": {"none": {"http://example.org/value": "w"}},
  "kinds": {"none": {"@id": "http://example.org/z"}},
  "input": {"none": {"http://example.org/value": "v"}}
}
"#;
    let graph = [
        "<http://example.org/a> <http://example.org/by> <http://example.org/x> .",
        "<http://example.org/a> <http://example.org/by> <http://example.org/y> .",
        "<http://example.org/a> <http://example.org/input> _:b0 .",
        "<http://example.org/a> <http://example.org/kinds> <http://example.org/z> .",
        "<http://example.org/a> <http://example.org/label> \"english\"@en .",
        "<http://example.org/a> <http://example.org/label> \"plain\" .",
        "<http://example.org/a> <http://example.org/note> \"n\" .",
        "<http://example.org/a> <http://example.org/things> _:b1 .",
        "<http://example.org/y> <http://example.org/role> \"k\" .",
        "_:b1 <http://example.org/value> \"w\" .",
        "_:b2 <http://example.org/value> \"v\" _:b0 .",
    ];
    let mut w = Workspace::new("none-alias", &[("a.jsonld", doc)]);
    w.assert_graph("a.jsonld", &graph);
    let outcome = w.rename("a.jsonld", "\"none\": \"@none\"", 2, "nolang");
    assert_eq!(outcome, Outcome::Edited(vec!["a.jsonld".into()]));
    w.assert_graph("a.jsonld", &graph);
    assert_eq!(w.text("a.jsonld"), doc.replace("\"none\"", "\"nolang\""));
    // And back: the first text, byte for byte.
    let back = w.rename("a.jsonld", "\"nolang\": \"@none\"", 2, "none");
    assert_eq!(back, Outcome::Edited(vec!["a.jsonld".into()]));
    assert_eq!(w.text("a.jsonld"), doc);
}

const INDEX_DOC: &str = r#"{"@context": {"@version": 1.1, "ex": "http://example.org/", "duty": "ex:role", "author": {"@id": "ex:author", "@container": "@index", "@index": "http://example.org/role"}, "editor": {"@id": "ex:editor", "@container": "@index", "@index": "ex:role"}, "reviewer": {"@id": "ex:reviewer", "@container": "@index", "@index": "duty"}}, "@id": "ex:book", "author": {"regular": {"@id": "ex:p1"}, "guest": {"@id": "ex:p2"}}, "editor": {"chief": {"@id": "ex:p3"}}, "reviewer": {"first": {"@id": "ex:p4"}}}"#;

/// A1/A2/A2-06: the property of a property-valued `@index` is written at
/// the `@index` value of the term definition (in full, compact, or as a
/// term); the map keys are its values.
#[test]
fn an_index_property_is_renamed_at_its_definition() {
    let vocab = "@prefix ex: <http://example.org/> .\nex:role a ex:Property .\n";
    let graph = |p: &str| {
        let mut lines = vec![
            "<http://example.org/book> <http://example.org/author> <http://example.org/p1> ."
                .to_string(),
            "<http://example.org/book> <http://example.org/author> <http://example.org/p2> ."
                .to_string(),
            "<http://example.org/book> <http://example.org/editor> <http://example.org/p3> ."
                .to_string(),
            "<http://example.org/book> <http://example.org/reviewer> <http://example.org/p4> ."
                .to_string(),
        ];
        for (s, o) in [
            ("p1", "regular"),
            ("p2", "guest"),
            ("p3", "chief"),
            ("p4", "first"),
        ] {
            lines.push(format!(
                "<http://example.org/{s}> <http://example.org/{p}> \"{o}\" ."
            ));
        }
        lines
    };
    let lines = |p: &str| graph(p);
    let mut w = Workspace::new("index-prop", &[("v.ttl", vocab), ("a.jsonld", INDEX_DOC)]);
    let before = lines("role");
    w.assert_graph(
        "a.jsonld",
        &before.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    let outcome = w.rename("v.ttl", "ex:role", 4, "ex:function");
    assert_eq!(
        outcome,
        Outcome::Edited(vec!["a.jsonld".into(), "v.ttl".into()])
    );
    let after = lines("function");
    w.assert_graph(
        "a.jsonld",
        &after.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    // The definitions change, each in its form; the map keys do not.
    let expected = INDEX_DOC
        .replace("\"duty\": \"ex:role\"", "\"duty\": \"ex:function\"")
        .replace(
            "\"@index\": \"http://example.org/role\"",
            "\"@index\": \"http://example.org/function\"",
        )
        .replace("\"@index\": \"ex:role\"", "\"@index\": \"ex:function\"");
    assert_eq!(w.text("a.jsonld"), expected);
}

/// B1/S3/S3-K1: a key of a property-valued index map is the value of the
/// property, not a spelling of it.
#[test]
fn a_map_key_is_no_use_of_the_index_property() {
    let mut w = Workspace::new("index-key", &[("a.jsonld", INDEX_DOC)]);
    w.open("a.jsonld");
    let on_key = at(&w, "a.jsonld", "\"regular\"", 3);
    let hover = w.ask("textDocument/hover", on_key.clone()).unwrap();
    assert!(
        !hover.to_string().contains("http://example.org/role"),
        "hover on the key shows the property: {hover}"
    );
    let mut params = on_key.clone();
    params["context"] = json!({"includeDeclaration": true});
    let refs = w.ask("textDocument/references", params).unwrap();
    assert!(
        refs.as_array().is_none_or(Vec::is_empty),
        "references on the key: {refs}"
    );
    assert_eq!(w.prepare("a.jsonld", "\"regular\"", 3), Ok(None));
}

/// A1/S3/S3-01: a context file whose own `@context` names another context.
#[test]
fn a_prefix_of_a_context_file_that_names_another_context_is_renamed_everywhere() {
    let files = [
        (
            "base.jsonld",
            r#"{"@context": {"schema": "https://schema.org/"}}"#,
        ),
        (
            "ctx.jsonld",
            r#"{"@context": ["base.jsonld", {"ex": "http://example.org/", "knows": {"@id": "ex:knows", "@type": "@id"}}]}"#,
        ),
        (
            "doc.jsonld",
            r#"{"@context": "ctx.jsonld", "@id": "ex:a", "knows": "ex:b", "schema:name": "A"}"#,
        ),
        (
            "other.jsonld",
            r#"{"@context": "ctx.jsonld", "@id": "ex:c", "knows": "ex:a"}"#,
        ),
    ];
    let doc = [
        "<http://example.org/a> <http://example.org/knows> <http://example.org/b> .",
        "<http://example.org/a> <https://schema.org/name> \"A\" .",
    ];
    let other = ["<http://example.org/c> <http://example.org/knows> <http://example.org/a> ."];
    let mut w = Workspace::new("ctx-names-ctx", &files);
    w.assert_graph("doc.jsonld", &doc);
    w.assert_graph("other.jsonld", &other);
    let outcome = w.rename("doc.jsonld", "ex:a", 1, "ns");
    assert_eq!(
        outcome,
        Outcome::Edited(vec![
            "ctx.jsonld".into(),
            "doc.jsonld".into(),
            "other.jsonld".into()
        ])
    );
    w.assert_graph("doc.jsonld", &doc);
    w.assert_graph("other.jsonld", &other);
    // No use keeps the old prefix.
    for (name, text) in files {
        assert_eq!(
            w.text(name),
            text.replace("\"ex\"", "\"ns\"").replace("\"ex:", "\"ns:"),
            "{name}"
        );
    }
}

/// A1/A2/A2-02 (A1/S3/S3-05): a prefix of the same name in another context
/// is another prefix; what is written with it stays.
#[test]
fn a_prefix_rename_leaves_another_contexts_terms() {
    let doc = r#"{"@context": {"ex": "http://a/"}, "@id": "urn:s", "ex:p": {"@context": {"ex": "http://b/", "ex:q": {"@type": "@id"}}, "@type": "ex:T", "ex:q": "urn:o"}}"#;
    let graph = [
        "<urn:s> <http://a/p> _:b0 .",
        "_:b0 <http://b/q> <urn:o> .",
        "_:b0 <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <http://b/T> .",
    ];
    let mut w = Workspace::new("two-prefixes", &[("a.jsonld", doc)]);
    w.assert_graph("a.jsonld", &graph);
    let outcome = w.rename("a.jsonld", "\"ex\": \"http://a/\"", 2, "z");
    assert_eq!(outcome, Outcome::Edited(vec!["a.jsonld".into()]));
    w.assert_graph("a.jsonld", &graph);
    assert_eq!(
        w.text("a.jsonld"),
        doc.replace("\"ex\": \"http://a/\"", "\"z\": \"http://a/\"")
            .replace("\"ex:p\"", "\"z:p\"")
    );
}

/// A1/S3/S3-03: a definition no use goes through has the IRI too.
#[test]
fn an_unused_definition_follows_an_iri_rename() {
    let onto = "@prefix ex: <http://example.org/> .\nex:name a ex:Property .\n";
    let context = r#"{"@context": {"ex": "http://example.org/", "name": "ex:name", "fullName": {"@id": "http://example.org/name"}}}"#;
    let data =
        r#"{"@context": ["context.jsonld", {"title": "ex:name"}], "@id": "ex:a", "name": "A"}"#;
    let renamed = |text: &str| {
        text.replace("ex:name", "ex:label")
            .replace("example.org/name", "example.org/label")
    };
    // A document that uses one of three terms of the IRI: the other two,
    // one in the context file and one in the document, follow.
    let mut w = Workspace::new(
        "unused-def",
        &[
            ("onto.ttl", onto),
            ("context.jsonld", context),
            ("data.jsonld", data),
        ],
    );
    let outcome = w.rename("onto.ttl", "ex:name", 4, "ex:label");
    assert_eq!(
        outcome,
        Outcome::Edited(vec![
            "context.jsonld".into(),
            "data.jsonld".into(),
            "onto.ttl".into()
        ])
    );
    w.assert_graph(
        "data.jsonld",
        &["<http://example.org/a> <http://example.org/label> \"A\" ."],
    );
    assert_eq!(w.text("context.jsonld"), renamed(context));
    assert_eq!(w.text("data.jsonld"), renamed(data));
    // No document uses the context file: its definitions follow too.
    let mut w = Workspace::new(
        "unused-ctx",
        &[("onto.ttl", onto), ("context.jsonld", context)],
    );
    let outcome = w.rename("onto.ttl", "ex:name", 4, "ex:label");
    assert_eq!(
        outcome,
        Outcome::Edited(vec!["context.jsonld".into(), "onto.ttl".into()])
    );
    assert_eq!(w.text("context.jsonld"), renamed(context));
}

/// B1/S3/S3-N1: the two equal copies of a protected term's definition are
/// renamed together, so the second is still the first defined again.
#[test]
fn a_protected_term_defined_twice_is_renamed_in_both_copies() {
    let context = r#"{"@version": 1.1, "@protected": true, "ex": "http://example.org/",
      "child": {"@id": "ex:child", "@context": {"name": "ex:name", "full": {"@id": "ex:full", "@nest": "name"}}}}"#;
    let text = format!(
        "{{\n  \"@context\": [\n    {context},\n    {context}\n  ],\n  \"@id\": \"ex:a\",\n  \"child\": {{\"@id\": \"ex:b\", \"name\": \"B\"}}\n}}\n"
    );
    let mut w = Workspace::new("protected-copies", &[("d.jsonld", &text)]);
    let graph = [
        "<http://example.org/a> <http://example.org/child> <http://example.org/b> .",
        "<http://example.org/b> <http://example.org/name> \"B\" .",
    ];
    w.assert_graph("d.jsonld", &graph);
    let outcome = w.rename("d.jsonld", "\"name\": \"B\"", 3, "label");
    assert_eq!(outcome, Outcome::Edited(vec!["d.jsonld".into()]));
    w.assert_graph("d.jsonld", &graph);
    assert_eq!(w.text("d.jsonld"), text.replace("\"name\"", "\"label\""));
}

/// A1/A2/A2-03 (A1/S3/S3-04): a definition's IRI is read in the context
/// where the definition is written, not where the term is first used.
#[test]
fn an_iri_rename_writes_the_form_of_the_definitions_context() {
    // The nested context has a prefix the outer one lacks.
    let doc = r#"{"@context": {"@vocab": "http://v.example/", "nm": "name"}, "@graph": [{"@context": {"o": "http://other.example/"}, "@id": "http://x.example/a", "nm": "x"}, {"@id": "http://x.example/b", "name": "y"}]}"#;
    let mut w = Workspace::new("def-context", &[("a.jsonld", doc)]);
    w.assert_graph(
        "a.jsonld",
        &[
            "<http://x.example/a> <http://v.example/name> \"x\" .",
            "<http://x.example/b> <http://v.example/name> \"y\" .",
        ],
    );
    let outcome = w.rename(
        "a.jsonld",
        "\"name\": \"y\"",
        2,
        "http://other.example/label",
    );
    assert_eq!(outcome, Outcome::Edited(vec!["a.jsonld".into()]));
    w.assert_graph(
        "a.jsonld",
        &[
            "<http://x.example/a> <http://other.example/label> \"x\" .",
            "<http://x.example/b> <http://other.example/label> \"y\" .",
        ],
    );
    assert!(
        w.text("a.jsonld")
            .contains(r#""nm": "http://other.example/label""#),
        "{}",
        w.text("a.jsonld")
    );
    // The nested context gives the definition's prefix another IRI: the
    // definition still reads in its own context.
    let doc = r#"{"@context": {"ex": "http://one.example/", "name": "ex:name"}, "@graph": [{"@context": {"ex": "http://two.example/"}, "@id": "http://x.example/a", "name": "x"}, {"@id": "http://x.example/b", "ex:name": "y"}]}"#;
    let mut w = Workspace::new("def-context-2", &[("a.jsonld", doc)]);
    let outcome = w.rename("a.jsonld", "\"ex:name\": \"y\"", 5, "ex:label");
    assert_eq!(outcome, Outcome::Edited(vec!["a.jsonld".into()]));
    w.assert_graph(
        "a.jsonld",
        &[
            "<http://x.example/a> <http://one.example/label> \"x\" .",
            "<http://x.example/b> <http://one.example/label> \"y\" .",
        ],
    );
    assert_eq!(w.text("a.jsonld"), doc.replace("ex:name", "ex:label"));
}

/// A1/A2/A2-04: a namespace that context strings use as a prefix keeps its
/// IRI, in the document and in a workspace context file.
#[test]
fn a_namespace_rename_leaves_terms_that_only_share_its_text() {
    let doc =
        r#"{"@context": {"ex": "http://a/", "q": "ex:q"}, "ex": 1, "q": 2, "@id": "http://a/"}"#;
    let mut w = Workspace::new("namespace", &[("a.jsonld", doc)]);
    let message = w
        .rename("a.jsonld", "\"@id\": \"http://a/\"", 9, "http://b/")
        .refusal("a namespace that a context string uses as a prefix");
    assert!(message.contains("prefix of compact IRIs"), "{message}");
    // The prefix and the term that depends on it are in a context file.
    let ctx = r#"{"@context": {"ex": "http://a/", "q": "ex:q"}}"#;
    let doc = r#"{"@context": "ctx.jsonld", "ex": 1, "@id": "http://a/"}"#;
    let mut w = Workspace::new("namespace-file", &[("ctx.jsonld", ctx), ("a.jsonld", doc)]);
    let message = w
        .rename("a.jsonld", "\"@id\": \"http://a/\"", 9, "http://b/")
        .refusal("a namespace that a context file's string uses as a prefix");
    assert!(message.contains("prefix of compact IRIs"), "{message}");
}

/// A1/A2/A2-06: the `@index` value of a definition in a context file names
/// the property of each node of the map. No map of the context file uses
/// it, and the document with the map writes no IRI: the context file is
/// visited, and its `@index` value renamed.
#[test]
fn an_index_property_of_a_context_file_is_renamed_there() {
    let ctx = r#"{"@context": {"by": {"@id": "http://example.org/by", "@container": "@index", "@index": "http://example.org/role"}}}"#;
    let doc = r#"{"@context": "ctx.jsonld", "@id": "http://example.org/a", "by": {"chair": {"@id": "http://example.org/b"}}}"#;
    let v = "<http://example.org/role> a <http://example.org/P> .\n";
    let mut w = Workspace::new(
        "index-in-context-file",
        &[("ctx.jsonld", ctx), ("a.jsonld", doc), ("v.ttl", v)],
    );
    let graph = |p: &str| {
        [
            "<http://example.org/a> <http://example.org/by> <http://example.org/b> .".to_string(),
            format!("<http://example.org/b> <http://example.org/{p}> \"chair\" ."),
        ]
    };
    w.assert_graph("a.jsonld", &graph("role").each_ref().map(String::as_str));
    let outcome = w.rename("v.ttl", "example.org/role", 12, "http://example.org/part");
    assert_eq!(
        outcome,
        Outcome::Edited(vec!["ctx.jsonld".into(), "v.ttl".into()])
    );
    assert_eq!(w.text("ctx.jsonld"), ctx.replace("/role", "/part"));
    w.assert_graph("a.jsonld", &graph("part").each_ref().map(String::as_str));
}

/// An `@index` value written as a term follows the term's definition: it
/// stays the term.
#[test]
fn an_index_value_written_as_a_term_stays_the_term() {
    let ctx = r#"{"@context": {"role": "http://example.org/role", "by": {"@id": "http://example.org/by", "@container": "@index", "@index": "role"}}}"#;
    let doc = r#"{"@context": "ctx.jsonld", "@id": "http://example.org/a", "by": {"chair": {"@id": "http://example.org/b"}}}"#;
    let v = "<http://example.org/role> a <http://example.org/P> .\n";
    let mut w = Workspace::new(
        "index-as-term",
        &[("ctx.jsonld", ctx), ("a.jsonld", doc), ("v.ttl", v)],
    );
    let outcome = w.rename("v.ttl", "example.org/role", 12, "http://example.org/part");
    assert_eq!(
        outcome,
        Outcome::Edited(vec!["ctx.jsonld".into(), "v.ttl".into()])
    );
    assert_eq!(w.text("ctx.jsonld"), ctx.replace("/role", "/part"));
    w.assert_graph(
        "a.jsonld",
        &[
            "<http://example.org/a> <http://example.org/by> <http://example.org/b> .",
            "<http://example.org/b> <http://example.org/part> \"chair\" .",
        ],
    );
}

/// Review 09, 9: `_` is no name for a prefix, used or not.
#[test]
fn an_unused_prefix_is_not_renamed_to_underscore() {
    let ctx = r#"{"@context":{"ex":"http://example.org/","name":"http://example.org/name"}}"#;
    let mut w = Workspace::new("underscore-unused", &[("ctx.jsonld", ctx)]);
    let message = w
        .rename("ctx.jsonld", "\"ex\":", 1, "_")
        .refusal("a prefix renamed to `_`");
    assert!(message.contains("'_'"), "{message}");
}

/// Review 09, 5: a prefix rename started in the context file reaches the
/// uses of a term whose key is written with the prefix, in each document.
#[test]
fn a_prefix_rename_in_a_context_file_reaches_its_compact_keys_in_users() {
    let ctx = r#"{"@context":{"ex":"http://example.org/","ex:nick":{"@type":"@id"}}}"#;
    let doc = r#"{"@context":"ctx.jsonld","@id":"http://example.org/a","ex:nick":"http://example.org/b"}"#;
    let mut w = Workspace::new(
        "prefix-from-file",
        &[("ctx.jsonld", ctx), ("doc.jsonld", doc)],
    );
    let graph = ["<http://example.org/a> <http://example.org/nick> <http://example.org/b> ."];
    w.assert_graph("doc.jsonld", &graph);
    let outcome = w.rename("ctx.jsonld", "\"ex\":", 1, "e");
    assert_eq!(
        outcome,
        Outcome::Edited(vec!["ctx.jsonld".into(), "doc.jsonld".into()])
    );
    assert_eq!(w.text("ctx.jsonld"), ctx.replace("\"ex", "\"e"));
    assert_eq!(
        w.text("doc.jsonld"),
        doc.replace("\"ex:nick\"", "\"e:nick\"")
    );
    w.assert_graph("doc.jsonld", &graph);
}

/// Review 09, 6: a namespace IRI renamed elsewhere leaves a prefix
/// definition that no use in its own file goes through: other documents
/// write compact IRIs with it.
#[test]
fn a_namespace_rename_leaves_a_prefix_definition_others_use() {
    let ctx = r#"{"@context":{"ex":"http://example.org/"}}"#;
    let doc = r#"{"@context":"ctx.jsonld","@id":"ex:a","ex:p":"x"}"#;
    let ttl = "<http://example.org/> <urn:p> 1 .\n";
    let mut w = Workspace::new(
        "namespace-elsewhere",
        &[("ctx.jsonld", ctx), ("doc.jsonld", doc), ("a.ttl", ttl)],
    );
    let graph = ["<http://example.org/a> <http://example.org/p> \"x\" ."];
    w.assert_graph("doc.jsonld", &graph);
    let outcome = w.rename("a.ttl", "http://example.org/", 1, "http://example.com/");
    assert_eq!(outcome, Outcome::Edited(vec!["a.ttl".into()]));
    assert_eq!(w.text("ctx.jsonld"), ctx);
    w.assert_graph("doc.jsonld", &graph);
}

/// Review 09, 1a: the `@index` property of a map whose definition is in a
/// `.json` context, which the workspace holds as no JSON-LD document. The
/// document with the map gives the property with no text of its own: the
/// context is edited, or the rename is refused; never a rename that leaves
/// the document with the old property.
#[test]
fn an_index_property_of_a_json_context_is_renamed_or_refused() {
    let ctx = r#"{"@context":{"@version":1.1,"ex":"http://example.org/","items":{"@id":"ex:items","@container":"@index","@index":"ex:slot"}}}"#;
    let doc = r#"{"@context":"ctx.json","@id":"ex:box","items":{"first":{"@id":"ex:item1"}}}"#;
    let ttl = "@prefix ex: <http://example.org/> .\n@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .\nex:slot a rdf:Property .\n";
    let mut w = Workspace::new(
        "index-in-json-context",
        &[("ctx.json", ctx), ("doc.jsonld", doc), ("a.ttl", ttl)],
    );
    let graph = |p: &str| {
        [
            "<http://example.org/box> <http://example.org/items> <http://example.org/item1> ."
                .to_string(),
            format!("<http://example.org/item1> <http://example.org/{p}> \"first\" ."),
        ]
    };
    w.assert_graph("doc.jsonld", &graph("slot").each_ref().map(String::as_str));
    match w.rename("a.ttl", "ex:slot", 4, "ex:rank") {
        Outcome::Refused(message) => assert!(message.contains("ctx.json"), "{message}"),
        Outcome::Edited(files) => {
            assert_eq!(files, ["a.ttl", "ctx.json"]);
            assert_eq!(w.text("ctx.json"), ctx.replace("ex:slot", "ex:rank"));
            w.assert_graph("doc.jsonld", &graph("rank").each_ref().map(String::as_str));
        }
    }
}

/// Review 09 re-check, 1: a context file's `@index` term that the document
/// uses as no map gives no node a property: the file is not edited.
#[test]
fn an_index_term_used_as_no_map_is_left() {
    let ctx = r#"{"@context":{"@version":1.1,"ex":"http://example.org/","items":{"@id":"ex:items","@container":"@index","@index":"ex:slot"}}}"#;
    let doc = r#"{"@context":"ctx.json","@id":"ex:box","items":"plain","ex:slot":"s"}"#;
    let ttl = "@prefix ex: <http://example.org/> .\nex:slot ex:p 1 .\n";
    let mut w = Workspace::new(
        "index-term-no-map",
        &[("ctx.json", ctx), ("doc.jsonld", doc), ("a.ttl", ttl)],
    );
    let outcome = w.rename("a.ttl", "ex:slot", 4, "ex:rank");
    assert_eq!(
        outcome,
        Outcome::Edited(vec!["a.ttl".into(), "doc.jsonld".into()])
    );
    assert_eq!(w.text("ctx.json"), ctx);
    assert_eq!(w.text("doc.jsonld"), doc.replace("ex:slot", "ex:rank"));
}

/// Review 09 re-check, 3: an `@index` value expands in the context of the
/// map. An inner context gives its prefix another IRI, so the document
/// gives its nodes `http://other.example/slot` with no text of its own:
/// the rename is refused, or every file reads the new IRI.
#[test]
fn an_index_property_read_in_an_inner_context_is_renamed_or_refused() {
    let ctx = r#"{"@context":{"@version":1.1,"ex":"http://example.org/","items":{"@id":"ex:items","@container":"@index","@index":"ex:slot"}}}"#;
    let doc = r#"{"@context":"ctx.json","@id":"ex:box","ex:child":{"@context":{"ex":"http://other.example/"},"@id":"ex:c","items":{"first":{"@id":"ex:item1"}}}}"#;
    let ttl = "<http://other.example/slot> <urn:p> 1 .\n";
    let mut w = Workspace::new(
        "index-inner-context",
        &[("ctx.json", ctx), ("doc.jsonld", doc), ("a.ttl", ttl)],
    );
    let slot = "<http://other.example/item1> <http://other.example/slot> \"first\" .";
    assert!(
        w.graph("doc.jsonld").iter().any(|t| t == slot),
        "{:?}",
        w.graph("doc.jsonld")
    );
    match w.rename(
        "a.ttl",
        "other.example/slot",
        1,
        "http://other.example/rank",
    ) {
        Outcome::Refused(message) => assert!(message.contains("doc.jsonld"), "{message}"),
        Outcome::Edited(_) => {
            let rank = slot.replace("/slot", "/rank");
            assert!(
                w.graph("doc.jsonld").contains(&rank),
                "{:?}",
                w.graph("doc.jsonld")
            );
        }
    }
}

/// The harness finds a context below the workspace by its URL, in the form
/// Windows gives (`file:///C:/...`): its canonical root path there is
/// `\\?\C:\...`, which no path read from a URL starts with.
#[test]
fn the_harness_finds_a_context_below_the_root_by_its_url() {
    let root = "file:///C:/Users/runner/AppData/Local/Temp/turtle-lsp-rename-x";
    assert!(below(root, &format!("{root}/ctx.jsonld")).is_some());
    assert!(below(root, &format!("{root}/sub/ctx.jsonld")).is_some());
    assert!(below(root, root).is_none());
    assert!(below(root, &format!("{root}-2/ctx.jsonld")).is_none());
    assert!(below(root, &format!("{root}/../other/ctx.jsonld")).is_none());
    assert!(below(root, "https://example.org/ctx.jsonld").is_none());
}
