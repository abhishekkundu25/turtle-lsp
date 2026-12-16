//! What the editor shows of a document: hover, document and workspace
//! symbols, folding ranges, the type hierarchy, semantic tokens, inlay hints
//! and code lenses. Two of them follow the client's settings: inlay hints
//! `inlayHints.labels`, and an RDF document's reference lenses
//! `codeLens.references`.
//!
//! A request on a URI the workspace has no document for answers `None`. The
//! type hierarchy is RDF only: a SPARQL document has no items.

use super::{Doc, Session};
use crate::analysis::Analysis;
use crate::features::{hierarchy, hover, inlay, lens, semantic, symbols};
use crate::sparql::features as sparql_features;
use crate::workspace::{SparqlFreshness, normalize_uri};
use lsp_types::{
    CodeLens, DocumentSymbol, FoldingRange, Hover, HoverContents, InlayHint, Location, Position,
    Range, SemanticTokens, SemanticTokensLegend, SymbolInformation, TypeHierarchyItem, Uri,
};
use std::sync::Arc;

impl Session<'_> {
    /// `textDocument/hover`; on an RDF document's resource, with reasoning
    /// on, what it infers of it, named with the document's prefixes and the
    /// project's. The server asks [`Session::hover_or_wait`].
    #[cfg(test)]
    pub(crate) fn hover(&mut self, uri: &str, pos: Position) -> Option<Hover> {
        self.hover_or_wait(uri, pos, crate::reasoning::HOVER_WAIT).0
    }

    /// [`Session::hover`], and when its proofs are still being searched
    /// for after `patience`, what ends when that search does: hovering
    /// again then has them.
    pub(crate) fn hover_or_wait(
        &mut self,
        uri: &str,
        pos: Position,
        patience: std::time::Duration,
    ) -> (Option<Hover>, Option<crossbeam_channel::Receiver<()>>) {
        let Some(doc) = self.doc(uri) else {
            return (None, None);
        };
        let reasoning = match (self.reasoning(), &doc) {
            (Some(shared), Doc::Rdf(a)) => Some((shared, self.ws.project_prefixes_for(&a.uri))),
            _ => None,
        };
        let k = self.ws.knowledge();
        let (mut hover, wait) = match doc {
            Doc::Rdf(a) => hover::hover_or_wait(&a, k, self.enc, pos, reasoning, patience),
            Doc::Sparql(q) => (sparql_features::hover(&q, k, self.enc, pos), None),
        };
        if let Some(Hover {
            contents: HoverContents::Markup(m),
            ..
        }) = &mut hover
            && self.plain_hover
        {
            super::plain::plain(m);
        }
        (hover, wait)
    }

    /// `textDocument/documentSymbol`, nested.
    pub(crate) fn document_symbols(&mut self, uri: &str) -> Option<Vec<DocumentSymbol>> {
        Some(match self.doc(uri)? {
            Doc::Rdf(a) => symbols::document_symbols(&a, self.enc),
            Doc::Sparql(q) => sparql_features::document_symbols(&q, self.enc),
        })
    }

    /// `textDocument/documentSymbol` for a client that takes them flat: the
    /// symbols of [`Session::document_symbols`] depth first, each located in
    /// `uri` (as the client spells it) and named in its parent's.
    pub(crate) fn flat_document_symbols(&mut self, uri: &Uri) -> Option<Vec<SymbolInformation>> {
        #[allow(deprecated)]
        fn walk(
            symbols: Vec<DocumentSymbol>,
            parent: Option<&str>,
            uri: &Uri,
            out: &mut Vec<SymbolInformation>,
        ) {
            for s in symbols {
                out.push(SymbolInformation {
                    name: s.name.clone(),
                    kind: s.kind,
                    tags: s.tags,
                    deprecated: None,
                    location: Location::new(uri.clone(), s.range),
                    container_name: parent.map(str::to_owned),
                });
                if let Some(children) = s.children {
                    walk(children, Some(&s.name), uri, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(self.document_symbols(uri.as_str())?, None, uri, &mut out);
        Some(out)
    }

    /// `workspace/symbol`: the workspace's terms that match `query`.
    pub(crate) fn workspace_symbols(&mut self, query: &str) -> Vec<SymbolInformation> {
        symbols::workspace_symbols(self.ws.knowledge(), self.enc, query)
    }

    /// `textDocument/foldingRange`.
    pub(crate) fn folding_ranges(&mut self, uri: &str) -> Option<Vec<FoldingRange>> {
        Some(match self.doc(uri)? {
            Doc::Rdf(a) => symbols::folding_ranges(&a),
            Doc::Sparql(q) => sparql_features::folding_ranges(&q),
        })
    }

    /// `textDocument/prepareTypeHierarchy`: the class or property at `pos`
    /// of an RDF document.
    pub(crate) fn prepare_type_hierarchy(
        &mut self,
        uri: &str,
        pos: Position,
    ) -> Option<Vec<TypeHierarchyItem>> {
        let Doc::Rdf(a) = self.doc(uri)? else {
            return None;
        };
        hierarchy::prepare(&a, self.ws.knowledge(), self.enc, pos)
    }

    /// `typeHierarchy/supertypes`, named with the prefixes of the document
    /// the item was asked from (its `data.uri`).
    pub(crate) fn supertypes(&mut self, item: &TypeHierarchyItem) -> Vec<TypeHierarchyItem> {
        let asking = self.asking(item);
        hierarchy::supertypes(item, self.ws.knowledge(), self.enc, asking.as_deref())
    }

    /// `typeHierarchy/subtypes`, named as [`Session::supertypes`] names them.
    pub(crate) fn subtypes(&mut self, item: &TypeHierarchyItem) -> Vec<TypeHierarchyItem> {
        let asking = self.asking(item);
        hierarchy::subtypes(item, self.ws.knowledge(), self.enc, asking.as_deref())
    }

    /// The RDF analysis of the document `item` was asked from.
    fn asking(&mut self, item: &TypeHierarchyItem) -> Option<Arc<Analysis>> {
        hierarchy::asking_uri(item).and_then(|u| self.ws.analysis(&normalize_uri(u)))
    }

    /// The legend of the tokens [`Session::semantic_tokens_full`] and
    /// [`Session::semantic_tokens_range`] give, for the server's
    /// capabilities.
    pub(crate) fn semantic_tokens_legend() -> SemanticTokensLegend {
        semantic::legend()
    }

    /// `textDocument/semanticTokens/full`.
    pub(crate) fn semantic_tokens_full(&mut self, uri: &str) -> Option<SemanticTokens> {
        let doc = self.doc(uri)?;
        let k = self.ws.knowledge();
        Some(match doc {
            Doc::Rdf(a) => semantic::full(&a, k, self.enc),
            Doc::Sparql(q) => sparql_features::semantic_tokens_full(&q, k, self.enc),
        })
    }

    /// `textDocument/semanticTokens/range`.
    pub(crate) fn semantic_tokens_range(
        &mut self,
        uri: &str,
        range: Range,
    ) -> Option<SemanticTokens> {
        let doc = self.doc(uri)?;
        let k = self.ws.knowledge();
        Some(match doc {
            Doc::Rdf(a) => semantic::range(&a, k, self.enc, range),
            Doc::Sparql(q) => sparql_features::semantic_tokens_range(&q, k, self.enc, range),
        })
    }

    /// `textDocument/inlayHint`: label hints in `range`, in the
    /// `inlayHints.labels` mode (none when it is `off`).
    pub(crate) fn inlay_hints(&mut self, uri: &str, range: Range) -> Option<Vec<InlayHint>> {
        let mode = self.settings.inlay_hint_labels;
        let doc = self.doc(uri)?;
        let k = self.ws.knowledge();
        Some(match doc {
            Doc::Rdf(a) => inlay::inlay_hints(&a, k, self.enc, range, mode),
            Doc::Sparql(q) => sparql_features::inlay_hints(&q, k, self.enc, range, mode),
        })
    }

    /// `textDocument/codeLens`: an RDF document's reference lenses,
    /// unresolved (none with `codeLens.references` off); a SPARQL query's
    /// "▶ Run query" lens, whatever that setting.
    pub(crate) fn code_lenses(&mut self, uri: &str) -> Option<Vec<CodeLens>> {
        Some(match self.doc(uri)? {
            Doc::Rdf(a) => lens::code_lenses(&a, self.enc, self.settings.code_lens_references),
            Doc::Sparql(q) => lens::query_lenses(&q, self.enc),
        })
    }

    /// `codeLens/resolve`: a reference lens with its count; any other lens
    /// as it is.
    pub(crate) fn resolve_code_lens(&mut self, lens: CodeLens) -> CodeLens {
        lens::resolve(lens, |iri| {
            self.term_references(iri, false, SparqlFreshness::Cached)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Encoding;
    use crate::settings::{InlayLabels, Settings};
    use crate::workspace::{Workspace, path_to_uri};
    use std::path::PathBuf;

    const PREFIXES: &str = "@prefix ex: <http://example.org/> .\n\
        @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n";

    /// A fresh folder below the temp dir (canonical), removed when dropped.
    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Dir {
            let d = std::env::temp_dir().join(format!(
                "turtle-lsp-ide-display-{name}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Dir(crate::workspace::real(&d))
        }

        /// Write `name` with `text`; its URI.
        fn write(&self, name: &str, text: &str) -> String {
            let path = self.0.join(name);
            std::fs::write(&path, text).unwrap();
            path_to_uri(&path).unwrap()
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A workspace over `dir` with `docs` (name, text) written and open;
    /// their URIs.
    fn workspace(dir: &Dir, docs: &[(&str, &str)]) -> (Workspace, Vec<String>) {
        let mut ws = Workspace::new(vec![dir.0.clone()], Default::default());
        ws.set_context_loader(Arc::new(crate::jsonld::loader::Bundled));
        let uris = docs
            .iter()
            .map(|(name, text)| {
                let uri = dir.write(name, text);
                ws.open_doc(uri.clone(), text.to_string(), 1);
                uri
            })
            .collect();
        (ws, uris)
    }

    /// The position `delta` characters into the last `needle` of `text`
    /// (ASCII: UTF-16 and UTF-8 agree).
    fn at(text: &str, needle: &str, delta: usize) -> Position {
        let i = text.rfind(needle).unwrap() + delta;
        let line = text[..i].matches('\n').count();
        let col = i - text[..i].rfind('\n').map_or(0, |n| n + 1);
        Position::new(line as u32, col as u32)
    }

    fn markdown(h: &Hover) -> &str {
        match &h.contents {
            lsp_types::HoverContents::Markup(m) => &m.value,
            other => panic!("not markdown: {other:?}"),
        }
    }

    fn everything() -> Range {
        Range::new(Position::new(0, 0), Position::new(100, 0))
    }

    #[test]
    fn hover_routes_to_the_rdf_or_the_sparql_implementation_by_document_kind() {
        let dir = Dir::new("hover");
        let ttl = format!("{PREFIXES}ex:a rdfs:label \"Alpha\" .\n");
        let rq = "PREFIX ex: <http://example.org/>\nSELECT ?s WHERE { ?s ex:p ex:a }\n";
        let (mut ws, uris) = workspace(&dir, &[("data.ttl", &ttl), ("q.rq", rq)]);
        let settings = Settings::default();
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);

        let rdf = s.hover(&uris[0], at(&ttl, "ex:a", 3)).unwrap();
        assert!(markdown(&rdf).contains("Alpha"), "{rdf:?}");
        assert_eq!(rdf.range.unwrap().start, at(&ttl, "ex:a", 0));

        // The SPARQL parse answers in the query's text, from what the
        // Turtle document says of the term.
        let sparql = s.hover(&uris[1], at(rq, "ex:a", 3)).unwrap();
        assert!(markdown(&sparql).contains("Alpha"), "{sparql:?}");
        assert_eq!(sparql.range.unwrap().start, at(rq, "ex:a", 0));
        // A `PREFIX` name shows its namespace.
        let prefix = s.hover(&uris[1], Position::new(0, 8)).unwrap();
        assert_eq!(markdown(&prefix), "**ex:** → `<http://example.org/>`");

        assert!(
            s.hover("file:///nowhere.ttl", Position::new(0, 0))
                .is_none()
        );
    }

    #[test]
    fn hover_on_a_resource_adds_its_inferred_types_with_their_proofs() {
        let dir = Dir::new("hover-inferred");
        let ttl = format!(
            "{PREFIXES}ex:Dog rdfs:subClassOf ex:Animal .\nex:rex a ex:Dog ; rdfs:label \"Rex\" .\n"
        );
        let (mut ws, uris) = workspace(&dir, &[("data.ttl", &ttl)]);
        let settings = Settings::default();
        let pos = at(&ttl, "ex:rex", 4);
        let today = markdown(
            &Session::new(&mut ws, Encoding::Utf16, &settings, false)
                .hover(&uris[0], pos)
                .unwrap(),
        )
        .to_string();
        assert!(!today.contains("Inferred"), "{today}");

        let shared = Arc::new(crate::reasoning::Shared::new(crate::worker::Spawn::Thread));
        let hover = |ws: &mut Workspace| hover_at(ws, &settings, &shared, &uris[0], pos);
        // No run has finished: today's hover.
        assert_eq!(hover(&mut ws), today);

        let docs = vec![(
            crate::knowledge::Source::Open,
            ws.analysis(&uris[0]).unwrap(),
        )];
        crate::reasoning::run_inline(
            &shared,
            &crate::reasoning::Job {
                generation: 1,
                docs,
                rules: crate::settings::Reasoning::Default,
                max_triples: 1000,
                enc: Encoding::Utf16,
                related: true,
                findings: false,
                project: Default::default(),
                cancel: Default::default(),
            },
        );
        shared.show(1);
        let md = hover(&mut ws);
        let link = |line: u32| format!("[data.ttl:{line}]({}#L{line})", uris[0]);
        assert_eq!(
            md,
            format!(
                "{today}\n\n**Inferred**\n\n\
                 - **ex:Animal** · _cax-sco_\n  \
                 - `ex:Dog rdfs:subClassOf ex:Animal` {}\n  \
                 - `ex:rex a ex:Dog` {}",
                link(3),
                link(4)
            )
        );
        // The asserted type is not listed again; a class has nothing inferred.
        assert!(!md.contains("**ex:Dog**"), "{md}");
        let class = hover_at(
            &mut ws,
            &settings,
            &shared,
            &uris[0],
            at(&ttl, "ex:Animal", 4),
        );
        assert!(!class.contains("Inferred"), "{class}");
    }

    /// A type no triple of a document gives (an axiom of the rules) is
    /// named on one line, without its proof.
    #[test]
    fn hover_folds_the_types_of_the_built_in_vocabulary_into_one_line() {
        let dir = Dir::new("hover-built-in");
        let ttl = format!(
            "{PREFIXES}@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .\n\
             ex:Dog rdfs:subClassOf ex:Animal .\nex:rex a ex:Dog ;\n  ex:age \"3\"^^xsd:integer .\n"
        );
        let (mut ws, uris) = workspace(&dir, &[("data.ttl", &ttl)]);
        let settings = Settings::default();
        let shared = Arc::new(crate::reasoning::Shared::new(crate::worker::Spawn::Thread));
        let docs = vec![(
            crate::knowledge::Source::Open,
            ws.analysis(&uris[0]).unwrap(),
        )];
        crate::reasoning::run_inline(
            &shared,
            &crate::reasoning::Job {
                generation: 1,
                docs,
                rules: crate::settings::Reasoning::Complete,
                max_triples: 1000,
                enc: Encoding::Utf16,
                related: true,
                findings: false,
                project: Default::default(),
                cancel: Default::default(),
            },
        );
        shared.show(1);
        let integer = hover_at(
            &mut ws,
            &settings,
            &shared,
            &uris[0],
            at(&ttl, "xsd:integer", 5),
        );
        let section = &integer[integer.find("\n\n**Inferred**").expect(&integer)..];
        assert_eq!(
            section,
            "\n\n**Inferred**\n\n- _From the built-in vocabulary:_ rdfs:Datatype"
        );
        let rex = hover_at(&mut ws, &settings, &shared, &uris[0], at(&ttl, "ex:rex", 4));
        assert!(rex.contains("- **ex:Animal** · _cax-sco_\n"), "{rex}");
        assert!(rex.contains("`ex:rex a ex:Dog`"), "{rex}");
    }

    /// In every RDF syntax, the proofs under an instance of `ex:C`
    /// (`ex:C ⊑ ex:B ⊑ ex:A`, axioms in another file) name IRIs with the
    /// document's prefixes, else the project's, else `<iri>`; the closest
    /// type comes first; and no base triple is written twice.
    #[test]
    fn hover_names_inferred_types_short_closest_first_and_each_step_once_in_every_syntax() {
        const NT_TYPE: &str = "<http://www.w3.org/1999/02/22-rdf-syntax-ns#type>";
        let nt = format!("<http://example.org/x> {NT_TYPE} <http://example.org/C> .\n");
        let nq = format!(
            "<http://example.org/x> {NT_TYPE} <http://example.org/C> <http://example.org/g> .\n"
        );
        let jsonld = "{\n  \"@context\": { \"ex\": \"http://example.org/\" },\n  \
                      \"@id\": \"ex:x\",\n  \"@type\": \"ex:C\"\n}\n";
        // (file, text, the instance's local name, has a prefix for ex:, a
        // prefixes.ttl next to it).
        let cases: [(&str, &str, &str, bool, bool); 6] = [
            (
                "data.ttl",
                "@prefix ex: <http://example.org/> .\nex:x a ex:C .\n",
                "x a ex:C",
                true,
                false,
            ),
            (
                "data.trig",
                "PREFIX ex: <http://example.org/>\nex:g {\n  ex:x a ex:C .\n}\n",
                "x a ex:C",
                true,
                false,
            ),
            ("data.nt", &nt, "x> <", false, false),
            ("data.nq", &nq, "x> <", false, false),
            ("data.jsonld", jsonld, "x\",", true, false),
            ("data.nt", &nt, "x> <", true, true),
        ];
        let onto = format!("{PREFIXES}ex:C rdfs:subClassOf ex:B .\nex:B rdfs:subClassOf ex:A .\n");
        for (file, text, needle, prefixed, prefix_file) in cases {
            let dir = Dir::new(&format!(
                "syntaxes-{}-{prefix_file}",
                file.replace('.', "-")
            ));
            let mut docs = vec![(file, text), ("onto.ttl", onto.as_str())];
            if prefix_file {
                docs.push(("prefixes.ttl", "@prefix ex: <http://example.org/> .\n"));
            }
            let (mut ws, uris) = workspace(&dir, &docs);
            let shared = Arc::new(crate::reasoning::Shared::new(crate::worker::Spawn::Thread));
            let docs = ws
                .knowledge()
                .docs()
                .map(|(_, s, a)| (s, a.clone()))
                .collect();
            crate::reasoning::run_inline(
                &shared,
                &crate::reasoning::Job {
                    generation: 1,
                    docs,
                    rules: crate::settings::Reasoning::Default,
                    max_triples: 1000,
                    enc: Encoding::Utf16,
                    related: true,
                    findings: false,
                    project: Default::default(),
                    cancel: Default::default(),
                },
            );
            shared.show(1);
            let settings = Settings::default();
            let md = hover_at(&mut ws, &settings, &shared, &uris[0], at(text, needle, 0));
            let section = &md[md
                .find("\n\n**Inferred**")
                .unwrap_or_else(|| panic!("{file}: {md}"))..];
            let (b, a, c_b) = if prefixed {
                ("**ex:B**", "**ex:A**", "`ex:C rdfs:subClassOf ex:B`")
            } else {
                (
                    "**<http://example.org/B>**",
                    "**<http://example.org/A>**",
                    "`<http://example.org/C> rdfs:subClassOf <http://example.org/B>`",
                )
            };
            if prefixed {
                assert!(!section.contains("<http"), "{file}: {section}");
            }
            // The closest type first.
            let (at_b, at_a) = (section.find(b), section.find(a));
            assert!(
                at_b.is_some() && at_a.is_some() && at_b < at_a,
                "{file}: {section}"
            );
            // Written once with its link; a later proof refers to it.
            assert_eq!(
                section.matches(&format!("{c_b} [")).count(),
                1,
                "{file}: {section}"
            );
            // Each base triple once: its link, and its text with it.
            let links: Vec<&str> = section
                .split("](")
                .skip(1)
                .map(|s| &s[..s.find(')').unwrap()])
                .collect();
            let mut unique = links.clone();
            unique.sort();
            unique.dedup();
            assert_eq!(links.len(), 3, "{file}: {section}");
            assert_eq!(unique.len(), 3, "{file}: {section}");
            assert!(section.contains(" (above)"), "{file}: {section}");
        }
    }

    fn hover_at(
        ws: &mut Workspace,
        settings: &Settings,
        shared: &Arc<crate::reasoning::Shared>,
        uri: &str,
        pos: Position,
    ) -> String {
        let mut s = Session::new(ws, Encoding::Utf16, settings, false).with_reasoning(Some(shared));
        markdown(&s.hover(uri, pos).unwrap()).to_string()
    }

    /// A Turtle file that uses the terms of an ontology in OWL Functional
    /// syntax (a `.owl` file): they are known (no `unknown-term` or
    /// `undescribed-term`, which a term no file describes gets), hover
    /// shows their labels, definition leads to their declarations, the
    /// Functional file's uses are among the references, and reasoning
    /// reads its axioms (the superclass of a `SubClassOf`).
    #[test]
    fn a_functional_ontology_serves_the_turtle_files_that_use_it() {
        let onto = "Prefix(ex:=<http://example.org/>)\nPrefix(rdfs:=<http://www.w3.org/2000/01/rdf-schema#>)\nOntology(<http://example.org/onto>\nDeclaration(Class(ex:Widget))\nDeclaration(Class(ex:Gadget))\nDeclaration(Class(ex:Part))\nDeclaration(ObjectProperty(ex:hasPart))\nAnnotationAssertion(rdfs:label ex:Widget \"Widget\"@en)\nSubClassOf(ex:Gadget ex:Widget)\nSubClassOf(ex:Widget ObjectSomeValuesFrom(ex:hasPart ex:Part))\n)\n";
        an_ontology_serves_the_turtle_files_that_use_it(
            "functional",
            onto,
            "Widget \"",
            "ex:Gadget))",
            "ex:Gadget ex:Widget",
        );
    }

    /// The same, with the same ontology written as OWL/XML in a `.owl`
    /// file.
    #[test]
    fn an_owl_xml_ontology_serves_the_turtle_files_that_use_it() {
        let onto = r#"<?xml version="1.0"?>
            <Ontology xmlns="http://www.w3.org/2002/07/owl#" ontologyIRI="http://example.org/onto">
            <Prefix name="ex" IRI="http://example.org/"/>
            <Prefix name="rdfs" IRI="http://www.w3.org/2000/01/rdf-schema#"/>
            <Declaration><Class abbreviatedIRI="ex:Widget"/></Declaration>
            <Declaration><Class abbreviatedIRI="ex:Gadget"/></Declaration>
            <Declaration><Class abbreviatedIRI="ex:Part"/></Declaration>
            <Declaration><ObjectProperty abbreviatedIRI="ex:hasPart"/></Declaration>
            <AnnotationAssertion><AnnotationProperty abbreviatedIRI="rdfs:label"/><AbbreviatedIRI>ex:Widget</AbbreviatedIRI><Literal xml:lang="en">Widget</Literal></AnnotationAssertion>
            <SubClassOf><Class abbreviatedIRI="ex:Gadget"/><Class abbreviatedIRI="ex:Widget"/></SubClassOf>
            <SubClassOf><Class abbreviatedIRI="ex:Widget"/><ObjectSomeValuesFrom><ObjectProperty abbreviatedIRI="ex:hasPart"/><Class abbreviatedIRI="ex:Part"/></ObjectSomeValuesFrom></SubClassOf>
            </Ontology>
        "#;
        an_ontology_serves_the_turtle_files_that_use_it(
            "owl-xml",
            onto,
            "Widget</AbbreviatedIRI>",
            r#"ex:Gadget"/></Declaration>"#,
            r#"ex:Gadget"/><Class abbreviatedIRI="ex:Widget"/></SubClassOf>"#,
        );
    }

    /// The checks of the two tests above, over `onto` in `onto.owl` of the
    /// folder `name`: the label of `ex:Widget` is hovered at the last
    /// `label_subject`, `ex:Gadget` is declared at the last `declaration`
    /// and used at the last `use_` (each needle starts with the term).
    fn an_ontology_serves_the_turtle_files_that_use_it(
        name: &str,
        onto: &str,
        label_subject: &str,
        declaration: &str,
        use_: &str,
    ) {
        let dir = Dir::new(name);
        let data = format!(
            "{PREFIXES}ex:w1 a ex:Gadget ;\n  ex:hasPart ex:p1 .\nex:p1 a ex:Part .\nex:w2 a ex:Gizmo .\n"
        );
        let (mut ws, uris) = workspace(&dir, &[("data.ttl", &data), ("onto.owl", onto)]);
        let (ttl, owl) = (&uris[0], &uris[1]);
        let settings = Settings::default();
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
        // Known: only the term no file describes is reported so.
        let inputs = crate::diagnose::DiagnosticInputs::new(&settings);
        let d = s.diagnostics(ttl, &inputs).unwrap();
        let nowhere: Vec<_> = d
            .iter()
            .filter(|d| {
                matches!(&d.code, Some(lsp_types::NumberOrString::String(c)) if c == "unknown-term" || c == "undescribed-term")
            })
            .map(|d| d.range.start)
            .collect();
        assert_eq!(nowhere, [at(&data, "ex:Gizmo", 0)], "{d:?}");
        // The label, from the Functional file.
        let h = s.hover(ttl, at(&data, "Gadget", 0)).unwrap();
        assert!(markdown(&h).contains("Gadget"), "{}", markdown(&h));
        let h = s.hover(owl, at(onto, label_subject, 0)).unwrap();
        assert!(markdown(&h).contains("Widget"), "{}", markdown(&h));
        // Definition: the declaration in the Functional file.
        let defs = s.definition(ttl, at(&data, "Gadget", 0)).unwrap();
        let shown: Vec<_> = defs
            .iter()
            .map(|l| (l.uri.as_str(), l.range.start))
            .collect();
        assert_eq!(shown, [(owl.as_str(), at(onto, declaration, 0))]);
        // References: the Turtle use and the Functional ones.
        let refs = s.references(ttl, at(&data, "Gadget", 0), false).unwrap();
        let mut shown: Vec<_> = refs
            .iter()
            .map(|l| (l.uri.as_str(), l.range.start))
            .collect();
        shown.sort();
        let mut want = vec![
            (ttl.as_str(), at(&data, "ex:Gadget", 0)),
            (owl.as_str(), at(onto, use_, 0)),
        ];
        want.sort();
        assert_eq!(shown, want);
        // The outline: one entry per term, at its declaration.
        let names: Vec<_> = s
            .document_symbols(owl)
            .unwrap()
            .into_iter()
            .map(|d| d.name)
            .collect();
        assert_eq!(
            names,
            [
                "prefixes",
                "ex:onto",
                "ex:Widget",
                "ex:Gadget",
                "ex:Part",
                "ex:hasPart"
            ]
        );
        // Reasoning: ex:w1 is a Widget by the Functional SubClassOf.
        let shared = Arc::new(crate::reasoning::Shared::new(crate::worker::Spawn::Thread));
        let docs = ws
            .knowledge()
            .docs()
            .map(|(_, s, a)| (s, a.clone()))
            .collect();
        crate::reasoning::run_inline(
            &shared,
            &crate::reasoning::Job {
                generation: 1,
                docs,
                rules: crate::settings::Reasoning::Default,
                max_triples: 1000,
                enc: Encoding::Utf16,
                related: true,
                findings: false,
                project: Default::default(),
                cancel: Default::default(),
            },
        );
        shared.show(1);
        let md = hover_at(&mut ws, &settings, &shared, ttl, at(&data, "w1", 0));
        let section = &md[md
            .find("\n\n**Inferred**")
            .unwrap_or_else(|| panic!("{md}"))..];
        assert!(section.contains("**ex:Widget**"), "{section}");
        assert!(
            section.contains("`ex:Gadget rdfs:subClassOf ex:Widget` ["),
            "{section}"
        );
    }

    #[test]
    fn inlay_hints_follow_the_labels_setting() {
        let dir = Dir::new("inlay");
        let ttl = format!("{PREFIXES}ex:P1234 rdfs:label \"pump pressure\" .\nex:a ex:P1234 1 .\n");
        let (mut ws, uris) = workspace(&dir, &[("data.ttl", &ttl)]);

        let settings = Settings::default();
        assert_eq!(settings.inlay_hint_labels, InlayLabels::Opaque);
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
        let hints = s.inlay_hints(&uris[0], everything()).unwrap();
        assert!(!hints.is_empty());
        assert!(
            hints.iter().all(|h| h.position.line >= 2),
            "only after the opaque name: {hints:?}"
        );

        let off = Settings {
            inlay_hint_labels: InlayLabels::Off,
            ..Settings::default()
        };
        let mut s = Session::new(&mut ws, Encoding::Utf16, &off, false);
        assert_eq!(
            s.inlay_hints(&uris[0], everything()).map(|h| h.len()),
            Some(0)
        );
    }

    #[test]
    fn code_lenses_count_references_in_turtle_and_run_a_query_file() {
        let dir = Dir::new("lens");
        let ttl = format!("{PREFIXES}ex:a rdfs:label \"A\" .\nex:b rdfs:seeAlso ex:a .\n");
        let rq = "PREFIX ex: <http://example.org/>\nSELECT ?s WHERE { ?s ex:p ex:a }\n";
        let (mut ws, uris) = workspace(&dir, &[("data.ttl", &ttl), ("q.rq", rq)]);

        let settings = Settings::default();
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
        let lenses = s.code_lenses(&uris[0]).unwrap();
        assert_eq!(lenses.len(), 2, "one per subject: {lenses:?}");
        assert!(
            lenses
                .iter()
                .all(|l| l.command.is_none() && l.data.is_some())
        );
        let first = s.resolve_code_lens(lenses[0].clone());
        assert_eq!(first.command.unwrap().title, "2 references");

        let run = s.code_lenses(&uris[1]).unwrap();
        assert_eq!(run.len(), 1, "{run:?}");
        let title = &run[0].command.as_ref().unwrap().title;
        assert_eq!(title, crate::extensions::run_query::RUN_QUERY_TITLE);
        assert_eq!(run[0].range.start, at(rq, "SELECT", 0));
        // A resolved lens comes back as it is.
        assert_eq!(s.resolve_code_lens(run[0].clone()), run[0]);

        let off = Settings {
            code_lens_references: false,
            ..Settings::default()
        };
        let mut s = Session::new(&mut ws, Encoding::Utf16, &off, false);
        assert_eq!(s.code_lenses(&uris[0]), Some(vec![]));
        assert_eq!(s.code_lenses(&uris[1]).unwrap().len(), 1);
    }

    /// Issue #46: the lens lists what Find References lists without the
    /// declarations, the uses in closed query and update files included.
    #[test]
    fn a_reference_lens_counts_the_uses_in_sparql_files() {
        let dir = Dir::new("lens-sparql");
        let ttl = format!("{PREFIXES}ex:acme a ex:Org .\nex:a ex:worksFor ex:acme .\n");
        let (mut ws, uris) = workspace(&dir, &[("data.ttl", &ttl)]);
        let rq = dir.write(
            "q.rq",
            "PREFIX ex: <http://example.org/>\nSELECT ?p WHERE { ?p ex:worksFor ex:acme }\n",
        );
        let ru = dir.write(
            "u.ru",
            "PREFIX ex: <http://example.org/>\nINSERT DATA { ex:b ex:worksFor ex:acme }\n",
        );
        let by_uri = |mut l: Vec<lsp_types::Location>| {
            l.sort_by(|a, b| a.uri.as_str().cmp(b.uri.as_str()));
            l
        };

        let settings = Settings::default();
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
        let found = by_uri(
            s.references(&uris[0], at(&ttl, "ex:acme a", 4), false)
                .unwrap(),
        );
        let files: Vec<&str> = found.iter().map(|l| l.uri.as_str()).collect();
        assert_eq!(files, [uris[0].as_str(), rq.as_str(), ru.as_str()]);

        let lens = s.code_lenses(&uris[0]).unwrap().remove(0);
        let command = s.resolve_code_lens(lens).command.unwrap();
        let listed = by_uri(serde_json::from_value(command.arguments.unwrap()[2].clone()).unwrap());
        assert_eq!(listed, found, "the lens lists what Find References finds");
        assert_eq!(command.title, "3 references");
    }

    /// A8-14: 100 lens resolves check the SPARQL files once, with and
    /// without a watcher; a new query file shows after the watcher's event,
    /// or after the interval when no one watches.
    #[test]
    fn resolving_many_lenses_checks_the_sparql_files_once() {
        use crate::workspace::SPARQL_REFRESHES;
        let refreshes = || SPARQL_REFRESHES.with(|c| c.get());
        for rescan in [false, true] {
            let dir = Dir::new(if rescan {
                "lens-many-poll"
            } else {
                "lens-many"
            });
            let ttl = format!("{PREFIXES}ex:acme a ex:Org .\n");
            let (mut ws, uris) = workspace(&dir, &[("data.ttl", &ttl)]);
            ws.set_rescan_sparql(rescan);
            dir.write(
                "q.rq",
                "PREFIX ex: <http://example.org/>\nSELECT ?p WHERE { ?p a ex:acme }\n",
            );
            let settings = Settings::default();
            let before = refreshes();
            let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
            let lens = s.code_lenses(&uris[0]).unwrap().remove(0);
            for _ in 0..100 {
                let n = s.resolve_code_lens(lens.clone()).command.unwrap().title;
                assert_eq!(n, "1 reference");
            }
            assert_eq!(refreshes() - before, 1, "rescan {rescan}");

            // A file created now.
            let new = dir.write(
                "p.rq",
                "PREFIX ex: <http://example.org/>\nSELECT ?p WHERE { ?p a ex:acme }\n",
            );
            let title = |s: &mut Session| s.resolve_code_lens(lens.clone()).command.unwrap().title;
            assert_eq!(title(&mut s), "1 reference", "not yet: rescan {rescan}");
            if rescan {
                ws.expire_sparql_check();
            } else {
                ws.sparql_files_changed(&[crate::workspace::uri_to_path(&new).unwrap()]);
            }
            let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
            assert_eq!(title(&mut s), "2 references", "after: rescan {rescan}");
        }
    }

    /// A file name with `[`, `]`, `^` or `|` had a URI the protocol's parser
    /// refuses, and resolving a lens whose term the file uses panicked.
    #[test]
    fn a_reference_lens_lists_a_file_whose_name_a_uri_must_escape() {
        let dir = Dir::new("lens-escaped");
        let ttl = format!("{PREFIXES}ex:a rdfs:label \"A\" .\n");
        let user = format!("{PREFIXES}ex:b rdfs:seeAlso ex:a .\n");
        let (mut ws, uris) = workspace(&dir, &[("data.ttl", &ttl)]);
        let on_disk = dir.0.join("notes [draft]^2.ttl");
        std::fs::write(&on_disk, &user).unwrap();
        assert!(ws.reindex_disk_file(&on_disk));
        // An open one, under the URI VS Code sends for it.
        let folder = path_to_uri(&dir.0).unwrap();
        let open = format!("{folder}/open%20%5B1%5D.ttl");
        std::fs::write(dir.0.join("open [1].ttl"), &user).unwrap();
        let open = crate::workspace::normalize_uri(&open);
        ws.open_doc(open.clone(), user.clone(), 1);

        let settings = Settings::default();
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
        let lens = s.code_lenses(&uris[0]).unwrap().remove(0);
        let command = s.resolve_code_lens(lens).command.unwrap();
        assert_eq!(command.title, "2 references");
        let listed: Vec<lsp_types::Location> =
            serde_json::from_value(command.arguments.unwrap()[2].clone()).unwrap();
        let mut files: Vec<&str> = listed.iter().map(|l| l.uri.as_str()).collect();
        files.sort_unstable();
        assert_eq!(
            files,
            [
                format!("{folder}/notes%20%5Bdraft%5D%5E2.ttl"),
                format!("{folder}/open%20%5B1%5D.ttl"),
            ]
        );
        // Its own lens resolves too.
        let own = s.code_lenses(&open).unwrap().remove(0);
        assert_eq!(
            s.resolve_code_lens(own).command.unwrap().title,
            "0 references"
        );
    }

    #[test]
    fn supertypes_are_named_with_the_prefixes_of_the_asking_document() {
        let dir = Dir::new("supertypes");
        let a = "@prefix my: <http://example.org/> .\n\
            @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
            my:B rdfs:subClassOf my:A .\n";
        let b = "@prefix ex: <http://example.org/> .\nex:x a ex:B .\n";
        let (mut ws, uris) = workspace(&dir, &[("a.ttl", a), ("b.ttl", b)]);
        let settings = Settings::default();
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);

        let names = |items: Vec<TypeHierarchyItem>| -> Vec<String> {
            items.into_iter().map(|i| i.name).collect()
        };
        let mut item = s
            .prepare_type_hierarchy(&uris[1], at(b, "ex:B", 3))
            .unwrap()
            .remove(0);
        assert_eq!(item.name, "ex:B");
        assert_eq!(names(s.supertypes(&item)), ["ex:A"]);

        item.data.as_mut().unwrap()["uri"] = uris[0].clone().into();
        assert_eq!(names(s.supertypes(&item)), ["my:A"]);
        assert_eq!(names(s.subtypes(&item)), Vec::<String>::new());

        item.data.as_mut().unwrap()["uri"] = serde_json::Value::Null;
        assert_eq!(names(s.supertypes(&item)), ["<http://example.org/A>"]);
    }

    #[test]
    fn the_type_hierarchy_has_no_items_in_a_query() {
        let dir = Dir::new("hierarchy-rq");
        let rq = "PREFIX rdfs: <http://www.w3.org/2000/01/rdf-schema#>\n\
            SELECT ?c WHERE { ?c a rdfs:Class }\n";
        let (mut ws, uris) = workspace(&dir, &[("q.rq", rq)]);
        let settings = Settings::default();
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
        assert!(
            s.prepare_type_hierarchy(&uris[0], at(rq, "rdfs:Class", 6))
                .is_none()
        );
    }

    #[test]
    fn display_requests_answer_none_for_an_unknown_document() {
        let dir = Dir::new("unknown");
        let (mut ws, _) = workspace(&dir, &[]);
        let settings = Settings::default();
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
        let uri = "file:///nowhere.ttl";
        assert!(s.document_symbols(uri).is_none());
        assert!(s.folding_ranges(uri).is_none());
        assert!(s.semantic_tokens_full(uri).is_none());
        assert!(s.semantic_tokens_range(uri, everything()).is_none());
        assert!(s.inlay_hints(uri, everything()).is_none());
        assert!(s.code_lenses(uri).is_none());
    }
}
