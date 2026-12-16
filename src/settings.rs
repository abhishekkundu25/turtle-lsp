//! Client settings: the `turtle` section of the editor's configuration.
//!
//! Read from `initializationOptions` and from `workspace/didChangeConfiguration`,
//! on top of an optional `turtle-lsp.json` at the workspace root (see
//! [`read_settings_file`]). Both nested (`{"inlayHints": {"labels": "all"}}`) and dotted
//! (`{"inlayHints.labels": "all"}`) keys are accepted. Unknown keys and values
//! of the wrong type are ignored, so a bad setting never stops the server.
//!
//! The settings file is untrusted: a cloned repository ships it. It cannot turn
//! on network fetching or lift a resource limit above the defaults (see
//! [`Layer::File`]); what it tried is reported in [`Ignored`].

use crate::syntax::PrefixMap;
use serde_json::Value;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

/// The workspace settings file, read from the workspace root.
pub(crate) const SETTINGS_FILE: &str = "turtle-lsp.json";

/// The largest `turtle-lsp.json` that is read.
pub(crate) const SETTINGS_FILE_MAX_BYTES: u64 = 1 << 20;

/// The settings in `<root>/turtle-lsp.json`: a JSON object with the keys of the
/// editor's `turtle` section, nested or dotted, optionally wrapped in a
/// top-level `"turtle"` object. `Ok(None)` when there is no such file; `Err`
/// with a message for the user when it cannot be read, is larger than 1 MB, is
/// not JSON, or is not an object.
pub(crate) fn read_settings_file(root: &Path) -> Result<Option<Value>, String> {
    let path = root.join(SETTINGS_FILE);
    let file = match std::fs::File::open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let mut bytes = Vec::new();
    file.take(SETTINGS_FILE_MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    settings_file(bytes, &path.display().to_string()).map(Some)
}

/// The settings in `bytes`, the contents of a `turtle-lsp.json` that the
/// messages call `name`, as [`read_settings_file`] reads them.
pub(crate) fn settings_file(bytes: Vec<u8>, name: &str) -> Result<Value, String> {
    if bytes.len() as u64 > SETTINGS_FILE_MAX_BYTES {
        return Err(format!(
            "{name}: larger than {} MB",
            SETTINGS_FILE_MAX_BYTES >> 20
        ));
    }
    let text = String::from_utf8(bytes).map_err(|_| format!("{name}: not valid UTF-8"))?;
    // A leading byte order mark is no character of the file.
    match serde_json::from_str::<Value>(text.strip_prefix('\u{feff}').unwrap_or(&text)) {
        Ok(v @ Value::Object(_)) => Ok(v),
        Ok(_) => Err(format!("{name}: expected a JSON object")),
        Err(e) => Err(format!("{name}: {e}")),
    }
}

/// `n` seconds as a [`Duration`]; `None` when `n` is negative, NaN, infinite
/// or too large to hold (`Duration::from_secs_f64` panics on those).
pub fn seconds(n: f64) -> Option<Duration> {
    Duration::try_from_secs_f64(n).ok()
}

/// Where a settings layer comes from, which decides how far it is trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// `turtle-lsp.json`: any repository can ship one, so it cannot turn on
    /// `imports.network` or set `query.timeoutSeconds`, `query.maxRows`,
    /// `query.maxBufferedRows`, `shacl.maxTriples` or `reasoning.maxTriples`
    /// beyond their defaults (0, "no limit", counts as beyond). A value past
    /// the default is replaced by the default.
    File,
    /// The editor (`initializationOptions`, the configuration section) and
    /// the command-line flags: the user's own choice.
    Client,
}

/// What the layers asked for and did not get.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Ignored {
    /// Keys the settings file may not set that way.
    pub(crate) untrusted: Vec<&'static str>,
    /// Keys whose number of seconds is negative or too large to hold, with
    /// the value as written.
    pub(crate) out_of_range: Vec<(&'static str, String)>,
}

impl Ignored {
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.untrusted.is_empty() && self.out_of_range.is_empty()
    }

    /// One sentence for the user, naming the keys; `None` when nothing was
    /// ignored. `source` is the file name.
    pub(crate) fn message(&self, source: &str) -> Option<String> {
        let mut parts = Vec::new();
        if !self.untrusted.is_empty() {
            parts.push(format!(
                "ignored {}: a settings file cannot turn on network access or raise a limit \
                 past its default; set them in the editor or on the command line",
                self.untrusted.join(", ")
            ));
        }
        if !self.out_of_range.is_empty() {
            let keys: Vec<String> = self
                .out_of_range
                .iter()
                .map(|(k, v)| format!("{k} needs a number of seconds, not {v}"))
                .collect();
            parts.push(keys.join("; "));
        }
        (!parts.is_empty()).then(|| format!("{source}: {}", parts.join("; ")))
    }

    fn untrusted(&mut self, key: &'static str) {
        if !self.untrusted.contains(&key) {
            self.untrusted.push(key);
        }
    }

    fn out_of_range(&mut self, key: &'static str, v: &Value) {
        if !self.out_of_range.iter().any(|(k, _)| *k == key) {
            self.out_of_range.push((key, v.to_string()));
        }
    }
}

/// Which terms get a label inlay hint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InlayLabels {
    /// Only terms whose IRI does not say what they are (e.g. `ex:P1234`).
    #[default]
    Opaque,
    All,
    Off,
}

/// How SHACL results treat `owl:imports` that are not loaded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum UnresolvedImports {
    /// Results the missing data could change are lowered to warnings and
    /// say so.
    #[default]
    Soften,
    /// As if the imports were empty: full severity, no note.
    Ignore,
}

/// Which rules reasoning runs (`reasoning.rules`), as TurbOWL's switches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reasoning {
    /// No reasoning: no thread, no state, every answer as without it.
    #[default]
    Off,
    /// TurbOWL's default switches.
    Default,
    /// Every W3C OWL 2 RL rule: slower, and its proofs can be slow.
    Complete,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Prefixes available in every file (on top of any `prefixes.ttl`).
    pub(crate) prefixes: PrefixMap,
    pub(crate) inlay_hint_labels: InlayLabels,
    pub(crate) shacl_enabled: bool,
    /// SHACL validation is skipped when the data has more triples than this.
    pub(crate) shacl_max_triples: u64,
    /// Validate about a second after typing stops, not only on save.
    pub(crate) shacl_on_type: bool,
    pub(crate) reasoning: Reasoning,
    /// Reasoning is skipped when the workspace has more triples than this.
    pub(crate) reasoning_max_triples: u64,
    /// TurbOWL's findings as diagnostics (`reasoning.diagnostics`). Off by
    /// default: a project's SHACL shapes often check the same rules.
    pub(crate) reasoning_diagnostics: bool,
    pub(crate) lint_undescribed_terms: bool,
    /// `lint.ignore`: diagnostic codes never reported. Unlike other keys, the
    /// layers add up.
    pub(crate) lint_ignore: Vec<String>,
    /// `lint.enable`: off-by-default checks switched on
    /// ([`crate::features::curation::OPT_IN`]); the layers add up, and
    /// `lint.ignore` wins.
    pub(crate) lint_enable: Vec<String>,
    /// Fetch `owl:imports` over the network.
    pub(crate) imports_network: bool,
    pub(crate) imports_unresolved: UnresolvedImports,
    pub(crate) format_line_width: u32,
    /// "N references" lenses above the subjects a document describes.
    pub(crate) code_lens_references: bool,
    /// Diagnose the workspace files that are not open, in the background.
    pub(crate) diagnostics_workspace: bool,
    /// Parse only the statements around an edit (the statement splice);
    /// off, every edit parses the whole document.
    pub(crate) parse_incremental: bool,
    /// `rename.rdfXml`: a rename edits the RDF/XML documents (`.owl`,
    /// `.rdf`) that use the IRI; off, it is refused when one does.
    pub(crate) rename_rdfxml: bool,
    /// "Run query" stops a query after this long; `None` (0) for no limit.
    pub query_timeout: Option<Duration>,
    /// "Run query" keeps at most this many rows (or triples) of an answer;
    /// `None` (0) keeps all.
    pub query_max_rows: Option<usize>,
    /// "Run query" stops a query that keeps more than this many rows in
    /// memory (to sort, deduplicate, group or join them); `None` (0) for no
    /// limit.
    pub query_max_buffered_rows: Option<usize>,
    /// The inferred triples a query runs over by default
    /// (`query.reasoning`), apart from `reasoning.rules`.
    pub(crate) query_reasoning: Reasoning,
}

/// The default `query.maxBufferedRows`: about 1 GB of ordinary rows (about 100
/// bytes each). The limit counts rows, so rows with long text take more.
pub(crate) const QUERY_MAX_BUFFERED_ROWS: usize = 10_000_000;
/// The default `query.timeoutSeconds`.
const QUERY_TIMEOUT: Duration = Duration::from_secs(30);
/// The default `query.maxRows`.
const QUERY_MAX_ROWS: usize = 1000;
/// The default `shacl.maxTriples`.
const SHACL_MAX_TRIPLES: u64 = 2_000_000;
/// The default `reasoning.maxTriples`: SHACL's.
const REASONING_MAX_TRIPLES: u64 = SHACL_MAX_TRIPLES;

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            prefixes: PrefixMap::default(),
            inlay_hint_labels: InlayLabels::Opaque,
            shacl_enabled: true,
            shacl_max_triples: SHACL_MAX_TRIPLES,
            shacl_on_type: true,
            reasoning: Reasoning::Default,
            reasoning_max_triples: REASONING_MAX_TRIPLES,
            reasoning_diagnostics: false,
            lint_undescribed_terms: true,
            lint_ignore: Vec::new(),
            lint_enable: Vec::new(),
            imports_network: false,
            imports_unresolved: UnresolvedImports::Soften,
            format_line_width: 100,
            code_lens_references: true,
            diagnostics_workspace: false,
            parse_incremental: true,
            rename_rdfxml: true,
            query_timeout: Some(QUERY_TIMEOUT),
            query_max_rows: Some(QUERY_MAX_ROWS),
            query_max_buffered_rows: Some(QUERY_MAX_BUFFERED_ROWS),
            query_reasoning: Reasoning::Off,
        }
    }
}

impl Settings {
    /// Defaults, overridden by each layer in turn (the settings file, then
    /// initializationOptions, then the configuration section; the server
    /// drops initializationOptions once a configuration section arrives).
    pub fn from_layers<'a>(layers: impl IntoIterator<Item = (Layer, &'a Value)>) -> Settings {
        Settings::layered(layers).0
    }

    /// [`Settings::from_layers`], and what the layers asked for and did not get.
    pub(crate) fn layered<'a>(
        layers: impl IntoIterator<Item = (Layer, &'a Value)>,
    ) -> (Settings, Ignored) {
        let mut s = Settings::default();
        let mut ignored = Ignored::default();
        for (layer, v) in layers {
            s.apply_layer(layer, v, &mut ignored);
        }
        (s, ignored)
    }

    /// `self` and `other` differ, if at all, only in the `query.*` settings.
    /// Those are read only when a query runs, so such a change touches no
    /// document's diagnostics, SHACL validation or reasoning.
    pub(crate) fn differ_only_in_queries(&self, other: &Settings) -> bool {
        let mut s = self.clone();
        s.query_timeout = other.query_timeout;
        s.query_max_rows = other.query_max_rows;
        s.query_max_buffered_rows = other.query_max_buffered_rows;
        s.query_reasoning = other.query_reasoning;
        s == *other
    }

    /// Whether diagnostics with `code` are reported: not in `lint.ignore`
    /// (nor `undescribed-term` with `lint.undescribedTerms` off), and an
    /// off-by-default check only when `lint.enable` lists it.
    pub(crate) fn lint_on(&self, code: &str) -> bool {
        let listed = |l: &[String]| l.iter().any(|c| c == code);
        !listed(&self.lint_ignore)
            && (self.lint_undescribed_terms || code != crate::features::lint::CODE)
            && (!(crate::features::curation::OPT_IN.contains(&code)
                || crate::features::skos_structure::OPT_IN.contains(&code))
                || listed(&self.lint_enable))
    }

    fn apply_layer(&mut self, layer: Layer, v: &Value, ignored: &mut Ignored) {
        if let Value::Object(map) = v {
            for (k, v) in map {
                let path: Vec<&str> = k.split('.').collect();
                self.apply_at(layer, ignored, &path, v);
            }
        }
    }

    fn apply_at(&mut self, layer: Layer, ig: &mut Ignored, path: &[&str], v: &Value) {
        let file = layer == Layer::File;
        match path {
            [] => self.apply_layer(layer, v, ig),
            ["turtle", rest @ ..] => self.apply_at(layer, ig, rest, v),
            ["prefixes"] => {
                if let Value::Object(p) = v {
                    self.prefixes = p
                        .iter()
                        .filter_map(|(k, v)| Some((prefix_name(k), v.as_str()?.to_string())))
                        .collect();
                }
            }
            ["prefixes", name @ ..] => {
                if let Some(iri) = v.as_str() {
                    self.prefixes
                        .insert(prefix_name(&name.join(".")), iri.to_string());
                }
            }
            ["inlayHints", "labels"] => {
                if let Some(l) = v.as_str().and_then(parse_labels) {
                    self.inlay_hint_labels = l;
                }
            }
            ["shacl", "enabled"] => set_bool(&mut self.shacl_enabled, v),
            ["shacl", "maxTriples"] => {
                if let Some(n) = v.as_u64().map(no_limit_at_zero) {
                    if file && n > SHACL_MAX_TRIPLES {
                        ig.untrusted("shacl.maxTriples");
                    }
                    self.shacl_max_triples = if file { n.min(SHACL_MAX_TRIPLES) } else { n };
                }
            }
            ["shacl", "onType"] => set_bool(&mut self.shacl_on_type, v),
            // The file may set the rules: its limit below and the time limit
            // of a run still hold. In an untrusted VS Code workspace the
            // extension sends the user's own rules, which go over the file's.
            ["reasoning", "rules"] => {
                if let Some(r) = v.as_str().and_then(parse_reasoning) {
                    self.reasoning = r;
                }
            }
            ["reasoning", "maxTriples"] => {
                if let Some(n) = v.as_u64().map(no_limit_at_zero) {
                    if file && n > REASONING_MAX_TRIPLES {
                        ig.untrusted("reasoning.maxTriples");
                    }
                    self.reasoning_max_triples = if file {
                        n.min(REASONING_MAX_TRIPLES)
                    } else {
                        n
                    };
                }
            }
            ["reasoning", "diagnostics"] => set_bool(&mut self.reasoning_diagnostics, v),
            ["lint", "undescribedTerms"] => set_bool(&mut self.lint_undescribed_terms, v),
            // The file may set these: they only hide or add warnings.
            ["lint", "ignore"] => add_codes(&mut self.lint_ignore, v),
            ["lint", "enable"] => add_codes(&mut self.lint_enable, v),
            ["imports", "network"] => {
                if file {
                    if v.as_bool() == Some(true) {
                        ig.untrusted("imports.network");
                    }
                } else {
                    set_bool(&mut self.imports_network, v);
                }
            }
            ["imports", "unresolved"] => {
                if let Some(u) = v.as_str().and_then(parse_unresolved) {
                    self.imports_unresolved = u;
                }
            }
            ["diagnostics", "workspace"] => set_bool(&mut self.diagnostics_workspace, v),
            // The file may set it: either way the results are the same.
            ["parse", "incremental"] => set_bool(&mut self.parse_incremental, v),
            // The file may set it: a rename shows its edits before they apply.
            ["rename", "rdfXml"] => set_bool(&mut self.rename_rdfxml, v),
            ["format", "lineWidth"] => {
                if let Some(n) = v.as_u64().and_then(|n| u32::try_from(n).ok()) {
                    self.format_line_width = n;
                }
            }
            ["codeLens", "references"] => set_bool(&mut self.code_lens_references, v),
            // The file may set it: `reasoning.maxTriples` still bounds it.
            ["query", "reasoning"] => {
                if let Some(r) = v.as_str().and_then(parse_reasoning) {
                    self.query_reasoning = r;
                }
            }
            ["query", "timeoutSeconds"] => {
                let Some(n) = v.as_f64() else { return };
                let Some(d) = seconds(n) else {
                    ig.out_of_range("query.timeoutSeconds", v);
                    return;
                };
                let mut t = (!d.is_zero()).then_some(d);
                if file && t.is_none_or(|t| t > QUERY_TIMEOUT) {
                    ig.untrusted("query.timeoutSeconds");
                    t = Some(QUERY_TIMEOUT);
                }
                self.query_timeout = t;
            }
            ["query", "maxRows"] => {
                if let Some(n) = v.as_u64().and_then(|n| usize::try_from(n).ok()) {
                    let mut n = (n > 0).then_some(n);
                    if file && n.is_none_or(|n| n > QUERY_MAX_ROWS) {
                        ig.untrusted("query.maxRows");
                        n = Some(QUERY_MAX_ROWS);
                    }
                    self.query_max_rows = n;
                }
            }
            ["query", "maxBufferedRows"] => {
                if let Some(n) = v.as_u64().and_then(|n| usize::try_from(n).ok()) {
                    let mut n = (n > 0).then_some(n);
                    if file && n.is_none_or(|n| n > QUERY_MAX_BUFFERED_ROWS) {
                        ig.untrusted("query.maxBufferedRows");
                        n = Some(QUERY_MAX_BUFFERED_ROWS);
                    }
                    self.query_max_buffered_rows = n;
                }
            }
            [head, rest @ ..] => {
                // A nested group, e.g. {"shacl": {"enabled": false}}.
                if let Value::Object(map) = v {
                    for (k, v) in map {
                        let mut p: Vec<&str> = vec![head];
                        p.extend_from_slice(rest);
                        p.extend(k.split('.'));
                        self.apply_at(layer, ig, &p, v);
                    }
                }
            }
        }
    }
}

/// A triple limit as written: 0 is no limit.
fn no_limit_at_zero(n: u64) -> u64 {
    if n == 0 { u64::MAX } else { n }
}

fn prefix_name(k: &str) -> String {
    k.trim_end_matches(':').to_string()
}

fn parse_labels(s: &str) -> Option<InlayLabels> {
    match s {
        "opaque" => Some(InlayLabels::Opaque),
        "all" => Some(InlayLabels::All),
        "off" => Some(InlayLabels::Off),
        _ => None,
    }
}

fn parse_reasoning(s: &str) -> Option<Reasoning> {
    match s {
        "off" => Some(Reasoning::Off),
        "default" => Some(Reasoning::Default),
        "complete" => Some(Reasoning::Complete),
        _ => None,
    }
}

fn parse_unresolved(s: &str) -> Option<UnresolvedImports> {
    match s {
        "soften" => Some(UnresolvedImports::Soften),
        "ignore" => Some(UnresolvedImports::Ignore),
        _ => None,
    }
}

/// Add the strings of the array `v` to `codes`, each once.
fn add_codes(codes: &mut Vec<String>, v: &Value) {
    for c in v.as_array().into_iter().flatten().filter_map(Value::as_str) {
        if !codes.iter().any(|x| x == c) {
            codes.push(c.to_string());
        }
    }
}

fn set_bool(slot: &mut bool, v: &Value) {
    if let Some(b) = v.as_bool() {
        *slot = b;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults() {
        let s = Settings::from_layers([]);
        assert_eq!(s.inlay_hint_labels, InlayLabels::Opaque);
        assert!(s.shacl_enabled && s.shacl_on_type);
        assert!(s.lint_undescribed_terms && !s.imports_network);
        assert_eq!(s.imports_unresolved, UnresolvedImports::Soften);
        assert_eq!(s.shacl_max_triples, 2_000_000);
        assert_eq!(s.reasoning, Reasoning::Default);
        assert_eq!(s.reasoning_max_triples, 2_000_000);
        assert!(!s.reasoning_diagnostics);
        assert_eq!(s.format_line_width, 100);
        assert!(s.code_lens_references);
        assert!(!s.diagnostics_workspace);
        assert!(s.parse_incremental);
        assert_eq!(s.query_timeout, Some(Duration::from_secs(30)));
        assert_eq!(s.query_max_rows, Some(1000));
        assert_eq!(s.query_max_buffered_rows, Some(10_000_000));
        assert!(s.prefixes.is_empty());
    }

    #[test]
    fn lint_lists_add_up_and_ignore_wins() {
        let file = json!({"lint": {"ignore": ["unused-prefix"], "enable": ["missing-label", "missing-definition"]}});
        let client = json!({"turtle": {"lint.ignore": ["missing-definition", "unused-prefix"], "lint": {"enable": ["duplicate-label"]}}});
        let s = Settings::from_layers([(Layer::File, &file), (Layer::Client, &client)]);
        assert_eq!(s.lint_ignore, ["unused-prefix", "missing-definition"]);
        assert!(!s.lint_on("unused-prefix"));
        assert!(s.lint_on("missing-label"));
        assert!(!s.lint_on("missing-definition"), "ignore wins over enable");
        assert!(s.lint_on("duplicate-label") && s.lint_on("syntax"));
        assert!(!s.lint_on("missing-ontology-license"), "off by default");
        let d = Settings::default();
        assert!(d.lint_on("duplicate-label") && d.lint_on("multiple-labels"));
        let off = Settings::from_layers([(Layer::File, &json!({"lint.undescribedTerms": false}))]);
        assert!(!off.lint_on("undescribed-term") && d.lint_on("undescribed-term"));
    }

    #[test]
    fn nested_and_dotted_keys() {
        let nested = json!({
            "prefixes": {"ex:": "http://example.org/", "bad": 3},
            "inlayHints": {"labels": "all"},
            "shacl": {"enabled": false, "maxTriples": 10, "onType": false},
            "reasoning": {"rules": "complete", "maxTriples": 20, "diagnostics": true},
            "lint": {"undescribedTerms": false},
            "imports": {"network": true, "unresolved": "ignore"},
            "format": {"lineWidth": 80},
            "codeLens": {"references": false},
            "diagnostics": {"workspace": true},
            "parse": {"incremental": false},
            "query": {"timeoutSeconds": 2.5, "maxRows": 0, "maxBufferedRows": 0},
            "server": {"path": "/ignored"},
        });
        let dotted = json!({
            "prefixes.ex": "http://example.org/",
            "inlayHints.labels": "all",
            "shacl.enabled": false,
            "shacl.maxTriples": 10,
            "shacl.onType": false,
            "reasoning.rules": "complete",
            "reasoning.maxTriples": 20,
            "reasoning.diagnostics": true,
            "lint": {"undescribedTerms": false},
            "imports.network": true,
            "imports.unresolved": "ignore",
            "turtle.format.lineWidth": 80,
            "codeLens.references": false,
            "diagnostics.workspace": true,
            "parse.incremental": false,
            "query.timeoutSeconds": 2.5,
            "query.maxRows": 0,
            "query.maxBufferedRows": 0,
        });
        let a = Settings::from_layers([(Layer::Client, &nested)]);
        assert_eq!(a, Settings::from_layers([(Layer::Client, &dotted)]));
        assert_eq!(a.prefixes.len(), 1);
        assert_eq!(a.prefixes["ex"], "http://example.org/");
        assert_eq!(a.inlay_hint_labels, InlayLabels::All);
        assert!(!a.shacl_enabled && !a.shacl_on_type);
        assert!(!a.lint_undescribed_terms && a.imports_network);
        assert_eq!(a.imports_unresolved, UnresolvedImports::Ignore);
        assert!(!a.code_lens_references);
        assert_eq!((a.shacl_max_triples, a.format_line_width), (10, 80));
        assert_eq!(
            (a.reasoning, a.reasoning_max_triples),
            (Reasoning::Complete, 20)
        );
        assert!(a.diagnostics_workspace && !a.parse_incremental);
        assert_eq!(a.query_timeout, Some(Duration::from_millis(2500)));
        assert_eq!((a.query_max_rows, a.query_max_buffered_rows), (None, None));
        let off = Settings::from_layers([(
            Layer::Client,
            &json!({"query": {"timeoutSeconds": 0, "maxRows": 5, "maxBufferedRows": 500}}),
        )]);
        assert_eq!((off.query_timeout, off.query_max_rows), (None, Some(5)));
        assert_eq!(off.query_max_buffered_rows, Some(500));
    }

    #[test]
    fn query_reasoning_is_off_by_default_and_set_by_the_editor_or_the_file() {
        assert_eq!(Settings::default().query_reasoning, Reasoning::Off);
        for layer in [Layer::File, Layer::Client] {
            for (v, want) in [
                ("default", Reasoning::Default),
                ("complete", Reasoning::Complete),
                ("off", Reasoning::Off),
            ] {
                let nested = Settings::from_layers([(layer, &json!({"query": {"reasoning": v}}))]);
                let dotted =
                    Settings::from_layers([(layer, &json!({"turtle.query.reasoning": v}))]);
                assert_eq!(
                    (nested.query_reasoning, dotted.query_reasoning),
                    (want, want)
                );
            }
        }
        // Apart from the editor's reasoning, and an unknown value is ignored.
        let s = Settings::from_layers([
            (Layer::File, &json!({"query.reasoning": "complete"})),
            (
                Layer::Client,
                &json!({"query.reasoning": "rdfs", "reasoning.rules": "default"}),
            ),
        ]);
        assert_eq!(
            (s.query_reasoning, s.reasoning),
            (Reasoning::Complete, Reasoning::Default)
        );
    }

    #[test]
    fn later_layers_override_and_bad_values_are_ignored() {
        let init = json!({"prefixes": {"ex": "http://a/"}, "format": {"lineWidth": 120}});
        let config = json!({
            "inlayHints": {"labels": "sometimes"},
            "shacl": {"enabled": "no", "maxTriples": -1},
            "reasoning": {"rules": "rdfs", "maxTriples": "many"},
            "imports": {"unresolved": "drop"},
            "format": {"lineWidth": 90},
            "query": {"timeoutSeconds": -1, "maxRows": 2.5, "maxBufferedRows": -1},
        });
        let s = Settings::from_layers([(Layer::Client, &init), (Layer::Client, &config)]);
        assert_eq!(s.prefixes["ex"], "http://a/");
        assert_eq!(s.format_line_width, 90);
        assert_eq!(s.inlay_hint_labels, InlayLabels::Opaque);
        assert!(s.shacl_enabled);
        assert_eq!(s.shacl_max_triples, 2_000_000);
        assert_eq!(s.reasoning, Reasoning::Default);
        assert_eq!(s.reasoning_max_triples, 2_000_000);
        assert_eq!(s.imports_unresolved, UnresolvedImports::Soften);
        assert_eq!(s.query_timeout, Some(Duration::from_secs(30)));
        assert_eq!(s.query_max_rows, Some(1000));
        assert_eq!(s.query_max_buffered_rows, Some(10_000_000));
        for bad in [json!(2.5), json!("lots"), json!(true)] {
            let s = Settings::from_layers([(
                Layer::Client,
                &json!({"query": {"maxBufferedRows": bad}}),
            )]);
            assert_eq!(s.query_max_buffered_rows, Some(10_000_000), "{bad}");
        }
        assert_eq!(
            Settings::from_layers([(Layer::Client, &Value::Null)]),
            Settings::default()
        );
    }

    fn temp_root(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("turtle-lsp-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn settings_file_absent_valid_and_wrapped() {
        let dir = temp_root("ok");
        assert_eq!(read_settings_file(&dir), Ok(None));

        std::fs::write(
            dir.join(SETTINGS_FILE),
            r#"{"lint.undescribedTerms": false, "prefixes": {"ex": "http://example.org/"}}"#,
        )
        .unwrap();
        let v = read_settings_file(&dir).unwrap().unwrap();
        let s = Settings::from_layers([(Layer::File, &v)]);
        assert!(!s.lint_undescribed_terms);
        assert_eq!(s.prefixes["ex"], "http://example.org/");

        std::fs::write(
            dir.join(SETTINGS_FILE),
            r#"{"turtle": {"format": {"lineWidth": 80}}}"#,
        )
        .unwrap();
        let v = read_settings_file(&dir).unwrap().unwrap();
        assert_eq!(
            Settings::from_layers([(Layer::File, &v)]).format_line_width,
            80
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn settings_file_invalid() {
        let dir = temp_root("bad");
        std::fs::write(dir.join(SETTINGS_FILE), "{ not json").unwrap();
        let e = read_settings_file(&dir).unwrap_err();
        assert!(e.contains(SETTINGS_FILE), "{e}");
        std::fs::write(dir.join(SETTINGS_FILE), "[1, 2]").unwrap();
        let e = read_settings_file(&dir).unwrap_err();
        assert!(e.contains("expected a JSON object"), "{e}");
        // A directory by that name cannot be read.
        std::fs::remove_file(dir.join(SETTINGS_FILE)).unwrap();
        std::fs::create_dir(dir.join(SETTINGS_FILE)).unwrap();
        assert!(read_settings_file(&dir).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn settings_file_is_the_lowest_layer() {
        let file = json!({"lint": {"undescribedTerms": false}, "format": {"lineWidth": 80}});
        let init = json!({"lint": {"undescribedTerms": true}});
        let s = Settings::from_layers([(Layer::File, &file), (Layer::Client, &init)]);
        assert!(s.lint_undescribed_terms);
        assert_eq!(s.format_line_width, 80);
    }

    fn layered(layer: Layer, v: Value) -> (Settings, Ignored) {
        Settings::layered([(layer, &v)])
    }

    #[test]
    fn seconds_rejects_what_a_duration_cannot_hold() {
        assert_eq!(seconds(2.5), Some(Duration::from_millis(2500)));
        assert_eq!(seconds(0.0), Some(Duration::ZERO));
        assert_eq!(seconds(1e300), None);
        assert_eq!(seconds(f64::MAX), None);
        assert_eq!(seconds(f64::INFINITY), None);
        assert_eq!(seconds(f64::NAN), None);
        assert_eq!(seconds(-1.0), None);
    }

    #[test]
    fn an_out_of_range_timeout_is_ignored_and_named_not_a_panic() {
        for layer in [Layer::File, Layer::Client] {
            for bad in [json!(1e300), json!(-5), json!(1.9e19)] {
                let (s, ig) = layered(layer, json!({"query": {"timeoutSeconds": bad}}));
                assert_eq!(s.query_timeout, Some(Duration::from_secs(30)), "{bad}");
                assert_eq!(ig.untrusted, Vec::<&str>::new());
                assert_eq!(ig.out_of_range.len(), 1, "{bad}");
                assert_eq!(ig.out_of_range[0].0, "query.timeoutSeconds");
                let m = ig.message("turtle-lsp.json").unwrap();
                assert!(
                    m.contains("query.timeoutSeconds needs a number of seconds"),
                    "{m}"
                );
            }
        }
        // 0 is "no limit" for the editor.
        let (s, ig) = layered(Layer::Client, json!({"query.timeoutSeconds": 0}));
        assert_eq!(s.query_timeout, None);
        assert!(ig.is_empty());
    }

    /// For every limit: `0` is no limit from the editor, and past the
    /// default (so the default, and named) from the settings file.
    #[test]
    fn zero_means_no_limit_for_every_limit_from_the_client_and_never_from_the_file() {
        // The limit stored, None for none.
        type Stored = fn(&Settings) -> Option<u64>;
        let limits: [(&str, u64, Stored); 5] = [
            ("shacl.maxTriples", 2_000_000, |s| {
                (s.shacl_max_triples != u64::MAX).then_some(s.shacl_max_triples)
            }),
            ("reasoning.maxTriples", 2_000_000, |s| {
                (s.reasoning_max_triples != u64::MAX).then_some(s.reasoning_max_triples)
            }),
            ("query.maxRows", 1000, |s| {
                s.query_max_rows.map(|n| n as u64)
            }),
            ("query.maxBufferedRows", 10_000_000, |s| {
                s.query_max_buffered_rows.map(|n| n as u64)
            }),
            ("query.timeoutSeconds", 30, |s| {
                s.query_timeout.map(|d| d.as_secs())
            }),
        ];
        for (key, default, stored) in limits {
            // (layer, value written, value stored, the file is told no)
            let table = [
                (Layer::Client, 0, None, false),
                (Layer::Client, 1, Some(1), false),
                (Layer::Client, default, Some(default), false),
                (Layer::Client, default + 1, Some(default + 1), false),
                (Layer::File, 0, Some(default), true),
                (Layer::File, 1, Some(1), false),
                (Layer::File, default, Some(default), false),
                (Layer::File, default + 1, Some(default), true),
            ];
            for (layer, written, expected, refused) in table {
                let (s, ig) = layered(layer, json!({ key: written }));
                let row = format!("{key} = {written} from {layer:?}");
                assert_eq!(stored(&s), expected, "{row}");
                assert_eq!(ig.untrusted == [key], refused, "{row}: {ig:?}");
            }
        }
    }

    #[test]
    fn the_settings_file_cannot_turn_on_the_network() {
        let (s, ig) = layered(Layer::File, json!({"imports": {"network": true}}));
        assert!(!s.imports_network);
        assert_eq!(ig.untrusted, ["imports.network"]);
        let (s, ig) = layered(Layer::File, json!({"turtle": {"imports.network": true}}));
        assert!(!s.imports_network && ig.untrusted == ["imports.network"]);
        // `false` asks for nothing.
        let (s, ig) = layered(Layer::File, json!({"imports": {"network": false}}));
        assert!(!s.imports_network && ig.is_empty());
        // The editor can.
        let (s, ig) = layered(Layer::Client, json!({"imports": {"network": true}}));
        assert!(s.imports_network && ig.is_empty());
    }

    #[test]
    fn the_settings_file_cannot_raise_a_limit_past_the_defaults() {
        let file = json!({
            "query": {"timeoutSeconds": 0, "maxRows": 0, "maxBufferedRows": 99_999_999_999u64},
            "shacl": {"maxTriples": 50_000_000},
            "reasoning": {"rules": "complete", "maxTriples": 50_000_000},
        });
        let (s, ig) = layered(Layer::File, file.clone());
        let d = Settings::default();
        // The rules it may choose; the size limit stays the default.
        assert_eq!(s.reasoning, Reasoning::Complete);
        assert_eq!(s.reasoning_max_triples, d.reasoning_max_triples);
        assert_eq!(s.query_timeout, d.query_timeout);
        assert_eq!(s.query_max_rows, d.query_max_rows);
        assert_eq!(s.query_max_buffered_rows, d.query_max_buffered_rows);
        assert_eq!(s.shacl_max_triples, d.shacl_max_triples);
        let mut keys = ig.untrusted.clone();
        keys.sort();
        assert_eq!(
            keys,
            [
                "query.maxBufferedRows",
                "query.maxRows",
                "query.timeoutSeconds",
                "reasoning.maxTriples",
                "shacl.maxTriples"
            ]
        );
        let m = ig.message("turtle-lsp.json").unwrap();
        assert!(m.starts_with("turtle-lsp.json: ignored "), "{m}");
        assert!(
            m.contains("shacl.maxTriples") && m.contains("query.maxRows"),
            "{m}"
        );
        // Past the defaults but not "unlimited".
        let (s, _) = layered(
            Layer::File,
            json!({"query.timeoutSeconds": 31, "query.maxRows": 1001}),
        );
        assert_eq!(
            (s.query_timeout, s.query_max_rows),
            (d.query_timeout, d.query_max_rows)
        );
        // The same values from the editor are honoured.
        let (s, ig) = layered(Layer::Client, file);
        assert_eq!((s.query_timeout, s.query_max_rows), (None, None));
        assert_eq!(s.query_max_buffered_rows, Some(99_999_999_999));
        assert_eq!(s.shacl_max_triples, 50_000_000);
        assert_eq!(s.reasoning_max_triples, 50_000_000);
        assert!(ig.is_empty());
    }

    #[test]
    fn the_settings_file_can_tighten_limits_and_the_editor_overrides_it() {
        let file = json!({
            "query": {"timeoutSeconds": 5, "maxRows": 10, "maxBufferedRows": 100},
            "shacl": {"maxTriples": 1000},
            "reasoning": {"maxTriples": 500},
        });
        let (s, ig) = layered(Layer::File, file.clone());
        assert_eq!(s.query_timeout, Some(Duration::from_secs(5)));
        assert_eq!(
            (s.query_max_rows, s.query_max_buffered_rows),
            (Some(10), Some(100))
        );
        assert_eq!(s.shacl_max_triples, 1000);
        assert_eq!(s.reasoning_max_triples, 500);
        assert!(ig.is_empty());
        let editor = json!({"query": {"maxRows": 50_000}, "imports": {"network": true}});
        let s = Settings::from_layers([(Layer::File, &file), (Layer::Client, &editor)]);
        assert_eq!(s.query_max_rows, Some(50_000));
        assert!(s.imports_network);
    }

    #[test]
    fn the_settings_file_is_read_up_to_one_megabyte() {
        let dir = temp_root("big");
        let pad = " ".repeat(SETTINGS_FILE_MAX_BYTES as usize - 2);
        std::fs::write(dir.join(SETTINGS_FILE), format!("{{{pad}}}")).unwrap();
        assert!(read_settings_file(&dir).unwrap().is_some());
        std::fs::write(dir.join(SETTINGS_FILE), format!("{{ {pad}}}")).unwrap();
        let e = read_settings_file(&dir).unwrap_err();
        assert!(e.contains("larger than 1 MB"), "{e}");
        // Not UTF-8: an error, not a panic.
        std::fs::write(dir.join(SETTINGS_FILE), [b'{', 0xff, b'}']).unwrap();
        assert!(read_settings_file(&dir).unwrap_err().contains("UTF-8"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
