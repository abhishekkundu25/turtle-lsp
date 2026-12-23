use super::*;
use oxrdf::graph::CanonicalizationAlgorithm;
use oxrdf::{BaseDirection, BlankNode, Graph, Literal, NamedNode, NamedOrBlankNode, Term};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

include!("../../../tests/support/corpus.rs");

const BASE: &str = "http://example.org/base";

fn term(n: &Node) -> Term {
    match n {
        Node::Iri(i) => NamedNode::new_unchecked(i.as_str()).into(),
        Node::Blank(b) => BlankNode::new_unchecked(format!("b{}", b.0)).into(),
        Node::Literal {
            value,
            datatype,
            lang,
            dir,
        } => match (lang, dir) {
            (Some(l), Some(d)) => Literal::new_directional_language_tagged_literal_unchecked(
                &**value,
                l.as_str(),
                match d {
                    Direction::Ltr => BaseDirection::Ltr,
                    Direction::Rtl => BaseDirection::Rtl,
                },
            )
            .into(),
            (Some(l), None) => {
                Literal::new_language_tagged_literal_unchecked(&**value, l.as_str()).into()
            }
            _ => Literal::new_typed_literal(&**value, NamedNode::new_unchecked(datatype.as_str()))
                .into(),
        },
        Node::Triple(t) => oxrdf::Triple::new(
            subject(&t.0),
            NamedNode::new_unchecked(t.1.as_str()),
            term(&t.2),
        )
        .into(),
    }
}

fn subject(n: &Node) -> NamedOrBlankNode {
    match term(n) {
        Term::NamedNode(n) => n.into(),
        Term::BlankNode(b) => b.into(),
        t => panic!("not a subject: {t}"),
    }
}

fn canonical(triples: impl IntoIterator<Item = oxrdf::Triple>) -> Graph {
    let mut g = Graph::new();
    for t in triples {
        g.insert(&t);
    }
    g.canonicalize(CanonicalizationAlgorithm::Unstable);
    g
}

fn graph(p: &Parsed) -> Graph {
    canonical(p.triples.iter().map(|t| {
        oxrdf::Triple::new(
            subject(&t.s),
            NamedNode::new_unchecked(t.p.as_str()),
            term(&t.o),
        )
    }))
}

/// `oxrdfxml`'s graph, or its first error.
fn theirs(text: &str, base: Option<&str>) -> Result<Graph, String> {
    let mut parser = oxrdfxml::RdfXmlParser::new();
    if let Some(b) = base {
        parser = parser.with_base_iri(b).map_err(|e| e.to_string())?;
    }
    let mut triples = Vec::new();
    for t in parser.for_slice(text) {
        triples.push(t.map_err(|e| e.to_string())?);
    }
    Ok(canonical(triples))
}

/// `None` when the graphs are equal, else the triples only one has.
fn difference(ours: &Graph, theirs: &Graph) -> Option<String> {
    if ours == theirs {
        return None;
    }
    let mut out = format!("ours {} triples, oxrdfxml {}\n", ours.len(), theirs.len());
    for (name, x, y) in [("ours", ours, theirs), ("oxrdfxml", theirs, ours)] {
        for t in x.iter().filter(|t| !y.contains(*t)).take(10) {
            writeln!(out, "  only {name}: {t}").unwrap();
        }
    }
    Some(out)
}

/// [`difference`], unless the graphs differ only where `oxrdfxml` keeps
/// the white space of an attribute value that XML 1.0 (3.3.3) makes
/// spaces: each triple only `oxrdfxml` has is, with its tabs and line
/// ends made spaces, a triple only ours has, each of ours used once,
/// and one of our triples with that subject (when an IRI), predicate
/// and value has as object the value of an attribute of `text` that
/// holds a tab or a line end (a character reference is not normalized).
fn difference_past_normalization(text: &str, p: &Parsed, theirs: &Graph) -> Option<String> {
    let ours = &graph(p);
    let iri = |n: &Node| match n {
        Node::Iri(i) => Some(i.as_str()),
        _ => None,
    };
    let normalized_values: FxHashSet<(Option<&str>, &str, &str)> = p
        .triples
        .iter()
        .filter_map(|t| {
            let Node::Literal { value, .. } = &t.o else {
                return None;
            };
            let (from, to) = (t.o_span.start as usize, t.o_span.end as usize);
            let quote = text[..from].chars().next_back()?;
            let quoted = matches!(quote, '"' | '\'') && text[to..].starts_with(quote);
            let raw = &text[from..to];
            let key = (iri(&t.s), t.p.as_str(), &**value);
            (quoted && raw.contains(['\t', '\n', '\r'])).then_some(key)
        })
        .collect();
    let mut only_ours: Vec<oxrdf::Triple> = ours
        .iter()
        .filter(|t| !theirs.contains(*t))
        .map(|t| t.into_owned())
        .collect();
    let normalized = |t: &oxrdf::TripleRef<'_>| -> Option<oxrdf::Triple> {
        let oxrdf::TermRef::Literal(l) = t.object else {
            return None;
        };
        let value = l
            .value()
            .replace("\r\n", " ")
            .replace(['\t', '\n', '\r'], " ");
        let s = match t.subject {
            oxrdf::NamedOrBlankNodeRef::NamedNode(n) => Some(n.as_str()),
            oxrdf::NamedOrBlankNodeRef::BlankNode(_) => None,
        };
        if !normalized_values.contains(&(s, t.predicate.as_str(), value.as_str())) {
            return None;
        }
        let o = match l.language() {
            Some(lang) => Literal::new_language_tagged_literal_unchecked(value, lang),
            None => Literal::new_typed_literal(value, l.datatype()),
        };
        Some(oxrdf::Triple::new(
            t.subject.into_owned(),
            t.predicate.into_owned(),
            o,
        ))
    };
    let explained = theirs.iter().filter(|t| !ours.contains(*t)).all(|t| {
        let at = normalized(&t).and_then(|n| only_ours.iter().position(|o| *o == n));
        at.map(|i| only_ours.swap_remove(i)).is_some()
    });
    if explained && only_ours.is_empty() {
        None
    } else {
        difference(ours, theirs)
    }
}

/// The oracle accepts a difference only where attribute-value
/// normalization explains it: not in element text, where a line end
/// stays, and each triple of ours explains one of `oxrdfxml`'s.
#[test]
fn only_attribute_normalization_explains_a_difference() {
    let doc = |body: &str| {
        format!(r#"{HEAD}<rdf:Description rdf:about="urn:ex:s"{body}</rdf:Description></rdf:RDF>"#)
    };
    let lit = |p: &str, v: &str| {
        oxrdf::Triple::new(
            NamedNode::new_unchecked("urn:ex:s"),
            NamedNode::new_unchecked(format!("urn:ex:{p}")),
            Literal::new_simple_literal(v),
        )
    };
    // An attribute value with a line end: explained.
    let text = doc(" e:p=\"a\nb\">");
    let p = parse(&text, None);
    let want = theirs(&text, None).unwrap();
    assert!(want.contains(&lit("p", "a\nb")));
    assert_eq!(difference_past_normalization(&text, &p, &want), None);
    // Element text keeps its line end: a space in ours is no
    // normalization.
    let text = doc("><e:p>a b</e:p>");
    let p = parse(&text, None);
    let want = canonical([lit("p", "a\nb")]);
    assert!(difference_past_normalization(&text, &p, &want).is_some());
    // Two of theirs, one of ours.
    let text = doc(" e:p=\"a\nb\" e:q=\"x\">");
    let p = parse(&text, None);
    let want = canonical([lit("p", "a\nb"), lit("p", "a\tb")]);
    assert!(difference_past_normalization(&text, &p, &want).is_some());
}

/// Our parse of a text `oxrdfxml` reads without error: no error, and
/// the same graph.
#[track_caller]
fn agrees(text: &str, base: Option<&str>) -> Parsed {
    let p = parse(text, base);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let want = theirs(text, base).expect("oxrdfxml reads it");
    if let Some(d) = difference(&graph(&p), &want) {
        panic!("{d}");
    }
    p
}

fn at(text: &str, s: Span) -> &str {
    &text[s.start as usize..s.end as usize]
}

/// Every span is inside the text and on character boundaries; refs and
/// statements are sorted and disjoint; `statement` never decreases.
#[track_caller]
fn spans_hold(text: &str, p: &Parsed) {
    let inside = |s: Span| {
        s.start <= s.end
            && (s.end as usize) <= text.len()
            && text.is_char_boundary(s.start as usize)
            && text.is_char_boundary(s.end as usize)
    };
    for t in &p.triples {
        assert!(inside(t.p_span) && inside(t.o_span), "{t:?}");
        assert!((t.statement as usize) < p.statements.len(), "{t:?}");
    }
    assert!(
        p.triples
            .windows(2)
            .all(|w| w[0].statement <= w[1].statement)
    );
    for e in &p.errors {
        assert!(inside(e.span), "{e:?}");
    }
    for r in &p.refs {
        assert!(inside(r.span), "{r:?}");
    }
    assert!(p.refs.windows(2).all(|w| w[0].span.end <= w[1].span.start));
    for s in &p.statements {
        assert!(inside(s.span), "{s:?}");
    }
    assert!(
        p.statements
            .windows(2)
            .all(|w| w[0].span.end <= w[1].span.start)
    );
}

#[test]
fn a_document_gives_its_triples_refs_and_statements() {
    let text = r##"<?xml version="1.0"?>
<!DOCTYPE rdf:RDF [
  <!ENTITY ex "http://example.org/">
]>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
         xmlns:rdfs="http://www.w3.org/2000/01/rdf-schema#"
         xmlns:ex="http://example.org/"
         xmlns="http://example.org/d#"
         xml:base="http://example.org/base">
  <!-- a class -->
  <rdfs:Class rdf:about="http://example.org/Dog" rdfs:label="Dog">
    <rdfs:subClassOf rdf:resource="&ex;Animal"/>
    <rdfs:comment xml:lang="en">A dog</rdfs:comment>
    <ex:size rdf:datatype="http://www.w3.org/2001/XMLSchema#integer">3</ex:size>
    <rdfs:seeAlso>
      <ex:Page rdf:about="#page"><ex:title>t</ex:title></ex:Page>
    </rdfs:seeAlso>
    <ex:list rdf:parseType="Collection"><rdf:Description rdf:about="a"/><ex:B/></ex:list>
    <ex:knows rdf:parseType="Resource"><ex:name>n</ex:name></ex:knows>
    <ex:ref rdf:ID="r1" rdf:nodeID="b1"/>
    <local>x</local>
  </rdfs:Class>
  <rdf:Seq rdf:ID="s"><rdf:li>a</rdf:li><rdf:li rdf:resource="#x"/></rdf:Seq>
</rdf:RDF>
"##;
    let p = agrees(text, None);
    spans_hold(text, &p);
    assert_eq!(p.syntax, Syntax::RdfXml);
    assert_eq!(p.document_base, None);
    assert_eq!(parse(text, Some(BASE)).document_base.as_deref(), Some(BASE));
    assert_eq!(p.statements.len(), 2);
    assert_eq!(
        p.statements[0]
            .subject
            .map(|(i, s)| (i.as_str(), at(text, s))),
        Some(("http://example.org/Dog", "http://example.org/Dog"))
    );
    assert!(at(text, p.statements[0].span).starts_with("<rdfs:Class"));
    assert!(at(text, p.statements[0].span).ends_with("</rdfs:Class>"));
    assert!(at(text, p.statements[1].span).starts_with("<rdf:Seq"));
    // Each triple's predicate and object, as written.
    let written: Vec<(&str, &str)> = p
        .triples
        .iter()
        .map(|t| (at(text, t.p_span), at(text, t.o_span)))
        .collect();
    for pair in [
        ("rdfs:label", "Dog"),
        ("rdfs:Class", "rdfs:Class"),
        ("rdfs:subClassOf", "&ex;Animal"),
        ("rdfs:comment", "A dog"),
        ("ex:size", "3"),
        ("ex:title", "t"),
        ("ex:name", "n"),
        ("local", "x"),
        ("rdf:li", "a"),
        ("rdf:li", "#x"),
    ] {
        assert!(written.contains(&pair), "{pair:?} not in {written:?}");
    }
    assert!(written.iter().any(|(p, o)| *p == "rdfs:seeAlso"
        && o.starts_with("<ex:Page")
        && o.ends_with("</ex:Page>")));
    assert!(
        written
            .iter()
            .any(|(p, o)| *p == "ex:knows" && *o == "<ex:name>n</ex:name>")
    );
    // Every reference slices its IRI or name; an anchor is near it.
    let base = oxiri::Iri::parse(BASE.to_string()).unwrap();
    for r in &p.refs {
        let s = at(text, r.span);
        match r.form {
            Form::Iri => assert_eq!(resolve(&base, s).unwrap().as_str(), r.iri.as_str()),
            Form::PName { prefix_len } => {
                assert_eq!(s.as_bytes()[prefix_len as usize], b':', "{s}");
                // An end tag's prefix is its start tag's use.
                if !text[..r.span.start as usize].ends_with("</") {
                    let use_ = p.prefix_uses.iter().find(|u| u.span == r.span).unwrap();
                    assert_eq!(use_.name.as_str(), &s[..prefix_len as usize]);
                }
                assert!(
                    r.iri.as_str().ends_with(&s[prefix_len as usize + 1..]),
                    "{s}"
                );
            }
            Form::Anchor => assert!(
                s.contains('&') || matches!(s, "local" | "rdf:li" | "r1" | "s"),
                "{s}"
            ),
            Form::A => panic!("no `a` in RDF/XML"),
        }
    }
    let roles = |iri: &str| -> Vec<Role> {
        p.refs
            .iter()
            .filter(|r| r.iri.as_str() == iri)
            .map(|r| r.role)
            .collect()
    };
    assert_eq!(roles("http://example.org/Dog"), [Role::Subject]);
    assert_eq!(roles("http://example.org/Animal"), [Role::Object]);
    assert_eq!(
        roles("http://www.w3.org/2001/XMLSchema#integer"),
        [Role::Datatype]
    );
    assert_eq!(
        roles("http://www.w3.org/2000/01/rdf-schema#subClassOf"),
        [Role::Predicate]
    );
    assert_eq!(roles(&format!("{RDF}_2")), [Role::Predicate]);
    assert!(p.prefixes.is_empty());
    assert_eq!(p.comments.len(), 1);
    // The same text with single-quoted entities reads the same.
    let single = text.replace(r#""http://example.org/">"#, "'http://example.org/'>");
    assert_ne!(single, text);
    let q = parse(&single, None);
    assert!(q.errors.is_empty(), "{:?}", q.errors);
    assert_eq!(graph(&q), graph(&p));
    // Blank nodes are numbered in the order they appear: two parses agree.
    assert_eq!(parse(text, None), p);
}

/// The name in an element's end tag is a reference too, with the start
/// tag's IRI, role and form: a rename edits it, so Find References and
/// highlights show it. An empty element, an end implied by an error, a
/// name from an entity and a name inside an XML literal give none.
#[test]
fn an_end_tag_names_its_element_iri() {
    let text = format!(
        "<!DOCTYPE r [<!ENTITY m \"<ex:q>1</ex:q>\">]>\n\
         <rdf:RDF xmlns:rdf=\"{RDF}\" xmlns:ex=\"http://example.org/\">\n\
         <ex:C rdf:about=\"http://example.org/s\"><ex:p>1</ex:p><ex:e/>&m;\
         <ex:x rdf:parseType=\"Literal\"><ex:in>t</ex:in></ex:x><ex:li rdf:parseType=\"Collection\"><ex:D/></ex:li></ex:C>\n\
         </rdf:RDF>\n"
    );
    let p = parse(&text, None);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    spans_hold(&text, &p);
    let refs = |local: &str| -> Vec<(String, Role, Form)> {
        p.refs
            .iter()
            .filter(|r| r.iri.as_str() == format!("http://example.org/{local}"))
            .map(|r| (at(&text, r.span).to_string(), r.role, r.form))
            .collect()
    };
    let pname = Form::PName { prefix_len: 2 };
    assert_eq!(
        refs("C"),
        [
            ("ex:C".into(), Role::Object, pname),
            ("ex:C".into(), Role::Object, pname)
        ]
    );
    assert_eq!(
        refs("p"),
        [
            ("ex:p".into(), Role::Predicate, pname),
            ("ex:p".into(), Role::Predicate, pname)
        ]
    );
    assert_eq!(refs("li").len(), 2);
    assert_eq!(refs("e"), [("ex:e".into(), Role::Predicate, pname)]);
    assert_eq!(refs("q"), [("&m;".into(), Role::Predicate, Form::Anchor)]);
    assert_eq!(refs("in"), []);
    assert_eq!(refs("D"), [("ex:D".into(), Role::Object, pname)]);
    // The end tag's reference is the second, after its content's.
    let c: Vec<u32> = p
        .refs
        .iter()
        .filter(|r| r.iri.as_str() == "http://example.org/C")
        .map(|r| r.span.start)
        .collect();
    assert_eq!(c[1] as usize, text.rfind("</ex:C>").unwrap() + 2);
    // An end that an error implies: no end-tag reference.
    let broken = format!(
        "<rdf:RDF xmlns:rdf=\"{RDF}\" xmlns:ex=\"http://example.org/\">\n<ex:C rdf:about=\"http://example.org/s\">\n</rdf:RDF>\n"
    );
    let p = parse(&broken, None);
    assert!(!p.errors.is_empty());
    assert_eq!(
        p.refs
            .iter()
            .filter(|r| r.iri.as_str() == "http://example.org/C")
            .count(),
        1
    );
}

/// A nested node element that only names an IRI (a collection item, or
/// a property's object) is a use of it, not a description.
#[test]
fn a_nested_element_that_only_names_an_iri_is_an_object() {
    let text = concat!(
        "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" ",
        "xmlns:owl=\"http://www.w3.org/2002/07/owl#\" xmlns:ex=\"http://example.org/\">\n",
        "  <owl:Class rdf:about=\"http://example.org/A\">\n",
        "    <owl:unionOf rdf:parseType=\"Collection\">\n",
        "      <rdf:Description rdf:about=\"http://example.org/B\"/>\n",
        "      <rdf:Description rdf:about=\"http://example.org/C\" ex:n=\"1\"/>\n",
        "      <ex:K rdf:about=\"http://example.org/D\"/>\n",
        "    </owl:unionOf>\n",
        "    <ex:p><rdf:Description rdf:about=\"http://example.org/E\"></rdf:Description></ex:p>\n",
        "    <ex:p><rdf:Description rdf:about=\"http://example.org/F\"><ex:q>x</ex:q></rdf:Description></ex:p>\n",
        "  </owl:Class>\n",
        "  <rdf:Description rdf:about=\"http://example.org/G\"/>\n",
        "</rdf:RDF>\n",
    );
    let p = agrees(text, None);
    let role = |iri: &str| {
        let roles: Vec<Role> = p
            .refs
            .iter()
            .filter(|r| r.iri.as_str() == format!("http://example.org/{iri}"))
            .map(|r| r.role)
            .collect();
        roles
    };
    for (iri, want) in [
        ("A", Role::Subject),
        ("B", Role::Object),
        ("C", Role::Subject),
        ("D", Role::Subject),
        ("E", Role::Object),
        ("F", Role::Subject),
        ("G", Role::Subject),
    ] {
        assert_eq!(role(iri), [want], "{iri}");
    }
}

#[test]
fn rdf_12_terms_read_as_oxrdfxml_reads_them() {
    let head = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:its="http://www.w3.org/2005/11/its" xmlns:ex="http://example.org/""#;
    for body in [
        // its:dir: on text, on property attributes, inherited by them (text
        // under an inherited one is a departure, below).
        r#" rdf:version="1.2"><rdf:Description rdf:about="http://example.org/a" xml:lang="ar" its:dir="rtl" ex:q="x"><ex:p its:dir="ltr">t</ex:p><ex:s ex:t="v"/></rdf:Description></rdf:RDF>"#,
        // Without rdf:version 1.2, its:dir is not read.
        r#"><rdf:Description rdf:about="http://example.org/a" xml:lang="en" its:dir="rtl" ex:q="x"><ex:p its:dir="ltr">t</ex:p></rdf:Description></rdf:RDF>"#,
        r#" rdf:version="1.2-basic"><rdf:Description rdf:about="http://example.org/a" xml:lang="en" its:dir="ltr"><ex:p its:dir="rtl">t</ex:p></rdf:Description></rdf:RDF>"#,
        // Triple terms, annotated and not.
        r#" rdf:version="1.2"><rdf:Description rdf:about="http://example.org/a"><ex:says rdf:parseType="Triple" rdf:annotation="http://example.org/r"><rdf:Description rdf:about="http://example.org/b"><ex:p rdf:resource="http://example.org/c"/></rdf:Description></ex:says><ex:hears rdf:parseType="Triple" rdf:annotationNodeID="n"><rdf:Description rdf:about="http://example.org/b"><ex:p rdf:resource="http://example.org/c"/></rdf:Description></ex:hears></rdf:Description></rdf:RDF>"#,
        r#" rdf:version="1.2"><rdf:Description rdf:about="http://example.org/a"><ex:says rdf:parseType="Triple"><rdf:Description rdf:about="http://example.org/b"><ex:p>x</ex:p></rdf:Description></ex:says><ex:q>y</ex:q></rdf:Description></rdf:RDF>"#,
        r#" rdf:version="1.2"><rdf:Description rdf:about="http://example.org/a"><ex:p rdf:annotationNodeID="n" rdf:ID="i" xml:lang="en">x</ex:p><ex:q rdf:annotation="http://example.org/r2" rdf:resource="http://example.org/o"/></rdf:Description></rdf:RDF>"#,
    ] {
        let text = format!("{head}{body}");
        let p = agrees(&text, Some(BASE));
        spans_hold(&text, &p);
    }
}

/// A1/S4/S4-2, decision D7(a): RDF/XML 1.2 (5.1.2) gives text the
/// direction in scope, inherited or its own, and `its:dir=""` takes the
/// direction away; it is no error.
#[test]
fn inherited_its_dir_reaches_text_and_empty_clears_it() {
    let text = r#"<?xml version="1.0"?>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/" xmlns:its="http://www.w3.org/2005/11/its" rdf:version="1.2" its:dir="rtl" xml:lang="ar">
  <rdf:Description rdf:about="http://example.org/s" ex:attr="A">
    <ex:text>inherited</ex:text>
    <ex:own its:dir="ltr">own</ex:own>
    <ex:empty/>
    <ex:reset its:dir="" ex:attr2="B"/>
  </rdf:Description>
</rdf:RDF>"#;
    let p = parse(text, None);
    spans_hold(text, &p);
    assert_eq!(p.errors, []);
    // `oxrdfxml` rejects `its:dir=""` (see the module doc).
    assert!(theirs(text, None).is_err());
    let literals: Vec<(&str, &str, Option<&str>, Option<Direction>)> = (p.triples.iter())
        .filter_map(|t| match &t.o {
            Node::Literal {
                value, lang, dir, ..
            } => Some((
                t.p.as_str().rsplit('/').next().unwrap(),
                &**value,
                lang.map(|l| l.as_str()),
                *dir,
            )),
            _ => None,
        })
        .collect();
    let (ar, rtl, ltr) = (Some("ar"), Some(Direction::Rtl), Some(Direction::Ltr));
    assert_eq!(
        literals,
        [
            ("attr", "A", ar, rtl),
            ("text", "inherited", ar, rtl),
            ("own", "own", ar, ltr),
            ("empty", "", ar, rtl),
            ("attr2", "B", ar, None),
        ]
    );
}

#[test]
fn rdf_11_forms_read_as_oxrdfxml_reads_them() {
    for text in [
        // A typed node element as the root, without rdf:RDF.
        r#"<ex:Thing xmlns:ex="http://example.org/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" rdf:about="a" ex:p="1"><ex:r rdf:type="http://example.org/T" ex:s="2"/></ex:Thing>"#,
        // Nested xml:base and xml:lang, rdf:li, containers, empty and
        // nested collections, rdf:nodeID shared, reification.
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/" xml:base="http://example.org/one/" xml:lang="en">
  <rdf:Bag rdf:about="bag" xml:base="http://example.org/two/"><rdf:li rdf:resource="x"/><rdf:li xml:lang="fr">deux</rdf:li><rdf:_7>seven</rdf:_7><rdf:li>three</rdf:li></rdf:Bag>
  <rdf:Description rdf:nodeID="n1"><ex:p rdf:nodeID="n1"/><ex:e rdf:parseType="Collection"/><ex:l rdf:parseType="Collection"><ex:T/><rdf:Description rdf:nodeID="n1"/></ex:l></rdf:Description>
  <rdf:Description rdf:ID="d"><ex:p rdf:ID="st">v</ex:p><ex:q rdf:parseType="Resource" rdf:ID="st2"><ex:r>w</ex:r></ex:q></rdf:Description>
  <rdf:Description><ex:empty/><ex:space>  </ex:space><ex:entity>a &amp; b &#x263A;</ex:entity><ex:cdata><![CDATA[<x>]]></ex:cdata></rdf:Description>
</rdf:RDF>"#,
    ] {
        let p = agrees(text, Some(BASE));
        spans_hold(text, &p);
    }
}

#[test]
fn errors_are_reported_and_the_rest_is_read() {
    let text = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/">
  <rdf:Description rdf:about="http://example.org/a" rdf:nodeID="x">
    <ex:p>one</ex:p>
    <nope:q>two</nope:q>
    <ex:r>three<ex:s/></ex:r>
    <rdf:Description/>
    <ex:t rdf:resource="http://example.org/b" rdf:nodeID="y"/>
    <ex:u>unclosed
  </rdf:Description>
  <rdf:Description rdf:about="http://example.org/c"><ex:v>ok</ex:v></rdf:Description>
</rdf:RDF>"#;
    let p = parse(text, None);
    spans_hold(text, &p);
    let found: Vec<(&str, &str)> = p
        .errors
        .iter()
        .map(|e| (e.code, at(text, e.span)))
        .collect();
    assert_eq!(
        found,
        [
            ("rdfxml-syntax", "rdf:nodeID"),
            ("rdfxml-syntax", "nope:q"),
            ("rdfxml-syntax", "ex:s"),
            ("rdfxml-syntax", "rdf:Description"),
            ("rdfxml-syntax", "rdf:nodeID"),
            ("xml-syntax", "ex:u"),
        ]
    );
    let objects: Vec<String> = p.triples.iter().map(|t| term(&t.o).to_string()).collect();
    for o in ["\"one\"", "\"three\"", "<http://example.org/b>", "\"ok\""] {
        assert!(objects.iter().any(|x| x == o), "{o} not in {objects:?}");
    }
    assert!(
        !objects
            .iter()
            .any(|x| x.contains("unclosed") || x == "\"two\"")
    );
}

#[test]
fn xml_literals_are_exclusive_canonical_xml() {
    let text = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/" xmlns="http://www.w3.org/1999/xhtml" xmlns:h="http://example.org/h">
<rdf:Description rdf:about="http://example.org/a"><ex:p rdf:parseType="Literal"><h:b z="1" a="&lt;&quot;"><i>x &amp; y</i><!-- c --><br/></h:b></ex:p><ex:e rdf:parseType="Literal"></ex:e></rdf:Description></rdf:RDF>"#;
    let p = parse(text, None);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let values: Vec<&str> = p
        .triples
        .iter()
        .filter_map(|t| match &t.o {
            Node::Literal { value, .. } => Some(&**value),
            _ => None,
        })
        .collect();
    assert_eq!(
        values,
        [
            r#"<h:b xmlns:h="http://example.org/h" a="&lt;&quot;" z="1"><i xmlns="http://www.w3.org/1999/xhtml">x &amp; y</i><!-- c --><br xmlns="http://www.w3.org/1999/xhtml"></br></h:b>"#,
            ""
        ]
    );
    // B1/S4/S4b-2: canonical XML with comments keeps a comment where it is
    // and writes a processing instruction with one space after its target.
    let text = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/">
<rdf:Description rdf:about="http://example.org/a"><ex:p rdf:parseType="Literal"><b>a</b><!-- kept? --><?pi  two  spaces ?><i/></ex:p></rdf:Description></rdf:RDF>"#;
    let p = parse(text, None);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let Node::Literal { value, .. } = &p.triples[0].o else {
        panic!("{:?}", p.triples)
    };
    assert_eq!(&**value, "<b>a</b><!-- kept? --><?pi two  spaces ?><i></i>");
    // Between two runs of text: in its place.
    let text = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/"><rdf:Description rdf:about="http://example.org/a"><ex:p rdf:parseType="Literal">a<!-- c -->b</ex:p></rdf:Description></rdf:RDF>"#;
    let p = parse(text, None);
    let Node::Literal { value, .. } = &p.triples[0].o else {
        panic!("{:?}", p.triples)
    };
    assert_eq!(&**value, "a<!-- c -->b");
}

/// Texts `oxrdfxml` reads into another graph than this parser, on
/// purpose (see the module doc): (name, text). Each must still be read
/// by `oxrdfxml` and still differ, so the list cannot go stale.
#[test]
fn oxrdfxml_departures() {
    let head = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/">"#;
    let cases = [
        (
            "XML literal namespaces",
            format!(
                r#"{head}<rdf:Description rdf:about="http://example.org/a"><ex:p rdf:parseType="Literal"><b/></ex:p></rdf:Description></rdf:RDF>"#
            ),
        ),
        (
            "whitespace, CDATA, text",
            format!(
                "{head}<rdf:Description rdf:about=\"http://example.org/a\"><ex:p>\n<![CDATA[x]]>\n</ex:p></rdf:Description></rdf:RDF>"
            ),
        ),
        (
            "an entity declared twice",
            format!(
                r#"<!DOCTYPE r [<!ENTITY e "http://example.org/1"><!ENTITY e "http://example.org/2">]>{head}<rdf:Description rdf:about="&e;"><ex:p>x</ex:p></rdf:Description></rdf:RDF>"#
            ),
        ),
        (
            "a parameter entity",
            format!(
                r#"<!DOCTYPE r [<!ENTITY % e "http://example.org/1">]>{head}<rdf:Description rdf:about="&e;"><ex:p>x</ex:p></rdf:Description></rdf:RDF>"#
            ),
        ),
        (
            "`<` in an attribute value",
            format!(
                r#"{head}<rdf:Description rdf:about="http://example.org/a" ex:q="a<b"/></rdf:RDF>"#
            ),
        ),
        (
            "rdf:type alone on an empty property element",
            format!(
                r#"{head}<rdf:Description rdf:about="http://example.org/a"><ex:p rdf:type="http://example.org/T"/></rdf:Description></rdf:RDF>"#
            ),
        ),
        (
            "a line end in an attribute value",
            format!(
                "{head}<rdf:Description rdf:about=\"http://example.org/a\" ex:q=\"a\nb\"/></rdf:RDF>"
            ),
        ),
        (
            "a tab in an attribute value",
            format!(
                "{head}<rdf:Description rdf:about=\"http://example.org/a\" ex:q=\"a\tb\"/></rdf:RDF>"
            ),
        ),
        (
            "a CR LF line end in text",
            format!(
                "{head}<rdf:Description rdf:about=\"http://example.org/a\"><ex:p>a\r\nb</ex:p></rdf:Description></rdf:RDF>"
            ),
        ),
        (
            "an unknown rdf:parseType",
            format!(
                r#"{head}<rdf:Description rdf:about="http://example.org/a"><ex:p rdf:parseType="Other"><ex:b>x</ex:b></ex:p></rdf:Description></rdf:RDF>"#
            ),
        ),
        (
            "rdf:parseType=\"Triple\" without rdf:version",
            format!(
                r#"{head}<rdf:Description rdf:about="http://example.org/a"><ex:says rdf:parseType="Triple"><rdf:Description rdf:about="http://example.org/s"><ex:p rdf:resource="http://example.org/o"/></rdf:Description></ex:says></rdf:Description></rdf:RDF>"#
            ),
        ),
        (
            "rdf:parseType=\"Triple\" under rdf:version=\"1.2-basic\"",
            format!(
                r#"{head}<rdf:Description rdf:about="http://example.org/a" rdf:version="1.2-basic"><ex:says rdf:parseType="Triple"><rdf:Description rdf:about="http://example.org/s"><ex:p rdf:resource="http://example.org/o"/></rdf:Description></ex:says></rdf:Description></rdf:RDF>"#
            ),
        ),
        (
            // B1/S4/S4b-2: canonical XML with comments.
            "a comment in an XML literal",
            format!(
                r#"{head}<rdf:Description rdf:about="http://example.org/a"><ex:p rdf:parseType="Literal"><b>a</b><!-- c --></ex:p></rdf:Description></rdf:RDF>"#
            ),
        ),
        (
            // A1/S4/S4-2, decision D7(a): RDF/XML 1.2 gives text the
            // direction in scope.
            "text under an inherited its:dir",
            r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:its="http://www.w3.org/2005/11/its" xmlns:ex="http://example.org/" rdf:version="1.2"><rdf:Description rdf:about="http://example.org/a" xml:lang="ar" its:dir="rtl"><ex:r>u</ex:r></rdf:Description></rdf:RDF>"#.to_string(),
        ),
    ];
    for (name, text) in cases {
        let want = theirs(&text, None).unwrap_or_else(|e| panic!("{name}: oxrdfxml: {e}"));
        let p = parse(&text, None);
        spans_hold(&text, &p);
        assert!(
            difference(&graph(&p), &want).is_some(),
            "{name}: the graphs agree now"
        );
    }
}

/// Texts `oxrdfxml` reads without error where this parser reports one
/// (see the module doc): (name, text, the errors as code and text at
/// the span). Each must still be read by `oxrdfxml`, so the list
/// cannot go stale.
#[test]
fn oxrdfxml_reads_what_this_parser_reports() {
    let head = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/">"#;
    let v12 = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/" rdf:version="1.2">"#;
    let cases = [
        (
            "rdf:bagID on a node element (RDF/XML 6.2.4)",
            format!(
                r#"{head}<rdf:Description rdf:about="http://example.org/s" rdf:bagID="b"><ex:p rdf:resource="http://example.org/o"/></rdf:Description></rdf:RDF>"#
            ),
            vec![("rdfxml-syntax", "rdf:bagID")],
        ),
        (
            "rdf:bagID on a property element (RDF/XML 6.2.4)",
            format!(
                r#"{head}<rdf:Description rdf:about="http://example.org/s"><ex:p rdf:bagID="b" rdf:resource="http://example.org/o"/></rdf:Description></rdf:RDF>"#
            ),
            vec![("rdfxml-syntax", "rdf:bagID")],
        ),
        (
            "rdf:Description as a property attribute (RDF/XML 7.2.2)",
            format!(
                r#"{head}<rdf:Description rdf:about="http://example.org/s" rdf:Description="x"/></rdf:RDF>"#
            ),
            vec![("rdfxml-syntax", "rdf:Description")],
        ),
        (
            "a property attribute on rdf:RDF (RDF/XML 7.2.9)",
            r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/" ex:p="v"><rdf:Description rdf:about="http://example.org/s"/></rdf:RDF>"#.to_string(),
            vec![("rdfxml-syntax", "ex:p")],
        ),
        (
            "rdf:about on rdf:RDF (RDF/XML 7.2.9)",
            r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/" rdf:about="http://example.org/x"><rdf:Description rdf:about="http://example.org/s" ex:p="v"/></rdf:RDF>"#.to_string(),
            vec![("rdfxml-syntax", "rdf:about")],
        ),
        (
            "rdf:annotation and rdf:annotationNodeID on one element (RDF 1.2 XML 6.2.22)",
            format!(
                r#"{v12}<rdf:Description rdf:about="http://example.org/s"><ex:q rdf:annotation="http://example.org/a" rdf:annotationNodeID="b1" rdf:resource="http://example.org/o"/></rdf:Description></rdf:RDF>"#
            ),
            vec![("rdfxml-syntax", "rdf:annotationNodeID")],
        ),
        (
            "rdf:annotation on parseType=\"Collection\" (RDF 1.2 XML 6.2.20)",
            format!(
                r#"{v12}<rdf:Description rdf:about="http://example.org/s"><ex:d rdf:annotation="http://example.org/r" rdf:parseType="Collection"><rdf:Description rdf:about="http://example.org/i"/></ex:d></rdf:Description></rdf:RDF>"#
            ),
            vec![("rdfxml-syntax", "rdf:annotation")],
        ),
        (
            "an empty prefixed namespace in XML 1.0 (Namespaces in XML 1.0, 3)",
            format!(
                r#"<?xml version="1.0"?>{head}<rdf:Description rdf:about="http://example.org/s" xmlns:ex=""><rdf:value>v</rdf:value></rdf:Description></rdf:RDF>"#
            ),
            vec![("xml-syntax", "xmlns:ex")],
        ),
        (
            "an XML declaration after white space (XML 1.0, 2.8)",
            format!(
                r#"


<?xml version="1.0"?>{head}<rdf:Description rdf:about="http://example.org/s"><ex:p>v</ex:p></rdf:Description></rdf:RDF>"#
            ),
            vec![("xml-syntax", "<?xml")],
        ),
        (
            "rdf:datatype with an object attribute (RDF/XML 7.2.16, 7.2.21)",
            format!(
                r#"{head}<rdf:Description rdf:about="http://example.org/s"><ex:p rdf:datatype="urn:T" rdf:resource="urn:o"/><ex:p rdf:datatype="urn:T" rdf:nodeID="b"/><ex:p rdf:datatype="urn:T" rdf:type="urn:C"/><ex:p rdf:datatype="urn:T" ex:q="v"/></rdf:Description></rdf:RDF>"#
            ),
            vec![
                ("rdfxml-syntax", "rdf:resource"),
                ("rdfxml-syntax", "rdf:nodeID"),
                ("rdfxml-syntax", "rdf:type"),
                ("rdfxml-syntax", "ex:q"),
            ],
        ),
        (
            "a node element in a property element with rdf:datatype (RDF/XML 7.2.16)",
            format!(
                r#"{head}<rdf:Description rdf:about="http://example.org/s"><ex:p rdf:datatype="urn:T"><rdf:Description rdf:about="urn:x"/></ex:p></rdf:Description></rdf:RDF>"#
            ),
            vec![("rdfxml-syntax", "rdf:Description")],
        ),
        (
            "rdf:resource on a node element (RDF/XML 7.2.11)",
            r#"<owl:Class xmlns:owl="http://www.w3.org/2002/07/owl#" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" rdf:resource="urn:x"/>"#.to_string(),
            vec![("rdfxml-syntax", "rdf:resource")],
        ),
        (
            "property element attributes on a node element (RDF/XML 7.2.11)",
            format!(
                r#"{head}<rdf:Description rdf:about="urn:s" rdf:datatype="urn:T" rdf:parseType="Resource" rdf:annotation="urn:a" rdf:annotationNodeID="a"><ex:p>x</ex:p></rdf:Description></rdf:RDF>"#
            ),
            vec![
                ("rdfxml-syntax", "rdf:datatype"),
                ("rdfxml-syntax", "rdf:parseType"),
                ("rdfxml-syntax", "rdf:annotation"),
                ("rdfxml-syntax", "rdf:annotationNodeID"),
            ],
        ),
        (
            "an element name with two colons (Namespaces in XML 1.0, 4)",
            r#"<p:a:b xmlns:p="urn:ex:"/>"#.to_string(),
            vec![("xml-syntax", "p:a:b")],
        ),
        (
            "attribute names with two colons or none after them (Namespaces in XML 1.0, 4)",
            r#"<p:C xmlns:p="urn:ex:" xmlns:a:b="urn:y" xmlns:="urn:z" p:q:r="v"/>"#.to_string(),
            vec![
                ("xml-syntax", "xmlns:a:b"),
                ("xml-syntax", "xmlns:"),
                ("xml-syntax", "p:q:r"),
            ],
        ),
        (
            "`]]>` in text (XML 1.0, 2.4)",
            format!(
                r#"{head}<rdf:Description rdf:about="http://example.org/s"><ex:p>a]]>b</ex:p></rdf:Description></rdf:RDF>"#
            ),
            vec![("xml-syntax", "]]>")],
        ),
        (
            "a control character in text and in an attribute value (XML 1.0, 2.2)",
            format!(
                "{head}<rdf:Description rdf:about=\"http://example.org/s\" ex:q=\"a\u{1}b\"><ex:p>a\u{8}b</ex:p></rdf:Description></rdf:RDF>"
            ),
            vec![("xml-syntax", "\u{1}"), ("xml-syntax", "\u{8}")],
        ),
        (
            "an XML declaration without a version (XML 1.0, 2.8)",
            format!(
                r#"<?xml?>{head}<rdf:Description rdf:about="http://example.org/s"><ex:p>v</ex:p></rdf:Description></rdf:RDF>"#
            ),
            vec![("xml-syntax", "<?xml")],
        ),
        (
            "an XML declaration whose name only ends in `version` (XML 1.0, 2.8)",
            format!(
                r#"<?xml myversion="1.0"?>{head}<rdf:Description rdf:about="http://example.org/s"><ex:p>v</ex:p></rdf:Description></rdf:RDF>"#
            ),
            vec![("xml-syntax", "myversion")],
        ),
        (
            "an XML declaration with no space between its attributes (XML 1.0, 2.8)",
            format!(
                r#"<?xml version="1.0"encoding="UTF-8"?>{head}<rdf:Description rdf:about="http://example.org/s"><ex:p>v</ex:p></rdf:Description></rdf:RDF>"#
            ),
            vec![("xml-syntax", "encoding")],
        ),
        (
            "an XML declaration with its encoding first (XML 1.0, 2.8)",
            format!(
                r#"<?xml encoding="UTF-8" version="1.0"?>{head}<rdf:Description rdf:about="http://example.org/s"><ex:p>v</ex:p></rdf:Description></rdf:RDF>"#
            ),
            vec![("xml-syntax", "encoding")],
        ),
        (
            "an XML declaration with an unknown attribute (XML 1.0, 2.8)",
            format!(
                r#"<?xml version="1.0" foo="1"?>{head}<rdf:Description rdf:about="http://example.org/s"><ex:p>v</ex:p></rdf:Description></rdf:RDF>"#
            ),
            vec![("xml-syntax", "foo")],
        ),
        (
            "an XML declaration with version 2.0 and standalone \"maybe\" (XML 1.0, 2.8, 2.9)",
            format!(
                r#"<?xml version="2.0" standalone="maybe"?>{head}<rdf:Description rdf:about="http://example.org/s"><ex:p>v</ex:p></rdf:Description></rdf:RDF>"#
            ),
            vec![("xml-syntax", "2.0")],
        ),
    ];
    for (name, text, errors) in cases {
        theirs(&text, None).unwrap_or_else(|e| panic!("{name}: oxrdfxml: {e}"));
        let p = parse(&text, None);
        spans_hold(&text, &p);
        assert_eq!(errors_at(&text, &p), errors, "{name}");
    }
}

/// Names that are no QName and malformed XML declarations, which
/// `oxrdfxml` rejects too, are reported; `]]>` in an attribute value and
/// `]]&gt;` in text are XML, and the declaration takes white space around
/// `=` and before `?>`.
#[test]
fn malformed_names_and_declarations_are_errors() {
    let body = r#"<rdf:Description rdf:about="http://example.org/s"><ex:p>a]]&gt;b</ex:p><ex:r ex:q="a]]>b"/></rdf:Description></rdf:RDF>"#;
    for (text, errors) in [
        (r#"<ex: xmlns="urn:ex:"/>"#.to_string(), vec!["ex:"]),
        (r#"<:a xmlns="urn:ex:"/>"#.to_string(), vec![":a"]),
        (
            format!(r#"<?xml version "1.0"?>{EX_HEAD}>{body}"#),
            vec!["version"],
        ),
        (
            format!(r#"<?xml version = '1.1' encoding="utf-8" standalone='no' ?>{EX_HEAD}>{body}"#),
            vec![],
        ),
    ] {
        let p = parse(&text, None);
        spans_hold(&text, &p);
        let want: Vec<_> = errors.into_iter().map(|e| ("xml-syntax", e)).collect();
        assert_eq!(errors_at(&text, &p), want, "{text}");
    }
}

/// The W3C RDF/XML suite (RDF 1.1), vendored in tests/w3c.
const W3C: &str = "https://w3c.github.io/rdf-tests/rdf/";

/// Tests where this parser departs from the suite: (test IRI, why).
/// A listed test that passes fails the run.
const W3C_KNOWN: &[(&str, &str)] = &[];

/// Evaluation tests `oxrdfxml` reads into another graph than the
/// suite's (and ours): their XML literals are not in exclusive
/// canonical form. Any other difference from `oxrdfxml` fails the run.
const W3C_NOT_OXRDFXML: &[&str] = &["xml-canon-test001", "xml-canon-test002"];

fn w3c_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/w3c/rdf-tests")
}

fn w3c_local(url: &str) -> PathBuf {
    w3c_dir().join(url.strip_prefix(W3C).expect("a suite URL"))
}

/// (test IRI, evaluation or not, action URL, result URL).
fn w3c_tests() -> Vec<(String, bool, String, Option<String>)> {
    use oxrdf::vocab::rdf;
    let url = format!("{W3C}rdf11/rdf-xml/manifest.ttl");
    let src = std::fs::read(w3c_local(&url)).unwrap();
    let mut g = Graph::new();
    for t in oxttl::TurtleParser::new()
        .with_base_iri(&url)
        .unwrap()
        .for_slice(&src)
    {
        g.insert(&t.unwrap());
    }
    let mf = |l: &str| {
        NamedNode::new_unchecked(format!(
            "http://www.w3.org/2001/sw/DataAccess/tests/test-manifest#{l}"
        ))
    };
    let manifest: NamedOrBlankNode = NamedNode::new_unchecked(&url).into();
    let mut list = g
        .object_for_subject_predicate(&manifest, &mf("entries"))
        .unwrap()
        .into_owned();
    let mut tests = Vec::new();
    while list != Term::NamedNode(rdf::NIL.into_owned()) {
        let node: NamedOrBlankNode = match &list {
            Term::BlankNode(b) => b.clone().into(),
            Term::NamedNode(n) => n.clone().into(),
            _ => panic!("bad list"),
        };
        let entry = g
            .object_for_subject_predicate(&node, rdf::FIRST)
            .unwrap()
            .into_owned();
        list = g
            .object_for_subject_predicate(&node, rdf::REST)
            .unwrap()
            .into_owned();
        let Term::NamedNode(entry) = entry else {
            panic!("an entry is an IRI")
        };
        let iri = |p: &str| match g.object_for_subject_predicate(&entry, &mf(p)) {
            Some(oxrdf::TermRef::NamedNode(n)) => Some(n.as_str().to_string()),
            _ => None,
        };
        let ty = match g.object_for_subject_predicate(&entry, rdf::TYPE) {
            Some(oxrdf::TermRef::NamedNode(n)) => n.as_str().to_string(),
            _ => panic!("{entry} has no type"),
        };
        let eval = match ty.strip_prefix("http://www.w3.org/ns/rdftest#") {
            Some("TestXMLEval") => true,
            Some("TestXMLNegativeSyntax") => false,
            _ => panic!("unknown test type {ty}"),
        };
        tests.push((
            entry.as_str().to_string(),
            eval,
            iri("action").unwrap(),
            iri("result"),
        ));
    }
    tests
}

/// `Ok` when the test passes, else why not.
fn w3c_run(eval: bool, action: &str, result: Option<&str>) -> Result<(), String> {
    let text = std::fs::read_to_string(w3c_local(action)).map_err(|e| e.to_string())?;
    let p = parse(&text, Some(action));
    spans_hold(&text, &p);
    if !eval {
        return if p.errors.is_empty() {
            Err("no error reported".into())
        } else {
            Ok(())
        };
    }
    if let Some(e) = p.errors.first() {
        return Err(format!("{} at {}: {}", e.code, e.span.start, e.message()));
    }
    let nt = std::fs::read(w3c_local(result.ok_or("no result")?)).map_err(|e| e.to_string())?;
    let want = canonical(
        oxttl::NTriplesParser::new()
            .for_slice(&nt)
            .map(|t| t.expect("the expected N-Triples parse")),
    );
    let got = graph(&p);
    if let Some(d) = difference(&got, &want) {
        return Err(d);
    }
    let name = action.rsplit_once('/').map_or(action, |x| x.0);
    let id = format!(
        "{}-{}",
        name.rsplit('/').next().unwrap_or(""),
        action
            .rsplit('/')
            .next()
            .unwrap_or("")
            .trim_end_matches(".rdf")
    );
    let listed = W3C_NOT_OXRDFXML.contains(&id.as_str());
    match theirs(&text, Some(action)) {
        Ok(g) if (g != got) != listed => Err(format!(
            "oxrdfxml {} this test (W3C_NOT_OXRDFXML lists {id}: {listed})",
            if listed {
                "now agrees on"
            } else {
                "gives another graph for"
            }
        )),
        _ => Ok(()),
    }
}

#[test]
fn rdfxml_w3c_suite() {
    let tests = w3c_tests();
    let (mut passed, mut failures, mut stale) = (0, Vec::new(), Vec::new());
    for (iri, eval, action, result) in &tests {
        let known = W3C_KNOWN.iter().find(|k| k.0 == iri);
        match (w3c_run(*eval, action, result.as_deref()), known) {
            (Ok(()), None) => passed += 1,
            (Ok(()), Some(_)) => stale.push(iri.clone()),
            (Err(_), Some(_)) => {}
            (Err(e), None) => failures.push(format!("{iri}: {e}")),
        }
    }
    eprintln!(
        "W3C rdf11/rdf-xml: {passed}/{} pass, {} known",
        tests.len(),
        W3C_KNOWN.len()
    );
    assert!(tests.len() >= 160, "only {} tests", tests.len());
    assert!(stale.is_empty(), "known failures now pass: {stale:?}");
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Corpus files where our graph departs from `oxrdfxml`'s on purpose:
/// (file, why). Only attribute-value normalization may explain it
/// ([`difference_past_normalization`]).
const CORPUS_KNOWN: &[(&str, &str)] = &[(
    "foaf.rdf",
    "two rdfs:comment attribute values hold a line end, which XML 1.0 (3.3.3) makes a space; oxrdfxml keeps it",
)];
const CORPUS: [&str; 4] = ["foaf.rdf", "obo-bfo.rdf", "obo-ro.rdf", "obo-pato.rdf"];

fn corpus(name: &str) -> Option<(String, String)> {
    let path = corpus_path(name)?;
    let text = std::fs::read_to_string(path).unwrap();
    Some((format!("http://example.org/corpus/{name}"), text))
}

#[test]
fn corpus_graphs_are_oxrdfxml_graphs() {
    for name in CORPUS {
        let Some((base, text)) = corpus(name) else {
            continue;
        };
        let p = parse(&text, Some(&base));
        assert!(
            p.errors.is_empty(),
            "{name}: {:?}",
            &p.errors[..p.errors.len().min(5)]
        );
        spans_hold(&text, &p);
        let want = theirs(&text, Some(&base)).unwrap_or_else(|e| panic!("{name}: {e}"));
        let ours = graph(&p);
        if let Some(d) = difference_past_normalization(&text, &p, &want) {
            panic!("{name}: {d}");
        }
        let known = CORPUS_KNOWN.iter().find(|k| k.0 == name);
        match (ours == want, known) {
            (true, None) => eprintln!("{name}: ok, {} triples", p.triples.len()),
            (false, Some((_, why))) => eprintln!("{name}: known difference: {why}"),
            (true, Some(_)) => panic!("{name} now agrees: remove it from CORPUS_KNOWN"),
            (false, None) => panic!(
                "{name}: attribute values normalized: add it to CORPUS_KNOWN\n{}",
                difference(&ours, &want).unwrap_or_default()
            ),
        }
    }
}

/// xorshift64: the same inputs on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// The start and end of every tag (not comments, PIs or declarations).
fn tags(text: &str) -> Vec<(usize, usize)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(o) = b[i..].iter().position(|&c| c == b'<') {
        let s = i + o;
        let Some(e) = b[s..].iter().position(|&c| c == b'>').map(|e| s + e + 1) else {
            break;
        };
        if !matches!(b.get(s + 1), Some(b'!' | b'?')) {
            out.push((s, e));
        }
        i = s + 1;
    }
    out
}

/// Parse a mutated text: no panic, spans inside it, in bounded time,
/// and `oxrdfxml`'s graph whenever it reads the text without error.
/// `true` when `oxrdfxml` read it.
#[track_caller]
fn survives(what: &str, text: &str, budget: Duration) -> bool {
    let started = Instant::now();
    let p = parse(text, Some(BASE));
    let took = started.elapsed();
    assert!(took < budget, "{what}: {took:?}");
    spans_hold(text, &p);
    // A1/S4/S4-5: a reference left as written is no part of an IRI.
    let reference = |iri: &str| {
        iri.match_indices('&').any(|(i, _)| {
            let rest = &iri[i + 1..];
            let name = rest
                .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':')))
                .unwrap_or(rest.len());
            name > 0 && rest[name..].starts_with(';')
        })
    };
    for t in &p.triples {
        for n in [&t.s, &t.o] {
            if let Node::Iri(i) = n {
                assert!(
                    !reference(i.as_str()),
                    "{what}: <{}> holds a reference",
                    i.as_str()
                );
            }
        }
    }
    let Ok(want) = theirs(text, Some(BASE)) else {
        return false;
    };
    if let Some(d) = difference_past_normalization(text, &p, &want) {
        panic!("{what}: oxrdfxml reads it, and the graphs differ: {d}");
    }
    true
}

fn fuzz(name: &str, text: &str, cuts: usize, edits: usize, seed: u64) {
    let mut rng = Rng(seed);
    let budget = Duration::from_millis(200) + Duration::from_micros(text.len() as u64 / 10);
    let mut accepted = 0;
    for i in 0..cuts {
        let mut at = rng.below(text.len());
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        accepted += usize::from(survives(
            &format!("{name} cut {i} at {at}"),
            &text[..at],
            budget,
        ));
    }
    let tags = tags(text);
    for i in 0..edits {
        let (s, e) = tags[rng.below(tags.len())];
        let mutated = if i % 2 == 0 {
            format!("{}{}", &text[..s], &text[e..])
        } else {
            format!("{}{}", &text[..e], &text[s..])
        };
        let what = format!(
            "{name} {} {:?}",
            if i % 2 == 0 { "deleted" } else { "doubled" },
            &text[s..e]
        );
        accepted += usize::from(survives(&what, &mutated, budget));
    }
    eprintln!(
        "{name}: {} mutations, {accepted} read by oxrdfxml",
        cuts + edits
    );
}

/// Cut and tag-edited corpus files: each survived, and read as
/// `oxrdfxml` reads it when it reads it. `CHAOS_ITERS=n` makes it n
/// mutations of FOAF and of BFO and n / 8 of RO (1.2 MB), two thirds of
/// them cuts; `CHAOS_SEED` changes the seed.
#[test]
fn mutated_corpus_files_are_survived() {
    let env = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
    let seed = env("CHAOS_SEED").unwrap_or(0x9E37_79B9_7F4A_7C15);
    let n = env("CHAOS_ITERS").map_or(300, |n| n as usize);
    for (name, count) in [
        ("foaf.rdf", n),
        ("obo-bfo.rdf", n),
        ("obo-ro.rdf", if n == 300 { n } else { n / 8 }),
        ("obo-pato.rdf", 5),
    ] {
        let Some((_, text)) = corpus(name) else {
            continue;
        };
        fuzz(name, &text, count * 2 / 3, count - count * 2 / 3, seed);
    }
}

/// Elements may nest 16,384 deep in RDF/XML: an end tag that closes no
/// open element, at depth d, d times, is found to close none without a
/// walk of the open elements. Depth d and 2d (each with d stray end tags):
/// at most 2.05 times the open elements walked ([`crate::owx::timing::work`]).
#[test]
fn deep_elements_with_stray_end_tags_scan_in_linear_work() {
    use crate::owx::timing::work::{counted, doubles_within};
    let make = |d: usize| {
        format!(
            r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/">{}{}{}</rdf:RDF>"#,
            "<rdf:Description><ex:p>".repeat(d / 2),
            "</ex:q>".repeat(d),
            "</ex:p></rdf:Description>".repeat(d / 2)
        )
    };
    doubles_within(
        "stray end tags: elements walked",
        4_000,
        2.05,
        |w| w.units,
        |d| {
            let text = make(d);
            counted(|| drop(parse(&text, None))).1
        },
    );
}

/// Inputs that would take quadratic time in a careless scanner: a tag
/// with 100,000 attributes, a long run of `%` in a DOCTYPE, 20,000
/// namespace declarations used by 100,000 names, and an XML literal
/// whose element uses 20,000 namespaces. Each parses well under a
/// second (a few tens of milliseconds measured).
#[test]
fn timing_long_inputs_parse_in_linear_time() {
    let rdf = r#"xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#""#;
    let mut attrs = String::new();
    for i in 0..100_000 {
        write!(attrs, " ex:a{i}=\"v\"").unwrap();
    }
    let many_attrs = format!(
        r#"<rdf:RDF {rdf} xmlns:ex="http://example.org/"><rdf:Description rdf:about="http://example.org/s"{attrs}/></rdf:RDF>"#
    );
    let percent = format!("<!DOCTYPE r [{} x;]><r/>", "%".repeat(200_000));
    let mut decls = String::new();
    for i in 0..20_000 {
        write!(decls, " xmlns:p{i}=\"http://example.org/{i}/\"").unwrap();
    }
    let mut names = String::new();
    for i in 0..100_000 {
        write!(names, "<p{}:q>x</p{}:q>", i % 20_000, i % 20_000).unwrap();
    }
    let many_names = format!(
        r#"<rdf:RDF {rdf}{decls}><rdf:Description rdf:about="http://example.org/s">{names}</rdf:Description></rdf:RDF>"#
    );
    let mut used = String::new();
    for i in 0..20_000 {
        write!(used, " p{i}:a=\"v\"").unwrap();
    }
    let literal = format!(
        r#"<rdf:RDF {rdf}{decls}><rdf:Description rdf:about="http://example.org/s"><p0:q rdf:parseType="Literal"><x{used}><y{used}/></x></p0:q></rdf:Description></rdf:RDF>"#
    );
    for (name, text, triples) in [
        ("attributes", &many_attrs, 100_000),
        ("percent", &percent, 0),
        ("names", &many_names, 100_000),
        ("literal", &literal, 1),
    ] {
        let started = Instant::now();
        let p = parse(text, None);
        let took = started.elapsed();
        eprintln!("{name}: {} bytes in {took:?}", text.len());
        assert_eq!(p.triples.len(), triples, "{name}: {:?}", p.errors.first());
        assert!(took < Duration::from_secs(1), "{name}: {took:?}");
    }
}

const HEAD: &str =
    r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:e="urn:ex:">"#;

/// The triples of `p` as N-Triples lines, sorted.
fn lines_of(p: &Parsed) -> Vec<String> {
    let mut v: Vec<String> = p
        .triples
        .iter()
        .map(|t| {
            oxrdf::Triple::new(
                subject(&t.s),
                NamedNode::new_unchecked(t.p.as_str()),
                term(&t.o),
            )
            .to_string()
        })
        .collect();
    v.sort();
    v
}

/// RDF/XML 7.2.21: an empty property element with only property
/// attributes, `rdf:type` among them, has a blank node object that
/// takes them.
#[test]
fn an_empty_property_element_with_rdf_type_has_a_blank_node_object() {
    let text = format!(
        r#"{HEAD}<rdf:Description rdf:about="urn:s"><e:p rdf:type="urn:T"/><e:q rdf:type="urn:T" e:r="v"/></rdf:Description></rdf:RDF>"#
    );
    let p = parse(&text, None);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    spans_hold(&text, &p);
    assert_eq!(
        lines_of(&p),
        [
            "<urn:s> <urn:ex:p> _:b0",
            "<urn:s> <urn:ex:q> _:b1",
            "_:b0 <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <urn:T>",
            "_:b1 <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <urn:T>",
            "_:b1 <urn:ex:r> \"v\"",
        ]
    );
}

/// XML 1.0 2.11 and 3.3.3: line ends are `\n`; in an attribute value,
/// white space is a space, but a character reference stays the
/// character. Spans stay over the text as written.
#[test]
fn line_ends_and_attribute_values_are_normalized() {
    let text = format!(
        "{HEAD}<rdf:Description rdf:about=\"urn:s\" e:a=\"a\nb\" e:b=\"a\r\nb\" e:c=\"a\tb&#10;c&#9;\"><e:t>a\r\nb\rc&#13;</e:t><e:d><![CDATA[x\r\ny]]></e:d></rdf:Description></rdf:RDF>"
    );
    let p = parse(&text, None);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    spans_hold(&text, &p);
    let value = |iri: &str| {
        let t = p.triples.iter().find(|t| t.p.as_str() == iri).unwrap();
        let Node::Literal { value, .. } = &t.o else {
            panic!()
        };
        (value.to_string(), at(&text, t.o_span))
    };
    assert_eq!(value("urn:ex:a"), ("a b".into(), "a\nb"));
    assert_eq!(value("urn:ex:b"), ("a b".into(), "a\r\nb"));
    assert_eq!(value("urn:ex:c"), ("a b\nc\t".into(), "a\tb&#10;c&#9;"));
    assert_eq!(value("urn:ex:t"), ("a\nb\nc\r".into(), "a\r\nb\rc&#13;"));
    assert_eq!(value("urn:ex:d").0, "x\ny");
}

/// A triple whose subject, predicate or object does not resolve to an
/// absolute IRI is dropped, whatever the path; the error stays.
#[test]
fn a_triple_with_an_iri_that_does_not_resolve_is_dropped() {
    let text = format!(
        r#"{HEAD}<rdf:Description rdf:about="bad subject"><e:p>text</e:p></rdf:Description><rdf:Description rdf:about="urn:s"><e:p rdf:resource="bad object"/><e:q rdf:datatype="bad type">1</e:q><e:ok>x</e:ok></rdf:Description></rdf:RDF>"#
    );
    let p = parse(&text, Some("http://example.org/"));
    spans_hold(&text, &p);
    assert_eq!(lines_of(&p), ["<urn:s> <urn:ex:ok> \"x\""]);
    let errors: Vec<&str> = p.errors.iter().map(|e| at(&text, e.span)).collect();
    assert_eq!(errors, ["bad subject", "bad object", "bad type"]);
    // rdf:ID with no base: no IRI, no triple.
    let text =
        format!(r#"{HEAD}<rdf:Description rdf:ID="a"><e:p>x</e:p></rdf:Description></rdf:RDF>"#);
    let p = parse(&text, None);
    assert!(p.triples.is_empty(), "{:?}", p.triples);
    assert_eq!(p.errors.len(), 1, "{:?}", p.errors);
}

/// RDF/XML 7.2.20: any other `rdf:parseType` reads as "Literal".
#[test]
fn an_unknown_parse_type_is_an_xml_literal() {
    let text = format!(
        r#"{HEAD}<rdf:Description rdf:about="urn:s"><e:p rdf:parseType="Other"><e:b>x</e:b></e:p></rdf:Description></rdf:RDF>"#
    );
    let p = parse(&text, None);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert_eq!(
        lines_of(&p),
        [
            r#"<urn:s> <urn:ex:p> "<e:b xmlns:e=\"urn:ex:\">x</e:b>"^^<http://www.w3.org/1999/02/22-rdf-syntax-ns#XMLLiteral>"#
        ]
    );
}

/// XML 1.0 4.4.2 and 4.5: an entity reference in a replacement text
/// expands where the entity is used, and a replacement text with
/// markup in content is read as markup. Everything read from it has
/// the span of the reference.
#[test]
fn entities_nest_and_their_markup_is_read() {
    let text = format!(
        r#"<!DOCTYPE r [<!ENTITY a "&b;"><!ENTITY b "value"><!ENTITY l "<e:label>hello</e:label>"><!ENTITY two "&l;<e:n>&a;</e:n>"><!ENTITY ltx "&lt;e:x/>"><!ENTITY sixty "&#60;e:y/>">]>{HEAD}<rdf:Description rdf:about="urn:s" e:p="&a;">&l;</rdf:Description><rdf:Description rdf:about="urn:t">&two;<e:q>&lt;</e:q></rdf:Description><rdf:Description rdf:about="urn:u"><e:text>&ltx;</e:text>&sixty;</rdf:Description></rdf:RDF>"#
    );
    let p = parse(&text, None);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    spans_hold(&text, &p);
    assert_eq!(
        lines_of(&p),
        [
            "<urn:s> <urn:ex:label> \"hello\"",
            "<urn:s> <urn:ex:p> \"value\"",
            "<urn:t> <urn:ex:label> \"hello\"",
            "<urn:t> <urn:ex:n> \"value\"",
            "<urn:t> <urn:ex:q> \"<\"",
            "<urn:u> <urn:ex:text> \"<e:x/>\"",
            "<urn:u> <urn:ex:y> \"\"",
        ]
    );
    for t in &p.triples {
        let (pred, obj) = (at(&text, t.p_span), at(&text, t.o_span));
        match t.p.as_str() {
            "urn:ex:label" => assert!(pred == "&l;" || pred == "&two;", "{pred}"),
            "urn:ex:n" => assert_eq!((pred, obj), ("&two;", "&two;")),
            "urn:ex:y" => assert_eq!(pred, "&sixty;"),
            _ => {}
        }
    }
    // References inside an entity are anchors at its reference.
    for r in &p.refs {
        let s = at(&text, r.span);
        if s.starts_with('&') {
            assert_eq!(r.form, Form::Anchor, "{s}");
        }
    }
}

/// The entity limits hold with references that nest: a recursive
/// entity is refused, markup that does not close is closed at the end
/// of its replacement text, and a markup entity in an attribute value
/// is reported.
/// B1/S4/S4b-1: a list written with nested `rdf:rest` elements takes two
/// levels per item; RDF/XML reads it past the 256 levels the other XML
/// readers keep (the grammar's limit is 16,384).
#[test]
fn a_long_list_of_nested_rest_elements_is_read() {
    for n in [126, 249] {
        let mut text = String::from(
            r#"<?xml version="1.0"?>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:owl="http://www.w3.org/2002/07/owl#" xmlns:rdfs="http://www.w3.org/2000/01/rdf-schema#">
<rdfs:Datatype rdf:about="http://example.org/CountryCode">
<owl:equivalentClass><rdfs:Datatype><owl:oneOf>
"#,
        );
        for i in 0..n {
            text += &format!(
                "<rdf:Description><rdf:type rdf:resource=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#List\"/><rdf:first>C{i}</rdf:first><rdf:rest>\n"
            );
        }
        text += "<rdf:Description rdf:about=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#nil\"/>\n";
        text += &"</rdf:rest></rdf:Description>\n".repeat(n);
        text +=
            "</owl:oneOf></rdfs:Datatype></owl:equivalentClass>\n</rdfs:Datatype>\n</rdf:RDF>\n";
        let p = parse(&text, None);
        assert_eq!(p.errors, [], "{n}");
        let firsts = (p.triples.iter())
            .filter(|t| t.p.as_str().ends_with("#first"))
            .count();
        assert_eq!(firsts, n);
    }
}

/// Review 11/5: a value with a reference left as written gives no IRI at
/// all, so it cannot take the triples of a valid value that spells the
/// same text (`&amp;x;`), and names no statement.
#[test]
fn an_unexpanded_value_takes_no_other_element_s_iri() {
    let text = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/"><rdf:Description rdf:about="http://example.org/&x;" ex:p="a"/><rdf:Description rdf:about="http://example.org/&amp;x;" ex:p="b"/><rdf:Description rdf:ID="&y;" ex:p="c"/><rdf:Description rdf:about="http://example.org/base#&amp;y;" ex:p="d"/></rdf:RDF>"#;
    let p = parse(text, Some("http://example.org/base"));
    assert_eq!(
        lines_of(&p),
        [
            "<http://example.org/&x;> <http://example.org/p> \"b\"",
            "<http://example.org/base#&y;> <http://example.org/p> \"d\"",
        ]
    );
    let subjects: Vec<&str> = (p.statements.iter())
        .filter_map(|s| s.subject.as_ref().map(|(i, _)| i.as_str()))
        .collect();
    assert_eq!(
        subjects,
        ["http://example.org/&x;", "http://example.org/base#&y;"],
    );
}

/// `depth` nested property elements, each with a relative `xml:base` that
/// the one inside resolves against, and each starting with `each`; `inner`
/// is in the innermost, and [`Q`] before and after them all.
fn nested_bases(depth: usize, segment: &str, each: &str, inner: &str) -> String {
    format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/" xml:base="http://example.org/"><rdf:Description rdf:about="s">{Q}{}{inner}{}{Q}</rdf:Description></rdf:RDF>"#,
        format!(r#"<ex:p rdf:parseType="Resource" xml:base="{segment}">{each}"#).repeat(depth),
        "</ex:p>".repeat(depth),
    )
}

/// A property whose object is a relative IRI.
const Q: &str = r#"<ex:q rdf:resource="x"/>"#;

/// The objects of `ex:q`, in document order.
fn q_objects(p: &Parsed) -> Vec<&str> {
    (p.triples.iter())
        .filter(|t| t.p.as_str() == "http://example.org/q")
        .map(|t| match &t.o {
            Node::Iri(i) => i.as_str(),
            o => panic!("not an IRI: {o:?}"),
        })
        .collect()
}

/// Each open element keeps its base, so nested relative `xml:base`s are
/// charged to the IRI budget: past it, one error at the `xml:base`; the
/// `rdf:ID`s, `xml:base`s and relative IRIs inside add none and give no
/// triple. What follows the nested elements is read under its own base.
#[test]
fn nested_xml_bases_are_charged_to_the_iri_budget() {
    let segment = format!("{}/", "a".repeat(39));
    let inner = format!(
        r#"{Q}<ex:r rdf:ID="i"/><ex:r xml:base="part/"><rdf:Description rdf:ID="j">{Q}</rdf:Description></ex:r>"#
    );
    let text = nested_bases(4_000, &segment, "", &inner);
    let p = parse(&text, None);
    assert_eq!(errors_at(&text, &p), [("rdfxml-syntax", segment.as_str())]);
    assert_eq!(
        p.errors[0].message(),
        "the IRIs are over 16 bytes per byte of text: the triples of the rest are dropped"
    );
    assert_eq!(q_objects(&p), ["http://example.org/x"; 2]);
}

/// Where a base is refused, a relative IRI does not resolve against the base
/// around it, which would name another resource. The lengths make the budget
/// end at an `xml:base` for some and at an `rdf:resource` for others.
#[test]
fn a_relative_iri_under_a_refused_base_names_nothing() {
    for length in 30..50 {
        let segment = format!("{}/", "a".repeat(length));
        let depth = 1_500;
        let p = parse(&nested_bases(depth, &segment, Q, ""), None);
        assert_eq!(p.errors.len(), 1, "{:?}", p.errors.first());
        let mut objects = q_objects(&p);
        assert_eq!(objects.pop(), Some("http://example.org/x"));
        assert!((100..depth).contains(&objects.len()), "{}", objects.len());
        for (level, object) in objects.iter().enumerate() {
            let want = format!("http://example.org/{}x", segment.repeat(level));
            assert!(*object == want, "level {level} of {}", objects.len());
        }
    }
}

/// Nor is it read as written: the text may be that of an IRI the document
/// made another way, from a namespace that is relative or has a `.` segment.
/// An absolute IRI reads as under any base.
#[test]
fn an_iri_under_a_refused_base_is_not_read_as_written() {
    let segment = format!("{}/", "a".repeat(39));
    let inner =
        r#"<ex:q rdf:resource="http://example.org/./x"/><ex:q rdf:resource="ab"/>"#.repeat(3);
    let text = nested_bases(4_000, &segment, "", &inner);
    let own = r#"<d:x xmlns:d="http://example.org/./">v</d:x><e:b xmlns:e="a">v</e:b>"#;
    let text = text.replacen(Q, &format!("{Q}{own}"), 1);
    let p = parse(&text, None);
    assert_eq!(
        errors_at(&text, &p),
        [("rdfxml-syntax", "e:b"), ("rdfxml-syntax", &segment)]
    );
    // Before the nested elements, three times inside, and after them.
    assert_eq!(q_objects(&p), ["http://example.org/x"; 5]);
}

/// Files with many `xml:base`s that are not crafted are inside the budget:
/// nested past the 256 levels the other XML readers keep, and one on each of
/// many node elements, absolute or relative.
#[test]
fn many_xml_bases_are_inside_the_iri_budget() {
    let p = parse(&nested_bases(300, "a/", Q, ""), None);
    assert_eq!(p.errors, []);
    assert_eq!(q_objects(&p).len(), 302);
    let n = 30_000;
    let base = "http://example.org/a/long/enough/path/to/an/ontology/of/the/usual/kind/";
    for own in [base, "part/"] {
        let text = format!(
            r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/" xml:base="{base}">{}</rdf:RDF>"#,
            (0..n).fold(String::new(), |mut s, i| {
                write!(s, r##"<ex:C xml:base="{own}" rdf:about="#t{i}"/>"##).unwrap();
                s
            })
        );
        let p = parse(&text, None);
        assert_eq!(p.errors, [], "{own}");
        assert_eq!(p.triples.len(), n, "{own}");
    }
}

/// Review 11/6: end tags that close nothing, inside an entity used deep in
/// the document, find so without a walk of the elements the entity opened,
/// also when an element of that name is open outside the entity. K opened
/// and K stray end tags, then 2K: at most 2.05 times the open elements
/// walked.
#[test]
fn stray_end_tags_in_a_deep_entity_scan_in_linear_work() {
    use crate::owx::timing::work::{counted, doubles_within};
    let make = |k: usize| {
        let entity = format!(
            "{}{}{}",
            "<p>".repeat(k),
            "</q>".repeat(k),
            "</p>".repeat(k)
        );
        format!(
            r#"<!DOCTYPE rdf:RDF [<!ENTITY e "{entity}">]><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">{}<q>{}&e;{}</q>{}</rdf:RDF>"#,
            "<r>".repeat(280),
            "<s>".repeat(20),
            "</s>".repeat(20),
            "</r>".repeat(280),
        )
    };
    doubles_within(
        "stray end tags in an entity: elements walked",
        2_500,
        2.05,
        |w| w.units,
        |k| {
            let text = make(k);
            counted(|| drop(parse(&text, None))).1
        },
    );
}

/// Review 11/7: XML 1.0, 4.2: the first declaration of an entity binds,
/// external or not.
#[test]
fn the_first_declaration_of_an_entity_binds_external_or_not() {
    let rdf = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/"><rdf:Description rdf:about="http://example.org/s" ex:p="&e;"/></rdf:RDF>"#;
    let text = format!(r#"<!DOCTYPE rdf:RDF [<!ENTITY e SYSTEM "x.ent"><!ENTITY e "v">]>{rdf}"#);
    let p = parse(&text, None);
    let e: Vec<_> = p.errors.iter().map(|e| e.message()).collect();
    assert_eq!(e, ["the external entity &e; is not read"]);
    assert!(
        !lines_of(&p).iter().any(|l| l.contains("\"v\"")),
        "{:?}",
        lines_of(&p)
    );
    let text = format!(r#"<!DOCTYPE rdf:RDF [<!ENTITY e "v"><!ENTITY e SYSTEM "x.ent">]>{rdf}"#);
    let p = parse(&text, None);
    assert_eq!(p.errors, []);
    assert_eq!(
        lines_of(&p),
        ["<http://example.org/s> <http://example.org/p> \"v\""]
    );
}

/// Review 11/9: a triple term left empty is an error again once the one
/// past the depth limit is closed.
#[test]
fn an_empty_triple_term_after_one_too_deep_is_an_error() {
    let open = r#"<ex:p rdf:parseType="Triple"><rdf:Description rdf:about="http://example.org/s">"#;
    let close = "</rdf:Description></ex:p>";
    let text = format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/" rdf:version="1.2"><rdf:Description rdf:about="http://example.org/s">{}<ex:p rdf:resource="http://example.org/o"/>{}<ex:q rdf:parseType="Triple"></ex:q></rdf:Description></rdf:RDF>"#,
        open.repeat(129),
        close.repeat(129)
    );
    let p = parse(&text, None);
    let e: Vec<_> = p.errors.iter().map(|e| e.message()).collect();
    assert_eq!(
        e,
        [
            "triple terms nest deeper than 128: this one is not read",
            "rdf:parseType=\"Triple\" holds exactly one triple"
        ]
    );
}

/// Review 11/10: a comment inside an element skipped for its depth is not
/// read, as its text is not: it is no part of an XML literal.
#[test]
fn a_comment_in_an_element_too_deep_is_not_in_the_literal() {
    let n = MAX_ELEMENT_DEPTH + 10;
    let text = format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/"><rdf:Description rdf:about="http://example.org/s"><ex:p rdf:parseType="Literal">{}<!-- deep -->x{}</ex:p></rdf:Description></rdf:RDF>"#,
        "<a>".repeat(n),
        "</a>".repeat(n)
    );
    let p = parse(&text, None);
    for t in &p.triples {
        if let Node::Literal { value, .. } = &t.o {
            assert!(
                !value.contains("deep"),
                "the skipped comment is in the literal"
            );
        }
    }
}

/// `rdf:parseType="Triple"` nests at most 128 deep: one error at the
/// first element past it, and its triple term is not read.
#[test]
fn triple_terms_nest_at_most_128_deep() {
    let open = r#"<ex:p rdf:parseType="Triple"><rdf:Description rdf:about="http://example.org/s">"#;
    let close = "</rdf:Description></ex:p>";
    let text = |n: usize| {
        format!(
            r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/" rdf:version="1.2"><rdf:Description rdf:about="http://example.org/s">{}<ex:p rdf:resource="http://example.org/o"/>{}</rdf:Description></rdf:RDF>"#,
            open.repeat(n),
            close.repeat(n)
        )
    };
    assert_eq!(parse(&text(128), None).errors, []);
    let deep = text(129);
    let p = parse(&deep, None);
    let e: Vec<_> = p.errors.iter().map(|e| e.message()).collect();
    assert_eq!(
        e,
        ["triple terms nest deeper than 128: this one is not read"]
    );
}

/// B1/S4/S4b-6: the expansion budget has the floor of the other budgets
/// (1 MiB): a licence text of 5,000 characters in an entity, used 50 times
/// in a 9 KB file, expands every time.
#[test]
fn a_long_entity_used_fifty_times_expands() {
    let mut text = format!(
        "<?xml version=\"1.0\"?>\n<!DOCTYPE rdf:RDF [<!ENTITY lic \"{}\">]>\n<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:ex=\"http://example.org/\">\n",
        "x".repeat(5000)
    );
    for i in 0..50 {
        text += &format!(
            "<ex:A rdf:about=\"http://example.org/a{i}\"><ex:licence>&lic;</ex:licence></ex:A>\n"
        );
    }
    text += "</rdf:RDF>\n";
    let p = parse(&text, None);
    assert_eq!(p.errors, []);
    let licences = (p.triples.iter())
        .filter(|t| matches!(&t.o, Node::Literal { value, .. } if value.len() == 5000))
        .count();
    assert_eq!(licences, 50);
}

/// A1/S4/S4-5: an external entity is not read; one never used is no
/// error, and its use is the error.
#[test]
fn an_unused_external_entity_is_no_error() {
    let head = "<!DOCTYPE rdf:RDF [ <!ENTITY e SYSTEM \"x.ent\"> ]>\n<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:ex=\"http://example.org/\">";
    let text =
        format!("{head}<rdf:Description rdf:about=\"http://example.org/s\" ex:p=\"v\"/></rdf:RDF>");
    let p = parse(&text, None);
    assert_eq!(p.errors, []);
    assert_eq!(p.triples.len(), 1);
    let text = format!(
        "{head}<rdf:Description rdf:about=\"http://example.org/s\" ex:p=\"v &e;\"/></rdf:RDF>"
    );
    let p = parse(&text, None);
    assert_eq!(errors_at(&text, &p).len(), 1, "{:?}", p.errors);
    assert_eq!(errors_at(&text, &p)[0].1, "&e;");
}

/// A1/S4/S4-5: a reference left unexpanded (here an entity a parameter
/// entity declares, which is not read) is no part of an IRI: the value
/// gives no IRI, and no triple.
#[test]
fn an_unexpanded_reference_gives_no_iri() {
    let text = "<!DOCTYPE rdf:RDF [ <!ENTITY % pe \"<!ENTITY x 'http://example.org/'>\"> %pe; ]>\n<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:ex=\"http://example.org/\"><rdf:Description rdf:about=\"&x;s\" ex:p=\"v\"/><rdf:Description rdf:ID=\"&x;\" ex:p=\"w\"/><ex:T rdf:about=\"http://example.org/t\" ex:q=\"x\"><ex:r rdf:resource=\"&x;o\"/></ex:T></rdf:RDF>";
    let p = parse(text, Some("http://example.org/base"));
    assert!(!p.errors.is_empty());
    let iris: Vec<&str> = (p.triples.iter())
        .flat_map(|t| [&t.s, &t.o])
        .filter_map(|n| match n {
            Node::Iri(i) => Some(i.as_str()),
            _ => None,
        })
        .collect();
    assert!(iris.iter().all(|i| !i.contains('&')), "{iris:?}");
    assert!(iris.contains(&"http://example.org/t"), "{iris:?}");
    // Nor of a base or a namespace: the base around stays, and the
    // namespace is not declared.
    let head = r#"<!DOCTYPE rdf:RDF [ <!ENTITY e SYSTEM "x.ent"> ]>"#;
    let rdf = r#"xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#""#;
    for text in [
        format!(
            r#"{head}<rdf:RDF {rdf} xmlns:ex="http://example.org/" xml:base="http://example.org/&e;/"><rdf:Description rdf:about="s" ex:p="v"/></rdf:RDF>"#
        ),
        format!(
            r#"{head}<rdf:RDF {rdf} xmlns:ex="http://example.org/&e;/"><rdf:Description rdf:about="http://example.org/s" ex:p="v"/></rdf:RDF>"#
        ),
    ] {
        let p = parse(&text, Some("http://example.org/base"));
        assert!(!p.errors.is_empty(), "{text}");
        assert!(
            p.triples.iter().all(|t| {
                !t.p.as_str().contains('&')
                    && [&t.s, &t.o]
                        .iter()
                        .all(|n| !matches!(n, Node::Iri(i) if i.as_str().contains('&')))
            }),
            "{text}: {:?}",
            p.triples
        );
    }
}

#[test]
fn nested_entities_keep_their_limits() {
    for (body, error) in [
        ("<!ENTITY a \"&b;\"><!ENTITY b \"&a;\">", "refers to itself"),
        ("<!ENTITY a \"<e:p>x\">", "is not closed in the entity &a;"),
        (
            "<!ENTITY a \"</rdf:Description>\">",
            "closes no open element",
        ),
        (
            "<!ENTITY a \"<e:p>x</e:p>\">",
            "puts `<` in an attribute value",
        ),
    ] {
        let text = format!(
            r#"<!DOCTYPE r [{body}]>{HEAD}<rdf:Description rdf:about="urn:s" e:v="&a;">&a;</rdf:Description></rdf:RDF>"#
        );
        let p = parse(&text, None);
        spans_hold(&text, &p);
        assert!(
            p.errors.iter().any(|e| e.message().contains(error)),
            "{body}: {:?}",
            p.errors
        );
        for e in &p.errors {
            assert_ne!(e.span.start, e.span.end, "{body}: {e:?}");
        }
    }
    // An element the entity leaves open ends at the reference (found by
    // the chaos test: a collection item's span ended inside the
    // replacement text).
    let text = format!(
        r#"<!DOCTYPE r [<!ENTITY a "x<e:N>">]>{HEAD}<rdf:Description rdf:about="urn:s"><e:list rdf:parseType="Collection">&a;</e:list></rdf:Description></rdf:RDF>"#
    );
    let p = parse(&text, None);
    spans_hold(&text, &p);
    assert!(!p.triples.is_empty());
    // A billion laughs in markup: refused past 64 KiB, and the text read
    // stays within the budget (`&a11;` is under the declaration limit:
    // the budget stops it).
    let mut decl = String::from("<!DOCTYPE r [<!ENTITY a0 \"<e:p>x</e:p>\">");
    for i in 1..30 {
        write!(decl, "<!ENTITY a{i} \"&a{0};&a{0};\">", i - 1).unwrap();
    }
    let text = format!(
        r#"{decl}]>{HEAD}<rdf:Description rdf:about="urn:s">{}</rdf:Description></rdf:RDF>"#,
        "&a11;&a12;&a29;".repeat(50)
    );
    let started = Instant::now();
    let p = parse(&text, None);
    assert!(started.elapsed() < Duration::from_secs(1));
    spans_hold(&text, &p);
    assert!(
        p.errors.iter().any(|e| e.message().contains("KiB")),
        "{:?}",
        p.errors
    );
    assert!(
        p.errors
            .iter()
            .any(|e| e.message().contains("expansion is over its limit")),
        "{:?}",
        p.errors
    );
    assert!(p.triples.len() >= 2048, "{}", p.triples.len());
    // Each triple takes at least ten steps of the expansion budget.
    let budget = text.len() * xml::EXPANSION_PER_BYTE + xml::MIN_EXPANSION;
    assert!(
        p.triples.len() <= budget / 10 + 10_000,
        "{}",
        p.triples.len()
    );
}

/// The work of expanding entities is bounded, not only the text they
/// expand to: a ladder of entities over an empty one expands to
/// nothing in 2^n steps (28 levels took 5.6 s), in an attribute value,
/// in element text and in markup. Past the budget one error is
/// reported, the rest of the references are kept as written, and the
/// document is read on.
#[test]
fn timing_entity_expansion_work_is_bounded() {
    let mut ladder = String::from("<!ENTITY e0 \"\">");
    for i in 1..200 {
        write!(ladder, "<!ENTITY e{i} \"&e{0};&e{0};\">", i - 1).unwrap();
    }
    ladder += "<!ENTITY m \"<e:p>&e199;</e:p>\">";
    for body in [
        r#"<rdf:Description rdf:about="urn:s" e:p="a&e199;b"/>"#,
        r#"<rdf:Description rdf:about="urn:s"><e:p>a&e199;b</e:p></rdf:Description>"#,
        r#"<rdf:Description rdf:about="urn:s">&m;</rdf:Description>"#,
    ] {
        let text = format!(
            r#"<!DOCTYPE r [{ladder}]>{HEAD}{body}<rdf:Description rdf:about="urn:t" e:q="after"/></rdf:RDF>"#
        );
        let started = Instant::now();
        let p = parse(&text, None);
        let took = started.elapsed();
        spans_hold(&text, &p);
        let budget: Vec<&str> = p
            .errors
            .iter()
            .map(|e| e.message())
            .filter(|m| m.contains("expansion"))
            .collect();
        assert_eq!(budget.len(), 1, "{body}: {:?}", p.errors);
        assert!(
            lines_of(&p).contains(&"<urn:t> <urn:ex:q> \"after\"".to_string()),
            "{body}"
        );
        assert!(took < Duration::from_secs(1), "{body}: {took:?}");
    }
    // Entities within the declaration limit, used past the budget: the
    // first uses expand, the rest are kept as written.
    let mut decl = String::from("<!DOCTYPE r [<!ENTITY a0 \"<e:p>x</e:p>\">");
    for i in 1..12 {
        write!(decl, "<!ENTITY a{i} \"&a{0};&a{0};\">", i - 1).unwrap();
    }
    let text = format!(
        r#"{decl}]>{HEAD}<rdf:Description rdf:about="urn:s">{}</rdf:Description><rdf:Description rdf:about="urn:t" e:q="after"/></rdf:RDF>"#,
        "&a11;".repeat(50)
    );
    let p = parse(&text, None);
    spans_hold(&text, &p);
    let m: Vec<&str> = p.errors.iter().map(|e| e.message()).collect();
    assert!(!m.iter().any(|m| m.contains("KiB")), "{m:?}");
    assert_eq!(
        m.iter().filter(|m| m.contains("expansion")).count(),
        1,
        "{m:?}"
    );
    assert!(p.triples.len() > 2048, "{}", p.triples.len());
    // Each triple takes at least ten steps of the expansion budget.
    let budget = text.len() * xml::EXPANSION_PER_BYTE + xml::MIN_EXPANSION;
    assert!(
        p.triples.len() <= budget / 10 + 10_000,
        "{}",
        p.triples.len()
    );
    assert!(lines_of(&p).contains(&"<urn:t> <urn:ex:q> \"after\"".to_string()));
}

/// A reference inside a CDATA section of a replacement text is text
/// when the entity is read as markup: no reference to itself.
#[test]
fn cdata_in_a_replacement_text_keeps_its_references_as_text() {
    let text = format!(
        r#"<!DOCTYPE r [<!ENTITY note "<e:p><![CDATA[&note;]]></e:p>">]>{HEAD}<rdf:Description rdf:about="urn:s">&note;</rdf:Description></rdf:RDF>"#
    );
    let p = parse(&text, None);
    spans_hold(&text, &p);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert_eq!(lines_of(&p), ["<urn:s> <urn:ex:p> \"&note;\""]);
}

/// Every span made inside or after an entity reference is over the
/// text, start before end: the white space an entity expands to is not
/// in the text (12 spaces from `&pad;`).
#[test]
fn spans_after_an_entity_are_in_the_text() {
    let text = format!(
        r#"<!DOCTYPE r [<!ENTITY pad "            ">]>{HEAD}&pad;x<rdf:Description rdf:about="urn:s"><e:p>&pad;y</e:p>&pad;z</rdf:Description></rdf:RDF>"#
    );
    let p = parse(&text, None);
    spans_hold(&text, &p);
    let errors: Vec<&str> = p.errors.iter().map(|e| at(&text, e.span)).collect();
    assert_eq!(errors, ["&pad;x", "&pad;z"], "{:?}", p.errors);
}

/// Namespaces in XML 6.3: two attributes with one namespace and local
/// name are an error; the tag is read on.
#[test]
fn two_attributes_with_one_expanded_name_are_an_error() {
    let text = format!(
        r#"{HEAD}<rdf:Description rdf:about="urn:s" xmlns:z="urn:ex:" e:p="1" z:p="2"><e:q>x</e:q></rdf:Description></rdf:RDF>"#
    );
    let p = parse(&text, None);
    spans_hold(&text, &p);
    let errors: Vec<(&str, &str)> = p
        .errors
        .iter()
        .map(|e| (e.code, at(&text, e.span)))
        .collect();
    assert_eq!(errors, [("xml-syntax", "z:p")]);
    assert!(lines_of(&p).contains(&"<urn:s> <urn:ex:q> \"x\"".to_string()));
    // Many attributes: the same, through the map.
    let many: String = (0..40).map(|i| format!(" e:a{i}=\"v\"")).collect();
    let text = format!(
        r#"{HEAD}<rdf:Description rdf:about="urn:s" xmlns:z="urn:ex:"{many} z:a3="w"/></rdf:RDF>"#
    );
    let p = parse(&text, None);
    let errors: Vec<&str> = p.errors.iter().map(|e| at(&text, e.span)).collect();
    assert_eq!(errors, ["z:a3"]);
}

/// XML 1.0 2.1: a document has a root element.
#[test]
fn a_document_without_a_root_element_is_an_error() {
    for text in [
        "<?xml version=\"1.0\"?>",
        "<?xml version=\"1.0\"?>\n<!-- c -->\n",
        "",
        "  \n",
    ] {
        let p = parse(text, None);
        spans_hold(text, &p);
        let errors: Vec<(&str, &str)> = p.errors.iter().map(|e| (e.code, e.message())).collect();
        assert_eq!(
            errors,
            [("xml-syntax", "the document has no root element")],
            "{text:?}"
        );
    }
}

/// The IRIs one parse makes are bounded by its text: a long namespace
/// with many short local names does not make the interner keep a copy
/// of the namespace per name past [`IRI_BYTES_PER_BYTE`].
#[test]
fn the_iris_a_parse_makes_are_bounded() {
    let unique = format!(
        "{:x}{:x}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let ns = format!("http://example.org/{unique}/{}/", "n".repeat(8 * 1024));
    let names = 20_000;
    let mut body = String::new();
    for i in 0..names {
        write!(body, "<x:p{i}>v</x:p{i}>").unwrap();
    }
    let text = format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:x="{ns}"><rdf:Description rdf:about="urn:s">{body}</rdf:Description></rdf:RDF>"#
    );
    let p = parse(&text, None);
    spans_hold(&text, &p);
    let iris: Vec<String> = (0..names).map(|i| format!("{ns}p{i}")).collect();
    let kept: Vec<&String> = iris.iter().filter(|i| Iri::get(i).is_some()).collect();
    let kept_bytes: usize = kept.iter().map(|i| i.len()).sum();
    let unbounded: usize = iris.iter().map(String::len).sum();
    let kept = kept.len();
    let budget = text.len() * IRI_BYTES_PER_BYTE + MIN_IRI_BYTES;
    eprintln!(
        "text {} bytes; {kept} of {names} IRIs kept, {kept_bytes} bytes (budget {budget}, unbounded {unbounded})",
        text.len()
    );
    assert!(kept_bytes <= budget, "{kept_bytes} > {budget}");
    assert!(kept < names);
    assert_eq!(p.triples.len(), kept);
    assert_eq!(
        p.errors.len(),
        1,
        "{:?}",
        &p.errors[..p.errors.len().min(3)]
    );
    assert!(p.errors[0].message().contains("bytes per byte of text"));
    // A second parse makes no more.
    let again = parse(&text, None);
    assert_eq!(again, p);
}

/// A property attribute whose name is refused (past the IRI budget, or
/// in no namespace) still makes its element an empty property element
/// with attributes: the object is a blank node, never the empty literal
/// the text does not say.
#[test]
fn a_refused_property_attribute_keeps_the_production() {
    let unique = format!(
        "{:x}{:x}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let ns = format!("http://example.org/{unique}/{}/", "n".repeat(8 * 1024));
    let mut body = String::new();
    for i in 0..20_000 {
        write!(body, "<x:p{i}>v</x:p{i}>").unwrap();
    }
    let text = format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:x="{ns}"><rdf:Description rdf:about="urn:ex:s">{body}</rdf:Description><rdf:Description rdf:about="urn:ex:s"><x:p0 x:fresh="v"/></rdf:Description></rdf:RDF>"#
    );
    let p = parse(&text, None);
    // `urn:ex:s` and `x:p0` were made before the budget was spent.
    assert!(Iri::get(&format!("{ns}fresh")).is_none());
    let p0 = format!("{ns}p0");
    let objects: Vec<&Node> = p
        .triples
        .iter()
        .filter(|t| t.p == p0.as_str())
        .map(|t| &t.o)
        .collect();
    assert_eq!(objects.len(), 2, "{objects:?}");
    assert!(matches!(objects[1], Node::Blank(_)), "{objects:?}");
    // A name in no namespace: reported, and the same production.
    let text = format!(
        r#"{HEAD}<rdf:Description rdf:about="urn:ex:t"><e:p plain="v"/></rdf:Description></rdf:RDF>"#
    );
    let p = parse(&text, None);
    let errors: Vec<&str> = p.errors.iter().map(|e| at(&text, e.span)).collect();
    assert_eq!(errors, ["plain"]);
    assert_eq!(p.triples.len(), 1, "{:?}", p.triples);
    assert!(matches!(p.triples[0].o, Node::Blank(_)), "{:?}", p.triples);
}

/// The release-build parse of PATO (21 MB, 257k triples): 71 ms
/// measured (2026-11-19, Apple silicon, load average 3.4). The budget
/// leaves room for CI, which builds without fat LTO on slower runners,
/// as the JSON-LD frontend's does.
/// A triple that names an IRI that is not absolute is dropped, as Turtle
/// and oxrdfxml drop it; the error stays.
#[test]
fn a_triple_with_an_invalid_iri_is_dropped_and_reported() {
    let text = concat!(
        "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:ex=\"http://example.org/\">\n",
        "  <rdf:Description rdf:about=\"http://example.org/a b\">\n",
        "    <ex:p rdf:resource=\"http://example.org/c\"/>\n",
        "  </rdf:Description>\n",
        "  <rdf:Description rdf:about=\"http://example.org/d\">\n",
        "    <ex:p rdf:resource=\"http://example.org/c\"/>\n",
        "  </rdf:Description>\n",
        "</rdf:RDF>\n",
    );
    let p = parse(text, Some("http://example.org/"));
    assert_eq!(p.triples.len(), 1, "{:?}", p.triples);
    assert_eq!(p.errors.len(), 1, "{:?}", p.errors);
    assert!(p.errors[0].message.contains("not an absolute IRI"));
}

/// The errors of a parse: their code and the text at their span.
fn errors_at<'t>(text: &'t str, p: &Parsed) -> Vec<(&'static str, &'t str)> {
    p.errors
        .iter()
        .map(|e| (e.code, at(text, e.span)))
        .collect()
}

const EX_HEAD: &str = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/""#;

/// RDF 1.2 XML Syntax 6.2.19: `rdf:parseType="Triple"` gives a triple
/// term whatever `rdf:version` says, as `rdf:annotation` gives one; a
/// version announcement only lets a parser warn early (RDF 1.2
/// Concepts 1.10).
#[test]
fn a_triple_term_is_read_whatever_the_version() {
    for version in [
        "",
        r#" rdf:version="1.1""#,
        r#" rdf:version="1.2-basic""#,
        r#" rdf:version="1.2""#,
    ] {
        let text = format!(
            r#"{EX_HEAD}{version}><rdf:Description rdf:about="http://example.org/a"><ex:q>sibling</ex:q><ex:says rdf:parseType="Triple"><rdf:Description rdf:about="http://example.org/s"><ex:p rdf:resource="http://example.org/o"/></rdf:Description></ex:says><ex:r rdf:annotation="http://example.org/n">x</ex:r></rdf:Description></rdf:RDF>"#
        );
        let p = parse(&text, None);
        spans_hold(&text, &p);
        assert_eq!(errors_at(&text, &p), [], "{version}");
        assert_eq!(
            lines_of(&p),
            [
                r#"<http://example.org/a> <http://example.org/q> "sibling""#,
                r#"<http://example.org/a> <http://example.org/r> "x""#,
                "<http://example.org/a> <http://example.org/says> <<( <http://example.org/s> <http://example.org/p> <http://example.org/o> )>>",
                r#"<http://example.org/n> <http://www.w3.org/1999/02/22-rdf-syntax-ns#reifies> <<( <http://example.org/a> <http://example.org/r> "x" )>>"#,
            ],
            "{version}"
        );
    }
}

/// RDF/XML 6.2.4 (`oldTerms`): `rdf:bagID`, `rdf:aboutEach` and
/// `rdf:aboutEachPrefix` were withdrawn; none is an attribute, on a node
/// or a property element. The element is read without it.
#[test]
fn withdrawn_rdf_attributes_are_errors() {
    for (attr, value) in [
        ("bagID", "bag1"),
        ("aboutEach", "http://example.org/b"),
        ("aboutEachPrefix", "http://example.org/"),
        // A1/S4/S4-3: a node element's name is no attribute either.
        ("Description", "x"),
    ] {
        let text = format!(
            r#"{EX_HEAD}><rdf:Description rdf:about="http://example.org/s" rdf:{attr}="{value}"><ex:p rdf:{attr}="{value}" rdf:resource="http://example.org/o"/></rdf:Description></rdf:RDF>"#
        );
        let p = parse(&text, None);
        spans_hold(&text, &p);
        let name = format!("rdf:{attr}");
        assert_eq!(
            errors_at(&text, &p),
            [("rdfxml-syntax", &*name), ("rdfxml-syntax", &*name)],
            "{attr}"
        );
        assert_eq!(
            lines_of(&p),
            ["<http://example.org/s> <http://example.org/p> <http://example.org/o>"],
            "{attr}"
        );
    }
}

/// A1/S4/S4-4 (decision 11-B): `rdf:RDF` takes `xml:lang`, `xml:base`,
/// `its:` and `rdf:version` only (RDF 1.2 XML Syntax 7.2.9); any other
/// attribute is an error, and gives nothing.
#[test]
fn attributes_on_rdf_rdf_are_errors() {
    let text = format!(
        r#"{EX_HEAD} rdf:about="http://example.org/x" ex:p="v"><rdf:Description rdf:about="http://example.org/s" ex:q="w"/></rdf:RDF>"#
    );
    let p = parse(&text, None);
    spans_hold(&text, &p);
    assert_eq!(
        errors_at(&text, &p),
        [("rdfxml-syntax", "rdf:about"), ("rdfxml-syntax", "ex:p")]
    );
    assert_eq!(
        lines_of(&p),
        ["<http://example.org/s> <http://example.org/q> \"w\""]
    );
}

/// Each `rdf:` name of RDF/XML (7.2.2 to 7.2.5: the syntax terms, the node
/// element name, `rdf:li` and the withdrawn terms) where the syntax refuses
/// it, as a property attribute and on `rdf:RDF`: its error, or the triple
/// a property attribute gives.
#[test]
fn every_rdf_name_is_refused_where_the_syntax_refuses_it() {
    // (name, errors and triples as a property attribute of a node element,
    // errors on `rdf:RDF`)
    let rows: [(&str, usize, usize, usize); 19] = [
        ("RDF", 1, 0, 1),
        ("Description", 1, 0, 1),
        ("li", 1, 0, 1),
        ("aboutEach", 1, 0, 1),
        ("aboutEachPrefix", 1, 0, 1),
        ("bagID", 1, 0, 1),
        ("ID", 1, 0, 1),
        // Twice on one element: an XML error.
        ("about", 1, 0, 1),
        ("nodeID", 1, 0, 1),
        ("resource", 1, 0, 1),
        ("datatype", 1, 0, 1),
        ("parseType", 1, 0, 1),
        ("annotation", 1, 0, 1),
        ("annotationNodeID", 1, 0, 1),
        ("version", 0, 0, 0),
        ("type", 0, 1, 1),
        ("value", 0, 1, 1),
        ("first", 0, 1, 1),
        ("_1", 0, 1, 1),
    ];
    let mut got = Vec::new();
    for (name, ..) in rows {
        let value = if name == "version" {
            "1.2"
        } else {
            "http://example.org/v"
        };
        let attr = format!(r#"rdf:{name}="{value}""#);
        let text = format!(
            r#"{EX_HEAD}><rdf:Description rdf:about="http://example.org/s" {attr}/></rdf:RDF>"#
        );
        let p = parse(&text, None);
        spans_hold(&text, &p);
        let on_node = (p.errors.len(), p.triples.len());
        let text = format!(
            r#"{EX_HEAD} {attr}><rdf:Description rdf:about="http://example.org/s"/></rdf:RDF>"#
        );
        let p = parse(&text, None);
        spans_hold(&text, &p);
        got.push((name, on_node.0, on_node.1, p.errors.len()));
    }
    assert_eq!(got, rows);
}

/// RDF 1.2 XML Syntax 6.2.15 to 6.2.22: a property element takes
/// `rdf:annotation` or `rdf:annotationNodeID`, not both
/// (`(annotationAttr | annotationNodeIDAttr)?`). The first is kept.
#[test]
fn both_annotation_attributes_are_an_error() {
    let text = format!(
        r#"{EX_HEAD} rdf:version="1.2"><rdf:Description rdf:about="http://example.org/s"><ex:q rdf:annotation="http://example.org/a" rdf:annotationNodeID="b1" rdf:resource="http://example.org/o"/></rdf:Description></rdf:RDF>"#
    );
    let p = parse(&text, None);
    spans_hold(&text, &p);
    assert_eq!(
        errors_at(&text, &p),
        [("rdfxml-syntax", "rdf:annotationNodeID")]
    );
    assert_eq!(
        lines_of(&p),
        [
            "<http://example.org/a> <http://www.w3.org/1999/02/22-rdf-syntax-ns#reifies> <<( <http://example.org/s> <http://example.org/q> <http://example.org/o> )>>",
            "<http://example.org/s> <http://example.org/q> <http://example.org/o>",
        ]
    );
}

/// RDF 1.2 XML Syntax 6.2.20: `parseTypeCollectionPropertyElt` is
/// `set(idAttr?, parseCollection)`: no annotation. The list is read
/// without it. `Literal`, `Resource`, an unknown parse type (6.2.17,
/// 6.2.18, 6.2.21) and `Triple` (6.1) take one.
#[test]
fn a_collection_takes_no_annotation() {
    for attr in [
        r#"rdf:annotation="http://example.org/r""#,
        r#"rdf:annotationNodeID="r""#,
    ] {
        let text = format!(
            r#"{EX_HEAD} rdf:version="1.2"><rdf:Description rdf:about="http://example.org/s"><ex:d {attr} rdf:parseType="Collection"><rdf:Description rdf:about="http://example.org/i"/></ex:d></rdf:Description></rdf:RDF>"#
        );
        let p = parse(&text, None);
        spans_hold(&text, &p);
        let name = attr.split('=').next().unwrap();
        assert_eq!(errors_at(&text, &p), [("rdfxml-syntax", name)], "{attr}");
        let lines = lines_of(&p);
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines.iter().all(|l| !l.contains("reifies")), "{lines:?}");
    }
    let node =
        r#"<rdf:Description rdf:about="http://example.org/i"><ex:p>v</ex:p></rdf:Description>"#;
    for (parse_type, content) in [
        ("Literal", node),
        ("Resource", "<ex:p>v</ex:p>"),
        ("Other", node),
        ("Triple", node),
    ] {
        let text = format!(
            r#"{EX_HEAD} rdf:version="1.2"><rdf:Description rdf:about="http://example.org/s"><ex:d rdf:annotation="http://example.org/r" rdf:parseType="{parse_type}">{content}</ex:d></rdf:Description></rdf:RDF>"#
        );
        let p = parse(&text, None);
        assert_eq!(errors_at(&text, &p), [], "{parse_type}");
        assert!(
            lines_of(&p).iter().any(|l| l.contains("reifies")),
            "{parse_type}"
        );
    }
}

#[test]
fn timing_rdfxml_parse() {
    let Some((base, text)) = corpus("obo-pato.rdf") else {
        return;
    };
    let interns = INTERNS.with(std::cell::Cell::get);
    let started = Instant::now();
    let p = parse(&text, Some(&base));
    let took = started.elapsed();
    let interns = INTERNS.with(std::cell::Cell::get) - interns;
    eprintln!(
        "obo-pato.rdf: {} triples in {took:?}, {interns} interner lookups",
        p.triples.len()
    );
    assert!(p.errors.is_empty());
    assert!(took < Duration::from_millis(500), "{took:?}");
}

/// The XML literals of `p` (`rdf:XMLLiteral` objects), in triple order.
fn xml_literals(p: &Parsed) -> Vec<&str> {
    let xml_literal = format!("{RDF}XMLLiteral");
    p.triples
        .iter()
        .filter_map(|t| match &t.o {
            Node::Literal {
                value, datatype, ..
            } if datatype.as_str() == xml_literal => Some(&**value),
            _ => None,
        })
        .collect()
}

/// An XML literal is exclusive canonical XML, so each sibling inside it
/// writes the namespaces it uses again: with a long namespace, the
/// literal grows with siblings × namespace length. Its bytes are bounded
/// by the text ([`LITERAL_BYTES_PER_BYTE`]): the literal that passes the
/// budget, and every later one, gives no triple, with one error; the
/// other triples are kept.
#[test]
fn the_xml_literals_a_parse_writes_are_bounded() {
    let ns = format!("http://example.org/{}/", "a".repeat(4096));
    let siblings = "<x:a/>".repeat(2000);
    let text = format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:x="{ns}"><rdf:Description rdf:about="http://example.org/s"><x:p rdf:parseType="Literal">{siblings}</x:p><x:q rdf:parseType="Literal"><b/></x:q><x:r>v</x:r></rdf:Description></rdf:RDF>"#
    );
    let p = parse(&text, None);
    spans_hold(&text, &p);
    let budget = text.len() * LITERAL_BYTES_PER_BYTE + MIN_LITERAL_BYTES;
    let written: usize = xml_literals(&p).iter().map(|v| v.len()).sum();
    // Unbounded, the first literal alone would be 2000 × 4,145 bytes.
    eprintln!(
        "text {} bytes; literals {written} bytes (budget {budget}, unbounded {})",
        text.len(),
        2000 * (r#"<x:a xmlns:x=""></x:a>"#.len() + ns.len())
    );
    assert!(written <= budget, "{written} > {budget}");
    assert_eq!(xml_literals(&p), Vec::<&str>::new());
    assert_eq!(
        lines_of(&p),
        [format!(r#"<http://example.org/s> <{ns}r> "v""#)]
    );
    let errors: Vec<(&str, &str)> = errors_at(&text, &p);
    assert_eq!(errors, [("rdfxml-syntax", "x:a")], "{:?}", p.errors);
    assert_eq!(
        p.errors[0].message(),
        "the XML literals are over 16 bytes per byte of text: this one and the ones after it give no triple"
    );
}

/// The budget is the parse's, not each literal's: literals that each
/// stay far inside it are cut where their total passes it.
#[test]
fn the_xml_literal_budget_is_shared_by_the_literals() {
    let ns = format!("http://example.org/{}/", "a".repeat(4096));
    let one = format!(
        r#"<x:p rdf:parseType="Literal">{}</x:p>"#,
        "<x:a/>".repeat(4)
    );
    let literals = 200;
    let text = format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:x="{ns}"><rdf:Description rdf:about="http://example.org/s">{}</rdf:Description></rdf:RDF>"#,
        one.repeat(literals)
    );
    let p = parse(&text, None);
    let budget = text.len() * LITERAL_BYTES_PER_BYTE + MIN_LITERAL_BYTES;
    let values = xml_literals(&p);
    let written: usize = values.iter().map(|v| v.len()).sum();
    eprintln!(
        "text {} bytes; {} of {literals} literals, {written} bytes (budget {budget})",
        text.len(),
        values.len()
    );
    assert!(values[0].len() * 10 < budget);
    assert!(written <= budget, "{written} > {budget}");
    assert!(!values.is_empty() && values.len() < literals);
    assert!(values.iter().all(|v| *v == values[0]));
    assert_eq!(p.errors.len(), 1, "{:?}", p.errors);
    assert!(p.errors[0].message().contains("bytes per byte of text"));
}

/// Literals a document writes, not crafted, stay inside the budget and
/// keep their canonical form: a namespace per element down a deep
/// literal (each written once), and a literal of XHTML `<br/>` siblings
/// over the floor, each of which writes the default namespace again (9.2
/// bytes per byte).
#[test]
fn real_xml_literals_are_inside_the_budget() {
    let depth = 200;
    let mut decls = String::new();
    let mut deep = String::new();
    let mut expected = String::new();
    for i in 0..depth {
        write!(decls, r#" xmlns:p{i}="http://example.org/ns/{i}/""#).unwrap();
        write!(deep, r#"<p{i}:e p{i}:a="v">"#).unwrap();
        write!(
            expected,
            r#"<p{i}:e xmlns:p{i}="http://example.org/ns/{i}/" p{i}:a="v">"#
        )
        .unwrap();
    }
    for i in (0..depth).rev() {
        write!(deep, "</p{i}:e>").unwrap();
        write!(expected, "</p{i}:e>").unwrap();
    }
    let brs = 250_000;
    let text = format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/" xmlns="http://www.w3.org/1999/xhtml"{decls}><rdf:Description rdf:about="http://example.org/s"><ex:deep rdf:parseType="Literal">{deep}</ex:deep><ex:brs rdf:parseType="Literal">{}</ex:brs></rdf:Description></rdf:RDF>"#,
        "<br/>".repeat(brs)
    );
    assert!(text.len() > MIN_LITERAL_BYTES);
    let p = parse(&text, None);
    assert_eq!(p.errors, [], "{:?}", p.errors.first());
    let br = r#"<br xmlns="http://www.w3.org/1999/xhtml"></br>"#;
    assert_eq!(xml_literals(&p), [expected, br.repeat(brs)]);
}

/// The interner lookups one parse of `text` makes ([`INTERNS`]).
fn interns(text: &str) -> (Parsed, usize) {
    let before = INTERNS.with(std::cell::Cell::get);
    let p = parse(text, None);
    (p, INTERNS.with(std::cell::Cell::get) - before)
}

/// A name repeated in a document is interned once per parse: each
/// distinct name IRI, and each prefix its uses record, takes one
/// interner lookup however often it is written.
#[test]
fn a_repeated_name_is_interned_once_per_parse() {
    // Blank subjects and literal objects: only names make IRIs.
    let node = r#"<ex:C ex:q="a"><ex:p>1</ex:p><ex:p>2</ex:p></ex:C>"#;
    for copies in [1, 100] {
        let text = format!("{EX_HEAD}>{}</rdf:RDF>", node.repeat(copies));
        let (p, n) = interns(&text);
        assert_eq!(p.errors, [], "{:?}", p.errors);
        assert_eq!(p.triples.len(), 4 * copies);
        assert_eq!(p.prefix_uses.len(), 4 * copies);
        // `ex:C`, `ex:q` and `ex:p`, and the prefix `ex`.
        assert_eq!(n, 4, "{copies} copies");
    }
}

/// One namespace under two prefixes, and a prefix bound again inside an
/// element, in a sibling and on a later node element: each name has the
/// IRI of the namespace in scope where it is written.
#[test]
fn a_name_has_the_namespace_in_scope_where_it_is_written() {
    let text = concat!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:a="http://example.org/one/" xmlns:b="http://example.org/one/">"#,
        r#"<rdf:Description rdf:about="http://example.org/s">"#,
        r#"<a:p>1</a:p><b:p>2</b:p>"#,
        r#"<a:p xmlns:a="http://example.org/two/">3</a:p>"#,
        r#"<a:p xmlns:a="http://example.org/three/">4</a:p>"#,
        r#"<a:p>5</a:p>"#,
        r#"</rdf:Description>"#,
        r#"<a:C xmlns:a="http://example.org/two/" rdf:about="http://example.org/t"><a:p>6</a:p></a:C>"#,
        r#"<a:C rdf:about="http://example.org/u" b:q="7"/>"#,
        r#"</rdf:RDF>"#,
    );
    let p = agrees(text, None);
    let s = "<http://example.org/s>";
    let rdf_type = "<http://www.w3.org/1999/02/22-rdf-syntax-ns#type>";
    let mut want = vec![
        format!(r#"{s} <http://example.org/one/p> "1""#),
        format!(r#"{s} <http://example.org/one/p> "2""#),
        format!(r#"{s} <http://example.org/two/p> "3""#),
        format!(r#"{s} <http://example.org/three/p> "4""#),
        format!(r#"{s} <http://example.org/one/p> "5""#),
        format!(r#"<http://example.org/t> {rdf_type} <http://example.org/two/C>"#),
        r#"<http://example.org/t> <http://example.org/two/p> "6""#.to_string(),
        format!(r#"<http://example.org/u> {rdf_type} <http://example.org/one/C>"#),
        r#"<http://example.org/u> <http://example.org/one/q> "7""#.to_string(),
    ];
    want.sort();
    assert_eq!(lines_of(&p), want);
}

/// A name whose IRI is not absolute is reported at each use, and gives
/// no triple.
#[test]
fn an_invalid_name_iri_is_reported_at_each_use() {
    let text = concat!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:rel="rel/">"#,
        r#"<rdf:Description rdf:about="http://example.org/s"><rel:p>1</rel:p><rel:p>2</rel:p></rdf:Description>"#,
        r#"</rdf:RDF>"#,
    );
    let p = parse(text, None);
    assert_eq!(p.triples, [], "{:?}", p.triples);
    assert_eq!(
        errors_at(text, &p),
        [("rdfxml-syntax", "rel:p"), ("rdfxml-syntax", "rel:p")]
    );
    assert!(
        p.errors
            .iter()
            .all(|e| e.message.contains("not an absolute IRI"))
    );
}
