//! The refresh oracle: whatever is edited in one document, every open
//! document shows what a fresh server shows for the same texts, a pull with
//! an old result id says "unchanged" only when the report is unchanged, and
//! the client is asked to refresh each kind of answer that changed for a
//! document nobody edited.
//!
//! A seeded generator edits a small workspace of Turtle, JSON-LD and SPARQL
//! documents through `server::Embedded`. The edits are drawn from the facts
//! the change channels carry (`src/server/refresh.rs`): a label or a
//! definition text, a predicate first or last used, a `sh:path`, a type or
//! a SKOS link of a described subject, a prefix binding, a term used in a
//! query, and open and close. After each step the answers of every open
//! document (pulled diagnostics, inlay hints, semantic tokens, resolved
//! lenses) are compared with a fresh server's. In busy mode an unrelated
//! request follows every step.
//!
//! The server's timers read the real clock, so the refresh requests, which
//! come once typing pauses (300 ms), are checked at the end of one sequence
//! in [`TIMED`] only. `REFRESH_SEED`, `REFRESH_ITERS` and `REFRESH_ONLY`
//! rerun one sequence; a failure prints them.

use lsp_server::{Message, Notification, Request};
use serde_json::{Value, json};
use std::time::Duration;
use turtle_lsp::server::Embedded;

/// One run of eight sequences in this many is short (a change that only one
/// channel carries is not hidden behind another), waits for the pause and
/// checks the refresh requests. A run of eight, so that the waiting is
/// shared out among the threads.
const TIMED: usize = 4;
const STEPS: usize = 20;

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % n
    }
}

fn env_or<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// The kinds of answer a client is asked to fetch again, with its request.
const KINDS: [(&str, &str); 4] = [
    ("diagnostics", "workspace/diagnostic/refresh"),
    ("hints", "workspace/inlayHint/refresh"),
    ("tokens", "workspace/semanticTokens/refresh"),
    ("lenses", "workspace/codeLens/refresh"),
];

/// A client that pulls diagnostics, takes every refresh and answers nothing.
struct Client {
    server: Embedded,
    next: i32,
    /// The methods of the server's requests, in order.
    asked: Vec<String>,
}

impl Client {
    fn start(options: Value) -> Client {
        let refresh = json!({"refreshSupport": true});
        let params = json!({
            "processId": null,
            "rootUri": null,
            "capabilities": {
                "textDocument": {"diagnostic": {}},
                "workspace": {"diagnostics": refresh, "inlayHint": refresh,
                    "semanticTokens": refresh, "codeLens": refresh},
            },
            "initializationOptions": options,
        });
        let (server, _) = Embedded::start(params).unwrap();
        Client {
            server,
            next: 1,
            asked: Vec::new(),
        }
    }

    fn note(&mut self, sent: Vec<Message>) -> Vec<Message> {
        for m in &sent {
            if let Message::Request(r) = m {
                self.asked.push(r.method.clone());
            }
        }
        sent
    }

    fn notify(&mut self, method: &str, params: Value) {
        let n = Message::Notification(Notification::new(method.into(), params));
        let sent = self.server.handle(vec![n]);
        self.note(sent);
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let id = self.next;
        let request = Message::Request(Request::new(id.into(), method.into(), params));
        let sent = self.server.handle(vec![request]);
        let answer = self.note(sent).into_iter().find_map(|m| match m {
            Message::Response(r) if r.id == id.into() => r.response_result.ok(),
            _ => None,
        });
        answer.unwrap_or_else(|| panic!("no result for {method}"))
    }

    /// Wait until the pause after the last change has passed, as an idle
    /// client (`busy`: one that keeps asking), and let the timer fire.
    fn pause(&mut self, busy: bool) {
        let Some(due) = self.server.due_in_ms() else {
            return;
        };
        let end = std::time::Instant::now() + Duration::from_millis(due.min(400.0) as u64 + 10);
        while std::time::Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
            if busy {
                self.ask("workspace/symbol", json!({"query": "s0"}));
            }
        }
        let sent = self.server.tick();
        self.note(sent);
    }

    /// What `doc` shows: its pulled diagnostics, inlay hints, semantic
    /// tokens and resolved lenses, by kind as in [`KINDS`].
    fn shown(&mut self, doc: &Doc) -> [Value; 4] {
        let id = json!({"uri": doc.uri()});
        let whole =
            json!({"start": {"line": 0, "character": 0}, "end": {"line": 999, "character": 0}});
        let report = self.ask("textDocument/diagnostic", json!({"textDocument": id}));
        let hints = self.ask(
            "textDocument/inlayHint",
            json!({"textDocument": id, "range": whole}),
        );
        let tokens = self.ask(
            "textDocument/semanticTokens/full",
            json!({"textDocument": id}),
        );
        let lenses = self.ask("textDocument/codeLens", json!({"textDocument": id}));
        let lenses: Vec<Value> = lenses
            .as_array()
            .into_iter()
            .flatten()
            .map(|l| {
                let resolved = self.ask("codeLens/resolve", l.clone());
                json!([resolved["range"], resolved["command"]["title"]])
            })
            .collect();
        [
            report["items"].clone(),
            hints,
            tokens["data"].clone(),
            lenses.into(),
        ]
    }
}

/// The settings of every server here: every label hint, the SKOS check
/// that reads other documents, and no background run (the timers read the
/// real clock; the SHACL case below turns validation on).
fn options() -> Value {
    json!({
        "inlayHints": {"labels": "all"},
        "lint": {"enable": ["skos-orphan-concept"]},
        "reasoning": {"rules": "off"},
        "shacl": {"enabled": false},
    })
}

const LABELS: [&str; 4] = ["Apple", "apple", " Apple", "Pear"];
const DEFINITIONS: [&str; 2] = ["a fruit", "A fruit"];
/// The statements a Turtle document can hold, one bit each. Each pair
/// (a use, what another document can say of it) is a cross-file fact:
/// a path for a property shape, a hierarchy link for a concept, an
/// instance for a target class, a predicate use, a term, a prefix use.
const LINES: [&str; 11] = [
    "ex:s0 a sh:PropertyShape .",
    "ex:s0 sh:path ex:q0 .",
    "ex:s1 a skos:Concept .",
    "ex:s1 skos:broader ex:s2 .",
    "ex:s3 sh:targetClass ex:T0 .",
    "ex:s2 a ex:T0 .",
    "ex:s2 ex:q1 \"v\" .",
    "ex:s0 ex:q2 ex:s1 .",
    "ex:s3 a owl:Class .",
    "und:x ex:q0 \"v\" .",
    "ex:s4 rdfs:subClassOf ex:T0 .",
];
/// The patterns a query can hold, one bit each.
const PATTERNS: [&str; 3] = ["ex:s0 ?p ?o .", "?s ex:q1 ex:s1 .", "?s a ex:T0 ."];

/// A document of the workspace, as a model its text is written from.
#[derive(Clone, Debug, PartialEq)]
struct Doc {
    name: &'static str,
    open: bool,
    version: i32,
    /// The [`LINES`] (Turtle) or [`PATTERNS`] (SPARQL) it holds.
    bits: u32,
    /// The label of `ex:s0` and of `ex:s2` ([`LABELS`], from 1), the
    /// definition of `ex:s0` ([`DEFINITIONS`], from 1), and the namespace
    /// `und:` is bound to (1 or 2); 0 for none.
    label: [usize; 2],
    definition: usize,
    und: usize,
}

impl Doc {
    fn new(name: &'static str) -> Doc {
        Doc {
            name,
            open: false,
            version: 0,
            bits: 0,
            label: [0; 2],
            definition: 0,
            und: 0,
        }
    }

    fn uri(&self) -> String {
        format!("file:///w/{}", self.name)
    }

    fn language(&self) -> &'static str {
        match self.name.rsplit('.').next() {
            Some("rq") => "sparql",
            Some("jsonld") => "jsonld",
            _ => "turtle",
        }
    }

    fn text(&self) -> String {
        let held = |all: &[&str]| -> Vec<String> {
            let lines = all.iter().enumerate();
            let held = lines.filter(|(i, _)| self.bits & (1 << i) != 0);
            held.map(|(_, l)| l.to_string()).collect()
        };
        let label = |i: usize| self.label[i].checked_sub(1).map(|l| LABELS[l]);
        let definition = self.definition.checked_sub(1).map(|d| DEFINITIONS[d]);
        match self.language() {
            "sparql" => format!(
                "PREFIX ex: <http://ex.org/>\nSELECT * WHERE {{\n  ?s ?p ?o .\n  {}\n}}\n",
                held(&PATTERNS).join("\n  ")
            ),
            "jsonld" => {
                let mut node = json!({"@id": "ex:s2", "ex:q3": "v"});
                if let Some(l) = label(1) {
                    node["rdfs:label"] = l.into();
                }
                if self.bits & 1 != 0 {
                    node["@type"] = "ex:T0".into();
                }
                let context = json!({"ex": "http://ex.org/",
                    "rdfs": "http://www.w3.org/2000/01/rdf-schema#"});
                serde_json::to_string_pretty(&json!({"@context": context, "@graph": [node]}))
                    .unwrap()
            }
            _ => {
                let mut text = String::from(
                    "@prefix ex: <http://ex.org/> .\n\
                     @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
                     @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
                     @prefix skos: <http://www.w3.org/2004/02/skos/core#> .\n\
                     @prefix sh: <http://www.w3.org/ns/shacl#> .\n",
                );
                if self.und > 0 {
                    let ns = ["a", "b"][self.und - 1];
                    text += &format!("@prefix und: <http://ex.org/{ns}/> .\n");
                }
                for (i, s) in ["s0", "s2"].into_iter().enumerate() {
                    if let Some(l) = label(i) {
                        text += &format!("ex:{s} rdfs:label \"{l}\" .\n");
                    }
                }
                if let Some(d) = definition {
                    text += &format!("ex:s0 skos:definition \"{d}\" .\n");
                }
                text + &held(&LINES).join("\n") + "\n"
            }
        }
    }

    /// Change one fact of the document.
    fn edit(&mut self, rng: &mut Rng) {
        match (self.language(), rng.below(8)) {
            ("sparql", _) => self.bits ^= 1 << rng.below(PATTERNS.len()),
            ("jsonld", 0..=3) => self.label[1] = rng.below(LABELS.len() + 1),
            ("jsonld", _) => self.bits ^= 1,
            (_, 0) => self.label[0] = rng.below(LABELS.len() + 1),
            (_, 1) => self.label[1] = rng.below(LABELS.len() + 1),
            (_, 2) => self.definition = rng.below(DEFINITIONS.len() + 1),
            (_, 3) => self.und = rng.below(3),
            _ => self.bits ^= 1 << rng.below(LINES.len()),
        }
    }
}

fn open(client: &mut Client, doc: &Doc) {
    let item = json!({"uri": doc.uri(), "languageId": doc.language(),
        "version": doc.version, "text": doc.text()});
    client.notify("textDocument/didOpen", json!({"textDocument": item}));
}

/// One step: a document is opened, edited or closed. Its index.
fn step(client: &mut Client, docs: &mut [Doc], rng: &mut Rng, fixed: Option<usize>) -> usize {
    // The first document stays as it is when `fixed`: the one watched.
    let from = usize::from(fixed.is_some());
    let i = from + rng.below(docs.len() - from);
    let doc = &mut docs[i];
    doc.version += 1;
    if !doc.open {
        doc.open = true;
        open(client, doc);
    } else if rng.below(10) == 0 {
        doc.open = false;
        let id = json!({"uri": doc.uri()});
        client.notify("textDocument/didClose", json!({"textDocument": id}));
    } else {
        doc.edit(rng);
        let id = json!({"uri": doc.uri(), "version": doc.version});
        let change = json!({"textDocument": id, "contentChanges": [{"text": doc.text()}]});
        client.notify("textDocument/didChange", change);
    }
    i
}

/// A server that was only ever given the open documents as they are now.
fn fresh(docs: &[Doc]) -> Client {
    let mut client = Client::start(options());
    for doc in docs.iter().filter(|d| d.open) {
        open(&mut client, doc);
    }
    client
}

/// The workspace: three Turtle documents, a JSON-LD one and a query.
fn workspace() -> Vec<Doc> {
    ["a.ttl", "b.ttl", "c.ttl", "d.jsonld", "q.rq"]
        .map(Doc::new)
        .into()
}

/// Run sequence `i` of the run `seed`: `Err` with what differed. With
/// `pulls`, only the pulled reports are checked, against their result ids;
/// without, what each document shows, and the refresh requests.
fn sequence(seed: u64, i: usize, pulls: bool) -> Result<(), String> {
    let mut rng = Rng(seed ^ (i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let (busy, timed) = (i % 2 == 1, !pulls && (i / 8).is_multiple_of(TIMED));
    let mut client = Client::start(options());
    let mut docs = workspace();
    // Something to show from the start.
    for doc in &mut docs {
        for _ in 0..4 {
            doc.edit(&mut rng);
        }
        doc.open = true;
        doc.version = 1;
        open(&mut client, doc);
    }
    // Per document: the report last pulled, and its result id.
    let mut pulled: Vec<Option<(Value, Value)>> = vec![None; docs.len()];
    // The refreshes of the opens go out first, where refreshes are checked.
    if timed {
        client.pause(false);
    }
    let before = client.shown(&docs[0]);
    client.asked.clear();
    let mut queries = false;
    for s in 0..1 + rng.below(if timed { 3 } else { STEPS }) {
        let edited = step(&mut client, &mut docs, &mut rng, timed.then_some(0));
        queries |= docs[edited].language() == "sparql";
        if busy {
            client.ask("workspace/symbol", json!({"query": "s1"}));
        }
        let mut oracle = fresh(&docs);
        for (d, doc) in docs.iter().enumerate().filter(|(_, d)| d.open) {
            let at = format!(
                "step {s}, {} after a change of {}",
                doc.name, docs[edited].name
            );
            let expected = oracle.shown(doc);
            if !pulls {
                let shown = client.shown(doc);
                for ((kind, _), (got, want)) in KINDS.iter().zip(shown.iter().zip(&expected)) {
                    if got != want {
                        return Err(format!("{at}: {kind}\n  shown {got}\n  fresh {want}"));
                    }
                }
                continue;
            }
            // A pull with the id of the last report.
            let id = json!({"uri": doc.uri()});
            let previous = pulled[d].as_ref().map(|p| p.1.clone());
            let params = json!({"textDocument": id, "previousResultId": previous});
            let report = client.ask("textDocument/diagnostic", params);
            match (report["kind"].as_str(), &pulled[d]) {
                (Some("unchanged"), Some((items, _))) if *items != expected[0] => {
                    return Err(format!(
                        "{at}: unchanged, but the report changed\n  was {items}\n  fresh {}",
                        expected[0]
                    ));
                }
                (Some("unchanged"), _) => {}
                _ => pulled[d] = Some((report["items"].clone(), report["resultId"].clone())),
            }
        }
    }
    if !timed {
        return Ok(());
    }
    // Once the client pauses: a refresh for each kind of answer of the
    // watched document that changed. Its lenses also count the uses in
    // other RDF documents, which no channel carries yet: a lens refresh
    // is required only after a query changed.
    client.pause(busy);
    let after = client.shown(&docs[0]);
    for (k, (kind, request)) in KINDS.iter().enumerate() {
        let changed = before[k] != after[k] && (*kind != "lenses" || queries);
        if changed && !client.asked.iter().any(|m| m == request) {
            return Err(format!(
                "the {kind} of {} changed and no {request} came (asked: {:?})\n  was {}\n  now {}",
                docs[0].name, client.asked, before[k], after[k]
            ));
        }
    }
    Ok(())
}

/// Whatever is edited, every open document shows what a fresh server
/// shows, and a watched document's answers that changed are asked for
/// again once the client pauses.
#[test]
fn other_documents_show_what_a_fresh_server_shows() {
    run(false);
}

/// On the same sequences: a pull with the result id of the last report
/// says "unchanged" only when a fresh server's report is that report.
#[test]
fn unchanged_only_when_nothing_changed() {
    run(true);
}

fn run(pulls: bool) {
    let seed = env_or("REFRESH_SEED", 0x5EED_0418_u64);
    let iters = env_or("REFRESH_ITERS", 500usize);
    let only = std::env::var("REFRESH_ONLY")
        .ok()
        .and_then(|v| v.parse().ok());
    let threads = std::thread::available_parallelism()
        .map_or(4, usize::from)
        .min(8);
    let failures: Vec<String> = std::thread::scope(|scope| {
        let shards: Vec<_> = (0..threads)
            .map(|t| {
                scope.spawn(move || {
                    let mine = (0..iters).filter(|i| i % threads == t);
                    let mine = mine.filter(|i| only.is_none_or(|o: usize| o == *i));
                    mine.filter_map(|i| {
                        let why = sequence(seed, i, pulls).err()?;
                        Some(format!(
                            "sequence {i} (replay with REFRESH_SEED={seed} REFRESH_ITERS={iters} REFRESH_ONLY={i}): {why}"
                        ))
                    })
                    .next()
                })
            })
            .collect();
        shards
            .into_iter()
            .filter_map(|s| s.join().unwrap())
            .collect()
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The fixed cases, one per finding: `a.ttl` is watched while `other` is
/// edited from `was` to `now`. The kinds of answer of `a.ttl` that must
/// change and be asked for again.
fn case(a: &str, other: (&str, &str), was: &str, now: &str, kinds: &[&str], busy: bool) {
    let mut client = Client::start(options());
    let uri = |name: &str| format!("file:///w/{name}");
    let item = |name: &str, language: &str, text: &str| json!({"textDocument": {"uri": uri(name), "languageId": language, "version": 1, "text": text}});
    client.notify("textDocument/didOpen", item("a.ttl", "turtle", a));
    client.notify("textDocument/didOpen", item(other.0, other.1, was));
    client.pause(false);
    let watched = Doc::new("a.ttl");
    let before = client.shown(&watched);
    client.asked.clear();
    let id = json!({"uri": uri(other.0), "version": 2});
    let change = json!({"textDocument": id, "contentChanges": [{"text": now}]});
    client.notify("textDocument/didChange", change);
    client.pause(busy);
    let after = client.shown(&watched);
    for (k, (kind, request)) in KINDS.iter().enumerate() {
        let asked = client.asked.iter().filter(|m| m == request).count();
        if kinds.contains(kind) {
            assert_ne!(before[k], after[k], "{kind} did not change");
            assert_eq!(asked, 1, "{request}: {:?}", client.asked);
        } else {
            assert_eq!(before[k], after[k], "{kind} changed");
        }
    }
}

const PRE: &str = "@prefix ex: <http://ex.org/> .\n\
    @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
    @prefix sh: <http://www.w3.org/ns/shacl#> .\n";

#[test]
fn a1_a5_4_a_label_edit_refreshes_the_hints_of_another_document() {
    let label = |l: &str| format!("{PRE}ex:s0 rdfs:label \"{l}\" .\n");
    let a = format!("{PRE}ex:s1 ex:q0 ex:s0 .\n");
    case(
        &a,
        ("b.ttl", "turtle"),
        &label("Apple"),
        &label("Pear"),
        &["hints"],
        false,
    );
}

#[test]
fn b2_t4_k1_a_first_use_as_a_predicate_refreshes_the_tokens_of_another_document() {
    let (was, now) = ("<urn:s> <urn:p> <urn:y> .\n", "<urn:s> <urn:x> <urn:y> .\n");
    case(
        "<urn:a> <urn:q> <urn:x> .\n",
        ("b.ttl", "turtle"),
        was,
        now,
        &["tokens"],
        false,
    );
}

#[test]
fn b2_t5_1_a_path_added_elsewhere_refreshes_the_diagnostics_of_the_shape() {
    let a = format!("{PRE}ex:S a sh:PropertyShape .\n");
    let b = |p: &str| format!("{PRE}ex:S {p} ex:o .\n");
    case(
        &a,
        ("b.ttl", "turtle"),
        &b("ex:p"),
        &b("sh:path"),
        &["diagnostics"],
        false,
    );
}

#[test]
fn b2_t5_3_a_changed_prefix_majority_refreshes_the_fix_of_another_document() {
    let bound = |ns: &str| format!("@prefix und: <http://ex.org/{ns}/> .\n");
    let mut client = Client::start(options());
    let texts = [
        ("a.ttl", "und:x a <http://ex.org/C> .\n".to_string()),
        ("b.ttl", bound("a")),
        ("c.ttl", bound("b")),
        ("d.ttl", bound("a")),
    ];
    for (name, text) in &texts {
        let item = json!({"uri": format!("file:///w/{name}"), "languageId": "turtle", "version": 1, "text": text});
        client.notify("textDocument/didOpen", json!({"textDocument": item}));
    }
    client.pause(false);
    let watched = Doc::new("a.ttl");
    let before = client.shown(&watched)[0].to_string();
    assert!(before.contains("http://ex.org/a/"), "{before}");
    client.asked.clear();
    let id = json!({"uri": "file:///w/d.ttl", "version": 2});
    let change = json!({"textDocument": id, "contentChanges": [{"text": bound("b")}]});
    client.notify("textDocument/didChange", change);
    client.pause(false);
    let asked = |m: &str| client.asked.iter().filter(|a| *a == m).count();
    assert_eq!(
        asked("workspace/diagnostic/refresh"),
        1,
        "{:?}",
        client.asked
    );
    let after = client.shown(&watched)[0].to_string();
    assert!(after.contains("http://ex.org/b/"), "{after}");
}

#[test]
fn b2_t6_2_a_query_that_uses_a_term_refreshes_its_lens() {
    let a = format!("{PRE}ex:s0 ex:q0 1 .\n");
    let query = |pattern: &str| format!("PREFIX ex: <http://ex.org/>\nASK {{ {pattern} }}\n");
    let (was, now) = (query("?s ?p ?o"), query("ex:s0 ?p ?o"));
    case(&a, ("q.rq", "sparql"), &was, &now, &["lenses"], false);
}

#[test]
fn b2_t6_14_a_client_that_keeps_asking_gets_the_refresh_all_the_same() {
    let label = |l: &str| format!("{PRE}ex:s0 rdfs:label \"{l}\" .\n");
    let a = format!("{PRE}ex:s1 ex:q0 ex:s0 .\n");
    case(
        &a,
        ("b.ttl", "turtle"),
        &label("Apple"),
        &label("Pear"),
        &["hints"],
        true,
    );
}

/// A closed file's report is not `unchanged` after the file was opened,
/// changed, saved and closed (the watcher's event came while it was open).
#[test]
fn a1_a5_11_a_closed_file_saved_with_another_text_is_reported_in_full() {
    let dir =
        std::env::temp_dir().join(format!("turtle-lsp-refresh-oracle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = dir.canonicalize().unwrap();
    let file = dir.join("a.ttl");
    let uri = url::Url::from_file_path(&file).unwrap().to_string();
    let root = url::Url::from_file_path(&dir).unwrap().to_string();
    let params = json!({
        "processId": null,
        "workspaceFolders": [{"uri": root, "name": "w"}],
        "capabilities": {"textDocument": {"diagnostic": {}},
            "workspace": {"diagnostics": {"refreshSupport": true}}},
    });
    let mut client = Client {
        server: Embedded::start(params).unwrap().0,
        next: 1,
        asked: Vec::new(),
    };
    let id = json!({"uri": uri});
    let watched = |client: &mut Client| {
        let changes = json!({"changes": [{"uri": uri, "type": 2}]});
        client.notify("workspace/didChangeWatchedFiles", changes);
    };
    std::fs::write(&file, "# good\n").unwrap();
    watched(&mut client);
    let first = client.ask("textDocument/diagnostic", json!({"textDocument": id}));
    assert_eq!(first["items"], json!([]));
    let item = json!({"uri": uri, "languageId": "turtle", "version": 1, "text": "# good\n"});
    client.notify("textDocument/didOpen", json!({"textDocument": item}));
    let change =
        json!({"textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": "bad"}]});
    client.notify("textDocument/didChange", change);
    std::fs::write(&file, "bad").unwrap();
    client.notify("textDocument/didSave", json!({"textDocument": id}));
    watched(&mut client);
    client.notify("textDocument/didClose", json!({"textDocument": id}));
    let params = json!({"textDocument": id, "previousResultId": first["resultId"]});
    let again = client.ask("textDocument/diagnostic", params);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(again["kind"], "full", "{again}");
    assert!(!again["items"].as_array().unwrap().is_empty(), "{again}");
}

/// A SHACL result stays on its statement when a line is typed above it,
/// and is where a fresh validation puts it.
#[test]
fn b1_s10b_5_a_shacl_result_moves_with_an_edit_above_it() {
    let shacl = json!({"reasoning": {"rules": "off"}});
    let text = format!(
        "{PRE}ex:S a sh:NodeShape ; sh:targetClass ex:T ; sh:property [ sh:path ex:p ; sh:minCount 1 ] .\n\
         ex:a a ex:T .\n"
    );
    let results = |client: &mut Client| -> Vec<Value> {
        let report = client.ask(
            "textDocument/diagnostic",
            json!({"textDocument": {"uri": "file:///w/a.ttl"}}),
        );
        let items = report["items"].as_array().unwrap().iter();
        let shacl = items.filter(|d| d["code"] == "shacl-violation");
        shacl.map(|d| d["range"].clone()).collect()
    };
    // The validation runs once the client pauses (1 s).
    let validated = |text: &str| {
        let mut client = Client::start(shacl.clone());
        let item =
            json!({"uri": "file:///w/a.ttl", "languageId": "turtle", "version": 1, "text": text});
        client.notify("textDocument/didOpen", json!({"textDocument": item}));
        while let Some(due) = client.server.due_in_ms() {
            std::thread::sleep(Duration::from_millis(due as u64 + 5));
            let sent = client.server.tick();
            client.note(sent);
        }
        client
    };
    let mut client = validated(&text);
    let first = results(&mut client);
    assert_eq!(first.len(), 1, "{first:?}");
    let at = json!({"line": 0, "character": 0});
    let change = json!({"textDocument": {"uri": "file:///w/a.ttl", "version": 2},
        "contentChanges": [{"range": {"start": at, "end": at}, "text": "# above\n"}]});
    client.notify("textDocument/didChange", change);
    let moved = results(&mut client);
    assert_ne!(moved, first);
    assert_eq!(moved, results(&mut validated(&format!("# above\n{text}"))));
}
