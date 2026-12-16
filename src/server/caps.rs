//! What the client declared it accepts, read once from its `initialize`
//! params: each answer asks this value, not the params.

use lsp_server::RequestId;
use lsp_types::{InitializeParams, MarkupKind};
use serde_json::Value;

/// The client's capabilities that shape the server's answers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ClientCaps {
    /// The client resolves a code action's edit lazily (`codeAction/resolve`):
    /// it names `edit` in `resolveSupport` and sends the action's `data`
    /// back (`dataSupport`).
    pub(super) resolve_edits: bool,
    /// The client takes snippets in completion items (`snippetSupport`).
    pub(super) snippets: bool,
    /// The client takes change annotations in workspace edits
    /// (`workspace.workspaceEdit.changeAnnotationSupport`, with
    /// `documentChanges`): a rename asks to confirm its RDF/XML edits.
    pub(super) change_annotations: bool,
    /// The client reads hovers as plain text only: it lists formats for
    /// them (`hover.contentFormat`) and Markdown is not one.
    pub(super) plain_hover: bool,
    /// The same for completion documentation
    /// (`completionItem.documentationFormat`).
    pub(super) plain_documentation: bool,
    /// The client takes code actions as literals
    /// (`codeActionLiteralSupport`); without, it runs commands only and is
    /// offered no code actions.
    pub(super) code_action_literals: bool,
    /// The client shows document symbols as a tree
    /// (`hierarchicalDocumentSymbolSupport`); else it gets them flat.
    pub(super) hierarchical_symbols: bool,
    /// The client can register file watchers dynamically.
    pub(super) watch_dynamic: bool,
    /// The registration of the file watchers, asked and not yet answered.
    watchers: Option<RequestId>,
}

impl ClientCaps {
    /// As `params` (and `raw`, the same params as JSON) declare.
    pub(super) fn of(params: &InitializeParams, raw: &Value) -> ClientCaps {
        let text_document = params.capabilities.text_document.as_ref();
        let code_action = text_document.and_then(|t| t.code_action.as_ref());
        let resolve_edits = code_action.is_some_and(|c| {
            c.data_support == Some(true)
                && c.resolve_support
                    .as_ref()
                    .is_some_and(|r| r.properties.iter().any(|p| p == "edit"))
        });
        let snippets = text_document
            .and_then(|t| t.completion.as_ref())
            .and_then(|c| c.completion_item.as_ref())
            .and_then(|i| i.snippet_support)
            .unwrap_or(false);
        let change_annotations = raw
            .pointer("/capabilities/workspace/workspaceEdit/documentChanges")
            .and_then(Value::as_bool)
            == Some(true)
            && raw
                .pointer("/capabilities/workspace/workspaceEdit/changeAnnotationSupport")
                .is_some_and(Value::is_object);
        // Only Markdown has marks to lose; no list is the protocol's default.
        let plain = |formats: Option<&Vec<MarkupKind>>| {
            formats.is_some_and(|f| !f.is_empty() && !f.contains(&MarkupKind::Markdown))
        };
        let plain_hover = plain(
            text_document
                .and_then(|t| t.hover.as_ref())
                .and_then(|h| h.content_format.as_ref()),
        );
        let plain_documentation = plain(
            text_document
                .and_then(|t| t.completion.as_ref())
                .and_then(|c| c.completion_item.as_ref())
                .and_then(|i| i.documentation_format.as_ref()),
        );
        let watch_dynamic = params
            .capabilities
            .workspace
            .as_ref()
            .and_then(|w| w.did_change_watched_files.as_ref())
            .and_then(|d| d.dynamic_registration)
            == Some(true);
        let code_action_literals =
            code_action.is_some_and(|c| c.code_action_literal_support.is_some());
        let hierarchical_symbols = text_document
            .and_then(|t| t.document_symbol.as_ref())
            .and_then(|d| d.hierarchical_document_symbol_support)
            == Some(true);
        ClientCaps {
            hierarchical_symbols,
            code_action_literals,
            watch_dynamic,
            watchers: None,
            resolve_edits,
            snippets,
            change_annotations,
            plain_hover,
            plain_documentation,
        }
    }

    /// The file watchers' registration was asked as request `id`.
    pub(super) fn watchers_asked(&mut self, id: RequestId) {
        self.watchers = Some(id);
    }

    /// The client answered request `id`, `ok` or with an error: whether that
    /// confirms the file watchers' registration.
    pub(super) fn watchers_confirmed(&mut self, id: &RequestId, ok: bool) -> bool {
        self.watchers.take_if(|w| w == id).is_some() && ok
    }
}
