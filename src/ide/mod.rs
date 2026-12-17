//! `ide::Session`: the editor requests over one workspace, for every kind of
//! document. A request names a document by URI; the session routes it by
//! kind (RDF documents to `features`, SPARQL documents to
//! `sparql::features`) and composes the answers where one family reaches
//! the other's documents. The language server builds a session per request
//! and only decodes the params and encodes the answer.
//!
//! Each group of requests has its own module: `navigation` (definition,
//! references, rename and the like), `display` and `edit`.

use crate::analysis::{Analysis, Encoding, SparqlAnalysis};
use crate::knowledge::Knowledge;
use crate::settings::Settings;
use crate::workspace::{Workspace, normalize_uri};
use std::sync::Arc;

mod display;
mod edit;
mod navigation;
mod plain;

/// The workspace, as one client sees it: the position encoding it
/// negotiated, its settings, whether it resolves code actions' edits
/// lazily (`codeAction/resolve`), whether it takes snippets in completion
/// items, and the reasoning state when reasoning is on.
pub(crate) struct Session<'w> {
    ws: &'w mut Workspace,
    enc: Encoding,
    settings: &'w Settings,
    resolve_edits: bool,
    snippets: bool,
    reasoning: Option<&'w Arc<crate::reasoning::Shared>>,
    /// The client takes change annotations in workspace edits.
    change_annotations: bool,
    /// The client reads hovers as plain text only.
    plain_hover: bool,
    /// The client reads completion documentation as plain text only.
    plain_documentation: bool,
}

/// A document, by kind.
pub(crate) enum Doc {
    Rdf(Arc<Analysis>),
    Sparql(Arc<SparqlAnalysis>),
}

impl<'w> Session<'w> {
    pub(crate) fn new(
        ws: &'w mut Workspace,
        enc: Encoding,
        settings: &'w Settings,
        resolve_edits: bool,
    ) -> Session<'w> {
        Session {
            ws,
            enc,
            settings,
            resolve_edits,
            snippets: false,
            reasoning: None,
            change_annotations: false,
            plain_hover: false,
            plain_documentation: false,
        }
    }

    /// The session for a client that reads hovers (`plain_hover`) and
    /// completion documentation (`plain_documentation`) as plain text only:
    /// those answers lose their Markdown marks.
    pub(crate) fn with_plain_text(
        self,
        plain_hover: bool,
        plain_documentation: bool,
    ) -> Session<'w> {
        Session {
            plain_hover,
            plain_documentation,
            ..self
        }
    }

    /// The session for a client that takes change annotations
    /// (`workspace.workspaceEdit.changeAnnotationSupport`, with
    /// `documentChanges`): a rename marks its edits of RDF/XML documents.
    pub(crate) fn with_change_annotations(self, change_annotations: bool) -> Session<'w> {
        Session {
            change_annotations,
            ..self
        }
    }

    /// The session for a client that takes snippets in completion items
    /// (`snippetSupport`) when `snippets` is set.
    pub(crate) fn with_snippets(self, snippets: bool) -> Session<'w> {
        Session { snippets, ..self }
    }

    /// The session with the reasoning state (`None` with reasoning off).
    pub(crate) fn with_reasoning(
        self,
        reasoning: Option<&'w Arc<crate::reasoning::Shared>>,
    ) -> Session<'w> {
        Session { reasoning, ..self }
    }

    /// The reasoning state; `None` with reasoning off.
    pub(crate) fn reasoning(&self) -> Option<&'w Arc<crate::reasoning::Shared>> {
        self.reasoning
    }

    /// The document at `uri` (in any spelling the client uses): an open
    /// SPARQL document's parse, else the RDF analysis of the open or indexed
    /// document, else the parse of a closed query that the scan shows
    /// ([`Workspace::closed_query`]). `None` when the workspace has no such
    /// document.
    pub(crate) fn doc(&mut self, uri: &str) -> Option<Doc> {
        self.find(uri).map(|(_, doc)| doc)
    }

    /// The knowledge index, and the position encoding the client negotiated.
    pub(crate) fn knowledge(&mut self) -> (&Knowledge, Encoding) {
        (self.ws.knowledge(), self.enc)
    }

    /// The settings in effect.
    pub(crate) fn settings(&self) -> &Settings {
        self.settings
    }

    /// The workspace's root folders (none in the browser build).
    pub(crate) fn roots(&self) -> &[std::path::PathBuf] {
        self.ws.roots()
    }

    /// The prefixes a document at `uri` may use undeclared: its
    /// `prefixes.ttl` and the `prefixes` setting.
    pub(crate) fn external_prefixes_for(&mut self, uri: &str) -> Arc<crate::syntax::PrefixMap> {
        self.ws.external_prefixes_for(uri)
    }

    /// [`Session::doc`] with the URI the workspace keys it by.
    fn find(&mut self, uri: &str) -> Option<(String, Doc)> {
        let u = normalize_uri(uri);
        let doc = self.find_key(&u)?;
        Some((u, doc))
    }

    /// The document the workspace keys by `key` (a [`normalize_uri`]).
    fn find_key(&mut self, key: &str) -> Option<Doc> {
        Some(match (self.ws.sparql(key), self.ws.analysis(key)) {
            (Some(q), _) => Doc::Sparql(q),
            (None, Some(a)) => Doc::Rdf(a),
            (None, None) => Doc::Sparql(self.ws.closed_query(key)?),
        })
    }
}
