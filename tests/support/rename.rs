//! The rename oracle: a workspace of files in a temp folder, opened in the
//! server a browser hosts (`server::Embedded`); `prepareRename` and `rename`
//! sent as LSP messages; the answer applied to the files; and every
//! document's graph read again, by a reader that is not the server
//! (`analysis::Analysis` on the file's text), to compare with the N-Triples
//! lines a case gives. Shared by tests/rename_oracle.rs and
//! tests/rename_oracle_jsonld.rs, each with
//! `#[path = "support/rename.rs"] mod rename;`.
//!
//! In the expected lines and in the lines [`Workspace::graph`] gives, the
//! folder's URL is written `ROOT` (`<ROOT/a.ttl#x>`), blank nodes are
//! `_:b0`, `_:b1` in the order of the sorted lines, and the lines are
//! sorted.
#![allow(dead_code)]

#[path = "oracle.rs"]
mod oracle;

use lsp_server::{Message, Notification, Request};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use turtle_lsp::analysis::Analysis;
use turtle_lsp::jsonld::{ContextLoader, LoadError, RemoteDocument};
use turtle_lsp::server::Embedded;
use turtle_lsp::syntax::{PrefixMap, Syntax};

/// The name of a folder's shared prefix file.
const PREFIX_FILE: &str = "prefixes.ttl";

/// What a rename request gave.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// An edit, applied to the files: the names of the files it changed,
    /// sorted (none for an edit that changes nothing).
    Edited(Vec<String>),
    /// An error, with its message. No file changed.
    Refused(String),
}

impl Outcome {
    /// The message of a refusal; panics on an edit, with the case's name.
    pub fn refusal(self, what: &str) -> String {
        match self {
            Outcome::Refused(message) => message,
            Outcome::Edited(files) => panic!("{what}: not refused, edited {files:?}"),
        }
    }

    /// The files of an edit; panics on a refusal, with the case's name.
    pub fn edited(self, what: &str) -> Vec<String> {
        match self {
            Outcome::Edited(files) => files,
            Outcome::Refused(message) => panic!("{what}: refused: {message}"),
        }
    }
}

/// A workspace folder with its server. The folder is removed when dropped.
pub struct Workspace {
    root: PathBuf,
    names: Vec<String>,
    open: Vec<String>,
    settings: Value,
    server: Embedded,
    next: i32,
}

impl Workspace {
    /// A new folder (named by `name`, which must differ between tests) with
    /// `files` (a name below the folder, and its text), and a server that
    /// has indexed them. No file is open.
    pub fn new(name: &str, files: &[(&str, &str)]) -> Workspace {
        Workspace::with_settings(name, files, Value::Null)
    }

    /// [`Workspace::new`] with the client's `initializationOptions`.
    pub fn with_settings(name: &str, files: &[(&str, &str)], settings: Value) -> Workspace {
        let root =
            std::env::temp_dir().join(format!("turtle-lsp-rename-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        for (name, text) in files {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
        }
        let names: Vec<String> = files.iter().map(|(n, _)| n.to_string()).collect();
        let server = start(&root, &names, &settings);
        Workspace {
            root,
            names,
            open: Vec::new(),
            settings,
            server,
            next: 1,
        }
    }

    /// The URL of file `name`.
    pub fn uri(&self, name: &str) -> String {
        uri(&self.root.join(name))
    }

    /// The text of file `name` on disk.
    pub fn text(&self, name: &str) -> String {
        std::fs::read_to_string(self.root.join(name)).unwrap()
    }

    /// Every file's text, by name.
    pub fn texts(&self) -> BTreeMap<String, String> {
        let text = |n: &String| (n.clone(), self.text(n));
        self.names.iter().map(text).collect()
    }

    /// Open file `name` in the editor, with its text on disk. A rename
    /// opens the file it starts in; the others stay closed unless a case
    /// opens them.
    pub fn open(&mut self, name: &str) {
        if self.open.iter().any(|n| n == name) {
            return;
        }
        self.open.push(name.to_string());
        let params = json!({"textDocument": {
            "uri": self.uri(name),
            "languageId": language_id(name),
            "version": 1,
            "text": self.text(name),
        }});
        self.server
            .handle(vec![Message::Notification(Notification::new(
                "textDocument/didOpen".into(),
                params,
            ))]);
    }

    /// The result of a request, or `Err` with the error's message.
    pub fn ask(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next += 1;
        let id = self.next;
        let request = Request::new(id.into(), method.into(), params);
        let sent = self.server.handle(vec![Message::Request(request)]);
        sent.into_iter()
            .find_map(|m| match m {
                Message::Response(r) if r.id == id.into() => {
                    Some(r.response_result.map_err(|e| e.message))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no response to {method}"))
    }

    /// The rows of the SELECT query in file `name`, run by the server over
    /// every RDF file (`turtle/query`), in the order the server gives them:
    /// each row's values in the order of the projection, joined by a space
    /// (`<iri>`, `"literal"`, `_:blank`, `-` for none).
    pub fn query(&mut self, name: &str) -> Vec<String> {
        let params = json!({"query": self.text(name), "base": self.uri(name)});
        let answer = self.ask("turtle/query", params).unwrap();
        let (Some(vars), Some(rows)) = (
            answer["head"]["vars"].as_array(),
            answer["results"]["bindings"].as_array(),
        ) else {
            panic!("no SELECT answer: {answer}");
        };
        let value = |v: &Value| match (v["type"].as_str(), v["value"].as_str()) {
            (Some("uri"), Some(iri)) => format!("<{iri}>"),
            (Some("bnode"), Some(label)) => format!("_:{label}"),
            (Some(_), Some(text)) => format!("{text:?}"),
            _ => "-".to_string(),
        };
        let row = |r: &Value| -> Vec<String> {
            let of = |var: &Value| value(&r[var.as_str().unwrap()]);
            vars.iter().map(of).collect()
        };
        rows.iter().map(|r| row(r).join(" ")).collect()
    }

    /// The position `delta` UTF-16 units into the first `needle` of file
    /// `name`, as request params.
    fn at(&self, name: &str, needle: &str, delta: usize) -> Value {
        let text = self.text(name);
        let i = text
            .find(needle)
            .unwrap_or_else(|| panic!("{needle:?} is not in {name}: {text}"));
        let line_start = text[..i].rfind('\n').map_or(0, |n| n + 1);
        json!({
            "textDocument": {"uri": self.uri(name)},
            "position": {
                "line": text[..i].matches('\n').count(),
                "character": text[line_start..i].encode_utf16().count() + delta,
            },
        })
    }

    /// `textDocument/prepareRename` at `delta` into the first `needle` of
    /// file `name` (opened first): the placeholder the client shows (the
    /// text of the range when the answer names none), `Ok(None)` where
    /// nothing is renamed, `Err` with a refusal's message.
    pub fn prepare(
        &mut self,
        name: &str,
        needle: &str,
        delta: usize,
    ) -> Result<Option<String>, String> {
        self.open(name);
        let at = self.at(name, needle, delta);
        let answer = self.ask("textDocument/prepareRename", at)?;
        if answer.is_null() {
            return Ok(None);
        }
        if let Some(placeholder) = answer["placeholder"].as_str() {
            return Ok(Some(placeholder.to_string()));
        }
        let range = answer.get("range").unwrap_or(&answer);
        let text = self.text(name);
        let (start, end) = (offset(&text, &range["start"]), offset(&text, &range["end"]));
        Ok(Some(text[start..end].to_string()))
    }

    /// `textDocument/rename` to `new_name` at `delta` into the first
    /// `needle` of file `name` (opened first). An edit is applied to the
    /// files on disk, and a fresh server is started on the result, with the
    /// same files open. A refusal must leave no edit behind: the files are
    /// compared with their texts before.
    ///
    /// Before it, the property every rename has: the name prepareRename
    /// shows there, sent back unchanged, is refused or changes no graph
    /// ([`Workspace::prepared_name_is_a_no_op`]).
    pub fn rename(&mut self, name: &str, needle: &str, delta: usize, new_name: &str) -> Outcome {
        self.prepared_name_is_a_no_op(name, needle, delta);
        match self.request_rename(name, needle, delta, new_name) {
            Err(message) => Outcome::Refused(message),
            Ok(changed) => {
                self.restart();
                Outcome::Edited(changed)
            }
        }
    }

    /// Sends the rename and applies an edit to the files on disk: the files
    /// it changed, sorted, or the message of the refusal, after which no
    /// file may differ.
    fn request_rename(
        &mut self,
        name: &str,
        needle: &str,
        delta: usize,
        new_name: &str,
    ) -> Result<Vec<String>, String> {
        self.open(name);
        let before = self.texts();
        let mut params = self.at(name, needle, delta);
        params["newName"] = json!(new_name);
        let answer = self.ask("textDocument/rename", params).inspect_err(|_| {
            assert_eq!(self.texts(), before, "a refused rename changed a file");
        })?;
        let mut changed = Vec::new();
        for (uri, edits) in edits_by_uri(&answer) {
            let name = self
                .names
                .iter()
                .find(|n| self.uri(n) == uri)
                .unwrap_or_else(|| panic!("the rename edits {uri}, which is no file of the case"))
                .clone();
            let text = self.text(&name);
            let after = apply(&text, &edits);
            if after != text {
                std::fs::write(self.root.join(&name), after).unwrap();
                changed.push(name);
            }
        }
        changed.sort();
        Ok(changed)
    }

    /// Fails when a rename to the name prepareRename shows at `delta` into
    /// the first `needle` of file `name` changes a graph: the user who
    /// accepts the shown name gets no change. The files are put back as
    /// they were. Nothing is checked where prepareRename offers no rename.
    pub fn prepared_name_is_a_no_op(&mut self, name: &str, needle: &str, delta: usize) {
        let Ok(Some(shown)) = self.prepare(name, needle, delta) else {
            return;
        };
        let (texts, graphs) = (self.texts(), self.graphs());
        if let Ok(changed) = self.request_rename(name, needle, delta, &shown) {
            let after = self.graphs();
            for (name, text) in &texts {
                std::fs::write(self.root.join(name), text).unwrap();
            }
            assert!(
                after == graphs,
                "renaming {needle:?} in {name} to the prepared name {shown:?} changed {changed:?}:\n  before: {graphs:?}\n  after: {after:?}"
            );
        }
    }

    /// The graph of every RDF file, by name ([`Workspace::graph`]).
    pub fn graphs(&self) -> BTreeMap<String, Vec<String>> {
        let rdf = |n: &&String| !matches!(language_id(n), "sparql" | "json");
        let graph = |n: &String| (n.clone(), self.graph(n));
        self.names.iter().filter(rdf).map(graph).collect()
    }

    /// A fresh server on the files as they are now, with the same files
    /// open.
    pub fn restart(&mut self) {
        self.server = start(&self.root, &self.names, &self.settings);
        self.next = 1;
        for name in std::mem::take(&mut self.open) {
            self.open(&name);
        }
    }

    /// The graph of RDF file `name` as it is on disk: sorted N-Quads lines
    /// (see the module documentation), read with the prefixes of the
    /// nearest `prefixes.ttl` and the contexts of the folder's files. Its
    /// syntax errors come first, as `error: …` lines, so that a case that
    /// expects a graph fails on a document that does not parse.
    pub fn graph(&self, name: &str) -> Vec<String> {
        let a = self.read(name);
        let mut lines: Vec<String> = oracle::ours(&a.parsed.triples)
            .iter()
            .map(|q| format!("{q} ."))
            .collect();
        let root = uri(&self.root);
        for line in &mut lines {
            *line = line.replace(&root, "ROOT");
        }
        let mut lines = numbered(lines);
        let errors = a.parsed.errors.iter();
        let mut out: Vec<String> = errors.map(|e| format!("error: {}", e.message())).collect();
        out.append(&mut lines);
        out
    }

    /// Fails unless the graph of file `name` is `expected` (in any order).
    #[track_caller]
    pub fn assert_graph(&self, name: &str, expected: &[&str]) {
        let mut expected: Vec<String> = expected.iter().map(|l| l.to_string()).collect();
        expected.sort();
        let got = self.graph(name);
        assert!(
            got == expected,
            "the graph of {name} is not the expected one\n  expected:\n    {}\n  got:\n    {}\n  text:\n{}",
            expected.join("\n    "),
            got.join("\n    "),
            self.text(name),
        );
    }

    /// File `name` read by `Analysis`, not by the server.
    fn read(&self, name: &str) -> Analysis {
        let path = self.root.join(name);
        let text = self.text(name);
        let uri = uri(&path);
        let syntax = Syntax::of(None, &uri, &text);
        let external = Arc::new(self.prefixes_for(&path));
        Analysis::with_loader(uri, &text, external, false, syntax, &Files(&self.root))
    }

    /// The prefixes the nearest `prefixes.ttl` at or above `path`'s folder
    /// (inside the workspace) gives a file at `path`; none for a
    /// `prefixes.ttl` itself.
    fn prefixes_for(&self, path: &Path) -> PrefixMap {
        let mut map = PrefixMap::default();
        if path.file_name().is_some_and(|n| n == PREFIX_FILE) {
            return map;
        }
        let mut dir = path.parent();
        while let Some(d) = dir.filter(|d| d.starts_with(&self.root)) {
            let file = d.join(PREFIX_FILE);
            if let Ok(text) = std::fs::read_to_string(&file) {
                let a = Analysis::new(uri(&file), &text, Arc::default(), false);
                for p in &a.parsed.prefixes {
                    map.insert(p.name.clone(), p.iri.to_string());
                }
                break;
            }
            dir = d.parent();
        }
        map
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A server on `root` that has been told of every file in `names`.
fn start(root: &Path, names: &[String], settings: &Value) -> Embedded {
    let params = json!({
        "processId": null,
        "rootUri": uri(root),
        "workspaceFolders": [{"uri": uri(root), "name": "w"}],
        "capabilities": {},
        "initializationOptions": settings,
    });
    let (mut server, _) = Embedded::start(params).unwrap();
    let created = |n: &String| json!({"uri": uri(&root.join(n)), "type": 1});
    let changes: Vec<Value> = names.iter().map(created).collect();
    server.handle(vec![Message::Notification(Notification::new(
        "workspace/didChangeWatchedFiles".into(),
        json!({"changes": changes}),
    ))]);
    server
}

fn uri(path: &Path) -> String {
    url::Url::from_file_path(path).unwrap().to_string()
}

/// The language id an editor gives a file of this name (the table in
/// `data/file-kinds.json`).
fn language_id(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("") {
        "ttl" => "turtle",
        "trig" => "trig",
        "nt" => "ntriples",
        "nq" => "nquads",
        "jsonld" => "jsonld",
        "json" => "json",
        "rq" | "ru" | "sparql" => "sparql",
        "ofn" => "ofn",
        _ => "xml",
    }
}

/// The contexts of the JSON-LD files: a `file:` URL below the root is the
/// file's text; nothing else loads.
struct Files<'a>(&'a Path);

impl ContextLoader for Files<'_> {
    fn load(&self, url: &str) -> Result<RemoteDocument, LoadError> {
        let path = url::Url::parse(url)
            .ok()
            .and_then(|u| u.to_file_path().ok())
            .filter(|p| p.starts_with(self.0))
            .ok_or(LoadError::NotFound)?;
        let text = std::fs::read_to_string(path).map_err(|_| LoadError::NotFound)?;
        Ok(RemoteDocument {
            url: url.to_string(),
            text: text.into(),
        })
    }
}

/// The text edits of a rename's answer by document URL, from either shape
/// (`changes` or `documentChanges`).
fn edits_by_uri(answer: &Value) -> Vec<(String, Vec<Value>)> {
    let mut out = Vec::new();
    if let Some(changes) = answer["changes"].as_object() {
        for (uri, edits) in changes {
            out.push((uri.clone(), edits.as_array().cloned().unwrap_or_default()));
        }
    }
    for change in answer["documentChanges"].as_array().into_iter().flatten() {
        let uri = change["textDocument"]["uri"].as_str().unwrap().to_string();
        out.push((uri, change["edits"].as_array().cloned().unwrap_or_default()));
    }
    out
}

/// The byte offset in `text` of an LSP position (UTF-16).
fn offset(text: &str, position: &Value) -> usize {
    let line = position["line"].as_u64().unwrap() as usize;
    let mut units = position["character"].as_u64().unwrap() as usize;
    let start = text
        .split_inclusive('\n')
        .take(line)
        .map(str::len)
        .sum::<usize>();
    let mut at = start;
    for c in text[start..].chars() {
        if units == 0 || c == '\n' {
            break;
        }
        units = units.saturating_sub(c.len_utf16());
        at += c.len_utf8();
    }
    at
}

/// `text` with the LSP text edits `edits` applied; they must not overlap.
fn apply(text: &str, edits: &[Value]) -> String {
    let mut spans: Vec<(usize, usize, &str)> = edits
        .iter()
        .map(|e| {
            (
                offset(text, &e["range"]["start"]),
                offset(text, &e["range"]["end"]),
                e["newText"].as_str().unwrap(),
            )
        })
        .collect();
    spans.sort_by_key(|s| (s.0, s.1));
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (start, end, new) in spans {
        assert!(at <= start && start <= end, "the edits overlap: {edits:?}");
        out.push_str(&text[at..start]);
        out.push_str(new);
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

/// `lines` (N-Quads, with canonical blank node labels) sorted with the
/// labels left out, then with the labels numbered in that order.
fn numbered(lines: Vec<String>) -> Vec<String> {
    let mut split: Vec<(String, Vec<String>)> = lines.iter().map(|l| labels(l)).collect();
    split.sort();
    let mut seen: Vec<String> = Vec::new();
    let mut out: Vec<String> = split
        .iter()
        .map(|(masked, found)| {
            let mut found = found.iter();
            let mut line = String::new();
            for (i, part) in masked.split("_:").enumerate() {
                if i > 0 {
                    let label = found.next().unwrap();
                    let n = match seen.iter().position(|s| s == label) {
                        Some(n) => n,
                        None => {
                            seen.push(label.clone());
                            seen.len() - 1
                        }
                    };
                    line.push_str(&format!("_:b{n}"));
                }
                line.push_str(part);
            }
            line
        })
        .collect();
    out.sort();
    out
}

/// An N-Quads line with every blank node label written `_:`, and the
/// labels in order. A `_:` inside a literal or an IRI is not a label.
fn labels(line: &str) -> (String, Vec<String>) {
    let (mut masked, mut found) = (String::with_capacity(line.len()), Vec::new());
    let mut rest = line;
    let mut closer = None;
    while let Some(c) = rest.chars().next() {
        match closer {
            Some('"') if c == '\\' => {
                let n = 1 + rest[1..].chars().next().map_or(0, char::len_utf8);
                masked.push_str(&rest[..n]);
                rest = &rest[n..];
                continue;
            }
            Some(end) if c == end => closer = None,
            Some(_) => {}
            None if c == '"' => closer = Some('"'),
            None if c == '<' && !rest.starts_with("<<") => closer = Some('>'),
            None if rest.starts_with("_:") => {
                let end = rest[2..]
                    .find(|c: char| c.is_whitespace() || c == ')' || c == '>')
                    .map_or(rest.len(), |i| i + 2);
                found.push(rest[2..end].to_string());
                masked.push_str("_:");
                rest = &rest[end..];
                continue;
            }
            None => {}
        }
        masked.push(c);
        rest = &rest[c.len_utf8()..];
    }
    (masked, found)
}
