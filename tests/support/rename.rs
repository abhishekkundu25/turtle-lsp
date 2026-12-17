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
    /// The edits of the last rename that was applied, by file name.
    last: BTreeMap<String, Vec<Value>>,
}

/// Where a request starts: a file and an LSP position (UTF-16).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub name: String,
    pub line: u64,
    pub character: u64,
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
            last: BTreeMap::new(),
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

    /// The place `delta` UTF-16 units into the first `needle` of file
    /// `name`.
    pub fn place(&self, name: &str, needle: &str, delta: usize) -> Place {
        let text = self.text(name);
        let i = text
            .find(needle)
            .unwrap_or_else(|| panic!("{needle:?} is not in {name}: {text}"));
        let line_start = text[..i].rfind('\n').map_or(0, |n| n + 1);
        Place {
            name: name.to_string(),
            line: text[..i].matches('\n').count() as u64,
            character: (text[line_start..i].encode_utf16().count() + delta) as u64,
        }
    }

    /// `place` as request params.
    fn params(&self, place: &Place) -> Value {
        json!({
            "textDocument": {"uri": self.uri(&place.name)},
            "position": {"line": place.line, "character": place.character},
        })
    }

    /// The position `delta` UTF-16 units into the first `needle` of file
    /// `name`, as request params.
    fn at(&self, name: &str, needle: &str, delta: usize) -> Value {
        self.params(&self.place(name, needle, delta))
    }

    /// `textDocument/references` (declarations included) at `place`, its
    /// file opened first: each location as `name@line:col-line:col`,
    /// sorted.
    pub fn references(&mut self, place: &Place) -> Vec<String> {
        self.open(&place.name);
        let mut params = self.params(place);
        params["context"] = json!({"includeDeclaration": true});
        let answer = self.ask("textDocument/references", params).unwrap();
        let mut out: Vec<String> = (answer.as_array().into_iter().flatten())
            .map(|l| {
                let uri = l["uri"].as_str().unwrap();
                let name = self.names.iter().find(|n| self.uri(n) == uri);
                let r = &l["range"];
                format!(
                    "{}@{}:{}-{}:{}",
                    name.map_or(uri, |n| n.as_str()),
                    r["start"]["line"],
                    r["start"]["character"],
                    r["end"]["line"],
                    r["end"]["character"]
                )
            })
            .collect();
        out.sort();
        out
    }

    /// Column `character` of line `line` of file `name` as the edits of
    /// the last rename move it: by each edit before it on its line. An
    /// edit that ends there moves the end of a range (`end`), not its
    /// start: an insertion there is part of the token that starts there.
    pub fn moved(&self, name: &str, line: u64, character: u64, end: bool) -> u64 {
        let mut shift: i64 = 0;
        for e in self.last.get(name).into_iter().flatten() {
            let (from, to) = (&e["range"]["start"], &e["range"]["end"]);
            if from["line"].as_u64() != Some(line) || to["line"].as_u64() != Some(line) {
                continue;
            }
            let (s, t) = (
                from["character"].as_u64().unwrap(),
                to["character"].as_u64().unwrap(),
            );
            let new = e["newText"].as_str().unwrap().encode_utf16().count() as i64;
            if t < character || (t == character && (end || s < t)) {
                shift += new - (t - s) as i64;
            }
        }
        (character as i64 + shift) as u64
    }

    /// The references `before` (from [`Workspace::references`]) as the
    /// edits of the last rename move them.
    pub fn moved_references(&self, before: &[String]) -> Vec<String> {
        let mut out: Vec<String> = before
            .iter()
            .map(|l| {
                let (name, range) = l.rsplit_once('@').unwrap();
                let (start, end) = range.split_once('-').unwrap();
                let point = |p: &str| -> (u64, u64) {
                    let (a, b) = p.split_once(':').unwrap();
                    (a.parse().unwrap(), b.parse().unwrap())
                };
                let ((l0, c0), (l1, c1)) = (point(start), point(end));
                let (c0, c1) = (
                    self.moved(name, l0, c0, false),
                    self.moved(name, l1, c1, true),
                );
                format!("{name}@{l0}:{c0}-{l1}:{c1}")
            })
            .collect();
        out.sort();
        out
    }

    /// The edits of the last rename that no range of `references` (from
    /// [`Workspace::references`], before the rename) holds, as
    /// `name@line:col-line:col`: a rename edits what references list.
    pub fn edits_outside(&self, references: &[String]) -> Vec<String> {
        let mut out = Vec::new();
        for (name, edits) in &self.last {
            for e in edits {
                let r = &e["range"];
                let at = |p: &Value| {
                    (
                        p["line"].as_u64().unwrap(),
                        p["character"].as_u64().unwrap(),
                    )
                };
                let (start, end) = (at(&r["start"]), at(&r["end"]));
                let held = references.iter().any(|l| {
                    let Some((n, range)) = l.rsplit_once('@') else {
                        return false;
                    };
                    let (a, b) = range.split_once('-').unwrap();
                    let point = |p: &str| -> (u64, u64) {
                        let (x, y) = p.split_once(':').unwrap();
                        (x.parse().unwrap(), y.parse().unwrap())
                    };
                    n == name && point(a) <= start && end <= point(b)
                });
                if !held {
                    out.push(format!(
                        "{name}@{}:{}-{}:{}",
                        start.0, start.1, end.0, end.1
                    ));
                }
            }
        }
        out
    }

    /// `place` as the edits of the last rename move it.
    pub fn moved_place(&self, place: &Place) -> Place {
        Place {
            character: self.moved(&place.name, place.line, place.character, false),
            ..place.clone()
        }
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
        self.prepare_at(&self.place(name, needle, delta))
    }

    /// [`Workspace::prepare`] at `place`.
    pub fn prepare_at(&mut self, place: &Place) -> Result<Option<String>, String> {
        let name = place.name.as_str();
        self.open(name);
        let at = self.params(place);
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
        self.rename_at(&self.place(name, needle, delta), new_name)
    }

    /// [`Workspace::rename`] at `place`.
    pub fn rename_at(&mut self, place: &Place, new_name: &str) -> Outcome {
        self.prepared_name_is_a_no_op_at(place);
        match self.request_rename(place, new_name) {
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
    fn request_rename(&mut self, place: &Place, new_name: &str) -> Result<Vec<String>, String> {
        self.open(&place.name);
        let before = self.texts();
        let mut params = self.params(place);
        params["newName"] = json!(new_name);
        let answer = self.ask("textDocument/rename", params).inspect_err(|_| {
            assert_eq!(self.texts(), before, "a refused rename changed a file");
        })?;
        let mut changed = Vec::new();
        self.last.clear();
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
                changed.push(name.clone());
            }
            self.last.entry(name).or_default().extend(edits);
        }
        changed.sort();
        Ok(changed)
    }

    /// Fails when a rename to the name prepareRename shows at `delta` into
    /// the first `needle` of file `name` is refused or changes a file: the
    /// user who accepts the shown name gets no change. The files are put
    /// back as they were. Nothing is checked where prepareRename offers no
    /// rename.
    pub fn prepared_name_is_a_no_op(&mut self, name: &str, needle: &str, delta: usize) {
        self.prepared_name_is_a_no_op_at(&self.place(name, needle, delta));
    }

    /// [`Workspace::prepared_name_is_a_no_op`] at `place`.
    pub fn prepared_name_is_a_no_op_at(&mut self, place: &Place) {
        let Ok(Some(shown)) = self.prepare_at(place) else {
            return;
        };
        let texts = self.texts();
        let outcome = self.request_rename(place, &shown);
        for (name, text) in &texts {
            std::fs::write(self.root.join(name), text).unwrap();
        }
        let at = format!("{}:{}:{}", place.name, place.line, place.character);
        match outcome {
            Ok(changed) => assert!(
                changed.is_empty(),
                "renaming at {at} to the prepared name {shown:?} changed {changed:?}"
            ),
            Err(message) => {
                panic!("renaming at {at} to the prepared name {shown:?} was refused: {message}")
            }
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
        let files = Files(uri(&self.root));
        let uri = uri(&path);
        let syntax = Syntax::of(None, &uri, &text);
        let external = Arc::new(self.prefixes_for(&path));
        Analysis::with_loader(uri, &text, external, false, syntax, &files)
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

/// The contexts of the JSON-LD files: a `file:` URL below the root (by
/// its URL) is the file's text; nothing else loads.
struct Files(String);

impl ContextLoader for Files {
    fn load(&self, url: &str) -> Result<RemoteDocument, LoadError> {
        let path = below(&self.0, url).ok_or(LoadError::NotFound)?;
        let text = std::fs::read_to_string(path).map_err(|_| LoadError::NotFound)?;
        Ok(RemoteDocument {
            url: url.to_string(),
            text: text.into(),
        })
    }
}

/// The path of `url` when it names a file below the folder whose URL is
/// `root`. URLs are compared, not paths: on Windows the root is canonical
/// (`\\?\C:\...`) and a path read from a URL is not (`C:\...`); both
/// have the URL `file:///C:/...`.
pub fn below(root: &str, url: &str) -> Option<PathBuf> {
    let url = url::Url::parse(url).ok()?;
    let rest = url.as_str().strip_prefix(root)?.strip_prefix('/')?;
    if rest.is_empty() {
        return None;
    }
    url.to_file_path().ok()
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
