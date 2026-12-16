//! Navigation and rename: definition, type definition, implementations,
//! references, document highlights, prepare rename and rename. Two requests
//! cross from RDF documents into SPARQL ones: references on an RDF term add
//! its uses in the workspace's SPARQL documents ([`Session::term_references`],
//! which the reference lenses count too), and renaming an RDF term
//! renames it there too. A SPARQL document reads the others only when the
//! cursor is on a term; variables and prefixes stay within the document.
//! Every rename leaves through one check (`Session::verify`): the documents
//! it edits, and those that read a prefix or a context through one of them,
//! must say after it what they said before, with the new name for the old.
//!
//! Prepare rename has one convention for both kinds: `Err` refuses with its
//! message, `Ok(None)` is nothing to rename.

use super::{Doc, Session};
use crate::analysis::{Analysis, Encoding, SparqlAnalysis};
use crate::features::navigation;
use crate::features::prefixes::uses_of;
use crate::knowledge::Source;
use crate::rdfxml::rename::Effect;
use crate::sparql::features as sparql_features;
use crate::syntax::{Iri, PrefixMap, Syntax};
use crate::workspace::{
    PREFIX_FILE, SparqlFreshness, file_key, find_prefix_file, is_view, normalize_uri, path_to_uri,
    uri_to_path,
};
use lsp_types::{
    AnnotatedTextEdit, ChangeAnnotation, ChangeAnnotationIdentifier, DocumentChanges,
    DocumentHighlight, Location, OneOf, OptionalVersionedTextDocumentIdentifier, Position,
    PrepareRenameResponse, TextDocumentEdit, TextEdit, Uri, WorkspaceEdit,
};
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// The change annotation of a rename's edits in RDF/XML documents.
pub(crate) const RDFXML_ANNOTATION: &str = "turtle-rdfxml";

impl Session<'_> {
    /// `textDocument/definition`; `None` when there is no document at `uri`.
    pub(crate) fn definition(&mut self, uri: &str, pos: Position) -> Option<Vec<Location>> {
        let (u, doc) = self.find(uri)?;
        let prefix_file = self.prefix_file_for(&u);
        let k = self.ws.knowledge();
        Some(match doc {
            Doc::Rdf(a) => navigation::definition(&a, k, self.enc, pos, prefix_file),
            Doc::Sparql(q) => sparql_features::definition(&q, k, self.enc, pos, prefix_file),
        })
    }

    /// `textDocument/typeDefinition`: none in a SPARQL document.
    pub(crate) fn type_definition(&mut self, uri: &str, pos: Position) -> Option<Vec<Location>> {
        Some(match self.doc(uri)? {
            Doc::Rdf(a) => navigation::type_definition(&a, self.ws.knowledge(), self.enc, pos),
            Doc::Sparql(_) => Vec::new(),
        })
    }

    /// `textDocument/implementation`: none in a SPARQL document.
    pub(crate) fn implementations(&mut self, uri: &str, pos: Position) -> Option<Vec<Location>> {
        Some(match self.doc(uri)? {
            Doc::Rdf(a) => navigation::implementations(&a, self.ws.knowledge(), self.enc, pos),
            Doc::Sparql(_) => Vec::new(),
        })
    }

    /// `textDocument/references`. An RDF term's references include its uses
    /// in the workspace's SPARQL documents, open or not.
    pub(crate) fn references(
        &mut self,
        uri: &str,
        pos: Position,
        include_declaration: bool,
    ) -> Option<Vec<Location>> {
        let enc = self.enc;
        let (u, doc) = self.find(uri)?;
        Some(match doc {
            Doc::Rdf(a) => {
                if let Some(offset) = a.offset(enc, pos)
                    && let Some(locs) = self.prefix_references(&u, &a, offset, include_declaration)
                {
                    return Some(locs);
                }
                let k = self.ws.knowledge();
                let mut locs = navigation::references(&a, k, enc, pos, include_declaration);
                if let Some((_, iri)) = rdf_term_at(&a, enc, pos) {
                    locs.extend(self.sparql_term_references(&iri, include_declaration));
                }
                locs
            }
            Doc::Sparql(q) => {
                // A prefix a prefixes.ttl declares: as at that declaration.
                if let Some(pf) = self.prefix_file_for(&u)
                    && let Some(name) = sparql_features::external_prefix_at(&q, enc, pos)
                    && let Some(decl) = crate::features::prefixes::effective(&pf, &name)
                {
                    let (pf_uri, at) = (pf.uri.clone(), decl.name_span.start);
                    return self.prefix_references(&pf_uri, &pf, at, include_declaration);
                }
                let others = self.sparql_others(&q, pos);
                let k = self.ws.knowledge();
                sparql_features::references(&q, k, enc, pos, include_declaration, &others)
            }
        })
    }

    /// The references of the prefix at `offset` of RDF document `u` (`a`),
    /// by its binding there: when a prefixes.ttl declares it, in every
    /// document and query that takes it from there
    /// ([`navigation::prefix_references`]). `None` when no prefix is there.
    fn prefix_references(
        &mut self,
        u: &str,
        a: &Analysis,
        offset: u32,
        include_declaration: bool,
    ) -> Option<Vec<Location>> {
        navigation::target_at(a, offset)
            .filter(|(t, _)| matches!(t, navigation::Target::Prefix(_)))?;
        let enc = self.enc;
        let file = self.prefix_file_for(u);
        let mut files = PrefixFiles::new(self.ws.roots());
        let k = self.ws.knowledge();
        let (mut locs, source) = navigation::prefix_references(
            a,
            k,
            enc,
            offset,
            include_declaration,
            file.as_deref(),
            &mut |uri| files.of(uri),
        );
        let source = source.and_then(|s| uri_to_path(&s.uri));
        if let (Some(source), Some((navigation::Target::Prefix(name), _))) =
            (source, navigation::target_at(a, offset))
        {
            let mut docs = self.ws.sparql_documents();
            docs.retain(|q| files.of(&q.uri).as_ref() == Some(&source));
            locs.extend(sparql_features::external_prefix_uses(&docs, &name, enc));
        }
        Some(locs)
    }

    /// Where the workspace uses RDF term `iri`: its references in the RDF
    /// documents (imports left out), then in the SPARQL documents, open or
    /// not; its descriptions too with `include_declaration`. Find References
    /// on the term and its reference lens both list this. `freshness` is how
    /// current the SPARQL files must be.
    pub(crate) fn term_references(
        &mut self,
        iri: &str,
        include_declaration: bool,
        freshness: SparqlFreshness,
    ) -> Vec<Location> {
        let k = self.ws.knowledge();
        let mut locs = navigation::term_references(k, self.enc, iri, include_declaration);
        let docs = self.ws.sparql_documents_as(freshness);
        locs.extend(sparql_features::term_references(
            iri,
            include_declaration,
            &docs,
            self.enc,
        ));
        locs
    }

    /// The uses of RDF term `iri` in the workspace's SPARQL documents.
    fn sparql_term_references(&mut self, iri: &str, include_declaration: bool) -> Vec<Location> {
        let docs = self.ws.sparql_documents();
        sparql_features::term_references(iri, include_declaration, &docs, self.enc)
    }

    /// `textDocument/documentHighlight`.
    pub(crate) fn highlights(
        &mut self,
        uri: &str,
        pos: Position,
    ) -> Option<Vec<DocumentHighlight>> {
        Some(match self.doc(uri)? {
            Doc::Rdf(a) => navigation::highlights(&a, self.enc, pos),
            Doc::Sparql(q) => sparql_features::highlights(&q, self.enc, pos),
        })
    }

    /// `textDocument/prepareRename`: `Err` refuses with its message (a
    /// JSON-LD term of a bundled or remote context, a query's prefix from
    /// outside), `Ok(None)` is nothing
    /// to rename at `pos`, no document at `uri` or a view of a file.
    pub(crate) fn prepare_rename(
        &mut self,
        uri: &str,
        pos: Position,
    ) -> Result<Option<PrepareRenameResponse>, String> {
        if is_view(uri) {
            return Ok(None);
        }
        let (rdfxml, enc) = (self.rdfxml(), self.enc);
        match self.find(uri) {
            Some((_, Doc::Rdf(a))) => navigation::prepare_rename(&a, enc, pos, rdfxml),
            Some((u, Doc::Sparql(q))) => {
                let prefix_file = || self.prefix_file_for(&u);
                match sparql_features::prepare_refusal(&q, enc, pos, prefix_file) {
                    Some(why) => Err(why),
                    None => Ok(sparql_features::prepare_rename(&q, enc, pos)),
                }
            }
            None => Ok(None),
        }
    }

    /// `textDocument/rename`: `Err` refuses with its message, `Ok(None)` is
    /// no document at `uri` or a view of a file, which is read-only.
    /// Renaming an RDF term renames it in the workspace's SPARQL documents
    /// too; a JSON-LD term is renamed as a term, not as its IRI.
    pub(crate) fn rename(
        &mut self,
        uri: &str,
        pos: Position,
        new_name: &str,
    ) -> Result<Option<WorkspaceEdit>, String> {
        if is_view(uri) {
            return Ok(None);
        }
        let Some((u, doc)) = self.find(uri) else {
            return Ok(None);
        };
        let rdfxml = self.rdfxml();
        let (edit, effect) = match doc {
            Doc::Rdf(a) => self.rdf_rename(&u, &a, pos, new_name)?,
            Doc::Sparql(q) => {
                let prefix_file = self.prefix_file_for(&u);
                let others = self.sparql_others(&q, pos);
                let k = self.ws.knowledge();
                let enc = self.enc;
                let effect = sparql_features::rename_effect(&q, enc, pos, new_name);
                let edit = sparql_features::rename(
                    &q,
                    k,
                    enc,
                    pos,
                    new_name,
                    prefix_file,
                    &others,
                    rdfxml,
                )?;
                (edit, effect)
            }
        };
        self.verify(&edit, effect)?;
        Ok(Some(self.annotated(edit)))
    }

    /// Whether a rename edits RDF/XML documents (`rename.rdfXml`).
    fn rdfxml(&self) -> navigation::RdfXml {
        if self.settings.rename_rdfxml {
            navigation::RdfXml::Edit
        } else {
            navigation::RdfXml::Refuse
        }
    }

    /// `edit` with each edit of an RDF/XML document marked by a change
    /// annotation that asks the user to confirm it (LSP 3.16), for a client
    /// that supports them ([`Session::with_change_annotations`]); a client
    /// that does not, and an edit of no RDF/XML document, get it as it is.
    fn annotated(&mut self, edit: WorkspaceEdit) -> WorkspaceEdit {
        if !self.change_annotations {
            return edit;
        }
        let Some(changes) = edit.changes.as_ref() else {
            return edit;
        };
        // Each document: whether it is RDF/XML, and the version the client
        // gave it when it is open (a closed file has none).
        let docs: Vec<(bool, Option<i32>)> = {
            let mut uris: Vec<&Uri> = changes.keys().collect();
            uris.sort_by(|x, y| x.as_str().cmp(y.as_str()));
            uris.iter()
                .map(|u| {
                    let rdfxml = self.doc(u.as_str()).is_some_and(|d| {
                        matches!(d, Doc::Rdf(a) if a.parsed.syntax == crate::syntax::Syntax::RdfXml)
                    });
                    (rdfxml, self.ws.version(&normalize_uri(u.as_str())))
                })
                .collect()
        };
        if !docs.iter().any(|(rdfxml, _)| *rdfxml) {
            return edit;
        }
        let mut changes: Vec<(Uri, Vec<TextEdit>)> =
            edit.changes.unwrap_or_default().into_iter().collect();
        changes.sort_by(|x, y| x.0.as_str().cmp(y.0.as_str()));
        let id: ChangeAnnotationIdentifier = RDFXML_ANNOTATION.to_string();
        let documents = changes
            .into_iter()
            .zip(docs)
            .map(|((uri, edits), (rdfxml, version))| TextDocumentEdit {
                text_document: OptionalVersionedTextDocumentIdentifier { uri, version },
                edits: edits
                    .into_iter()
                    .map(|text_edit| {
                        if rdfxml {
                            OneOf::Right(AnnotatedTextEdit {
                                text_edit,
                                annotation_id: id.clone(),
                            })
                        } else {
                            OneOf::Left(text_edit)
                        }
                    })
                    .collect(),
            })
            .collect();
        WorkspaceEdit {
            changes: None,
            document_changes: Some(DocumentChanges::Edits(documents)),
            change_annotations: Some(HashMap::from([(
                id,
                ChangeAnnotation {
                    label: "Rename in RDF/XML".into(),
                    needs_confirmation: Some(true),
                    description: Some(
                        "Edits RDF/XML documents (.owl, .rdf): check them before they are applied"
                            .into(),
                    ),
                },
            )])),
        }
    }

    /// The one exit of every rename: `Err` unless the workspace reads after
    /// `edit` as before it, under `effect` ([`navigation::verified`]). It
    /// collects the documents to read again: those `edit` changes; for an
    /// edited prefixes.ttl, the documents it serves that use a prefix it
    /// now binds otherwise; for an edited JSON-LD context file, the
    /// documents that read it. A term rename reads again only the documents
    /// it edits.
    fn verify(&mut self, edit: &WorkspaceEdit, effect: Effect) -> Result<(), String> {
        let enc = self.enc;
        // Each document to read again, with its text after the edit when
        // this reads it, and the edits (`None` and none: the edit leaves its
        // text as it is; a Turtle-family text is made from the edits only
        // when it is parsed again).
        let mut docs: Vec<(Doc, Option<String>, Vec<navigation::Cut>)> = Vec::new();
        // Each edited prefixes.ttl with the prefixes it binds otherwise.
        let mut rebound: Vec<(PathBuf, Rebound)> = Vec::new();
        // Each edited JSON-LD document, as a context file is asked for.
        let mut contexts: FxHashMap<String, Arc<str>> = FxHashMap::default();
        for (uri, edits) in edit.changes.iter().flatten() {
            // An edit names a document by its key, mostly: a key is made
            // only for another URI.
            let (u, found) = match self.find_key(uri.as_str()) {
                Some(doc) => (uri.to_string(), Some(doc)),
                None => {
                    let u = normalize_uri(uri.as_str());
                    let found = self.find_key(&u);
                    (u, found)
                }
            };
            // The name first: a path is made only for a prefixes.ttl.
            let named = u.ends_with(PREFIX_FILE);
            let prefix_file =
                (named.then(|| uri_to_path(&u)).flatten()).filter(|p| p.ends_with(PREFIX_FILE));
            let doc = match found {
                Some(doc) => doc,
                // A file the index does not hold, read from disk as the
                // rename read it: a prefixes.ttl, or a context file, which
                // has no graph of its own to keep.
                None => {
                    let path = uri_to_path(&u);
                    let Some(text) = path.and_then(|p| crate::workspace::read_text(&p)) else {
                        continue;
                    };
                    let mut starts = crate::analysis::LineStarts::new(&text);
                    let at = |p| Some(starts.offset(&text, enc, p));
                    if prefix_file.is_none() {
                        let spans = navigation::edit_spans(edits, at)?;
                        let after = navigation::edited(&text, &spans);
                        contexts.insert(file_key(&u), Arc::from(after));
                        continue;
                    }
                    Doc::Rdf(Arc::new(Analysis::new(
                        u.clone(),
                        &text,
                        Arc::default(),
                        false,
                    )))
                }
            };
            let spans = navigation::edit_spans(edits, |p| doc.offset(enc, p))?;
            let read = match &doc {
                Doc::Rdf(a) => a.parsed.syntax == Syntax::JsonLd || prefix_file.is_some(),
                Doc::Sparql(_) => true,
            };
            let after = read.then(|| navigation::edited(doc.text(), &spans));
            if let (Doc::Rdf(a), Some(after)) = (&doc, &after) {
                if a.parsed.syntax == Syntax::JsonLd {
                    contexts.insert(file_key(&u), Arc::from(after.as_str()));
                }
                if let Some(path) = prefix_file {
                    let was = self.ws.over_settings(&a.text, &u);
                    let now = self.ws.over_settings(after, &u);
                    let names = was.keys().chain(now.keys());
                    let changed = names.filter(|n| was.get(*n) != now.get(*n));
                    let changed = changed.map(|n| (n.clone(), now.get(n).cloned()));
                    rebound.push((path, changed.collect::<FxHashMap<_, _>>()));
                }
            }
            docs.push((doc, after, spans));
        }
        let mut dirs: FxHashMap<PathBuf, Option<PathBuf>> = FxHashMap::default();
        // The documents read again so far, by URI: made only when a
        // prefixes.ttl or a context file is edited, for the documents it
        // serves.
        let users: Vec<String> = (contexts.keys())
            .flat_map(|u| self.ws.context_users_of(u))
            .collect();
        let mut listed: FxHashSet<String> = match rebound.is_empty() && users.is_empty() {
            true => FxHashSet::default(),
            false => docs.iter().map(|(d, ..)| d.uri().to_string()).collect(),
        };
        if !rebound.is_empty() {
            let k = self.ws.knowledge();
            let mut served: Vec<Doc> = (k.docs())
                .filter(|(_, src, d)| *src != Source::External && d.parsed.syntax.has_prefixes())
                .map(|(_, _, d)| Doc::Rdf(d.clone()))
                .collect();
            served.extend(self.ws.sparql_documents().into_iter().map(Doc::Sparql));
            for doc in served {
                let changed = self.rebound_for(doc.uri(), &rebound, &mut dirs);
                if changed.is_some_and(|c| c.keys().any(|n| doc.names_prefix(n)))
                    && listed.insert(doc.uri().to_string())
                {
                    docs.push((doc, None, Vec::new()));
                }
            }
        }
        for u in users {
            // A view of a file is no part of the workspace's graph.
            if !is_view(&u)
                && !listed.contains(&u)
                && let Some((_, doc @ Doc::Rdf(_))) = self.find(&u)
            {
                listed.insert(u);
                docs.push((doc, None, Vec::new()));
            }
        }
        let mut renamed = Vec::with_capacity(docs.len());
        for (doc, after, spans) in &docs {
            // The prefixes from outside, with those its prefixes.ttl binds
            // otherwise now.
            let external = |was: &Arc<PrefixMap>, changed: Option<&Rebound>| match changed {
                None => was.clone(),
                Some(changed) => {
                    let mut now = (**was).clone();
                    for (name, namespace) in changed {
                        match namespace {
                            Some(ns) => now.insert(name.clone(), ns.clone()),
                            None => now.remove(name),
                        };
                    }
                    Arc::new(now)
                }
            };
            let changed = self.rebound_for(doc.uri(), &rebound, &mut dirs);
            renamed.push(match doc {
                Doc::Rdf(a) => navigation::Renamed::Rdf(
                    a,
                    after.as_deref(),
                    external(&a.external, changed),
                    spans,
                ),
                Doc::Sparql(q) => {
                    let after = after.as_deref().unwrap_or(q.text());
                    navigation::Renamed::Sparql(q, after, external(&q.external, changed))
                }
            });
        }
        let web = self.ws.contexts();
        let loader = self.ws.contexts_after(&*web, &contexts);
        navigation::verified(&renamed, effect, &loader)
    }

    /// What the edited prefixes.ttl that serves the document at `uri` binds
    /// otherwise, among `rebound`; `None` for a document none of them
    /// serves, and for a prefixes.ttl, which takes no prefix from one.
    /// `dirs` keeps the prefixes.ttl of each folder asked for.
    fn rebound_for<'r>(
        &self,
        uri: &str,
        rebound: &'r [(PathBuf, Rebound)],
        dirs: &mut FxHashMap<PathBuf, Option<PathBuf>>,
    ) -> Option<&'r Rebound> {
        if rebound.is_empty() {
            return None;
        }
        let path = uri_to_path(uri).filter(|p| !p.ends_with(PREFIX_FILE))?;
        let dir = path.parent()?;
        let file = match dirs.get(dir) {
            Some(file) => file.clone(),
            None => {
                let file = self.ws.find_prefix_file(dir);
                dirs.insert(dir.to_path_buf(), file.clone());
                file
            }
        }?;
        rebound.iter().find(|(p, _)| *p == file).map(|(_, c)| c)
    }

    /// The rename of RDF document `u`: its prefixes may come from a
    /// prefixes.ttl, here or for the other documents the rename reaches.
    /// With the edit, what it does to the graphs: the IRI of a term reads
    /// as the new one; a prefix or a JSON-LD term changes none.
    fn rdf_rename(
        &mut self,
        u: &str,
        a: &Analysis,
        pos: Position,
        new_name: &str,
    ) -> Result<(WorkspaceEdit, Effect), String> {
        let enc = self.enc;
        let file = self.prefix_file_for(u);
        let shared = a
            .offset(enc, pos)
            .and_then(|offset| navigation::shared_prefix_at(a, offset, file.as_deref()))
            .map(|(old, source)| (old, uri_to_path(&source.uri)));
        let mut files = PrefixFiles::new(self.ws.roots());
        let mut file_of = |uri: &str| files.of(uri);
        let scope = navigation::PrefixScope {
            file,
            file_of: &mut file_of,
        };
        let rdfxml = self.rdfxml();
        let k = self.ws.knowledge();
        let mut edit = navigation::rename(a, k, enc, pos, new_name, scope, rdfxml)?;
        let term = rdf_term_at(a, enc, pos)
            .filter(|(offset, _)| navigation::jsonld::term_at(a, *offset).is_none())
            .map(|(offset, old)| {
                navigation::renamed_iri_at(a, k, offset, &old, new_name).map(|new| (old, new))
            })
            .transpose()?;
        let mut effect = Effect::Same;
        if let Some((old, new_iri)) = term {
            let docs = self.ws.sparql_documents();
            sparql_features::rdf_term_rename(&old, &new_iri, &docs, enc, &mut edit)?;
            effect = Effect::Maps(Iri::intern(&old), Iri::intern(&new_iri));
        }
        // A prefix a prefixes.ttl declares: the queries taking it from there.
        if let Some((old, Some(source))) = shared {
            let mut docs = self.ws.sparql_documents();
            docs.retain(|q| file_of(&q.uri).as_ref() == Some(&source));
            let new = new_name.trim_end_matches(':');
            sparql_features::rdf_prefix_rename(&old, new, &docs, enc, &mut edit)?;
        }
        Ok((edit, effect))
    }

    /// The workspace's SPARQL documents for a query's references or rename,
    /// read only when the cursor is on a term (an IRI, prefixed name or `a`):
    /// variables and prefixes stay within the document.
    fn sparql_others(&mut self, q: &SparqlAnalysis, pos: Position) -> Vec<Arc<SparqlAnalysis>> {
        let on_term = q
            .offset(self.enc, pos)
            .is_some_and(|off| q.doc.structure().refs.iter().any(|r| r.span.contains(off)));
        if on_term {
            self.ws.sparql_documents()
        } else {
            Vec::new()
        }
    }

    /// The prefixes.ttl that supplies prefixes to `uri`'s folder: the open
    /// document's analysis, else the file read from disk.
    fn prefix_file_for(&mut self, uri: &str) -> Option<Arc<Analysis>> {
        let dir = uri_to_path(uri)?.parent()?.to_path_buf();
        let file = self.ws.find_prefix_file(&dir)?;
        let file_uri = path_to_uri(&file)?;
        if let Some(a) = self.ws.analysis(&file_uri) {
            return Some(a);
        }
        let text = crate::workspace::read_text(&file)?;
        Some(Arc::new(Analysis::new(
            file_uri,
            &text,
            Arc::new(Default::default()),
            false,
        )))
    }
}

/// The prefixes.ttl that supplies the documents of each folder asked for,
/// under the workspace roots (each folder looked up once).
struct PrefixFiles {
    roots: Vec<PathBuf>,
    dirs: FxHashMap<PathBuf, Option<PathBuf>>,
}

impl PrefixFiles {
    fn new(roots: &[PathBuf]) -> Self {
        PrefixFiles {
            roots: roots.to_vec(),
            dirs: FxHashMap::default(),
        }
    }

    /// The prefixes.ttl that supplies the document at `uri`, if any.
    fn of(&mut self, uri: &str) -> Option<PathBuf> {
        let dir = uri_to_path(uri)?.parent()?.to_path_buf();
        let roots = &self.roots;
        let file = self.dirs.entry(dir);
        file.or_insert_with_key(|d| find_prefix_file(roots, d))
            .clone()
    }
}

/// The prefixes a prefixes.ttl binds otherwise after a rename: each name
/// with its namespace now (`None`: it binds the name no more).
type Rebound = FxHashMap<String, Option<String>>;

impl Doc {
    fn uri(&self) -> &str {
        match self {
            Doc::Rdf(a) => &a.uri,
            Doc::Sparql(q) => &q.uri,
        }
    }

    fn text(&self) -> &str {
        match self {
            Doc::Rdf(a) => &a.text,
            Doc::Sparql(q) => q.text(),
        }
    }

    /// The byte offset of `pos`, from the line index of the analysis.
    fn offset(&self, enc: Encoding, pos: Position) -> Option<u32> {
        match self {
            Doc::Rdf(a) => a.offset(enc, pos),
            Doc::Sparql(q) => q.offset(enc, pos),
        }
    }

    /// Whether the document writes a name with prefix `name`.
    fn names_prefix(&self, name: &str) -> bool {
        match self {
            Doc::Rdf(a) => !uses_of(a, name).is_empty(),
            Doc::Sparql(q) => {
                let prefix =
                    |s: crate::syntax::Span| &q.text()[s.start as usize..s.end as usize - 1];
                let mut refs = q.doc.structure().refs.iter();
                refs.any(|r| r.prefix_span().is_some_and(|s| prefix(s) == name))
            }
        }
    }
}

/// The offset and IRI of the term at `pos` in an RDF document, if the
/// cursor is on one. A JSON-LD term, used or on its definition's key
/// (which is no reference), is the IRI its definition gives it; an alias
/// of a keyword is no IRI.
fn rdf_term_at(a: &Analysis, enc: Encoding, pos: Position) -> Option<(u32, String)> {
    let offset = a.offset(enc, pos)?;
    if let Some(t) = navigation::jsonld::term_at(a, offset) {
        let iri = a.source_index.definition(t.definition).iri.as_deref()?;
        return (!iri.starts_with('@')).then(|| (offset, iri.to_string()));
    }
    match navigation::target_at(a, offset)? {
        (navigation::Target::Iri(iri), _) => Some((offset, iri.to_string())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::workspace::Workspace;
    use std::path::Path;

    const TTL: &str = "@prefix ex: <http://example.org/> .\nex:a ex:p ex:o .\n";
    const QUERY: &str = "PREFIX ex: <http://example.org/>\nSELECT ?s WHERE { ?s ex:p ?o }\n";

    /// A fresh folder below the temp dir (canonical), removed when dropped.
    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Dir {
            let d =
                std::env::temp_dir().join(format!("turtle-lsp-ide-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Dir(crate::workspace::real(&d))
        }

        /// Write `name` with `text`; its URI.
        fn write(&self, name: &str, text: &str) -> String {
            let path = self.0.join(name);
            std::fs::write(&path, text).unwrap();
            uri_of(&path)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn uri_of(path: &Path) -> String {
        path_to_uri(path).unwrap()
    }

    /// A workspace over `dir` whose JSON-LD contexts are the bundled ones.
    fn workspace(dir: &Dir) -> Workspace {
        let mut ws = Workspace::new(vec![dir.0.clone()], Default::default());
        ws.set_context_loader(Arc::new(crate::jsonld::loader::Bundled));
        ws
    }

    /// The position `delta` characters into the first `needle` of `text`
    /// (ASCII: UTF-16 and UTF-8 agree), or of the last with `last`.
    fn at(text: &str, needle: &str, delta: usize, last: bool) -> Position {
        let i = if last {
            text.rfind(needle)
        } else {
            text.find(needle)
        };
        let i = i.unwrap() + delta;
        let line = text[..i].matches('\n').count();
        let col = i - text[..i].rfind('\n').map_or(0, |n| n + 1);
        Position::new(line as u32, col as u32)
    }

    /// `text` with single-line `edits` applied.
    fn apply(text: &str, edits: &[TextEdit]) -> String {
        let starts: Vec<usize> = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .collect();
        let offset = |p: Position| starts[p.line as usize] + p.character as usize;
        let mut edits = edits.to_vec();
        edits.sort_by_key(|e| std::cmp::Reverse(offset(e.range.start)));
        let mut out = text.to_string();
        for e in edits {
            out.replace_range(offset(e.range.start)..offset(e.range.end), &e.new_text);
        }
        out
    }

    fn uris(locs: &[Location]) -> Vec<&str> {
        locs.iter().map(|l| l.uri.as_str()).collect()
    }

    fn changed(edit: &WorkspaceEdit) -> Vec<&str> {
        let mut out: Vec<&str> = edit
            .changes
            .as_ref()
            .unwrap()
            .keys()
            .map(|u| u.as_str())
            .collect();
        out.sort();
        out
    }

    fn edits_of<'e>(edit: &'e WorkspaceEdit, uri: &str) -> &'e [TextEdit] {
        let changes = edit.changes.as_ref().unwrap();
        changes.iter().find(|(u, _)| u.as_str() == uri).unwrap().1
    }

    #[test]
    fn references_on_an_rdf_term_include_its_uses_in_a_closed_query_file() {
        let dir = Dir::new("refs-rdf");
        let ttl = dir.write("data.ttl", TTL);
        let rq = dir.write("q.rq", QUERY);
        let mut ws = workspace(&dir);
        ws.open_doc(ttl.clone(), TTL.into(), 1);
        let settings = Settings::default();
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
        let locs = s.references(&ttl, at(TTL, "ex:p", 3, false), true).unwrap();
        assert_eq!(uris(&locs), [ttl.as_str(), rq.as_str()], "{locs:?}");
    }

    /// Whether the other SPARQL files were read shows in a file written
    /// after the first request: without file watching, a file created after
    /// the folders were read is not found until the prefixes change.
    #[test]
    fn references_on_a_sparql_variable_leave_the_other_query_files_unread() {
        let dir = Dir::new("refs-var");
        let a = dir.write("a.rq", QUERY);
        let settings = Settings::default();

        let mut ws = workspace(&dir);
        ws.open_doc(a.clone(), QUERY.into(), 1);
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
        let vars = s.references(&a, at(QUERY, "?s", 1, true), true).unwrap();
        assert_eq!(vars.len(), 2, "{vars:?}");
        assert!(uris(&vars).iter().all(|u| *u == a), "{vars:?}");
        let b = dir.write("b.rq", QUERY);
        let terms = s.references(&a, at(QUERY, "ex:p", 3, false), true).unwrap();
        assert!(uris(&terms).contains(&b.as_str()), "{terms:?}");

        // The probe tells: once a term's references read the folders, a file
        // written after them is not found.
        let mut ws = workspace(&dir);
        ws.open_doc(a.clone(), QUERY.into(), 1);
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
        s.references(&a, at(QUERY, "ex:p", 3, false), true);
        let c = dir.write("c.rq", QUERY);
        let terms = s.references(&a, at(QUERY, "ex:p", 3, false), true).unwrap();
        assert!(!uris(&terms).contains(&c.as_str()), "{terms:?}");
    }

    /// A view of a query file (a revision in a diff) is no document of the
    /// workspace: a term's references, its reference lens and its rename
    /// read the file, and not the view beside it. References that start in
    /// the view still read the view.
    #[test]
    fn a_view_of_a_query_file_is_no_document_of_the_workspace() {
        let dir = Dir::new("sparql-view");
        let ttl = dir.write("data.ttl", TTL);
        let rq = dir.write("q.rq", QUERY);
        let view = format!("{rq}?rev=1");
        let mut ws = workspace(&dir);
        ws.open_doc(ttl.clone(), TTL.into(), 1);
        let old = QUERY.replace("?o", "?old");
        ws.open_doc(view.clone(), old.clone(), 1);
        assert!(ws.is_sparql(&view));
        let settings = Settings::default();
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
        let on_p = at(TTL, "ex:p", 3, false);
        let locs = s.references(&ttl, on_p, true).unwrap();
        assert_eq!(uris(&locs), [ttl.as_str(), rq.as_str()], "{locs:?}");
        let lens = s.term_references("http://example.org/p", true, SparqlFreshness::Disk);
        assert_eq!(uris(&lens), [ttl.as_str(), rq.as_str()], "{lens:?}");
        let edit = s.rename(&ttl, on_p, "ex:q").unwrap().unwrap();
        assert_eq!(changed(&edit), [ttl.as_str(), rq.as_str()]);
        // From the view: the view, and the workspace.
        let from_view = s
            .references(&view, at(&old, "ex:p", 3, false), true)
            .unwrap();
        let mut found = uris(&from_view);
        found.sort();
        assert_eq!(
            found,
            [ttl.as_str(), rq.as_str(), view.as_str()],
            "{from_view:?}"
        );
    }

    /// Decision D1: a view of a file (a revision in a diff) is never a
    /// rename target, so no rename starts in one, whatever its kind: a
    /// query term, an RDF term, a prefix that `prefixes.ttl` declares and a
    /// term of a JSON-LD context file. The same rename from the file works.
    #[test]
    fn rename_is_not_offered_in_a_view() {
        let dir = Dir::new("rename-view");
        dir.write("prefixes.ttl", "@prefix ex: <http://example.org/> .\n");
        dir.write(
            "ctx.jsonld",
            r#"{"@context": {"name": "http://ex.org/name"}}"#,
        );
        let shared = "ex:a ex:p ex:o .\n";
        let json = r#"{"@context": "ctx.jsonld", "@id": "http://ex.org/a", "name": "A"}"#;
        let cases = [
            ("q.rq", QUERY, at(QUERY, "ex:p", 3, false), "ex:q"),
            ("a.ttl", TTL, at(TTL, "ex:p", 3, false), "ex:q"),
            ("b.ttl", shared, at(shared, "ex:p", 1, false), "fx"),
            ("a.jsonld", json, at(json, "\"name\"", 2, false), "label"),
        ];
        let settings = Settings::default();
        let mut wrong = Vec::new();
        for (name, text, pos, new_name) in cases {
            let file = dir.write(name, text);
            let view = format!("{file}?rev=1");
            let mut ws = workspace(&dir);
            ws.open_doc(file.clone(), text.into(), 1);
            ws.open_doc(view.clone(), text.into(), 1);
            let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
            let from_file = (
                s.prepare_rename(&file, pos).map(|r| r.is_some()),
                s.rename(&file, pos, new_name).map(|e| e.is_some()),
            );
            assert_eq!(from_file, (Ok(true), Ok(true)), "{name}");
            let from_view = (s.prepare_rename(&view, pos), s.rename(&view, pos, new_name));
            if from_view != (Ok(None), Ok(None)) {
                wrong.push(format!("{name}: {from_view:?}"));
            }
        }
        assert!(wrong.is_empty(), "renamed from a view: {wrong:#?}");
    }

    #[test]
    fn renaming_an_rdf_term_rewrites_its_uses_in_a_query_file() {
        let dir = Dir::new("rename-rdf");
        let ttl = dir.write("data.ttl", TTL);
        let rq = dir.write("q.rq", QUERY);
        let mut ws = workspace(&dir);
        ws.open_doc(ttl.clone(), TTL.into(), 1);
        let settings = Settings::default();
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
        let edit = s
            .rename(&ttl, at(TTL, "ex:p", 3, false), "ex:q")
            .unwrap()
            .unwrap();
        assert_eq!(changed(&edit), [ttl.as_str(), rq.as_str()]);
        assert_eq!(
            apply(TTL, edits_of(&edit, &ttl)),
            TTL.replace("ex:p", "ex:q")
        );
        assert_eq!(
            apply(QUERY, edits_of(&edit, &rq)),
            QUERY.replace("ex:p", "ex:q")
        );
    }

    const OWL: &str = "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:ex=\"http://example.org/\">\n\
        <rdf:Description rdf:about=\"urn:ex:s\"><ex:p rdf:resource=\"http://example.org/o\"/></rdf:Description>\n\
        </rdf:RDF>\n";

    /// A rename that edits an RDF/XML document marks those edits with a
    /// change annotation that asks the user to confirm them, for a client
    /// that takes change annotations: the whole edit is then document
    /// changes, the Turtle and SPARQL ones plain. A client without them,
    /// and a rename that edits no RDF/XML document, get plain changes.
    #[test]
    fn a_rename_that_edits_rdfxml_asks_to_confirm_it() {
        let dir = Dir::new("rename-rdfxml");
        let ttl = dir.write("data.ttl", TTL);
        // A name whose URI escapes characters is found again all the same.
        let owl = dir.write("my onto é.owl", OWL);
        assert!(owl.contains("%20"), "{owl}");
        let rq = dir.write("q.rq", QUERY);
        // A closed file has no version.
        let closed = dir.write("closed.owl", OWL);
        let mut ws = workspace(&dir);
        ws.index_paths(vec![dir.0.join("closed.owl")]);
        ws.open_doc(ttl.clone(), TTL.into(), 3);
        ws.open_doc(owl.clone(), OWL.into(), 4);
        ws.open_doc(rq.clone(), QUERY.into(), 5);
        let versions = HashMap::from([
            (ttl.as_str(), Some(3)),
            (owl.as_str(), Some(4)),
            (rq.as_str(), Some(5)),
            (closed.as_str(), None),
        ]);
        let settings = Settings::default();
        let want_owl = OWL.replace("<ex:p ", "<ex:q ");
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
        let edit = s
            .rename(&ttl, at(TTL, "ex:p", 3, false), "ex:q")
            .unwrap()
            .unwrap();
        assert!(edit.document_changes.is_none() && edit.change_annotations.is_none());
        let mut all = [ttl.as_str(), owl.as_str(), rq.as_str(), closed.as_str()];
        all.sort();
        assert_eq!(changed(&edit), all);
        assert_eq!(apply(OWL, edits_of(&edit, &owl)), want_owl);

        for from in [ttl.as_str(), rq.as_str(), owl.as_str()] {
            let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false)
                .with_change_annotations(true);
            let text = match from {
                f if f == ttl => TTL,
                f if f == rq => QUERY,
                _ => OWL,
            };
            let edit = s
                .rename(from, at(text, "ex:p", 3, false), "ex:q")
                .unwrap()
                .unwrap();
            assert!(edit.changes.is_none(), "{from}");
            let notes = edit.change_annotations.as_ref().unwrap();
            let note = &notes[RDFXML_ANNOTATION];
            assert_eq!(note.needs_confirmation, Some(true));
            assert_eq!(note.label, "Rename in RDF/XML");
            let Some(DocumentChanges::Edits(docs)) = &edit.document_changes else {
                panic!("{edit:?}")
            };
            let mut uris: Vec<&str> = docs.iter().map(|d| d.text_document.uri.as_str()).collect();
            uris.sort();
            assert_eq!(uris, all, "{from}");
            for d in docs {
                let uri = d.text_document.uri.as_str();
                let rdfxml = uri == owl || uri == closed;
                assert_eq!(d.text_document.version, versions[uri], "{uri}");
                let mut plain = Vec::new();
                for e in &d.edits {
                    match e {
                        OneOf::Right(a) => {
                            assert!(rdfxml, "{e:?}");
                            assert_eq!(a.annotation_id, RDFXML_ANNOTATION);
                            plain.push(a.text_edit.clone());
                        }
                        OneOf::Left(t) => {
                            assert!(!rdfxml, "{e:?}");
                            plain.push(t.clone());
                        }
                    }
                }
                if rdfxml {
                    assert_eq!(apply(OWL, &plain), want_owl);
                }
            }
        }
        // No RDF/XML edit: plain changes.
        let mut s =
            Session::new(&mut ws, Encoding::Utf16, &settings, false).with_change_annotations(true);
        let edit = s
            .rename(&ttl, at(TTL, "ex:a", 3, false), "ex:b")
            .unwrap()
            .unwrap();
        assert!(edit.document_changes.is_none() && edit.change_annotations.is_none());
        assert_eq!(changed(&edit), [ttl.as_str()]);
    }

    /// A closed file that starts with a byte order mark is read as the
    /// client reads it, without the mark: a rename's edits land at the
    /// columns the client sees, in RDF/XML and in Turtle, whose parser
    /// would not read the mark at all.
    #[test]
    fn a_closed_file_with_a_byte_order_mark_is_edited_where_the_client_sees_it() {
        let dir = Dir::new("rename-bom");
        let rdf = "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:ex=\"http://example.org/\"><rdf:Description rdf:about=\"http://example.org/w1\"><ex:partOf rdf:resource=\"http://example.org/w2\"/></rdf:Description></rdf:RDF>\n";
        let ttl = "@prefix ex: <http://example.org/> . ex:w1 ex:partOf ex:w2 .\n";
        let w = dir.write("w.rdf", &format!("\u{feff}{rdf}"));
        let b = dir.write("b.ttl", &format!("\u{feff}{ttl}"));
        let a_text = "@prefix ex: <http://example.org/> .\nex:w9 ex:partOf ex:w1 .\n";
        let a = dir.write("a.ttl", a_text);
        let mut ws = workspace(&dir);
        ws.index_paths(vec![dir.0.join("w.rdf"), dir.0.join("b.ttl")]);
        ws.open_doc(a.clone(), a_text.into(), 1);
        let settings = Settings::default();
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
        let edit = s
            .rename(&a, at(a_text, "ex:w1", 3, true), "ex:w7")
            .unwrap()
            .unwrap();
        assert_eq!(
            apply(rdf, edits_of(&edit, &w)),
            rdf.replace("example.org/w1", "example.org/w7")
        );
        assert_eq!(
            apply(ttl, edits_of(&edit, &b)),
            ttl.replace("ex:w1", "ex:w7")
        );
    }

    /// With `rename.rdfXml` off, a rename that would edit an RDF/XML
    /// document is refused, from any document, and none starts in one.
    #[test]
    fn with_rename_rdfxml_off_rdfxml_is_not_edited() {
        let dir = Dir::new("rename-rdfxml-off");
        let ttl = dir.write("data.ttl", TTL);
        let owl = dir.write("onto.owl", OWL);
        let rq = dir.write("q.rq", QUERY);
        let mut ws = workspace(&dir);
        ws.open_doc(ttl.clone(), TTL.into(), 1);
        ws.open_doc(owl.clone(), OWL.into(), 1);
        ws.open_doc(rq.clone(), QUERY.into(), 1);
        let (on, off) = (
            Settings::default(),
            Settings::from_layers([(
                crate::settings::Layer::Client,
                &serde_json::json!({"rename": {"rdfXml": false}}),
            )]),
        );
        assert!(on.rename_rdfxml && !off.rename_rdfxml);
        let shown = crate::features::navigation::shown(&owl);
        for (from, text) in [(&ttl, TTL), (&rq, QUERY), (&owl, OWL)] {
            let mut s = Session::new(&mut ws, Encoding::Utf16, &off, false);
            let err = s
                .rename(from, at(text, "ex:p", 3, false), "ex:q")
                .unwrap_err();
            assert_eq!(
                err,
                format!("can't rename in {shown}: an RDF/XML document is not edited")
            );
        }
        let pos = at(OWL, "ex:p", 3, false);
        let mut s = Session::new(&mut ws, Encoding::Utf16, &off, false);
        assert_eq!(s.prepare_rename(&owl, pos), Ok(None));
        let mut s = Session::new(&mut ws, Encoding::Utf16, &on, false);
        assert!(s.prepare_rename(&owl, pos).unwrap().is_some());
    }

    #[test]
    fn renaming_a_prefix_in_a_query_names_the_closed_prefixes_ttl_declaring_it() {
        let dir = Dir::new("rename-prefix");
        dir.write("prefixes.ttl", "@prefix ex: <http://example.org/> .\n");
        let text = "SELECT ?s WHERE { ?s ex:p ?o }\n";
        let rq = dir.write("q.rq", text);
        let mut ws = workspace(&dir);
        ws.open_doc(rq.clone(), text.into(), 1);
        let settings = Settings::default();
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
        let err = s.rename(&rq, at(text, "ex:p", 1, false), "fx").unwrap_err();
        let file = dir.0.join("prefixes.ttl");
        assert_eq!(
            err,
            format!(
                "prefix 'ex:' is declared in {}; rename it there",
                file.display()
            )
        );
    }

    #[test]
    fn renaming_a_json_ld_term_renames_the_term_not_its_iri() {
        let dir = Dir::new("rename-jsonld");
        let text = r#"{ "@context": { "name": "http://schema.org/name" }, "@id": "http://example.org/ann", "name": "Ann" }"#;
        let json = dir.write("ann.jsonld", text);
        dir.write(
            "q.rq",
            "SELECT ?n WHERE { ?s <http://schema.org/name> ?n }\n",
        );
        let mut ws = workspace(&dir);
        ws.open_doc(json.clone(), text.into(), 1);
        let settings = Settings::default();
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
        let edit = s
            .rename(&json, at(text, "\"name\"", 2, true), "fullName")
            .unwrap()
            .unwrap();
        assert_eq!(changed(&edit), [json.as_str()]);
        assert_eq!(
            apply(text, edits_of(&edit, &json)),
            text.replace("\"name\":", "\"fullName\":")
        );
    }

    #[test]
    fn prepare_rename_has_nothing_in_a_query_and_refuses_a_bundled_json_ld_term() {
        let dir = Dir::new("prepare");
        let rq = dir.write("q.rq", QUERY);
        let text = r#"{ "@context": "https://schema.org/", "@type": "Person", "name": "Ann" }"#;
        let json = dir.write("ann.jsonld", text);
        let mut ws = workspace(&dir);
        ws.open_doc(rq.clone(), QUERY.into(), 1);
        ws.open_doc(json.clone(), text.into(), 1);
        let settings = Settings::default();
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
        assert_eq!(
            s.prepare_rename(&rq, at(QUERY, "SELECT", 2, false)),
            Ok(None)
        );
        let err = s
            .prepare_rename(&json, at(text, "\"name\"", 2, false))
            .unwrap_err();
        assert!(err.contains("https://schema.org/"), "{err}");
    }

    /// A subquery right inside `OPTIONAL`, `MINUS`, `GRAPH`, `SERVICE`,
    /// `EXISTS` or `WHERE` is a scope of its own: renaming a variable it does
    /// not project leaves the one outside alone.
    #[test]
    fn renaming_a_variable_of_a_subquery_in_a_keyword_group_keeps_the_outer_one() {
        let dir = Dir::new("rename-subquery");
        let settings = Settings::default();
        for keyword in [
            "OPTIONAL",
            "MINUS",
            "GRAPH <urn:g>",
            "SERVICE <urn:s>",
            "FILTER EXISTS",
        ] {
            let text = format!(
                "SELECT ?x WHERE {{\n  VALUES ?x {{ 1 }}\n  {keyword} {{ SELECT ?y WHERE {{ ?x <urn:p> ?y }} }}\n}}\n"
            );
            let want = text.replace("{ ?x <urn:p>", "{ ?local <urn:p>");
            let rq = dir.write("q.rq", &text);
            let mut ws = workspace(&dir);
            ws.open_doc(rq.clone(), text.clone(), 1);
            let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
            let edit = s
                .rename(&rq, at(&text, "?x <urn:p>", 1, false), "local")
                .unwrap()
                .unwrap();
            assert_eq!(apply(&text, edits_of(&edit, &rq)), want, "{keyword}");
        }
        for text in [
            "SELECT ?x WHERE { SELECT ?y WHERE { ?x <urn:p> ?y } }\n",
            "INSERT { <urn:s> <urn:p> ?x } WHERE { SELECT ?y WHERE { ?x <urn:p> ?y } }\n",
        ] {
            let want = text.replace("{ ?x <urn:p>", "{ ?local <urn:p>");
            let rq = dir.write("q.rq", text);
            let mut ws = workspace(&dir);
            ws.open_doc(rq.clone(), text.into(), 1);
            let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
            let edit = s
                .rename(&rq, at(text, "?x <urn:p>", 1, false), "local")
                .unwrap()
                .unwrap();
            assert_eq!(apply(text, edits_of(&edit, &rq)), want, "{text}");
        }
    }

    /// A rename that edits a context file changes what every document that
    /// reads the file says, also one the rename does not edit. Here the new
    /// IRI ends in `/`, so the term `p` becomes a prefix, and `p:foreign` in
    /// a document that never named the old IRI would read through it: the
    /// whole rename is refused, naming that document.
    #[test]
    fn a_rename_that_changes_a_document_it_does_not_edit_is_refused() {
        let dir = Dir::new("rename-context-user");
        let context = r#"{"@context": {"p": "urn:old"}}"#;
        let ctx = dir.write("ctx.jsonld", context);
        let user = r#"{"@context": "ctx.jsonld", "@id": "urn:a", "p": 1}"#;
        let a = dir.write("a.jsonld", user);
        let other = "{\"@context\": \"ctx.jsonld\", \"@id\": \"urn:b\",\n \"p:foreign\": 2}";
        let b = dir.write("b.jsonld", other);
        let vocab = "<urn:old> a <urn:Property> .\n";
        let v = dir.write("v.ttl", vocab);
        let mut ws = workspace(&dir);
        for (uri, text) in [(&ctx, context), (&a, user), (&b, other), (&v, vocab)] {
            ws.open_doc(uri.clone(), text.into(), 1);
        }
        let settings = Settings::default();
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
        let pos = at(vocab, "urn:old", 2, false);
        let err = s.rename(&v, pos, "http://example.org/new/").unwrap_err();
        assert!(err.contains("b.jsonld") && err.contains("line 2"), "{err}");
        // A new IRI that makes no prefix is written in the context file.
        let edit = s.rename(&v, pos, "urn:other").unwrap().unwrap();
        assert_eq!(changed(&edit), [ctx.as_str(), v.as_str()]);
    }

    /// The documents the check of a term rename reads: `edited` open
    /// documents that name the term beside `others` that do not, 2,000
    /// triples each.
    fn rename_checked(edited: usize, others: usize) -> usize {
        let body: String = (0..2000)
            .map(|i| format!("ex:s{i} ex:p \"v{i}\" .\n"))
            .collect();
        let head = "@prefix ex: <http://example.org/> .\n";
        let named = format!("{head}ex:old ex:p ex:o .\n{body}");
        let unrelated = format!("{head}{body}");
        // No roots: nothing is read from disk.
        let mut ws = Workspace::new(Vec::new(), Default::default());
        for i in 0..edited {
            ws.open_doc(format!("file:///w/e{i}.ttl"), named.clone(), 1);
        }
        for i in 0..others {
            ws.open_doc(format!("file:///w/u{i}.ttl"), unrelated.clone(), 1);
        }
        let settings = Settings::default();
        let mut s = Session::new(&mut ws, Encoding::Utf16, &settings, false);
        let pos = at(&named, "ex:old", 4, false);
        let checked = || navigation::CHECKED.with(|c| c.get());
        let before = checked();
        let edit = s
            .rename("file:///w/e0.ttl", pos, "ex:new")
            .unwrap()
            .unwrap();
        assert_eq!(changed(&edit).len(), edited);
        checked() - before
    }

    /// The check of a rename reads the documents the rename edits, and no
    /// other: as many as it edits, whatever the documents beside them.
    /// (Its time was measured here; the token proof made the check too
    /// quick to time.)
    #[test]
    fn a_term_rename_checks_only_the_files_it_edits() {
        assert_eq!(rename_checked(10, 10), 10);
        assert_eq!(rename_checked(20, 10), 20);
        assert_eq!(rename_checked(10, 40), 10);
    }
}
