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
//! A change to a layer is acted on in two steps: [`Layers::relayer`] says
//! what the new settings change, the server acts on that, and
//! [`Layers::commit`] makes them current.

use super::client::Client;
use crate::settings::{Layer, SETTINGS_FILE, Settings, read_settings_file, settings_file};
use lsp_server::RequestId;
use lsp_types::request::Request as _;
use lsp_types::{ConfigurationItem, ConfigurationParams};
use serde_json::Value;
use std::path::PathBuf;

pub(super) struct Layers {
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
    /// The layers at startup: the settings file (and its warning) and the
    /// client's `initializationOptions`.
    pub(super) fn new(
        (file, file_error): (Value, Option<String>),
        init_options: Value,
        config_pull: bool,
    ) -> Layers {
        let settings =
            Settings::from_layers([(Layer::File, &file), (Layer::Client, &init_options)]);
        Layers {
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
    /// `initializationOptions` as well as the previous section, and the
    /// answer to a request sent before it. False when there is no section
    /// (Null), and nothing changed.
    pub(super) fn set_config(&mut self, section: Value) -> bool {
        if section.is_null() {
            return false;
        }
        self.init_options = Value::Null;
        self.config = section;
        self.config_request = None;
        true
    }

    /// `turtle-lsp.json` changed on disk: read it again from `root`. An
    /// invalid file counts as absent; the warning to show, if any.
    pub(super) fn reload_file(&mut self, root: Option<&PathBuf>) -> Option<String> {
        let (file, error) = read_file(root);
        self.file = file;
        error
    }

    /// `turtle-lsp.json`'s bytes as a host without the disk read them
    /// (`None`: there is none), read as [`Layers::reload_file`] reads the
    /// file on disk.
    pub(super) fn set_file(&mut self, bytes: Option<Vec<u8>>) -> Option<String> {
        let read = bytes.map(|b| settings_file(b, SETTINGS_FILE));
        let (file, error) = file_layer(read.transpose());
        self.file = file;
        error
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

    /// The client answered request `id` with `item`, the first item of the
    /// result (None for an error): whether the layers changed. Only the
    /// pending `workspace/configuration` request counts. Its section
    /// replaces the last one, as [`Layers::set_config`]; `null` says the
    /// client has none, and clears it (not `initializationOptions`).
    pub(super) fn answered(&mut self, id: &RequestId, item: Option<Value>) -> bool {
        if self.config_request.as_ref() != Some(id) {
            return false;
        }
        self.config_request = None;
        match item {
            None => false,
            Some(Value::Null) => !std::mem::take(&mut self.config).is_null(),
            Some(section) => self.set_config(section),
        }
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

/// The settings layer from `turtle-lsp.json` at `root`, and the warning to
/// show for it, if any: Null when there is no root, no file, or a bad file;
/// the warning names the keys of a good file that it may not set.
pub(super) fn read_file(root: Option<&PathBuf>) -> (Value, Option<String>) {
    file_layer(root.map_or(Ok(None), |r| read_settings_file(r)))
}

/// The settings layer of a settings file as read, and the warning to show
/// for it, as [`read_file`] says.
fn file_layer(read: Result<Option<Value>, String>) -> (Value, Option<String>) {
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
        let mut l = Layers::new(
            (Value::Null, None),
            json!({"format": {"lineWidth": 80}}),
            false,
        );
        assert_eq!(l.settings().format_line_width, 80);
        configure(&mut l, json!({"codeLens": {"references": false}}));
        assert_eq!(l.settings().format_line_width, 100);
        assert!(!l.settings().code_lens_references);

        // Under the section, the settings file shows through.
        let file = (json!({"format": {"lineWidth": 90}}), None);
        let mut l = Layers::new(file, json!({"format": {"lineWidth": 80}}), false);
        assert_eq!(l.settings().format_line_width, 80);
        configure(&mut l, json!({}));
        assert_eq!(l.settings().format_line_width, 90);
        // No section: the client keeps what it sent.
        let mut l = Layers::new(
            (Value::Null, None),
            json!({"format": {"lineWidth": 80}}),
            false,
        );
        assert_eq!(configure(&mut l, Value::Null), None);
        assert_eq!(l.settings().format_line_width, 80);
    }

    #[test]
    fn relayer_reports_what_changed_and_commits_nothing_itself() {
        let mut l = Layers::new((Value::Null, None), Value::Null, false);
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
        let mut l = Layers::new((Value::Null, None), Value::Null, false);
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
        let mut l = Layers::new((Value::Null, None), Value::Null, false);
        l.request_config(&mut client);
        assert!(rx.try_iter().next().is_none());
        let mut l = Layers::new((Value::Null, None), Value::Null, true);
        l.request_config(&mut client);
        let id = match rx.try_iter().next().unwrap() {
            lsp_server::Message::Request(r) => {
                assert_eq!(r.method, "workspace/configuration");
                r.id
            }
            other => panic!("{other:?}"),
        };
        let item = || Some(json!({}));
        assert!(!l.answered(&RequestId::from(99), item()));
        assert!(l.answered(&id, item()));
        assert!(!l.answered(&id, item()), "answered once");
    }

    /// Whatever order the client pushes its section, is asked for it and
    /// answers, the newest thing it said is in force: a push over an earlier
    /// request's answer, the answer to the last request over older ones,
    /// and `null` as "no section". `initializationOptions` (width 80) count
    /// until the client sends a section; the default width is 100.
    #[test]
    fn the_last_word_of_the_client_wins_in_every_order() {
        #[derive(Clone, Copy)]
        enum Event {
            /// `didChangeConfiguration` with the section, of this width.
            Push(u32),
            /// `didChangeConfiguration` with `turtle: null`.
            PushNull,
            /// The server asks (a `didChangeConfiguration` without the key).
            Ask,
            /// Request `n` (counted from 0) answered with this width.
            Answer(usize, u32),
            /// Request `n` answered `[null]`.
            AnswerNull(usize),
            /// Request `n` answered with an error.
            Error(usize),
        }
        use Event::*;
        let table: &[(&[Event], u32)] = &[
            (&[], 80),
            (&[Push(400)], 400),
            (&[PushNull], 80),
            (&[Push(400), PushNull], 400),
            (&[Ask, Answer(0, 300)], 300),
            (&[Ask, Push(400), Answer(0, 300)], 400),
            (&[Ask, Push(400), AnswerNull(0)], 400),
            (&[Ask, Push(400), Ask, Answer(1, 300)], 300),
            (&[Ask, AnswerNull(0)], 80),
            (&[Push(400), Ask, AnswerNull(0)], 100),
            (&[Ask, Answer(0, 300), Ask, AnswerNull(1)], 100),
            (&[Ask, Ask, Answer(0, 300), Answer(1, 200)], 200),
            (&[Ask, Ask, Answer(1, 200), Answer(0, 300)], 200),
            (&[Ask, Error(0)], 80),
            (&[Ask, Answer(0, 300), Ask, Error(1)], 300),
            (&[Ask, Answer(0, 300), Answer(0, 200)], 300),
        ];
        let (tx, _rx) = crate::server::wire::memory();
        let mut client = Client::new(tx);
        let width = |w: u32| json!({"format": {"lineWidth": w}});
        for (row, (events, expected)) in table.iter().enumerate() {
            let mut l = Layers::new((Value::Null, None), width(80), true);
            let mut asked = Vec::new();
            for e in *events {
                let changed = match *e {
                    Push(w) => l.set_config(width(w)),
                    PushNull => l.set_config(Value::Null),
                    Ask => {
                        l.request_config(&mut client);
                        asked.push(RequestId::from(format!(
                            "turtle-{}",
                            client.next_number() - 1
                        )));
                        false
                    }
                    Answer(n, w) => l.answered(&asked[n], Some(width(w))),
                    AnswerNull(n) => l.answered(&asked[n], Some(Value::Null)),
                    Error(n) => l.answered(&asked[n], None),
                };
                if let Some(change) = changed.then(|| l.relayer()).flatten() {
                    l.commit(change);
                }
            }
            assert_eq!(l.settings().format_line_width, *expected, "row {row}");
        }
    }
}
