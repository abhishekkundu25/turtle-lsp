//! Turtle 1.2, TriG 1.2, N-Triples 1.2 and N-Quads 1.2 syntax: a lexer and a resilient
//! recursive-descent parser that records the span of every term, so every
//! editor feature reads one parse. JSON-LD and RDF/XML have their own
//! frontends, which build the same [`Parsed`], and so have OWL Functional
//! syntax and OWL/XML; this module calls none of them.
//! [`sniff`] tells from a text's start which syntax it is in.

mod iri;
pub mod lexer;
pub(crate) mod lines;
pub(crate) mod names;
mod parser;
pub(crate) mod sniff;
pub(crate) mod splice;
pub(crate) mod strings;

pub use iri::Iri;
pub(crate) use iri::{IriKey, IriMap, Recent};
pub(crate) use parser::{has_scheme, token_iri};
pub use parser::{parse, parse_with_base};
use rustc_hash::FxHashMap;
use std::borrow::Cow;

pub const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
pub(crate) const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
pub const XSD: &str = "http://www.w3.org/2001/XMLSchema#";

/// The IRIs a parse makes (a namespace and a local name, a reference
/// resolved against the base) total at most this many bytes per byte of
/// text, plus [`MIN_IRI_BYTES`]: the interner keeps every IRI for good, and
/// a long namespace or base used by many short names would otherwise make
/// it keep far more than the text. The budget of the frontends that build
/// IRIs from parts (RDF/XML, OWL, JSON-LD).
pub(crate) const IRI_BYTES_PER_BYTE: usize = 16;
pub(crate) const MIN_IRI_BYTES: usize = 1 << 20;

/// The language a document is written in. One parser reads the first four:
/// TriG adds graph blocks to Turtle, N-Triples is read as Turtle with every
/// construct N-Triples forbids reported as an error, and N-Quads is N-Triples
/// with an optional graph label before each line's `.`. JSON-LD, RDF/XML,
/// OWL Functional syntax and OWL/XML have their own frontends, which build
/// the same [`Parsed`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Syntax {
    #[default]
    Turtle,
    TriG,
    NTriples,
    NQuads,
    /// JSON-LD 1.1 (`.jsonld`). Generic `.json` files are not JSON-LD.
    JsonLd,
    /// RDF/XML 1.1. No language id or extension names it: a `.owl` or
    /// `.rdf` text is RDF/XML when its content says so ([`Syntax::of`]).
    /// Only rename and completion edit it: it has no tokens, no formatting
    /// and no statement splice.
    RdfXml,
    /// OWL 2 Functional-Style Syntax (`.ofn`, the `ofn` language id, or a
    /// `.owl` text that starts so). Its frontend checks the text and maps
    /// its axioms to RDF triples by the W3C mapping. Only rename and
    /// completion edit it, as RDF/XML: it has no tokens, no formatting and
    /// no statement splice.
    OwlFunctional,
    /// The OWL 2 XML Serialization (OWL/XML: `.owx`, or a `.owl` or `.rdf`
    /// text whose root is OWL/XML's `Ontology`): a notational variant of OWL
    /// Functional syntax, read as Functional syntax is and never edited: no
    /// tokens, no formatting and no statement splice. No language id names
    /// it: editors keep it in their XML language.
    OwlXml,
}

/// The family of a [`Syntax`] ([`Syntax::family`]). It decides the
/// document's token and statement representation, and what writes its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Family {
    /// Turtle, TriG, N-Triples and N-Quads: one parser gives the tokens and
    /// the Turtle statements, which the statement splice and the formatter
    /// work on.
    Turtle,
    /// JSON-LD: no tokens and no statement splice; its own frontend gives
    /// the statements (node objects) and writes the text.
    JsonLd,
    /// RDF/XML, OWL Functional syntax and OWL/XML: no tokens, no formatting
    /// and no statement splice. Nothing writes the text but a rename
    /// (`features::navigation::rename_term`) and completion
    /// (`features::completes`).
    ReadOnly,
}

impl Syntax {
    /// The family of the syntax: the one place that groups the syntaxes by
    /// their token and statement representation and what writes their text.
    pub(crate) const fn family(self) -> Family {
        match self {
            Syntax::Turtle => Family::Turtle,
            Syntax::TriG => Family::Turtle,
            Syntax::NTriples => Family::Turtle,
            Syntax::NQuads => Family::Turtle,
            Syntax::JsonLd => Family::JsonLd,
            Syntax::RdfXml => Family::ReadOnly,
            Syntax::OwlFunctional => Family::ReadOnly,
            Syntax::OwlXml => Family::ReadOnly,
        }
    }

    /// From an LSP language id (`turtle`, `trig`, `ntriples` / `n-triples`,
    /// `nquads` / `n-quads`, `jsonld`, `ofn`).
    pub(crate) fn from_language_id(id: &str) -> Option<Syntax> {
        match id.to_ascii_lowercase().as_str() {
            "turtle" => Some(Syntax::Turtle),
            "trig" => Some(Syntax::TriG),
            "ntriples" | "n-triples" => Some(Syntax::NTriples),
            "nquads" | "n-quads" => Some(Syntax::NQuads),
            "jsonld" => Some(Syntax::JsonLd),
            "ofn" => Some(Syntax::OwlFunctional),
            _ => None,
        }
    }

    /// From the extension of a path or URI, in any letter case (`Data.TTL` is
    /// Turtle): `.ttl` / `.turtle`, `.trig`, `.nt`, `.nq`, `.jsonld`, `.ofn`,
    /// `.owx`. Not `.xml`: an ordinary XML file is no RDF.
    pub fn from_extension(path: &str) -> Option<Syntax> {
        let name = path.rsplit(['/', '\\']).next()?;
        let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
        match ext.as_str() {
            "ttl" | "turtle" => Some(Syntax::Turtle),
            "trig" => Some(Syntax::TriG),
            "nt" => Some(Syntax::NTriples),
            "nq" => Some(Syntax::NQuads),
            "jsonld" => Some(Syntax::JsonLd),
            "ofn" => Some(Syntax::OwlFunctional),
            "owx" => Some(Syntax::OwlXml),
            _ => None,
        }
    }

    /// Whether a path or URI names a file whose syntax its content gives:
    /// `.owl` or `.rdf`, in any letter case. Such a name is RDF/XML, or
    /// Turtle, JSON-LD, OWL Functional syntax or OWL/XML written under it
    /// ([`Syntax::of_content`]).
    pub fn by_content(path: &str) -> bool {
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        name.rsplit_once('.').is_some_and(|(_, ext)| {
            ext.eq_ignore_ascii_case("owl") || ext.eq_ignore_ascii_case("rdf")
        })
    }

    /// The syntax of a text whose name does not fix one, from how it
    /// starts ([`sniff::Sniffed`]): Turtle (N-Triples too), JSON-LD, OWL
    /// Functional syntax or OWL/XML when it is that, else RDF/XML. A text in
    /// OWL Manchester syntax, which is not read, is RDF/XML here too: the
    /// RDF/XML frontend names it in an `unsupported-syntax` error. A text of white
    /// space only (or nothing) is RDF/XML, as its `.owl` or `.rdf` name
    /// says: it gets no Turtle completion or formatting until Turtle is
    /// written in it.
    pub(crate) fn of_content(text: &str) -> Syntax {
        let blank = text
            .trim_start_matches('\u{feff}')
            .trim_start_matches([' ', '\t', '\r', '\n'])
            .is_empty();
        if blank {
            return Syntax::RdfXml;
        }
        match sniff::Sniffed::of(text) {
            sniff::Sniffed::Turtle => Syntax::Turtle,
            sniff::Sniffed::JsonLd => Syntax::JsonLd,
            sniff::Sniffed::Functional => Syntax::OwlFunctional,
            sniff::Sniffed::OwlXml => Syntax::OwlXml,
            sniff::Sniffed::RdfXml | sniff::Sniffed::Manchester => Syntax::RdfXml,
        }
    }

    /// The syntax of a document, the one place that decides it. A `trig`,
    /// `ntriples`, `nquads`, `jsonld` or `ofn` language id wins. Otherwise (no id,
    /// one this server does not know, such as `json` or `xml`, or the
    /// generic `turtle`) the name decides: its extension, or, for a name
    /// whose syntax its content gives ([`Syntax::by_content`]), `text`
    /// ([`Syntax::of_content`]); else Turtle. A caller that has no text yet
    /// passes `""`, which reads as Turtle, but as RDF/XML for an `.owl` or
    /// `.rdf` name.
    pub fn of(language_id: Option<&str>, uri: &str, text: &str) -> Syntax {
        match language_id.and_then(Syntax::from_language_id) {
            // `turtle` is what editors send when they lump RDF files together:
            // a `.trig`, `.nt`, `.nq`, `.jsonld` or `.ofn` name is the better
            // witness then.
            Some(Syntax::Turtle) | None => match Syntax::from_extension(uri) {
                Some(s) => s,
                None if Syntax::by_content(uri) => Syntax::of_content(text),
                None => Syntax::Turtle,
            },
            Some(specific) => specific,
        }
    }

    /// N-Triples and N-Quads: one statement per line, every term written in
    /// full, no directives, no prefixes.
    pub fn is_line_based(self) -> bool {
        matches!(self, Syntax::NTriples | Syntax::NQuads)
    }

    /// Whether the document can use `@prefix` / `PREFIX` prefixes and gets
    /// the project's (`prefixes.ttl`): Turtle and TriG. The line-based
    /// syntaxes have none, JSON-LD defines its own in `@context`, RDF/XML
    /// in XML namespaces, OWL Functional syntax in `Prefix(…)` declarations
    /// and OWL/XML in `Prefix` elements.
    pub(crate) fn has_prefixes(self) -> bool {
        match self {
            Syntax::Turtle | Syntax::TriG => true,
            Syntax::NTriples
            | Syntax::NQuads
            | Syntax::JsonLd
            | Syntax::RdfXml
            | Syntax::OwlFunctional
            | Syntax::OwlXml => false,
        }
    }

    /// Whether the document writes its ontology header and its imports as
    /// constructs of the syntax (OWL Functional's `Ontology(…)` and
    /// `Import(…)`, OWL/XML's `Ontology` and `Import` elements), so no
    /// reference in it names `owl:Ontology` or `owl:imports` though its
    /// triples hold them.
    pub(crate) fn has_keyword_header(self) -> bool {
        match self {
            Syntax::OwlFunctional | Syntax::OwlXml => true,
            Syntax::Turtle
            | Syntax::TriG
            | Syntax::NTriples
            | Syntax::NQuads
            | Syntax::JsonLd
            | Syntax::RdfXml => false,
        }
    }
}

/// Byte range into the document text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

impl Span {
    pub fn new(start: u32, end: u32) -> Self {
        Span { start, end }
    }
    pub(crate) fn contains(&self, offset: u32) -> bool {
        self.start <= offset && offset <= self.end
    }
    /// [`Span::contains`] with the end left out: of two touching tokens,
    /// the one that starts at a cursor holds it. A lookup takes such a
    /// token first and one that ends at the cursor only when none starts
    /// there.
    pub(crate) fn holds(&self, offset: u32) -> bool {
        self.start <= offset && offset < self.end
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Subject of a top-level statement: this is where a resource is described.
    Subject,
    /// The subject of a statement that says more about a resource the
    /// document introduces elsewhere: an OWL axiom (Functional syntax or
    /// OWL/XML) about a term whose definition (its `Declaration`) is another
    /// axiom. Neither a definition nor a use of the term.
    About,
    Predicate,
    Object,
    Datatype,
    /// Inside a triple term or reified triple, at that triple's `Part`:
    /// read for display; the quoted triple asserts nothing.
    Quoted(Part),
    /// The name of a TriG graph block (`ex:g { ... }`, `GRAPH ex:g { ... }`)
    /// or the graph label of an N-Quads line.
    Graph,
}

/// Where a term of a quoted triple stands in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Subject,
    Predicate,
    Object,
    Datatype,
}

impl Role {
    /// Where a resource is introduced: a top-level subject, or a graph name
    /// (the block holds the graph's triples). Definition goes here.
    pub(crate) fn is_definition(self) -> bool {
        matches!(self, Role::Subject | Role::Graph)
    }

    /// Where a statement says something about the resource, a definition
    /// or not: not a use of it.
    pub(crate) fn is_subject(self) -> bool {
        matches!(self, Role::Subject | Role::About)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// `<http://...>`
    Iri,
    /// `prefix:local`; `prefix_len` is the byte length of `prefix` (before the colon).
    PName { prefix_len: u32 },
    /// The `a` keyword.
    A,
    /// The span is near the IRI, not its text: the XML tag of the triple it
    /// is in (RDF/XML), which may spell the IRI through a namespace or an
    /// entity, or not at all, or an OWL/XML value with an entity or
    /// character reference in it. Nothing slices the text at it or writes
    /// there.
    Anchor,
}

/// One occurrence of an IRI in the text.
#[derive(Clone, Debug, PartialEq)]
pub struct Ref {
    pub span: Span,
    pub iri: Iri,
    pub role: Role,
    pub form: Form,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PrefixDecl {
    pub name: String,
    pub iri: Iri,
    /// Whole directive including the trailing `.` if any.
    pub span: Span,
    pub name_span: Span,
    pub iri_span: Span,
}

/// A use of a prefix name (`ex` in `ex:a`), resolved or not.
#[derive(Clone, Debug, PartialEq)]
pub struct PrefixUse {
    /// The prefix name, without the colon.
    pub name: Iri,
    /// Span of the whole prefixed name.
    pub span: Span,
    pub resolved: bool,
}

/// A blank node, numbered per document. Labelled nodes (`_:b1`) and the
/// nodes the parser generates (`[ ]`, collections, reifiers) share one
/// numbering, so they never collide.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlankId(pub u32);

/// The base direction of a directional language-tagged string
/// (`"text"@ar--rtl`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Direction {
    Ltr,
    Rtl,
}

impl Direction {
    /// `ltr` or `rtl`, as written after `--`.
    pub(crate) fn parse(s: &str) -> Option<Direction> {
        match s {
            "ltr" => Some(Direction::Ltr),
            "rtl" => Some(Direction::Rtl),
            _ => None,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Direction::Ltr => "ltr",
            Direction::Rtl => "rtl",
        }
    }
}

impl std::fmt::Display for Direction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Node {
    Iri(Iri),
    Blank(BlankId),
    Literal {
        value: Box<str>,
        datatype: Iri,
        /// The bare language tag, lowercased (`en`, never `en--rtl`).
        lang: Option<Iri>,
        /// The base direction; only with a `lang` (`rdf:dirLangString`).
        dir: Option<Direction>,
    },
    Triple(Box<(Node, Iri, Node)>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Triple {
    pub s: Node,
    pub p: Iri,
    pub o: Node,
    /// The predicate as written (`a`, `ex:p`, `<...>`). Generated triples
    /// (`rdf:first`, `rdf:rest`, `rdf:reifies`) use the span of the item,
    /// triple or annotated object they come from.
    pub p_span: Span,
    /// The whole object term, including nested `[ ]`, `( )` and `<< >>`.
    pub o_span: Span,
    /// Index into [`Parsed::statements`]; the subject is that statement's.
    pub statement: u32,
    /// The TriG or N-Quads graph the triple is in; `None` is the default
    /// graph (and always the case in Turtle and N-Triples).
    pub graph: Option<GraphName>,
    /// A term was written as a prefixed name whose prefix is not declared.
    /// The term is kept as the name's own text (`nope:p`), which is not what
    /// the author meant, so the query and SHACL graph leave the triple out.
    pub unresolved: bool,
}

/// The name of a TriG or N-Quads graph: an IRI or a blank node. Kept apart from [`Node`]
/// because it is `Copy` and 8 bytes, and every triple carries one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GraphName {
    Iri(Iri),
    Blank(BlankId),
}

impl From<GraphName> for Node {
    fn from(g: GraphName) -> Node {
        match g {
            GraphName::Iri(i) => Node::Iri(i),
            GraphName::Blank(b) => Node::Blank(b),
        }
    }
}

/// A TriG graph block: `{ ... }`, `ex:g { ... }` or `GRAPH ex:g { ... }`.
#[derive(Clone, Debug, PartialEq)]
pub struct GraphBlock {
    /// From `GRAPH` or the name to the closing `}` (or the last token of an
    /// unclosed block).
    pub span: Span,
    /// `None` for a bare `{ ... }` (the default graph).
    pub name: Option<GraphName>,
    pub name_span: Option<Span>,
    /// The statements inside, as a range of [`Parsed::statements`].
    pub statements: std::ops::Range<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Statement {
    pub span: Span,
    /// The top-level subject, if it is an IRI.
    pub subject: Option<(Iri, Span)>,
    /// The graph label of an N-Quads line, and where it is written; `None`
    /// in the default graph and in the other syntaxes (TriG graphs are
    /// [`Parsed::graphs`]).
    pub graph: Option<(GraphName, Span)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SyntaxError {
    pub span: Span,
    /// Borrowed when the text is fixed, as most are.
    pub(crate) message: Cow<'static, str>,
    pub severity: Severity,
    /// The diagnostic code: `syntax` for Turtle and its relatives,
    /// `json-syntax` and `jsonld-context` for JSON-LD, `xml-syntax` and
    /// `rdfxml-syntax` for RDF/XML, `ofn-syntax` for OWL Functional syntax,
    /// `xml-syntax` and `owx-syntax` for OWL/XML, and `unsupported-syntax`
    /// for a text in an OWL syntax that is not read.
    pub code: &'static str,
}

impl SyntaxError {
    pub fn new(
        span: Span,
        message: impl Into<Cow<'static, str>>,
        severity: Severity,
        code: &'static str,
    ) -> SyntaxError {
        SyntaxError {
            span,
            message: message.into(),
            severity,
            code,
        }
    }

    /// What is wrong, as shown to the user.
    pub fn message(&self) -> &str {
        &self.message
    }
}

/// `s` as an error quotes it: at most 60 characters, then `…`. A name or
/// value quoted in many errors costs bytes linear in the text.
pub(crate) fn shown(s: &str) -> Cow<'_, str> {
    const MAX: usize = 60;
    match s.char_indices().nth(MAX) {
        None => Cow::Borrowed(s),
        Some((i, _)) => Cow::Owned(format!("{}…", &s[..i])),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parsed {
    pub syntax: Syntax,
    pub prefixes: Vec<PrefixDecl>,
    pub(crate) base: Option<String>,
    /// The base the parse started from (the document's URL), if any; `base`
    /// is the last `@base` directive.
    pub document_base: Option<String>,
    pub statements: Vec<Statement>,
    /// TriG graph blocks in text order (empty in the other syntaxes).
    pub graphs: Vec<GraphBlock>,
    pub refs: Vec<Ref>,
    pub prefix_uses: Vec<PrefixUse>,
    pub triples: Vec<Triple>,
    pub errors: Vec<SyntaxError>,
    pub comments: Vec<Span>,
    pub tokens: Vec<lexer::Token>,
}

impl Parsed {
    /// The statements around `span`, innermost first. JSON-LD statements
    /// nest as node objects do (sorted by start): every one that contains
    /// `span`. The other syntaxes' statements never overlap: the last one
    /// starting at or before `span`, which contains it when any does (an
    /// unfinished statement may end before it).
    pub(crate) fn statements_around(&self, span: Span) -> impl Iterator<Item = usize> + '_ {
        let st = &self.statements;
        let i = st.partition_point(|s| s.span.start <= span.start);
        let nested = self.syntax == Syntax::JsonLd;
        (0..i)
            .rev()
            .take(if nested { i } else { 1 })
            .filter(move |&j| !nested || span.end <= st[j].span.end)
    }

    /// The innermost statement around `span` (see
    /// [`Parsed::statements_around`]).
    pub(crate) fn statement_at(&self, span: Span) -> Option<usize> {
        self.statements_around(span).next()
    }
}

/// Prefixes visible before the first line of a document (from `prefixes.ttl`).
pub type PrefixMap = FxHashMap<String, String>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_owl_syntaxes_write_their_header_as_keywords() {
        let others = [
            Syntax::Turtle,
            Syntax::TriG,
            Syntax::NTriples,
            Syntax::NQuads,
            Syntax::JsonLd,
            Syntax::RdfXml,
        ];
        for syntax in others {
            assert!(!syntax.has_keyword_header(), "{syntax:?}");
        }
        assert!(Syntax::OwlFunctional.has_keyword_header());
        assert!(Syntax::OwlXml.has_keyword_header());
        // The import sync and the import diagnostics ask the method.
        let imports = include_str!("../imports/mod.rs");
        assert!(!imports.contains("Syntax::OwlFunctional"));
    }

    #[test]
    fn extensions_are_read_in_any_letter_case() {
        for (path, syntax) in [
            ("a/Data.TTL", Syntax::Turtle),
            ("x.Turtle", Syntax::Turtle),
            ("file:///w/G.TriG", Syntax::TriG),
            ("a.NT", Syntax::NTriples),
            ("a.Nq", Syntax::NQuads),
            ("C:\\w\\ctx.JSONLD", Syntax::JsonLd),
            ("file:///w/onto.ofn", Syntax::OwlFunctional),
            ("b/Onto.OFN", Syntax::OwlFunctional),
            ("file:///w/onto.owx", Syntax::OwlXml),
            ("b/Onto.OWX", Syntax::OwlXml),
        ] {
            assert_eq!(Syntax::from_extension(path), Some(syntax), "{path}");
        }
        assert_eq!(Syntax::from_extension("a.JSON"), None);
        assert_eq!(Syntax::from_language_id("ofn"), Some(Syntax::OwlFunctional));
        // A `.ofn` name is Functional whatever its text says.
        assert_eq!(
            Syntax::of(
                None,
                "file:///w/a.ofn",
                "@prefix ex: <http://example.org/> ."
            ),
            Syntax::OwlFunctional
        );
        assert_eq!(
            Syntax::of(Some("turtle"), "file:///w/a.ofn", ""),
            Syntax::OwlFunctional
        );
        assert_eq!(
            Syntax::of(Some("turtle"), "file:///W/DATA.NQ", ""),
            Syntax::NQuads
        );
        // A `.owx` name is OWL/XML whatever its text says, and is never
        // taken from its content.
        let rdf_xml = "<?xml version=\"1.0\"?>\n<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"/>";
        for uri in ["file:///w/onto.owx", "b/Onto.OWX"] {
            assert!(!Syntax::by_content(uri), "{uri}");
            for id in [None, Some("xml"), Some("turtle"), Some("")] {
                for text in ["", "@prefix ex: <http://example.org/> .", rdf_xml] {
                    assert_eq!(Syntax::of(id, uri, text), Syntax::OwlXml, "{uri} {id:?}");
                }
            }
            // A language id that names a syntax still wins.
            assert_eq!(Syntax::of(Some("ofn"), uri, ""), Syntax::OwlFunctional);
            assert_eq!(Syntax::of(Some("trig"), uri, ""), Syntax::TriG);
        }
    }

    #[test]
    fn an_owl_or_rdf_name_takes_its_syntax_from_its_content() {
        let xml = "<?xml version=\"1.0\"?>\n<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"/>";
        let functional = "Prefix(:=<http://example.org/>)\nOntology(<http://example.org/o>)\n";
        let functional_late = "# written by hand\n\n  Ontology (<http://example.org/o>\n)\n";
        // OWL/XML, after a BOM, an XML declaration or a DOCTYPE.
        let owl_xml = [
            "<?xml version=\"1.0\"?>\n<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\" ontologyIRI=\"http://example.org/o\"/>",
            "\u{feff}<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\" ontologyIRI=\"http://example.org/o\"/>",
            "\u{feff}<?xml version=\"1.0\"?>\n<!DOCTYPE Ontology [\n  <!ENTITY ex \"http://example.org/\">\n]>\n<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\" xml:base=\"http://example.org/o\" ontologyIRI=\"http://example.org/o\">\n  <Declaration><Class IRI=\"&ex;A\"/></Declaration>\n</Ontology>\n",
        ];
        // RDF/XML with a BOM and a DOCTYPE too.
        let xml_doctype = "\u{feff}<?xml version=\"1.0\"?>\n<!DOCTYPE rdf:RDF [\n  <!ENTITY ex \"http://example.org/\">\n]>\n<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"/>";
        // Manchester syntax, which is not read, stays RDF/XML: its frontend
        // names it (`unsupported-syntax`).
        let manchester = "Prefix: ex: <http://example.org/o#>\nOntology: <http://example.org/o>\n";
        let turtle = "@prefix ex: <http://example.org/> .\nex:a ex:b ex:c .\n";
        let json = "{\"@id\": \"http://example.org/a\"}";
        for uri in [
            "file:///w/onto.owl",
            "file:///w/DATA.RDF",
            "C:\\w\\x.Owl",
            "onto.owl",
        ] {
            assert!(Syntax::by_content(uri), "{uri}");
            assert_eq!(Syntax::from_extension(uri), None, "{uri}");
            for id in [
                None,
                Some("xml"),
                Some(""),
                Some("turtle"),
                Some("plaintext"),
            ] {
                assert_eq!(Syntax::of(id, uri, xml), Syntax::RdfXml, "{uri} {id:?}");
                assert_eq!(
                    Syntax::of(id, uri, xml_doctype),
                    Syntax::RdfXml,
                    "{uri} {id:?}"
                );
                for text in owl_xml {
                    assert_eq!(
                        Syntax::of(id, uri, text),
                        Syntax::OwlXml,
                        "{uri} {id:?} {text:?}"
                    );
                }
                for text in [functional, functional_late] {
                    assert_eq!(
                        Syntax::of(id, uri, text),
                        Syntax::OwlFunctional,
                        "{uri} {id:?} {text:?}"
                    );
                }
                assert_eq!(
                    Syntax::of(id, uri, manchester),
                    Syntax::RdfXml,
                    "{uri} {id:?}"
                );
                assert_eq!(Syntax::of(id, uri, turtle), Syntax::Turtle, "{uri} {id:?}");
                assert_eq!(Syntax::of(id, uri, json), Syntax::JsonLd, "{uri} {id:?}");
                // Nothing typed yet, or only white space, is RDF/XML, as
                // the name says.
                for blank in ["", " \n\t\r\n", "\u{feff}", "\u{feff}\n  "] {
                    assert_eq!(
                        Syntax::of(id, uri, blank),
                        Syntax::RdfXml,
                        "{uri} {id:?} {blank:?}"
                    );
                }
                // White space then Turtle, past the sniff's reach, is Turtle.
                let late = format!("{}{turtle}", " ".repeat(70 * 1024));
                assert_eq!(Syntax::of(id, uri, &late), Syntax::Turtle, "{uri} {id:?}");
            }
            // A language id that names a syntax wins over the content.
            assert_eq!(Syntax::of(Some("trig"), uri, xml), Syntax::TriG);
            assert_eq!(Syntax::of(Some("trig"), uri, owl_xml[0]), Syntax::TriG);
            assert_eq!(
                Syntax::of(Some("ofn"), uri, owl_xml[0]),
                Syntax::OwlFunctional
            );
        }
        // Any other name keeps the syntax its extension gives, whatever the
        // text: `.xml` is not taken, OWL/XML or not (`.owx` is OWL/XML by
        // name, `extensions_are_read_in_any_letter_case`).
        for uri in ["file:///w/a.ttl", "file:///w/a.xml", "untitled:1"] {
            assert!(!Syntax::by_content(uri), "{uri}");
            for text in [xml, owl_xml[0], owl_xml[2]] {
                assert_eq!(Syntax::of(None, uri, text), Syntax::Turtle, "{uri}");
            }
        }
        assert_eq!(Syntax::of(None, "file:///w/a.jsonld", xml), Syntax::JsonLd);
    }

    #[test]
    fn a_node_stays_small() {
        // Every triple holds two; the base direction fits beside the tag.
        assert!(std::mem::size_of::<Node>() <= 32);
    }
}
