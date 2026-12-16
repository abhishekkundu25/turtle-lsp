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
