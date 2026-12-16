//! The editor and `check` show the same diagnostics: a document open in the
//! server (`Embedded`, the server a browser hosts) and the same file given to
//! `batch::analyse` come out equal, whatever the document is, because both
//! are composed by `diagnose::document`. (Import statuses are the one input
//! the two get differently, from the server's resolution passes, so the
//! documents here have no imports; `diagnose`'s own tests cover those.)

use lsp_server::{Message, Notification};
use serde_json::{Value, json};
use turtle_lsp::batch::{self, BatchFile, Options};
use turtle_lsp::server::Embedded;
use turtle_lsp::settings::{Layer, Settings};

/// What the server publishes for `text` opened at `file:///work/{name}`.
fn published(name: &str, text: &str) -> Vec<Value> {
    published_as(name, text, "turtle")
}

/// [`published`], with the client's language id.
fn published_as(name: &str, text: &str, language_id: &str) -> Vec<Value> {
    let (mut server, _) =
        Embedded::start(json!({"processId": null, "rootUri": null, "capabilities": {}})).unwrap();
    let uri = format!("file:///work/{name}");
    let open = Message::Notification(Notification::new(
        "textDocument/didOpen".into(),
        json!({"textDocument": {"uri": uri, "languageId": language_id, "version": 1, "text": text}}),
    ));
    let sent = server.handle(vec![open]);
    sent.into_iter()
        .rev()
        .find_map(|m| match m {
            Message::Notification(n)
                if n.method == "textDocument/publishDiagnostics" && n.params["uri"] == uri =>
            {
                Some(
                    n.params["diagnostics"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default(),
                )
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("nothing published for {name}"))
}

/// What `batch::analyse` finds for the same file, as the server would send it.
fn batched(name: &str, text: &str) -> Vec<Value> {
    let files = [BatchFile::named(name, text.to_string(), false)];
    let opts = Options {
        fixes: false,
        ..Options::default()
    };
    let report = batch::analyse(&files, &Settings::default(), &opts);
    report.files[0]
        .problems
        .iter()
        .map(|p| serde_json::to_value(&p.diagnostic).unwrap())
        .collect()
}

#[test]
fn an_open_document_has_the_diagnostics_check_reports() {
    let rdf = "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
        @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
        @prefix unused: <http://u/> .\n\
        @prefix sh: <http://www.w3.org/ns/shacl#> .\n\
        <http://x/o> a owl:Ontology .\n\
        <http://x/a> rdfs:labl \"a\" ; foaf:name \"b\" .\n\
        <http://x/P> a sh:PropertyShape .\n\
        <http://x/s> <http://x/p> \"1\"^^<http://www.w3.org/2001/XMLSchema#integer> , \"x\"^^<http://www.w3.org/2001/XMLSchema#integer> .\n";
    let sparql = "PREFIX rdfs: <http://www.w3.org/2000/01/rdf-schema#>\n\
        PREFIX unused: <http://u/>\n\
        SELECT ?s WHERE { ?s rdfs:labl ?o . ?s foaf:name ?n }\n";
    for (name, text) in [("a.ttl", rdf), ("q.rq", sparql)] {
        let (server, check) = (published(name, text), batched(name, text));
        assert!(check.len() >= 3, "{name}: {check:?}");
        assert_eq!(server, check, "{name}");
    }
}

/// The class of B1/S10/S10b-3: with `reasoning.diagnostics` on, a
/// document open in the server, once its reasoning has run, has the
/// diagnostics `batch::analyse` reports under the same settings, reasoning
/// findings and skipped-run notes included.
#[test]
fn an_open_document_has_the_reasoning_findings_check_reports() {
    let text = "@prefix ex: <http://example.org/> .\n\
        @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
        @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
        ex:Cat a owl:Class ; owl:disjointWith ex:Dog .\n\
        ex:Dog a owl:Class .\n\
        ex:Kitten rdfs:subClassOf ex:Cat .\n\
        ex:tom a ex:Kitten, ex:Dog .\n\
        ex:age a owl:FunctionalProperty ; a owl:DatatypeProperty .\n";
    for settings in [
        json!({"reasoning": {"rules": "default", "diagnostics": true}}),
        json!({"reasoning": {"rules": "complete", "diagnostics": true}}),
        json!({"reasoning": {"rules": "default", "diagnostics": true, "maxTriples": 1}}),
        json!({"reasoning": {"rules": "default", "diagnostics": false}}),
    ] {
        let (mut server, _) = Embedded::start(json!({
            "processId": null, "rootUri": null, "capabilities": {},
            "initializationOptions": settings,
        }))
        .unwrap();
        let uri = "file:///work/cats.ttl";
        let open = Message::Notification(Notification::new(
            "textDocument/didOpen".into(),
            json!({"textDocument": {"uri": uri, "languageId": "turtle", "version": 1, "text": text}}),
        ));
        let mut sent = server.handle(vec![open]);
        // The reasoning run waits for a pause in typing: run the timers.
        let start = std::time::Instant::now();
        while let Some(ms) = server.due_in_ms() {
            if start.elapsed() > Duration::from_secs(20) {
                break;
            }
            std::thread::sleep(Duration::from_millis(ms.max(0.0) as u64));
            sent.extend(server.tick());
        }
        let published = sent
            .into_iter()
            .rev()
            .find_map(|m| match m {
                Message::Notification(n)
                    if n.method == "textDocument/publishDiagnostics" && n.params["uri"] == uri =>
                {
                    n.params["diagnostics"].as_array().cloned()
                }
                _ => None,
            })
            .unwrap();
        let files = [BatchFile::named("cats.ttl", text.to_string(), false)];
        let opts = Options {
            fixes: false,
            ..Options::default()
        };
        let report = batch::analyse(
            &files,
            &Settings::from_layers([(Layer::Client, &settings)]),
            &opts,
        );
        let batched: Vec<Value> = report.files[0]
            .problems
            .iter()
            .map(|p| serde_json::to_value(&p.diagnostic).unwrap())
            .collect();
        let reasoned = |ds: &[Value]| {
            ds.iter()
                .filter(|d| {
                    let c = d["code"].as_str().unwrap_or_default();
                    c.starts_with("turbowl/") || c == "reasoning-skipped"
                })
                .count()
        };
        let on = settings["reasoning"]["diagnostics"] == true;
        assert_eq!(reasoned(&batched) > 0, on, "{settings}: {batched:#?}");
        assert_eq!(published, batched, "{settings}");
    }
}

/// An `.owl` or `.rdf` file's syntax is its content's, and a `.ofn` or
/// `.owx` file's its name's, the same for the server, whatever language id the client
/// sends (none, VS Code for the Web; `xml`, the web editor; `turtle`), and
/// for `check`.
#[test]
fn an_owl_file_has_the_diagnostics_check_reports_whatever_its_content() {
    let xml = "<?xml version=\"1.0\"?>\n\
        <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"\n\
        \x20        xmlns:rdfs=\"http://www.w3.org/2000/01/rdf-schema#\">\n\
        \x20 <rdf:Description rdf:about=\"http://example.org/a\">\n\
        \x20   <rdfs:label>a</rdfs:label>\n\
        \x20   <rdfs:seeAlso><rdf:Description><rdfs:label>b</rdfs:label></rdf:Description></rdfs:seeAlso>\n\
        \x20 </rdf:Description>\n\
        </rdf:RDF>\n";
    let broken = xml.replace("</rdf:Description>\n</rdf:RDF>", "</rdf:Descr>\n</rdf:RDF>");
    let functional = "Prefix(:=<http://example.org/>)\nOntology(<http://example.org/o>)\n";
    let broken_functional = "Prefix(:=<http://example.org/>)\nOntology(SubClassOf(:A nope:B))\n";
    let owl_xml = "<?xml version=\"1.0\"?>\n<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\" ontologyIRI=\"http://example.org/o\">\n  <Prefix name=\"\" IRI=\"http://example.org/\"/>\n  <Declaration><Class abbreviatedIRI=\":A\"/></Declaration>\n</Ontology>\n";
    let broken_owx = owl_xml.replace(
        "</Ontology>",
        "  <SubClassOf><Class abbreviatedIRI=\":A\"/><Class abbreviatedIRI=\"nope:B\"/></SubClassOf>\n</Ontology>",
    );
    let bad_xml = owl_xml.replace("</Declaration>", "</Declaratio>");
    // A misspelt `skos:Concept`, as each syntax writes a reference to it.
    let misspelt_xml = xml
        .replace(
            "xmlns:rdfs=",
            "xmlns:skos=\"http://www.w3.org/2004/02/skos/core#\"\n         xmlns:rdfs=",
        )
        .replace("<rdfs:label>a</rdfs:label>", "<rdf:type rdf:resource=\"http://www.w3.org/2004/02/skos/core#Conceptt\"/><skos:prefLabl>a</skos:prefLabl>");
    let misspelt_functional = "Prefix(:=<http://example.org/>)\nPrefix(skos:=<http://www.w3.org/2004/02/skos/core#>)\nOntology(<http://example.org/o>\nSubClassOf(:A skos:Conceptt)\nSubClassOf(:A <http://www.w3.org/2004/02/skos/core#Conceptt>)\n)\n";
    let misspelt_owx = owl_xml
        .replace(
            "  <Declaration>",
            "  <Prefix name=\"skos\" IRI=\"http://www.w3.org/2004/02/skos/core#\"/>\n  <Declaration>",
        )
        .replace(
            "</Ontology>",
            "  <SubClassOf><Class abbreviatedIRI=\":A\"/><Class abbreviatedIRI=\"skos:Conceptt\"/></SubClassOf>\n  <SubClassOf><Class abbreviatedIRI=\":A\"/><Class IRI=\"http://www.w3.org/2004/02/skos/core#Conceptt\"/></SubClassOf>\n</Ontology>",
        );
    let manchester = "Prefix: : <http://example.org/>\nOntology: <http://example.org/o>\n";
    let turtle = "@prefix ex: <http://example.org/> .\nex:a ex:b ex:c ; ex:d \"1\"^^<http://www.w3.org/2001/XMLSchema#integer> , \"x\"^^<http://www.w3.org/2001/XMLSchema#integer> .\n";
    for (name, text, code) in [
        ("onto.owl", xml, None),
        ("broken.rdf", broken.as_str(), Some("xml-syntax")),
        ("functional.owl", functional, None),
        ("broken.owl", broken_functional, Some("ofn-syntax")),
        ("broken.ofn", broken_functional, Some("ofn-syntax")),
        ("owlxml.owl", owl_xml, None),
        ("broken-owlxml.owl", broken_owx.as_str(), Some("owx-syntax")),
        ("onto.owx", owl_xml, None),
        ("Broken.OWX", broken_owx.as_str(), Some("owx-syntax")),
        ("xml-error.owx", bad_xml.as_str(), Some("xml-syntax")),
        ("misspelt.rdf", misspelt_xml.as_str(), Some("unknown-term")),
        ("misspelt.owl", misspelt_functional, Some("unknown-term")),
        ("misspelt.ofn", misspelt_functional, Some("unknown-term")),
        ("misspelt.owx", misspelt_owx.as_str(), Some("unknown-term")),
        ("manchester.owl", manchester, Some("unsupported-syntax")),
        ("turtle.owl", turtle, Some("invalid-literal")),
    ] {
        let check = batched(name, text);
        let codes: Vec<&str> = check.iter().filter_map(|d| d["code"].as_str()).collect();
        assert_eq!(codes.first().copied(), code, "{name}: {check:?}");
        if code == Some("unknown-term") {
            // Two misspelt references; the "did you mean" in the message,
            // with no fix data: nothing writes these syntaxes.
            assert_eq!(codes, ["unknown-term", "unknown-term"], "{name}: {check:?}");
            for d in &check {
                let message = d["message"].as_str().unwrap();
                assert!(message.contains("Did you mean '"), "{name}: {message}");
                assert_eq!(d.get("data"), None, "{name}: {d}");
            }
        }
        for id in ["turtle", "", "xml"] {
            assert_eq!(published_as(name, text, id), check, "{name} as {id:?}");
        }
    }
}

// ---- closed files: one answer, whoever asks ----

use lsp_server::{Request, RequestId, Response};
use std::collections::HashMap;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// The stdio server as an editor starts it (the workspace-diagnostics pass
/// needs its threads), over the folder `root`, with `diagnostics.workspace`
/// on and a cache of its own. Stopped when dropped.
struct Editor {
    child: Child,
    stdin: ChildStdin,
    messages: Receiver<Message>,
    next_id: i32,
    /// Every `publishDiagnostics` so far, by file ([`below_folder`]), in
    /// order.
    published: HashMap<String, Vec<Publication>>,
}

/// One `publishDiagnostics`: its version, and its diagnostics as lines to
/// compare.
type Publication = (Option<i64>, Vec<String>);

const SEVERITIES: [&str; 5] = ["", "error", "warning", "info", "hint"];

/// The binary under test; `TURTLE_LSP_BIN` names another one, as it does for
/// the Node tests.
fn binary() -> PathBuf {
    std::env::var_os("TURTLE_LSP_BIN").map_or_else(
        || PathBuf::from(env!("CARGO_BIN_EXE_turtle-lsp")),
        PathBuf::from,
    )
}

/// Diagnostics as the server sends them (0-based positions; the texts here
/// are ASCII), as lines to compare.
fn lines_of_server(diagnostics: &Value) -> Vec<String> {
    let mut lines: Vec<String> = diagnostics
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| {
            let at = |end: &str, part: &str| d["range"][end][part].as_u64().unwrap() + 1;
            format!(
                "{}:{}-{}:{} {}[{}] {}",
                at("start", "line"),
                at("start", "character"),
                at("end", "line"),
                at("end", "character"),
                SEVERITIES[d["severity"].as_u64().unwrap() as usize],
                d["code"].as_str().unwrap_or_default(),
                d["message"].as_str().unwrap()
            )
        })
        .collect();
    lines.sort();
    lines
}

impl Editor {
    fn start(root: &Path) -> Editor {
        let mut child = Command::new(binary())
            .current_dir(root)
            .env("TURTLE_LSP_CACHE_DIR", root.join(".cache"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let (tx, messages) = channel();
        std::thread::spawn(move || {
            while let Ok(Some(m)) = Message::read(&mut stdout) {
                if tx.send(m).is_err() {
                    break;
                }
            }
        });
        let mut editor = Editor {
            child,
            stdin,
            messages,
            next_id: 0,
            published: HashMap::new(),
        };
        editor.ask(
            "initialize",
            json!({
                "processId": null,
                "capabilities": {},
                "workspaceFolders": [{"uri": uri_of(root), "name": "w"}],
                "initializationOptions": {"diagnostics": {"workspace": true}},
            }),
        );
        editor.notify("initialized", json!({}));
        editor
    }

    fn send(&mut self, message: Message) {
        message.write(&mut self.stdin).unwrap();
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.send(Message::Notification(Notification::new(
            method.into(),
            params,
        )));
    }

    /// Take what the server sent, for at most `wait`, until `done` says so.
    /// False when the time ran out.
    fn pump(&mut self, wait: Duration, mut done: impl FnMut(&Editor, &Message) -> bool) -> bool {
        let end = Instant::now() + wait;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let Ok(message) = self.messages.recv_timeout(left) else {
                return false;
            };
            match &message {
                Message::Notification(n) if n.method == "textDocument/publishDiagnostics" => {
                    let uri = below_folder(n.params["uri"].as_str().unwrap()).to_string();
                    let lines = lines_of_server(&n.params["diagnostics"]);
                    let version = n.params["version"].as_i64();
                    self.published
                        .entry(uri)
                        .or_default()
                        .push((version, lines));
                }
                Message::Request(r) => {
                    let answer = Response::new_ok(r.id.clone(), Value::Null);
                    self.send(Message::Response(answer));
                }
                _ => {}
            }
            if done(self, &message) {
                return true;
            }
        }
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = RequestId::from(self.next_id);
        self.send(Message::Request(Request::new(
            id.clone(),
            method.into(),
            params,
        )));
        let mut answer = None;
        let answered = self.pump(Duration::from_secs(30), |_, m| match m {
            Message::Response(r) if r.id == id => {
                answer = Some(r.response_result.clone().unwrap());
                true
            }
            _ => false,
        });
        assert!(answered, "no answer to {method}");
        answer.unwrap()
    }

    /// The publications for `uri` so far.
    fn publications(&self, uri: &str) -> &[Publication] {
        let file = below_folder(uri);
        self.published.get(file).map_or(&[], Vec::as_slice)
    }

    /// Wait until a publication for `uri` after its first `seen` ones is one
    /// that `wanted` accepts; its lines.
    fn published_after(
        &mut self,
        uri: &str,
        seen: usize,
        wanted: impl Fn(Option<i64>) -> bool,
    ) -> Vec<String> {
        let found = |e: &Editor| {
            let new = e.publications(uri).iter().skip(seen);
            new.rev().find(|(v, _)| wanted(*v)).map(|(_, d)| d.clone())
        };
        if found(self).is_none() {
            self.pump(Duration::from_secs(20), |e, _| found(e).is_some());
        }
        found(self).unwrap_or_else(|| panic!("nothing published for {uri}"))
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        self.next_id += 1;
        let shutdown = Request::new(self.next_id.into(), "shutdown".into(), Value::Null);
        let _ = Message::Request(shutdown).write(&mut self.stdin);
        let _ = Message::Notification(Notification::new("exit".into(), Value::Null))
            .write(&mut self.stdin);
        let end = Instant::now() + Duration::from_secs(3);
        while Instant::now() < end && matches!(self.child.try_wait(), Ok(None)) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The name of the folder of [`closed_files_agree`], up to the process id.
const FOLDER: &str = "turtle-lsp-closed-agree-";

/// What names a file of that folder in `uri`, however the URI spells what
/// is above the folder (the server and this test may write a Windows drive
/// differently): the path from the folder's name on.
fn below_folder(uri: &str) -> &str {
    uri.rsplit_once(FOLDER).map_or(uri, |(_, below)| below)
}

/// The `file:` URI of `path`, as the other integration tests make it: on
/// Windows with the drive (also from the `\\?\C:\` form that
/// `canonicalize` gives), and percent-encoded everywhere.
fn uri_of(path: &Path) -> String {
    url::Url::from_file_path(path).unwrap().to_string()
}

/// What `turtle-lsp check --format json` reports in `root`: lines by the
/// file's path below the root.
fn checked(root: &Path) -> HashMap<String, Vec<String>> {
    checked_paths(root, &[])
}

/// [`checked`] of the files or folders `paths` (relative to `root`).
fn checked_paths(root: &Path, paths: &[&str]) -> HashMap<String, Vec<String>> {
    let out = Command::new(binary())
        .args(["check", "--format", "json"])
        .args(paths)
        .current_dir(root)
        .env("TURTLE_LSP_CACHE_DIR", root.join(".cache"))
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let files = report["files"].as_array().unwrap().iter();
    files
        .map(|f| {
            let mut lines: Vec<String> = f["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .map(|d| {
                    let at = |end: &str, part: &str| d["range"][end][part].as_u64().unwrap();
                    format!(
                        "{}:{}-{}:{} {}[{}] {}",
                        at("start", "line"),
                        at("start", "column"),
                        at("end", "line"),
                        at("end", "column"),
                        d["severity"].as_str().unwrap(),
                        d["code"].as_str().unwrap_or_default(),
                        d["message"].as_str().unwrap()
                    )
                })
                .collect();
            lines.sort();
            (f["path"].as_str().unwrap().to_string(), lines)
        })
        .collect()
}

/// The class of B2/T5/b2-T5-4 and B2/T6/b2-T6-13: a closed file has one
/// list of diagnostics, whoever asks. For an RDF file and a query, each in
/// the scan, in a skipped folder and behind a link: `check`, the
/// workspace-diagnostics pass, the push when its document closes and a
/// document pull give the same list, and none where the scan does not go.
#[test]
fn closed_files_agree() {
    let rdf = "<http://x/a> foaf:name \"A\" .\n";
    let query = "SELECT ?x WHERE { ?a bad:foo ?b }\n";
    let root = std::env::temp_dir().join(format!("{FOLDER}{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let outside = root.with_extension("outside");
    let _ = std::fs::remove_dir_all(&outside);
    /// Removes the folders when the test ends, also when it fails.
    struct Folders([PathBuf; 2]);
    impl Drop for Folders {
        fn drop(&mut self) {
            for folder in &self.0 {
                let _ = std::fs::remove_dir_all(folder);
            }
        }
    }
    let _folders = Folders([root.clone(), outside.clone()]);
    let write = |path: PathBuf, text: &str| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    };
    std::fs::create_dir_all(root.join(".git")).unwrap();
    // (name below the root, text, language id, whether the scan shows it)
    // Unix adds the linked files below.
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut files = vec![
        ("data/in.ttl", rdf, "turtle", true),
        ("queries/in.rq", query, "sparql", true),
        ("node_modules/skipped.ttl", rdf, "turtle", false),
        ("node_modules/skipped.rq", query, "sparql", false),
    ];
    for (name, text, ..) in &files {
        write(root.join(name), text);
    }
    #[cfg(unix)]
    for (name, text, id) in [
        ("linked.ttl", rdf, "turtle"),
        ("linked.rq", query, "sparql"),
    ] {
        let target = write(outside.join(name), text);
        std::os::unix::fs::symlink(target, root.join(name)).unwrap();
        files.push((name, text, id, false));
    }

    let cli = checked(&root);
    let mut editor = Editor::start(&root);
    // The pass: every file it shows is published; the others never are.
    let shown: Vec<&str> = files.iter().filter(|f| f.3).map(|f| f.0).collect();
    for name in &shown {
        editor.published_after(&uri_of(&root.join(name)), 0, |_| true);
    }
    editor.pump(Duration::from_millis(500), |_, _| false);
    for (name, text, language_id, in_scan) in files {
        let uri = uri_of(&root.join(name));
        let none = Vec::new();
        let check = cli.get(name).unwrap_or(&none);
        assert_eq!(!check.is_empty(), in_scan, "check, {name}: {check:?}");
        let pass = editor.publications(&uri).last().map_or(&none, |(_, d)| d);
        assert_eq!(pass, check, "the pass, {name}");
        let pull = |editor: &mut Editor| {
            let report = editor.ask(
                "textDocument/diagnostic",
                json!({"textDocument": {"uri": uri}}),
            );
            lines_of_server(&report["items"])
        };
        assert_eq!(&pull(&mut editor), check, "a pull, {name}");
        // Open and closed again: the push on close.
        let seen = editor.publications(&uri).len();
        editor.notify(
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri, "languageId": language_id, "version": 1, "text": text}}),
        );
        let open = editor.published_after(&uri, seen, |v| v == Some(1));
        assert!(!open.is_empty(), "the open document, {name}");
        let seen = editor.publications(&uri).len();
        editor.notify(
            "textDocument/didClose",
            json!({"textDocument": {"uri": uri}}),
        );
        let closed = editor.published_after(&uri, seen, |v| v.is_none());
        assert_eq!(&closed, check, "the push on close, {name}");
        assert_eq!(&pull(&mut editor), check, "a pull after the close, {name}");
    }
}

/// The class of B2/T5/b2-T5-2: `check` of one file reports, for every file
/// it shows (the file, and the files it reads as context that it names),
/// what `check` of the whole folder reports for that file, under the
/// workspace's settings.
#[test]
fn a_subset_check_reports_what_the_folder_check_reports() {
    let root = std::env::temp_dir().join(format!("turtle-lsp-subset-agree-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join(".cache")).unwrap();
    /// Removes the folder when the test ends, also when it fails.
    struct Folder(PathBuf);
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _folder = Folder(root.clone());
    let files = [
        (
            "shapes.ttl",
            "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
             @prefix ex: <http://example.org/> .\n\
             ex:S a sh:NodeShape ; sh:targetClass ex:C ;\n\
             \x20   sh:property [ sh:path ex:name ; sh:minCount 1 ] .\n",
        ),
        (
            "data.ttl",
            "@prefix ex: <http://example.org/> .\n\
             @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
             ex:x a ex:C ; rdfs:labl \"x\" .\n",
        ),
        ("other.ttl", "<http://example.org/y> foaf:name \"y\" .\n"),
    ];
    for (name, text) in files {
        std::fs::write(root.join(name), text).unwrap();
    }
    for settings in [
        r#"{"shacl":{"maxTriples":1},"lint":{"ignore":["shacl-skipped"]}}"#,
        r#"{"shacl":{"maxTriples":1}}"#,
        r#"{"lint":{"ignore":["unknown-term","shacl-violation"]}}"#,
        r#"{}"#,
    ] {
        std::fs::write(root.join("turtle-lsp.json"), settings).unwrap();
        let whole = checked(&root);
        for (name, _) in files {
            let one = checked_paths(&root, &[name]);
            for (shown, lines) in &one {
                let none = Vec::new();
                let all = whole.get(shown).unwrap_or(&none);
                assert_eq!(lines, all, "check {name}, {shown}, settings {settings}");
            }
        }
    }
}

/// What `Embedded` publishes last for each of `files`, opened and saved
/// with `settings` from the client: lines by name.
fn embedded(settings: &Value, files: &[(&str, &str)]) -> HashMap<String, Vec<String>> {
    let (mut server, _) = Embedded::start(json!({
        "processId": null, "rootUri": null, "capabilities": {},
        "initializationOptions": settings,
    }))
    .unwrap();
    let uri = |name: &str| format!("file:///work/{name}");
    let mut sent = Vec::new();
    for (name, text) in files {
        sent.extend(server.handle(vec![Message::Notification(Notification::new(
            "textDocument/didOpen".into(),
            json!({"textDocument": {"uri": uri(name), "languageId": "turtle", "version": 1, "text": text}}),
        ))]));
    }
    for (name, _) in files {
        sent.extend(server.handle(vec![Message::Notification(Notification::new(
            "textDocument/didSave".into(),
            json!({"textDocument": {"uri": uri(name)}}),
        ))]));
    }
    // Validation and reasoning wait for a pause: run the timers.
    let start = Instant::now();
    while let Some(ms) = server.due_in_ms() {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "the timers never stop"
        );
        std::thread::sleep(Duration::from_millis(ms.max(0.0) as u64));
        sent.extend(server.tick());
    }
    let mut out = HashMap::new();
    for m in sent {
        if let Message::Notification(n) = m
            && n.method == "textDocument/publishDiagnostics"
        {
            let name = n.params["uri"]
                .as_str()
                .unwrap()
                .trim_start_matches("file:///work/");
            out.insert(name.to_string(), lines_of_server(&n.params["diagnostics"]));
        }
    }
    out
}

/// `lines` with the severity of a skipped SHACL or reasoning run left out:
/// `check` shows one as a warning, so that a check never passes without
/// validation unnoticed (`SKIPPED` in `src/cli/check.rs`); the editor shows
/// its own severity.
fn without_skip_severity(lines: &[String]) -> Vec<String> {
    let mut out: Vec<String> = lines
        .iter()
        .map(|l| {
            let (range, rest) = l.split_once(' ').unwrap();
            match rest.split_once('[') {
                Some((_, code))
                    if code.starts_with("shacl-skipped]")
                        || code.starts_with("reasoning-skipped]") =>
                {
                    format!("{range} skipped[{code}")
                }
                _ => l.clone(),
            }
        })
        .collect();
    out.sort();
    out
}

/// The settings oracle (tickets 11 and 12): one workspace with
/// `lint.ignore`, `shacl.maxTriples` and `reasoning.diagnostics` set,
/// checked whole, checked file by file and open in the editor, gives each
/// file one list.
#[test]
fn check_and_the_editor_agree_under_the_settings() {
    let root =
        std::env::temp_dir().join(format!("turtle-lsp-settings-agree-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join(".cache")).unwrap();
    /// Removes the folder when the test ends, also when it fails.
    struct Folder(PathBuf);
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _folder = Folder(root.clone());
    let files = [
        (
            "shapes.ttl",
            "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
             @prefix ex: <http://example.org/> .\n\
             ex:S a sh:NodeShape ; sh:targetClass ex:Cat ;\n\
             \x20   sh:property [ sh:path ex:name ; sh:minCount 1 ] .\n",
        ),
        (
            "cats.ttl",
            "@prefix ex: <http://example.org/> .\n\
             @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
             @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
             ex:Cat a owl:Class ; owl:disjointWith ex:Dog .\n\
             ex:Dog a owl:Class .\n\
             ex:tom a ex:Cat , ex:Dog ; rdfs:labl \"Tom\" .\n",
        ),
        ("other.ttl", "<http://example.org/y> foaf:name \"y\" .\n"),
    ];
    for (name, text) in files {
        std::fs::write(root.join(name), text).unwrap();
    }
    // The codes the folder check showed, over all the settings.
    let mut seen: Vec<String> = Vec::new();
    for settings in [
        json!({"lint": {"ignore": ["unknown-term"]}, "shacl": {"maxTriples": 1}, "reasoning": {"diagnostics": true}}),
        json!({"lint": {"ignore": ["shacl-violation", "turbowl/cax-dw"]}, "reasoning": {"diagnostics": true}}),
        json!({"lint": {"ignore": ["shacl-skipped", "reasoning-skipped"]}, "shacl": {"maxTriples": 1}, "reasoning": {"diagnostics": true, "maxTriples": 1}}),
        json!({"reasoning": {"diagnostics": true, "maxTriples": 1}}),
        json!({"reasoning": {"diagnostics": false}}),
    ] {
        std::fs::write(root.join("turtle-lsp.json"), settings.to_string()).unwrap();
        let whole = checked(&root);
        for line in whole.values().flatten() {
            let code = line.split_once('[').unwrap().1.split_once(']').unwrap().0;
            if !seen.iter().any(|c| c == code) {
                seen.push(code.to_string());
            }
        }
        let editor = embedded(&settings, &files);
        let none = Vec::new();
        let reasoning_skipped = |l: &String| l.contains("[reasoning-skipped]");
        let told = whole.values().flatten().any(reasoning_skipped);
        for (name, _) in files {
            let all = whole.get(name).unwrap_or(&none);
            for (shown, lines) in &checked_paths(&root, &[name]) {
                let mut all = whole.get(shown).unwrap_or(&none).clone();
                // A file read as context is shown for its skipped runs only.
                if shown != name {
                    all.retain(|l| {
                        l.contains("[shacl-skipped]") || l.contains("[reasoning-skipped]")
                    });
                }
                assert_eq!(lines, &all, "check {name}, {shown}, settings {settings}");
            }
            // The editor tells a skipped reasoning run on each open
            // document; check tells it once, on the file with the smallest
            // URI.
            let open = editor.get(name).unwrap_or(&none);
            assert_eq!(
                open.iter().any(reasoning_skipped),
                told,
                "the editor, {name}, settings {settings}"
            );
            let other = |lines: &[String]| {
                let kept: Vec<String> = lines
                    .iter()
                    .filter(|l| !reasoning_skipped(l))
                    .cloned()
                    .collect();
                without_skip_severity(&kept)
            };
            assert_eq!(
                other(open),
                other(all),
                "the editor, {name}, settings {settings}"
            );
        }
    }
    // What the settings act on was there to compare.
    for code in [
        "shacl-violation",
        "shacl-skipped",
        "reasoning-skipped",
        "unknown-term",
        "undeclared-prefix",
    ] {
        assert!(
            seen.iter().any(|c| c == code),
            "{code} never shown: {seen:?}"
        );
    }
    assert!(
        seen.iter().any(|c| c.starts_with("turbowl/")),
        "no reasoning finding: {seen:?}"
    );
}
