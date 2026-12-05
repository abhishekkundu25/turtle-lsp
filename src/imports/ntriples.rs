//! RDF/XML, OWL Functional syntax and OWL/XML as N-Triples text, for the
//! cache of a fetched import (a cache file holds Turtle). The RDF/XML
//! frontend ([`crate::rdfxml`]) reads RDF/XML, with its limits on what the
//! XML may ask for, and the Functional and OWL/XML frontends
//! ([`crate::ofn`], [`crate::owx`]) map their axioms to RDF; a local import
//! is analysed by its frontend directly, over the file's own text.

use crate::rdf::dataset::node_term;
use crate::syntax::strings::turtle_lang;
use crate::syntax::{Iri, Node, Parsed, SyntaxError};
use oxilangtag::LanguageTag;
use std::borrow::Cow;

/// RDF/XML as N-Triples text, and its first error, as "line L, column C:
/// why" (columns count characters). The frontend reads on past an error, so
/// the triples after it are kept too, except those with an IRI or a
/// language tag that does not parse (the frontend keeps them as written,
/// and N-Triples could not hold them). Fails when there is an error and no
/// triple, and when `bytes` are not UTF-8.
pub fn rdf_xml_to_ntriples(bytes: &[u8], base: &str) -> Result<(String, Option<String>), String> {
    let text = super::load::utf8(bytes)?;
    ntriples(text, crate::rdfxml::parse(text, Some(base)))
}

/// [`rdf_xml_to_ntriples`] for OWL Functional syntax: the triples of the
/// axioms read whole (an axiom with an error gives none), and the first
/// error.
pub fn functional_to_ntriples(
    bytes: &[u8],
    base: &str,
) -> Result<(String, Option<String>), String> {
    let text = super::load::utf8(bytes)?;
    ntriples(text, crate::ofn::parse(text, Some(base)))
}

/// [`rdf_xml_to_ntriples`] for OWL/XML: the triples of the axioms read
/// whole (an axiom with an error gives none), and the first error.
pub fn owl_xml_to_ntriples(bytes: &[u8], base: &str) -> Result<(String, Option<String>), String> {
    let text = super::load::utf8(bytes)?;
    ntriples(text, crate::owx::parse(text, Some(base)))
}

/// The triples of `parsed`, the parse of `text`, as N-Triples text, and its
/// first error (a warning is none).
fn ntriples(text: &str, parsed: Parsed) -> Result<(String, Option<String>), String> {
    let first_error = parsed
        .errors
        .iter()
        .find(|e| e.severity == crate::syntax::Severity::Error);
    let stop = first_error.map(|e| stopped_at(text, e));
    if parsed.triples.is_empty()
        && let Some(stop) = stop
    {
        return Err(stop);
    }
    let mut out = String::new();
    // Only an error can leave a term that does not parse.
    let check = first_error.is_some();
    for t in &parsed.triples {
        use std::fmt::Write;
        if check && !(is_iri(t.p) && writable(&t.s) && writable(&t.o)) {
            continue;
        }
        let (s, o) = (turtle_safe(&t.s), turtle_safe(&t.o));
        let s = node_term(s.as_ref().unwrap_or(&t.s), 0);
        let o = node_term(o.as_ref().unwrap_or(&t.o), 0);
        let _ = writeln!(out, "{s} <{}> {o} .", t.p);
    }
    Ok((out, stop))
}

/// `n` with each language tag that Turtle reads as a directive in the form
/// [`turtle_lang`] gives, or `None` when it has none: the cache file is read
/// as Turtle.
fn turtle_safe(n: &Node) -> Option<Node> {
    match n {
        Node::Literal {
            value,
            datatype,
            lang: Some(l),
            dir: None,
        } => match turtle_lang(l.as_str()) {
            Cow::Owned(tag) => Some(Node::Literal {
                value: value.clone(),
                datatype: *datatype,
                lang: Some(Iri::intern(&tag)),
                dir: None,
            }),
            Cow::Borrowed(_) => None,
        },
        Node::Triple(t) => {
            let (s, o) = (turtle_safe(&t.0), turtle_safe(&t.2));
            (s.is_some() || o.is_some()).then(|| {
                Node::Triple(Box::new((
                    s.unwrap_or_else(|| t.0.clone()),
                    t.1,
                    o.unwrap_or_else(|| t.2.clone()),
                )))
            })
        }
        _ => None,
    }
}

/// Whether N-Triples can hold `n` as it is: its IRIs are absolute IRIs and
/// its language tag is one.
fn writable(n: &Node) -> bool {
    match n {
        Node::Iri(i) => is_iri(*i),
        Node::Blank(_) => true,
        Node::Literal { datatype, lang, .. } => {
            is_iri(*datatype) && lang.is_none_or(|l| LanguageTag::parse(l.as_str()).is_ok())
        }
        Node::Triple(t) => writable(&t.0) && is_iri(t.1) && writable(&t.2),
    }
}

fn is_iri(i: Iri) -> bool {
    oxiri::Iri::parse(i.as_str()).is_ok()
}

/// Where and why an RDF/XML, Functional or OWL/XML text has an error: "line L, column C: why", at
/// the end of the error's span.
pub(super) fn stopped_at(text: &str, e: &SyntaxError) -> String {
    let (line, column) = line_column(text.as_bytes(), u64::from(e.span.end));
    format!("line {line}, column {column}: {}", e.message())
}

/// The line and column (both from 1; the column in characters) of byte
/// `offset` of `text`.
fn line_column(text: &[u8], offset: u64) -> (usize, usize) {
    let end = usize::try_from(offset)
        .unwrap_or(usize::MAX)
        .min(text.len());
    let before = &text[..end];
    let line_start = before
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |i| i + 1);
    let line = before.iter().filter(|&&b| b == b'\n').count() + 1;
    // Skip UTF-8 continuation bytes.
    let column = before[line_start..]
        .iter()
        .filter(|&&b| b & 0xC0 != 0x80)
        .count()
        + 1;
    (line, column)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::imports::load::Format;
    use crate::imports::load::parse;

    const RDF: &str = "xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"";

    /// `<rdf:RDF>` around `body`, after a DOCTYPE declaring `entities`.
    fn with_doctype(entities: &str, body: &str) -> String {
        format!(
            "<?xml version=\"1.0\"?>\n<!DOCTYPE rdf:RDF [\n{entities}\n]>\n<rdf:RDF {RDF}>\n{body}\n</rdf:RDF>\n"
        )
    }

    fn ntriples(xml: &str) -> String {
        let (nt, truncated) = rdf_xml_to_ntriples(xml.as_bytes(), "http://example.org/x").unwrap();
        assert_eq!(truncated, None, "{nt}");
        nt
    }

    #[test]
    fn character_references_in_entity_values_are_expanded_once() {
        let xml = with_doctype(
            "<!ENTITY ex \"http://example.org/a&#35;\">\n<!ENTITY hex 'http://example.org/b&#x23;'>\n<!ENTITY esc \"x&#38;#38;lol0;y\">",
            "<rdf:Description rdf:about=\"&ex;S\"><rdf:type rdf:resource=\"&hex;T\"/><rdf:value>&esc;</rdf:value></rdf:Description>",
        );
        let nt = ntriples(&xml);
        assert!(nt.contains("<http://example.org/a#S>"), "{nt}");
        assert!(nt.contains("<http://example.org/b#T>"), "{nt}");
        // `&#38;` gives `&`, which is not read as the start of a reference
        // again: no entity grows another.
        assert!(nt.contains("\"x&lol0;y\""), "{nt}");
    }

    #[test]
    fn single_quoted_entity_values_load_and_keep_their_offsets() {
        let xml = with_doctype(
            "<!ENTITY ex 'http://example.org/q#'>\n<!ENTITY dq \"http://example.org/d#\">",
            "<rdf:Description rdf:about=\"&ex;S\"><rdf:type rdf:resource=\"&dq;T\"/></rdf:Description>",
        );
        let nt = ntriples(&xml);
        assert!(nt.contains("<http://example.org/q#S>"), "{nt}");
        assert!(nt.contains("<http://example.org/d#T>"), "{nt}");
        // A single-quoted value may hold `"`.
        let quoted = with_doctype(
            "<!ENTITY e 'say \"hi\"'>",
            "<rdf:Description rdf:about=\"http://example.org/s\"><rdf:value>&e;</rdf:value></rdf:Description>",
        );
        let nt = ntriples(&quoted);
        assert!(nt.contains("\"say \\\"hi\\\"\""), "{nt}");
    }

    #[test]
    fn a_mid_file_error_keeps_the_triples_around_it_and_says_where() {
        let xml = format!(
            "<?xml version=\"1.0\"?>\n<rdf:RDF {RDF} xmlns:ex=\"http://example.org/\">\n  <ex:A rdf:about=\"http://example.org/a\"/>\n  <ex:B rdf:about=\"http://example.org/b\" rdf:nodeID=\"n\"/>\n  <ex:D rdf:about=\"http://example.org/d\"/>\n</rdf:RDF>\n"
        );
        let (nt, truncated) = rdf_xml_to_ntriples(xml.as_bytes(), "http://example.org/").unwrap();
        // The reading goes on past the error.
        assert!(nt.contains("<http://example.org/a>"), "{nt}");
        assert!(nt.contains("<http://example.org/b>"), "{nt}");
        assert!(nt.contains("<http://example.org/d>"), "{nt}");
        let truncated = truncated.expect("the error is reported");
        // The first error by place, at the end of its span (the name
        // `rdf:nodeID`, which is not read).
        assert_eq!(
            truncated,
            "line 4, column 52: rdf:about and rdf:nodeID cannot be on one node element"
        );
        // Columns count characters, not bytes.
        assert_eq!(line_column("a\né😀x".as_bytes(), 8), (2, 3));
        assert_eq!(line_column(b"ab", 99), (1, 3));
        // An error before any triple is a failure, with its place.
        let e = rdf_xml_to_ntriples(b"<rdf:RDF", "http://example.org/").unwrap_err();
        assert!(e.starts_with("line 1, column "), "{e}");
        // Bytes that are not UTF-8 are a failure, never replaced.
        let e =
            rdf_xml_to_ntriples(b"<rdf:RDF ex:p='a\xFFb'/>", "http://example.org/").unwrap_err();
        assert_eq!(e, "not valid UTF-8 (first bad byte at offset 16)");
    }

    #[test]
    fn a_language_tag_spelled_as_a_directive_reads_back() {
        // From the nightly chaos run, seed 47267046513, iteration 173763.
        let xml = format!(
            "<rdf:RDF {RDF} xmlns:ex=\"http://example.org/\" xmlns:its=\"http://www.w3.org/2005/11/its\" its:version=\"2.0\" rdf:version=\"1.2\">\n  <rdf:Description rdf:about=\"http://example.org/a\">\n    <ex:p xml:lang=\"prefix\">one</ex:p>\n    <ex:p xml:lang=\"Base\">two</ex:p>\n    <ex:p xml:lang=\"version\">three</ex:p>\n    <ex:p xml:lang=\"prefix\" its:dir=\"ltr\">four</ex:p>\n    <ex:q rdf:parseType=\"Triple\"><rdf:Description rdf:about=\"http://example.org/s\"><ex:p xml:lang=\"base\">five</ex:p></rdf:Description></ex:q>\n  </rdf:Description>\n</rdf:RDF>\n"
        );
        let nt = ntriples(&xml);
        let o = parse(nt.as_bytes(), Format::Turtle, "http://example.org/x", false).unwrap();
        assert!(o.analysis.parsed.errors.is_empty(), "{nt}");
        let langs: Vec<_> = o
            .analysis
            .parsed
            .triples
            .iter()
            .filter_map(|t| match &t.o {
                Node::Literal { lang, .. } => Some(lang.map(|l| l.as_str())),
                Node::Triple(q) => match &q.2 {
                    Node::Literal { lang, .. } => Some(lang.map(|l| l.as_str())),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        assert_eq!(
            langs,
            [
                Some("prefix"),
                Some("base"),
                Some("version"),
                Some("prefix"),
                Some("base")
            ],
            "{nt}"
        );
    }

    #[test]
    fn rdf_xml_becomes_ntriples() {
        let xml = br##"<?xml version="1.0"?>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
         xmlns:rdfs="http://www.w3.org/2000/01/rdf-schema#"
         xmlns:owl="http://www.w3.org/2002/07/owl#">
  <owl:Class rdf:about="#Gear">
    <rdfs:label xml:lang="en">Gear "wheel"</rdfs:label>
  </owl:Class>
</rdf:RDF>"##;
        let (nt, truncated) = rdf_xml_to_ntriples(xml, "http://ex.com/rx").unwrap();
        assert_eq!(truncated, None);
        let o = parse(nt.as_bytes(), Format::Turtle, "http://ex.com/rx", false).unwrap();
        assert!(o.analysis.parsed.errors.is_empty(), "{nt}");
        assert_eq!(
            o.analysis.label("http://ex.com/rx#Gear"),
            Some("Gear \"wheel\"")
        );
        assert!(rdf_xml_to_ntriples(b"<rdf:RDF", "http://ex.com/").is_err());
        // An ASCII file that declares an encoding extending ASCII reads the
        // same in UTF-8: it is read whole, not truncated.
        let latin = String::from_utf8(xml.to_vec())
            .unwrap()
            .replace("version=\"1.0\"", "version=\"1.0\" encoding=\"ISO-8859-1\"");
        let (nt_latin, truncated) =
            rdf_xml_to_ntriples(latin.as_bytes(), "http://ex.com/rx").unwrap();
        assert_eq!((nt_latin.as_str(), truncated), (nt.as_str(), None));
        // A long start tag is read: no XML reader with a cost per tag that
        // grows faster than its size is left.
        let mut long = format!("<?xml version='1.0'?><rdf:RDF {RDF} ").into_bytes();
        long.extend(std::iter::repeat_n(b' ', 70 * 1024));
        long.extend(b"><rdf:Description rdf:about=\"http://ex.com/a\" rdf:value=\"v\"/></rdf:RDF>");
        let (nt, truncated) = rdf_xml_to_ntriples(&long, "http://ex.com/").unwrap();
        assert_eq!(
            (nt.as_str(), truncated),
            (
                "<http://ex.com/a> <http://www.w3.org/1999/02/22-rdf-syntax-ns#value> \"v\" .\n",
                None
            )
        );
        // Entities that refer to entities expand, within the scanner's
        // budget, in a fetched import and in a local file alike.
        let laughs = with_doctype(
            "<!ENTITY a \"x\">\n<!ENTITY b \"&a;&a;\">",
            "<rdf:Description rdf:about=\"http://ex.com/s\"><rdf:value>&b;</rdf:value></rdf:Description>",
        );
        let nt = ntriples(&laughs);
        assert!(nt.contains("\"xx\""), "{nt}");
        let o = parse(laughs.as_bytes(), Format::RdfXml, "http://ex.com/", true).unwrap();
        assert_eq!(o.analysis.parsed.triples.len(), 1);
        let mut decls = String::from("<!ENTITY l0 \"lol\">");
        for i in 1..10 {
            let p = i - 1;
            decls.push_str(&format!(
                "\n<!ENTITY l{i} \"{}\">",
                format!("&l{p};").repeat(10)
            ));
        }
        let bomb = with_doctype(
            &decls,
            "<rdf:Description rdf:about=\"http://ex.com/s\"><rdf:value>&l9;</rdf:value></rdf:Description>",
        );
        let out = rdf_xml_to_ntriples(bomb.as_bytes(), "http://ex.com/");
        let (nt, truncated) = out.clone().unwrap_or_default();
        assert!(
            nt.len() < 64 * 16 * 1024 + 64 * 1024 + bomb.len() * 16,
            "{}",
            nt.len()
        );
        assert!(out.is_err() || truncated.is_some(), "{out:?}");
    }

    const OWL: &str = "xmlns=\"http://www.w3.org/2002/07/owl#\"";

    /// An OWL/XML ontology with the prefixes `:` and `rdfs:`, holding `body`.
    fn owl_xml(body: &str) -> String {
        format!(
            "<?xml version=\"1.0\"?>\n<Ontology {OWL} ontologyIRI=\"http://example.org/o\">\n  <Prefix name=\"\" IRI=\"http://example.org/o#\"/>\n  <Prefix name=\"rdfs\" IRI=\"http://www.w3.org/2000/01/rdf-schema#\"/>\n{body}</Ontology>\n"
        )
    }

    /// The N-Triples of an OWL/XML document are those of its Functional
    /// form: the same axioms, mapped by the same rules.
    #[test]
    fn owl_xml_becomes_the_ntriples_of_its_functional_form() {
        let xml = owl_xml(
            r#"  <Import>http://example.org/b</Import>
  <Annotation><AnnotationProperty abbreviatedIRI="rdfs:comment"/><Literal xml:lang="en">An "ontology"</Literal></Annotation>
  <Declaration><Class abbreviatedIRI=":A"/></Declaration>
  <Declaration><DataProperty IRI="http://example.org/o#size"/></Declaration>
  <SubClassOf><Class abbreviatedIRI=":A"/><Class IRI="http://example.org/o#B"/></SubClassOf>
  <AnnotationAssertion><AnnotationProperty abbreviatedIRI="rdfs:label"/><IRI>http://example.org/o#A</IRI><Literal>A \ thing</Literal></AnnotationAssertion>
  <DataPropertyAssertion><DataProperty abbreviatedIRI=":size"/><NamedIndividual abbreviatedIRI=":a"/><Literal datatypeIRI="http://www.w3.org/2001/XMLSchema#integer">3</Literal></DataPropertyAssertion>
"#,
        );
        let functional = r#"Prefix(:=<http://example.org/o#>)
Prefix(rdfs:=<http://www.w3.org/2000/01/rdf-schema#>)
Ontology(<http://example.org/o>
Import(<http://example.org/b>)
Annotation(rdfs:comment "An \"ontology\""@en)
Declaration(Class(:A))
Declaration(DataProperty(<http://example.org/o#size>))
SubClassOf(:A <http://example.org/o#B>)
AnnotationAssertion(rdfs:label <http://example.org/o#A> "A \\ thing")
DataPropertyAssertion(:size :a "3"^^<http://www.w3.org/2001/XMLSchema#integer>)
)
"#;
        let base = "http://example.org/x";
        let (nt, truncated) = owl_xml_to_ntriples(xml.as_bytes(), base).unwrap();
        assert_eq!(truncated, None, "{nt}");
        let lines = |nt: &str| {
            let mut v: Vec<String> = nt.lines().map(str::to_string).collect();
            v.sort();
            v
        };
        let (from_functional, _) = functional_to_ntriples(functional.as_bytes(), base).unwrap();
        assert_eq!(lines(&nt), lines(&from_functional));
        assert_eq!(nt.lines().count(), 8, "{nt}");
        // The cached text reads back as the same graph, with its import.
        let o = parse(nt.as_bytes(), Format::Turtle, base, false).unwrap();
        assert!(o.analysis.parsed.errors.is_empty(), "{nt}");
        assert_eq!(o.analysis.parsed.triples.len(), 8);
        assert_eq!(o.imports, ["http://example.org/b"]);
        assert_eq!(
            o.analysis.label("http://example.org/o#A"),
            Some("A \\ thing")
        );
    }

    /// A broken axiom gives nothing; the others are kept, and the first
    /// error says where it is. An error and no triple fails, and so do
    /// bytes that are not UTF-8.
    #[test]
    fn an_owl_xml_error_keeps_the_other_axioms_and_says_where() {
        let base = "http://example.org/x";
        let xml = owl_xml(
            r#"  <Declaration><Class abbreviatedIRI=":A"/></Declaration>
  <SubClassOf><Class abbreviatedIRI=":A"/><Class abbreviatedIRI="nope:B"/></SubClassOf>
  <Declaration><Class abbreviatedIRI=":C"/></Declaration>
"#,
        );
        let (nt, truncated) = owl_xml_to_ntriples(xml.as_bytes(), base).unwrap();
        assert!(nt.contains("<http://example.org/o#A>"), "{nt}");
        assert!(nt.contains("<http://example.org/o#C>"), "{nt}");
        assert!(!nt.contains("subClassOf"), "{nt}");
        // The ontology and the two declarations.
        assert_eq!(nt.lines().count(), 3, "{nt}");
        assert_eq!(
            truncated.as_deref(),
            Some(
                "line 6, column 72: Undeclared prefix 'nope:': an OWL/XML document declares each prefix it uses, as <Prefix name=\"nope\" IRI=\"…\"/>"
            )
        );
        // An error before any triple is a failure, with its place.
        // (a version IRI without an ontology IRI breaks the header).
        let header = format!("<Ontology {OWL} versionIRI=\"http://example.org/v\"/>");
        let e = owl_xml_to_ntriples(header.as_bytes(), base).unwrap_err();
        assert!(e.starts_with("line 1, column "), "{e}");
        // So is a document whose root is not OWL/XML's.
        let e = owl_xml_to_ntriples(b"<rdf:RDF xmlns:rdf=\"x\"/>", base).unwrap_err();
        assert!(e.starts_with("line 1, column "), "{e}");
        // Bytes that are not UTF-8 are a failure, never replaced.
        let mut bytes = format!("<Ontology {OWL}><!-- a").into_bytes();
        let at = bytes.len();
        bytes.extend(b"\xFF -->");
        let e = owl_xml_to_ntriples(&bytes, base).unwrap_err();
        assert_eq!(
            e,
            format!("not valid UTF-8 (first bad byte at offset {at})")
        );
    }

    /// Entities that refer to entities expand within the scanner's budget:
    /// a billion laughs in a literal neither runs away nor grows the text.
    #[test]
    fn an_owl_xml_entity_bomb_stays_within_the_scanner_limits() {
        let mut decls = String::from("<!ENTITY l0 \"lol\">");
        for i in 1..10 {
            let p = i - 1;
            decls.push_str(&format!(
                "\n<!ENTITY l{i} \"{}\">",
                format!("&l{p};").repeat(10)
            ));
        }
        let body = owl_xml(
            r#"  <Declaration><Class abbreviatedIRI=":A"/></Declaration>
  <AnnotationAssertion><AnnotationProperty abbreviatedIRI="rdfs:label"/><IRI>http://example.org/o#A</IRI><Literal>&l9;</Literal></AnnotationAssertion>
"#,
        );
        let bomb = body.replacen(
            "<Ontology",
            &format!("<!DOCTYPE Ontology [\n{decls}\n]>\n<Ontology"),
            1,
        );
        let out = owl_xml_to_ntriples(bomb.as_bytes(), "http://example.org/x");
        let (nt, truncated) = out.clone().unwrap_or_default();
        assert!(
            nt.len() < 64 * 16 * 1024 + 64 * 1024 + bomb.len() * 16,
            "{}",
            nt.len()
        );
        assert!(out.is_err() || truncated.is_some(), "{out:?}");
        // A small one expands.
        let laughs = body.replacen(
            "<Ontology",
            "<!DOCTYPE Ontology [\n<!ENTITY a \"x\">\n<!ENTITY l9 \"&a;&a;\">\n]>\n<Ontology",
            1,
        );
        let (nt, truncated) =
            owl_xml_to_ntriples(laughs.as_bytes(), "http://example.org/x").unwrap();
        assert_eq!(truncated, None, "{nt}");
        assert!(nt.contains("\"xx\""), "{nt}");
    }

    /// A triple with an IRI that does not parse is dropped by the frontend,
    /// and one with a language tag that does not parse is kept as written
    /// (each with an error); the N-Triples leave both out, so the cached
    /// Turtle reads back as the same graph.
    #[test]
    fn terms_that_do_not_parse_are_left_out() {
        let xml = format!(
            "<rdf:RDF {RDF} xmlns:ex=\"http://example.org/\">\n  <rdf:Description rdf:about=\"http://example.org/a\">\n    <ex:p rdf:resource=\"http://example.org/x&gt; &lt;y\"/>\n    <ex:q xml:lang=\"not a tag\">v</ex:q>\n    <ex:r>kept</ex:r>\n  </rdf:Description>\n</rdf:RDF>\n"
        );
        let from_xml = crate::rdfxml::parse(&xml, Some("http://example.org/"));
        assert_eq!(from_xml.triples.len(), 2, "{:?}", from_xml.errors);
        assert_eq!(from_xml.errors.len(), 2, "{:?}", from_xml.errors);
        let (nt, truncated) = rdf_xml_to_ntriples(xml.as_bytes(), "http://example.org/").unwrap();
        assert!(truncated.is_some());
        assert_eq!(
            nt,
            "<http://example.org/a> <http://example.org/r> \"kept\" .\n"
        );
        let o = parse(nt.as_bytes(), Format::Turtle, "http://example.org/", false).unwrap();
        assert!(o.analysis.parsed.errors.is_empty(), "{nt}");
        assert_eq!(o.analysis.parsed.triples.len(), 1);
    }

    #[test]
    fn blank_nodes_and_triple_terms_are_written_as_ntriples() {
        let xml = format!(
            "<rdf:RDF {RDF} rdf:version=\"1.2\" xmlns:ex=\"http://example.org/\">\n  <ex:A rdf:about=\"http://example.org/a\">\n    <ex:part><ex:Part><ex:name xml:lang=\"en\">x \\ \"y\"</ex:name></ex:Part></ex:part>\n    <ex:list rdf:parseType=\"Collection\"><ex:B/><ex:C/></ex:list>\n    <ex:says rdf:parseType=\"Triple\"><rdf:Description rdf:about=\"http://example.org/s\"><ex:q rdf:resource=\"http://example.org/o\"/></rdf:Description></ex:says>\n  </ex:A>\n</rdf:RDF>\n"
        );
        let nt = ntriples(&xml);
        let o = parse(nt.as_bytes(), Format::Turtle, "http://example.org/x", false).unwrap();
        assert!(o.analysis.parsed.errors.is_empty(), "{nt}");
        let from_xml = crate::rdfxml::parse(&xml, Some("http://example.org/x"));
        assert_eq!(
            o.analysis.parsed.triples.len(),
            from_xml.triples.len(),
            "{nt}"
        );
        assert!(nt.contains("\"x \\\\ \\\"y\\\"\"@en"), "{nt}");
        assert!(
            nt.contains(
                "<<( <http://example.org/s> <http://example.org/q> <http://example.org/o> )>>"
            ),
            "{nt}"
        );
    }
}
