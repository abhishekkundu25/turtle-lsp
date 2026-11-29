//! The settings and the layers they are made of: `turtle-lsp.json` at the
//! first workspace root, `initializationOptions` and the last `turtle`
//! configuration section, in that order over the defaults.
//!
//! The first configuration section the client sends (in
//! `didChangeConfiguration` or a `workspace/configuration` answer) replaces
//! `initializationOptions`: the client's latest view of its settings
//! supersedes its start-up snapshot, so a key the user removed falls back to
//! `turtle-lsp.json` or the default.
//!
//! `turtle-lsp.json` comes from one [`FileSource`], fixed at startup: the
//! file on disk, or an open document of that name ([`Documents`]), for a
//! server whose workspace is the documents its host opens. Either way the
//! text is read by [`Layers::reload_file`], which takes it as untrusted
//! (`Layer::File`).
//!
//! A change to a layer is acted on in two steps: [`Layers::relayer`] says
//! what the new settings change, the server acts on that, and
//! [`Layers::commit`] makes them current.

use super::client::Client;
use crate::analysis::{Encoding, LineStarts};
use crate::settings::{Layer, SETTINGS_FILE, Settings, parse_settings_file, read_settings_file};
use lsp_server::RequestId;
use lsp_types::request::Request as _;
use lsp_types::{ConfigurationItem, ConfigurationParams, TextDocumentContentChangeEvent};
use rustc_hash::{FxHashMap, FxHashSet};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Where `turtle-lsp.json` comes from.
pub(super) enum FileSource {
    /// The file at the first workspace root (`root`), on disk: read at
    /// startup and again when the client's watchers report it changed.
    Disk { root: PathBuf },
    /// An open document named `turtle-lsp.json` (see [`Documents`]).
    Document(Documents),
}

/// The open documents below the first workspace folder, for the settings
/// document: `turtle-lsp.json` at the folder's top while it is open; else,
/// while every open document sits in one folder at the top (a project the
/// host imported or opened as a folder), the one at that folder's top. The
/// server keeps every `turtle-lsp.json` out of the workspace. The settings
/// document is read when it opens, is saved and closes, as a file on disk
/// changes when it is saved; an edit waits for the save. It is read again
/// when another document becomes the settings document.
pub(super) struct Documents {
    /// The folder's URI, ending in '/'.
    root: String,
    /// The texts of the open `turtle-lsp.json` documents that can be the
    /// settings document, by URI.
    texts: FxHashMap<String, String>,
    /// The open documents below the folder, by URI.
    open: FxHashSet<String>,
    /// Per name at the top of the folder ("" for a file there), how many
    /// of them are at or below it.
    tops: FxHashMap<String, usize>,
}

impl Documents {
    /// The name at the top of the folder that `uri` is at or below ("" for
    /// a file at the top), and whether `uri` can be the settings document.
    fn place<'u>(&self, uri: &'u str) -> Option<(&'u str, bool)> {
        let rest = uri.strip_prefix(&self.root)?;
        Some(match rest.split_once('/') {
            None => ("", rest == SETTINGS_FILE),
            Some((top, below)) => (top, below == SETTINGS_FILE),
        })
    }

    /// The URI of the settings document, if it is open.
    fn chosen(&self) -> Option<String> {
        let top = format!("{}{SETTINGS_FILE}", self.root);
        if self.texts.contains_key(&top) {
            return Some(top);
        }
        let mut tops = self.tops.keys();
        let (Some(folder), None) = (tops.next(), tops.next()) else {
            return None;
        };
        let inner = format!("{}{folder}/{SETTINGS_FILE}", self.root);
        (!folder.is_empty() && self.texts.contains_key(&inner)).then_some(inner)
    }

    fn text(&self) -> Option<&String> {
        self.texts.get(&self.chosen()?)
    }
}

impl FileSource {
    /// The settings documents of the workspace folder `root`, as the client
    /// names it in `initialize`.
    pub(super) fn document(root: &str) -> Option<FileSource> {
        let dir = format!("{}/", root.trim_end_matches('/'));
        let top = url::Url::parse(&dir).ok()?.join(SETTINGS_FILE).ok()?;
        let top = crate::workspace::normalize_uri(top.as_str());
        Some(FileSource::Document(Documents {
            root: top.strip_suffix(SETTINGS_FILE)?.to_string(),
            texts: FxHashMap::default(),
            open: FxHashSet::default(),
            tops: FxHashMap::default(),
        }))
    }

    /// The settings layer and the warning to show for it, if any: Null when
    /// there is no file or a bad one; the warning names the keys of a good
    /// file that it may not set.
    fn read(&self) -> (Value, Option<String>) {
        let read = match self {
            FileSource::Disk { root } => read_settings_file(root),
            FileSource::Document(docs) => docs
                .text()
                .map(|t| parse_settings_file(&SETTINGS_FILE, t.as_bytes()))
                .transpose(),
        };
        match read {
            Ok(Some(v)) => {
                let (_, ignored) = Settings::layered([(Layer::File, &v)]);
                let warning = ignored
                    .message(SETTINGS_FILE)
                    .map(|m| format!("turtle-lsp: {m}"));
                (v, warning)
            }
            Err(e) => (
                Value::Null,
                Some(format!("turtle-lsp: {e}; its settings are ignored")),
            ),
            Ok(None) => (Value::Null, None),
        }
    }
}

pub(super) struct Layers {
    /// Where `turtle-lsp.json` comes from: none without a workspace folder.
    source: Option<FileSource>,
    /// `turtle-lsp.json` (Null when absent or invalid).
    file: Value,
    /// The warning about `turtle-lsp.json` at startup (unusable, or keys it
    /// may not set), shown once started.
    file_error: Option<String>,
    init_options: Value,
    /// The last `turtle` configuration section.
    config: Value,
    /// The defaults overridden by the layers.
    settings: Settings,
    /// The client can answer `workspace/configuration`.
    config_pull: bool,
    /// The pending `workspace/configuration` request.
    config_request: Option<RequestId>,
}

/// What new settings change, before they are made current.
pub(super) struct SettingsChange {
    settings: Settings,
    prefixes: bool,
    network: bool,
    queries_only: bool,
}

impl SettingsChange {
    /// The new settings.
    pub(super) fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The `prefixes` setting changed.
    pub(super) fn prefixes(&self) -> bool {
        self.prefixes
    }

    /// `imports.network` changed.
    pub(super) fn network(&self) -> bool {
        self.network
    }

    /// Only `query.*` settings changed, which queries read when they run
    /// (see [`Settings::differ_only_in_queries`]).
    pub(super) fn queries_only(&self) -> bool {
        self.queries_only
    }
}

impl Layers {
    /// The layers at startup: the settings file from `source` (and its
    /// warning) and the client's `initializationOptions`.
    pub(super) fn new(
        source: Option<FileSource>,
        init_options: Value,
        config_pull: bool,
    ) -> Layers {
        let (file, file_error) = source.as_ref().map(FileSource::read).unwrap_or_default();
        let settings =
            Settings::from_layers([(Layer::File, &file), (Layer::Client, &init_options)]);
        Layers {
            source,
            file,
            file_error,
            init_options,
            config: Value::Null,
            settings,
            config_pull,
            config_request: None,
        }
    }

    pub(super) fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The startup warning about `turtle-lsp.json`, once.
    pub(super) fn take_file_error(&mut self) -> Option<String> {
        self.file_error.take()
    }

    /// The client's `turtle` configuration section changed. It replaces
    /// `initializationOptions` as well as the previous section. False when
    /// there is no section (Null), and nothing changed.
    pub(super) fn set_config(&mut self, section: Value) -> bool {
        if section.is_null() {
            return false;
        }
        self.init_options = Value::Null;
        self.config = section;
        true
    }

    /// `turtle-lsp.json` changed: read it again from its source. An invalid
    /// file counts as absent; the warning to show, if any.
    pub(super) fn reload_file(&mut self) -> Option<String> {
        let (file, error) = self
            .source
            .as_ref()
            .map(FileSource::read)
            .unwrap_or_default();
        self.file = file;
        error
    }

    /// `path` is the settings file on disk ([`FileSource::Disk`]).
    pub(super) fn is_file(&self, path: &Path) -> bool {
        matches!(&self.source, Some(FileSource::Disk { root }) if root.join(SETTINGS_FILE) == path)
    }

    /// The document `uri` opened, with `text` when it is named
    /// `turtle-lsp.json`: whether the settings document changed, so the
    /// file is read again ([`FileSource::Document`]).
    pub(super) fn document_opened(&mut self, uri: &str, text: Option<String>) -> bool {
        self.documents_changed(uri, |docs, top, settings| {
            if docs.open.insert(uri.to_string()) {
                *docs.tops.entry(top.to_string()).or_default() += 1;
            }
            if let (true, Some(text)) = (settings, text) {
                docs.texts.insert(uri.to_string(), text);
            }
        })
    }

    /// The document `uri` closed: whether the settings document changed.
    pub(super) fn document_closed(&mut self, uri: &str) -> bool {
        self.documents_changed(uri, |docs, top, _| {
            if !docs.open.remove(uri) {
                return;
            }
            if let Some(n) = docs.tops.get_mut(top) {
                *n -= 1;
                if *n == 0 {
                    docs.tops.remove(top);
                }
            }
            docs.texts.remove(uri);
        })
    }

    /// `change` on the open documents for `uri`; whether the settings
    /// document is another one now, or is `uri`.
    fn documents_changed(
        &mut self,
        uri: &str,
        change: impl FnOnce(&mut Documents, &str, bool),
    ) -> bool {
        let Some(FileSource::Document(docs)) = &mut self.source else {
            return false;
        };
        let Some((top, settings)) = docs.place(uri) else {
            return false;
        };
        let before = docs.chosen();
        change(docs, top, settings);
        let after = docs.chosen();
        before != after || after.as_deref() == Some(uri)
    }

    /// The text of the open `turtle-lsp.json` document `uri` that can be the
    /// settings document, to edit.
    pub(super) fn document_text(&mut self, uri: &str) -> Option<&mut String> {
        match &mut self.source {
            Some(FileSource::Document(docs)) => docs.texts.get_mut(uri),
            _ => None,
        }
    }

    /// `uri` is the settings document.
    pub(super) fn is_document(&self, uri: &str) -> bool {
        matches!(&self.source, Some(FileSource::Document(docs)) if docs.chosen().as_deref() == Some(uri))
    }

    /// Ask the client for its `turtle` section, when it can answer.
    pub(super) fn request_config(&mut self, client: &mut Client) {
        if !self.config_pull {
            return;
        }
        let params = ConfigurationParams {
            items: vec![ConfigurationItem {
                scope_uri: None,
                section: Some("turtle".into()),
            }],
        };
        let id = client.request(lsp_types::request::WorkspaceConfiguration::METHOD, params);
        self.config_request = Some(id);
    }

    /// The client answered request `id`: whether it is the pending
    /// `workspace/configuration` request (which is no longer pending).
    pub(super) fn config_answered(&mut self, id: &RequestId) -> bool {
        if self.config_request.as_ref() != Some(id) {
            return false;
        }
        self.config_request = None;
        true
    }

    /// The settings recomputed from the layers, when they differ from the
    /// current ones: what they change. Nothing is current until
    /// [`Layers::commit`].
    pub(super) fn relayer(&self) -> Option<SettingsChange> {
        let new = Settings::from_layers([
            (Layer::File, &self.file),
            (Layer::Client, &self.init_options),
            (Layer::Client, &self.config),
        ]);
        if new == self.settings {
            return None;
        }
        Some(SettingsChange {
            prefixes: new.prefixes != self.settings.prefixes,
            network: new.imports_network != self.settings.imports_network,
            queries_only: new.differ_only_in_queries(&self.settings),
            settings: new,
        })
    }

    /// Make the settings of `change` current.
    pub(super) fn commit(&mut self, change: SettingsChange) {
        self.settings = change.settings;
    }
}

/// Apply the client's edits `changes` to `text`, each in the text the ones
/// before it left. A position that converts to no offset skips its change,
/// as the workspace's edits do.
pub(super) fn apply_changes(
    text: &mut String,
    changes: Vec<TextDocumentContentChangeEvent>,
    enc: Encoding,
) {
    for ch in changes {
        let Some(r) = ch.range else {
            *text = ch.text;
            continue;
        };
        let lines = LineStarts::new(text);
        let (Some(s), Some(e)) = (
            lines.offset(text, enc, r.start),
            lines.offset(text, enc, r.end),
        ) else {
            continue;
        };
        let (s, e) = (s.min(e) as usize, e.max(s) as usize);
        text.replace_range(s.min(text.len())..e.min(text.len()), &ch.text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Set `section` and make what it changes current; what it changed.
    fn configure(l: &mut Layers, section: Value) -> Option<(bool, bool)> {
        if !l.set_config(section) {
            return None;
        }
        let change = l.relayer()?;
        let what = (change.prefixes(), change.network());
        l.commit(change);
        Some(what)
    }

    #[test]
    fn a_configuration_section_replaces_the_initialization_options() {
        let mut l = Layers::new(None, json!({"format": {"lineWidth": 80}}), false);
        assert_eq!(l.settings().format_line_width, 80);
        configure(&mut l, json!({"codeLens": {"references": false}}));
        assert_eq!(l.settings().format_line_width, 100);
        assert!(!l.settings().code_lens_references);

        // Under the section, the settings file shows through.
        let file = FileSource::document("file:///w").unwrap();
        let mut l = Layers::new(Some(file), json!({"format": {"lineWidth": 80}}), false);
        let json = r#"{"format": {"lineWidth": 90}}"#;
        assert!(l.document_opened("file:///w/turtle-lsp.json", Some(json.into())));
        assert!(l.reload_file().is_none());
        assert_eq!(l.settings().format_line_width, 80);
        configure(&mut l, json!({}));
        assert_eq!(l.settings().format_line_width, 90);
        // No section: the client keeps what it sent.
        let mut l = Layers::new(None, json!({"format": {"lineWidth": 80}}), false);
        assert_eq!(configure(&mut l, Value::Null), None);
        assert_eq!(l.settings().format_line_width, 80);
    }

    /// The settings document is the open `turtle-lsp.json` at the top; else,
    /// while every open document is in one folder at the top, the one at
    /// that folder's top (an imported project); other ones are inert.
    #[test]
    fn the_settings_document_is_the_top_one_or_the_one_folders() {
        let mut l = Layers::new(FileSource::document("file:///w"), Value::Null, false);
        let width = |l: &mut Layers| {
            l.reload_file();
            let change = l.relayer();
            if let Some(c) = change {
                l.commit(c);
            }
            l.settings().format_line_width
        };
        let w = |n: u32| Some(format!(r#"{{"format": {{"lineWidth": {n}}}}}"#));
        // An imported project: its own settings once they open.
        assert!(!l.document_opened("file:///w/p/a.ttl", None));
        assert!(!l.document_opened("file:///w/p/q/turtle-lsp.json", w(70)));
        assert!(l.document_opened("file:///w/p/turtle-lsp.json", w(80)));
        assert_eq!(width(&mut l), 80);
        assert!(l.is_document("file:///w/p/turtle-lsp.json"));
        // A file outside the folder: the project is no longer the workspace.
        assert!(l.document_opened("file:///w/b.ttl", None));
        assert_eq!(width(&mut l), 100);
        assert!(l.document_closed("file:///w/b.ttl"));
        assert_eq!(width(&mut l), 80);
        // A close of what is not open, or a second open, counts for nothing.
        assert!(!l.document_closed("file:///w/c.ttl"));
        assert!(!l.document_opened("file:///w/p/a.ttl", None));
        assert!(!l.document_closed("file:///w/p/a.ttl"));
        assert!(l.document_opened("file:///w/c.ttl", None));
        assert!(l.document_closed("file:///w/c.ttl"));
        assert!(!l.document_opened("file:///w/p/a.ttl", None));
        // The one at the top comes first.
        assert!(l.document_opened("file:///w/turtle-lsp.json", w(90)));
        assert_eq!(width(&mut l), 90);
        assert!(!l.document_closed("file:///w/p/a.ttl"));
        assert!(l.document_closed("file:///w/turtle-lsp.json"));
        assert_eq!(width(&mut l), 80);
        assert!(l.document_closed("file:///w/p/turtle-lsp.json"));
        assert_eq!(width(&mut l), 100);
        // On disk, the documents are not the settings.
        let mut l = Layers::new(
            Some(FileSource::Disk { root: "/w".into() }),
            Value::Null,
            false,
        );
        assert!(!l.document_opened("file:///w/turtle-lsp.json", w(90)));
    }

    #[test]
    fn relayer_reports_what_changed_and_commits_nothing_itself() {
        let mut l = Layers::new(None, Value::Null, false);
        assert!(l.relayer().is_none(), "nothing changed");
        assert!(l.set_config(json!({"prefixes": {"ex": "http://example.org/"}})));
        let change = l.relayer().expect("a change");
        assert!(change.prefixes() && !change.network());
        assert_eq!(
            change.settings().prefixes.get("ex").map(String::as_str),
            Some("http://example.org/")
        );
        assert!(l.settings().prefixes.is_empty(), "not current yet");
        l.commit(change);
        assert!(!l.settings().prefixes.is_empty());
        assert!(l.relayer().is_none());
        // Another setting is a change that is neither.
        let change = configure(
            &mut l,
            json!({"prefixes": {"ex": "http://example.org/"}, "format": {"lineWidth": 70}}),
        );
        assert_eq!(change, Some((false, false)));
        let change = configure(&mut l, json!({"imports": {"network": true}}));
        assert_eq!(change, Some((true, true)));
    }

    #[test]
    fn a_change_to_query_settings_alone_is_queries_only() {
        let mut l = Layers::new(None, Value::Null, false);
        let queries_only = |l: &mut Layers, section: Value| {
            assert!(l.set_config(section));
            let change = l.relayer().expect("a change");
            let only = change.queries_only();
            l.commit(change);
            only
        };
        for query in [
            json!({"reasoning": "default"}),
            json!({"reasoning": "default", "maxRows": 5}),
            json!({"reasoning": "default", "maxRows": 5, "timeoutSeconds": 3}),
            json!({"reasoning": "default", "maxRows": 5, "timeoutSeconds": 3, "maxBufferedRows": 9}),
        ] {
            assert!(queries_only(&mut l, json!({"query": query})), "{query}");
        }
        assert!(!queries_only(
            &mut l,
            json!({"query": {"reasoning": "default", "maxRows": 5, "timeoutSeconds": 3, "maxBufferedRows": 9}, "reasoning": {"rules": "complete"}})
        ));
        assert!(!queries_only(
            &mut l,
            json!({"query": {"reasoning": "off"}, "reasoning": {"rules": "off"}})
        ));
    }

    #[test]
    fn the_configuration_request_is_sent_only_to_a_client_that_answers_it() {
        let (tx, rx) = crate::server::wire::memory();
        let mut client = Client::new(tx);
        let mut l = Layers::new(None, Value::Null, false);
        l.request_config(&mut client);
        assert!(rx.try_iter().next().is_none());
        let mut l = Layers::new(None, Value::Null, true);
        l.request_config(&mut client);
        let id = match rx.try_iter().next().unwrap() {
            lsp_server::Message::Request(r) => {
                assert_eq!(r.method, "workspace/configuration");
                r.id
            }
            other => panic!("{other:?}"),
        };
        assert!(!l.config_answered(&RequestId::from(99)));
        assert!(l.config_answered(&id));
        assert!(!l.config_answered(&id), "answered once");
    }
}
