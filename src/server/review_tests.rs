use super::*;
use crate::workspace::path_to_uri;
use serde_json::json;

/// A fresh folder below the temp dir (canonical), removed when dropped.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let d =
            std::env::temp_dir().join(format!("turtle-lsp-review-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(crate::workspace::real(&d))
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A server (not started) for the workspace folder `root`, with the
/// client's connection end, which must outlive it.
fn server_at(root: &std::path::Path, init: Value) -> (Server, wire::Outbox) {
    let (here, host) = wire::memory();
    let root = path_to_uri(root).unwrap();
    let (server, _, _) = Server::configure(
        here,
        json!({
            "capabilities": {},
            "workspaceFolders": [{"uri": root, "name": "w"}],
            "initializationOptions": init,
        }),
        Spawn::Thread,
    )
    .unwrap();
    (server, host)
}

fn configuration(settings: Value) -> Notification {
    Notification::new(
        "workspace/didChangeConfiguration".into(),
        json!({ "settings": settings }),
    )
}

fn event(p: &std::path::Path, typ: FileChangeType) -> FileEvent {
    FileEvent {
        uri: path_to_uri(p).unwrap().parse().unwrap(),
        typ,
    }
}

fn first_subject(server: &Server, path: &std::path::Path) -> String {
    let uri = path_to_uri(path).unwrap();
    match &server.ws.indexed_analysis(&uri).unwrap().parsed.triples[0].s {
        crate::syntax::Node::Iri(i) => i.as_str().to_string(),
        other => panic!("{other:?}"),
    }
}

/// The settings are the `turtle` section of the notification's
/// `settings`: the shape the VS Code extension sends.
#[test]
fn a_configuration_change_is_read_from_its_turtle_section() {
    let dir = Dir::new("shape");
    let (mut s, _client) = server_at(&dir.0, Value::Null);
    s.notification(configuration(json!({"format": {"lineWidth": 80}})));
    assert_eq!(
        s.layers.settings().format_line_width,
        100,
        "no turtle section"
    );
    s.notification(configuration(
        json!({"turtle": {"format": {"lineWidth": 80}}}),
    ));
    assert_eq!(s.layers.settings().format_line_width, 80);
}

/// A key the user removed is not kept from `initializationOptions`: the
/// client's latest section replaces its start-up snapshot, and the key
/// comes from turtle-lsp.json again (or the default).
#[test]
fn a_configuration_section_replaces_the_initialization_options() {
    let dir = Dir::new("layers");
    let (mut s, _client) = server_at(&dir.0, json!({"format": {"lineWidth": 80}}));
    assert_eq!(s.layers.settings().format_line_width, 80);
    s.notification(configuration(
        json!({"turtle": {"codeLens": {"references": false}}}),
    ));
    assert_eq!(s.layers.settings().format_line_width, 100);
    assert!(!s.layers.settings().code_lens_references);

    let dir = Dir::new("layers-file");
    std::fs::write(
        dir.0.join(SETTINGS_FILE),
        r#"{"format": {"lineWidth": 90}}"#,
    )
    .unwrap();
    let (mut s, _client) = server_at(&dir.0, json!({"format": {"lineWidth": 80}}));
    assert_eq!(s.layers.settings().format_line_width, 80);
    s.notification(configuration(json!({"turtle": {}})));
    assert_eq!(s.layers.settings().format_line_width, 90);
    // A client that only says "something changed" keeps what it sent.
    let (mut s, _client) = server_at(&dir.0, json!({"format": {"lineWidth": 80}}));
    s.notification(configuration(Value::Null));
    assert_eq!(s.layers.settings().format_line_width, 80);
}

/// A notification that changes a prefixes.ttl and a data file it
/// serves parses the data file once, with the new prefixes: not with the
/// old ones and then again in the background.
#[test]
fn prefixes_and_a_data_file_changed_together_parse_the_data_once_with_the_new_prefixes() {
    let dir = Dir::new("prefixes");
    let prefixes = dir.0.join("prefixes.ttl");
    let data = dir.0.join("data.ttl");
    std::fs::write(&prefixes, "@prefix ex: <http://old.example/> .\n").unwrap();
    std::fs::write(&data, "ex:a ex:p ex:o .\n").unwrap();
    let (mut s, _client) = server_at(&dir.0, Value::Null);
    s.watched_files_changed(vec![
        event(&data, FileChangeType::CREATED),
        event(&prefixes, FileChangeType::CREATED),
    ]);
    assert_eq!(first_subject(&s, &data), "http://old.example/a");

    std::fs::write(&prefixes, "@prefix ex: <http://newer.example/> .\n").unwrap();
    std::fs::write(&data, "ex:b ex:p ex:o .\n").unwrap();
    s.watched_files_changed(vec![
        event(&data, FileChangeType::CHANGED),
        event(&prefixes, FileChangeType::CHANGED),
    ]);
    assert_eq!(first_subject(&s, &data), "http://newer.example/b");
    // Nothing was left to parse again in the background.
    assert!(
        s.index
            .reparsed()
            .recv_timeout(Duration::from_millis(500))
            .is_err()
    );
}

/// A1/S9/S9-9: the server applies what the merge of the initial index
/// returns. `a.ttl` was read with the prefixes.ttl that changed before the
/// index landed; it is parsed again, and `references` then finds the term
/// in it.
#[test]
fn a_file_the_index_read_with_old_prefixes_is_parsed_again_after_the_merge() {
    let dir = Dir::new("merge-prefixes");
    let prefixes = dir.0.join("prefixes.ttl");
    let (a, b) = (dir.0.join("a.ttl"), dir.0.join("b.ttl"));
    std::fs::write(&prefixes, "@prefix ex: <http://old.example/> .\n").unwrap();
    std::fs::write(&a, "ex:Thing a ex:Class .\n").unwrap();
    std::fs::write(
        &b,
        "<http://new.example/ns#Thing> a <http://x.example/C> .\n",
    )
    .unwrap();
    let (mut s, _client) = server_at(&dir.0, Value::Null);
    s.ws.expect_initial_index();
    let roots = s.ws.roots().to_vec();
    let files = Workspace::new(roots.clone(), Default::default())
        .parse_paths(Workspace::scan_roots(&roots));
    std::fs::write(&prefixes, "@prefix ex: <http://new.example/ns#> .\n").unwrap();
    s.watched_files_changed(vec![event(&prefixes, FileChangeType::CHANGED)]);
    s.merge_index(Ok(files));
    // The request waits for the parse that the merge started.
    let answer = s
        .request(Request::new(
            1.into(),
            "textDocument/references".into(),
            json!({
                "textDocument": {"uri": path_to_uri(&b).unwrap()},
                "position": {"line": 0, "character": 5},
                "context": {"includeDeclaration": true},
            }),
        ))
        .unwrap()
        .unwrap();
    let found: Vec<Value> = serde_json::from_str(&answer).unwrap();
    let in_a = path_to_uri(&a).unwrap();
    assert!(found.iter().any(|l| l["uri"] == in_a.as_str()), "{answer}");
}

/// A workspace-diagnostics thread that cannot start turns them off with
/// a warning, instead of panicking; a settings change turns them on again.
#[test]
fn a_workspace_diagnostics_thread_that_cannot_start_turns_them_off_with_a_warning() {
    let dir = Dir::new("wsdiag-start");
    let file = dir.0.join("a.ttl");
    std::fs::write(&file, "ex:a ex:p ex:o .\n").unwrap();
    let (mut s, host) = server_at(&dir.0, json!({"diagnostics": {"workspace": true}}));
    let roots = s.ws.roots().to_vec();
    let files = Workspace::new(roots.clone(), Default::default())
        .parse_paths(Workspace::scan_roots(&roots));
    s.merge_index(Ok(files));
    assert!(s.wsdiag.due().is_some(), "a pass is due");
    let _ = host.try_iter().count();

    worker::failing_starts(|| s.wsdiag_start());
    let sent: Vec<Message> = host.try_iter().collect();
    let warned = sent.iter().any(|m| {
            matches!(m, Message::Notification(n) if n.method == "window/showMessage"
                && n.params["message"].as_str().unwrap().contains("could not start its workspace diagnostics thread"))
        });
    assert!(warned, "{sent:?}");
    assert!(s.wsdiag.due().is_none(), "nothing is due any more");
    s.wsdiag.invalidate_all();
    assert!(s.wsdiag.due().is_none(), "they are off");

    // A settings change turns them on again, and the pass runs.
    s.notification(configuration(json!({"turtle": {
        "diagnostics": {"workspace": true},
        "format": {"lineWidth": 80},
    }})));
    assert!(s.wsdiag.due().is_some());
    s.wsdiag_start();
    let chunk = s
        .wsdiag
        .results()
        .recv_timeout(Duration::from_secs(10))
        .expect("a pass's results");
    let _ = host.try_iter().count();
    s.wsdiag_chunk(Some(chunk));
    let uri = path_to_uri(&file).unwrap();
    let published = host.try_iter().any(|m| {
        matches!(m, Message::Notification(n) if n.method == "textDocument/publishDiagnostics"
                && n.params["uri"] == uri.as_str())
    });
    assert!(published, "the closed file's diagnostics went out");
}

/// A server with workspace diagnostics on and its index merged, as the
/// initial index leaves it.
fn wsdiag_server(root: &std::path::Path) -> (Server, wire::Outbox) {
    let (mut s, host) = server_at(root, json!({"diagnostics": {"workspace": true}}));
    let roots = s.ws.roots().to_vec();
    let files = Workspace::new(roots.clone(), Default::default())
        .parse_paths(Workspace::scan_roots(&roots));
    s.merge_index(Ok(files));
    (s, host)
}

/// Feed the running workspace-diagnostics pass's results to the server
/// until the pass finishes: the files it diagnosed. A stopped pass's
/// results are fed too (the server drops them), not counted.
fn finish_pass(s: &mut Server) -> Vec<String> {
    let mut diagnosed = Vec::new();
    loop {
        let chunk = s
            .wsdiag
            .results()
            .recv_timeout(Duration::from_secs(10))
            .expect("a pass's results");
        let (current, finished) = (s.wsdiag.is_current(&chunk), chunk.is_finished());
        if current {
            diagnosed.extend(chunk.uris().map(str::to_owned));
        }
        s.wsdiag_chunk(Some(chunk));
        if current && finished {
            return diagnosed;
        }
    }
}

/// Whether `sent` clears the diagnostics of `uri`.
fn cleared(sent: &[Message], uri: &str) -> bool {
    sent.iter().any(|m| {
        matches!(m, Message::Notification(n) if n.method == "textDocument/publishDiagnostics"
            && n.params["uri"] == uri && n.params["diagnostics"] == json!([]))
    })
}

/// Typing stops a full workspace-diagnostics pass; the pass that resumes
/// still sweeps every closed file (a query deleted without a watcher to
/// tell is found gone, and its diagnostics cleared), and does not
/// diagnose again the files the stopped pass did, RDF or SPARQL.
#[test]
fn an_interrupted_workspace_pass_resumes_its_sweep_without_checking_a_file_twice() {
    let dir = Dir::new("wsdiag-resume");
    // More files than one chunk of results, which stops among the queries.
    let file = |name: String, text: &str| {
        let p = dir.0.join(name);
        std::fs::write(&p, text).unwrap();
        path_to_uri(&p).unwrap()
    };
    let closed: FxHashSet<String> = (0..4)
        .map(|i| file(format!("f{i}.ttl"), "ex:a ex:p ex:o .\n"))
        .chain((0..20).map(|i| file(format!("k{i:02}.rq"), "SELECT * WHERE { ?s ?p ?o }\n")))
        .collect();
    let query = dir.0.join("q.rq");
    std::fs::write(&query, "SELECT WHERE {\n").unwrap();
    let q = path_to_uri(&query).unwrap();
    let (mut s, host) = wsdiag_server(&dir.0);
    // An open query to type in.
    let typed = path_to_uri(&dir.0.join("typed.rq")).unwrap();
    let text = "SELECT * WHERE { ?s ?p ?o }\n";
    s.notification(Notification::new(
        "textDocument/didOpen".into(),
        json!({"textDocument": {"uri": typed, "languageId": "sparql", "version": 1, "text": text}}),
    ));
    s.wsdiag_start();
    finish_pass(&mut s);
    assert!(s.wsdiag.shows(&q), "the query's error is shown");

    // Deleted, and no watcher tells: only a full pass finds it gone.
    std::fs::remove_file(&query).unwrap();
    s.wsdiag.invalidate_all();
    s.wsdiag_start();
    let chunk = s
        .wsdiag
        .results()
        .recv_timeout(Duration::from_secs(10))
        .expect("a pass's results");
    assert!(s.wsdiag.is_current(&chunk) && !chunk.is_finished());
    let before: Vec<String> = chunk.uris().map(str::to_owned).collect();
    s.wsdiag_chunk(Some(chunk));
    // Typing stops the pass; it resumes once typing pauses.
    s.notification(Notification::new(
        "textDocument/didChange".into(),
        json!({"textDocument": {"uri": typed, "version": 2},
               "contentChanges": [{"text": format!("# typing\n{text}")}]}),
    ));
    let _ = host.try_iter().count();
    s.wsdiag_start();
    let after = finish_pass(&mut s);

    assert!(
        after.iter().all(|u| !before.contains(u)),
        "diagnosed twice: {before:?} {after:?}"
    );
    let diagnosed: FxHashSet<String> = before.into_iter().chain(after).collect();
    assert_eq!(diagnosed, closed, "every closed file, once");
    let sent: Vec<Message> = host.try_iter().collect();
    assert!(!s.wsdiag.shows(&q) && cleared(&sent, &q), "{sent:?}");
}

/// A deleted folder and a deleted query clear the workspace diagnostics
/// shown for them, below the folder too, at once: no pass need finish.
#[test]
fn a_deleted_folder_and_query_clear_their_workspace_diagnostics_at_once() {
    let dir = Dir::new("wsdiag-deleted");
    for folder in ["gone/deep", "gone2"] {
        std::fs::create_dir_all(dir.0.join(folder)).unwrap();
    }
    let below = dir.0.join("gone/deep/b.ttl");
    let beside = dir.0.join("gone2/c.ttl");
    let query = dir.0.join("old.rq");
    for p in [&below, &beside] {
        std::fs::write(p, "ex:a ex:p ex:o .\n").unwrap();
    }
    std::fs::write(&query, "SELECT WHERE {\n").unwrap();
    let uris = [&below, &beside, &query].map(|p| path_to_uri(p).unwrap());
    let (mut s, host) = wsdiag_server(&dir.0);
    s.wsdiag_start();
    finish_pass(&mut s);
    assert!(uris.iter().all(|u| s.wsdiag.shows(u)), "all three shown");

    std::fs::remove_dir_all(dir.0.join("gone")).unwrap();
    std::fs::remove_file(&query).unwrap();
    let _ = host.try_iter().count();
    s.watched_files_changed(vec![
        event(&dir.0.join("gone"), FileChangeType::DELETED),
        event(&query, FileChangeType::DELETED),
    ]);
    let sent: Vec<Message> = host.try_iter().collect();
    let [below, beside, query] = uris;
    for uri in [&below, &query] {
        assert!(
            !s.wsdiag.shows(uri) && cleared(&sent, uri),
            "{uri}: {sent:?}"
        );
    }
    assert!(s.wsdiag.shows(&beside), "a folder named alike stays");
}

/// Decision D1: a view of a query file (a revision in a diff) is no
/// workspace file. Closing it clears its diagnostics, as for a view of an
/// RDF file; the file's own diagnostics are not shown under the view.
#[test]
fn closing_a_view_of_a_query_file_clears_its_diagnostics() {
    let dir = Dir::new("wsdiag-view");
    let query = dir.0.join("q.rq");
    std::fs::write(&query, "SELECT WHERE {\n").unwrap();
    let view = format!("{}?rev=1", path_to_uri(&query).unwrap());
    let (mut s, host) = wsdiag_server(&dir.0);
    s.notification(Notification::new(
        "textDocument/didOpen".into(),
        json!({"textDocument": {"uri": view, "languageId": "sparql", "version": 1,
               "text": "SELECT * WHERE { ?s ?p ?o }\n"}}),
    ));
    let _ = host.try_iter().count();
    s.notification(Notification::new(
        "textDocument/didClose".into(),
        json!({"textDocument": {"uri": view}}),
    ));
    let sent: Vec<Message> = host.try_iter().collect();
    let last = sent.iter().rev().find_map(|m| match m {
        Message::Notification(n)
            if n.method == "textDocument/publishDiagnostics" && n.params["uri"] == view =>
        {
            Some(n.params["diagnostics"].clone())
        }
        _ => None,
    });
    assert_eq!(last, Some(json!([])), "{sent:?}");
    assert!(!s.wsdiag.shows(&view));
}

/// A folder of queries deleted while a pass runs: what the pass read
/// before cannot show them again. Nothing indexed was below it, so
/// knowledge did not change.
#[test]
fn a_deleted_folder_of_queries_is_not_shown_again_by_the_running_pass() {
    let dir = Dir::new("wsdiag-queries");
    std::fs::create_dir_all(dir.0.join("queries")).unwrap();
    let query = dir.0.join("queries/q.rq");
    std::fs::write(&query, "SELECT WHERE {\n").unwrap();
    let q = path_to_uri(&query).unwrap();
    let (mut s, _host) = wsdiag_server(&dir.0);
    s.wsdiag_start();
    finish_pass(&mut s);
    assert!(s.wsdiag.shows(&q));

    // A pass reads the folder; its results arrive after the deletion.
    s.wsdiag.invalidate_all();
    s.wsdiag_start();
    let mut chunks = Vec::new();
    loop {
        let chunk = s
            .wsdiag
            .results()
            .recv_timeout(Duration::from_secs(10))
            .expect("a pass's results");
        let finished = chunk.is_finished();
        chunks.push(chunk);
        if finished {
            break;
        }
    }
    std::fs::remove_dir_all(dir.0.join("queries")).unwrap();
    s.watched_files_changed(vec![event(&dir.0.join("queries"), FileChangeType::DELETED)]);
    assert!(!s.wsdiag.shows(&q));
    for chunk in chunks {
        s.wsdiag_chunk(Some(chunk));
    }
    assert!(!s.wsdiag.shows(&q), "shown again");
}

/// Catalogs, imported RDF/XML files and JSON-LD context files count
/// wherever the client reports them, also in folders the index skips.
#[test]
fn import_sources_and_context_files_in_skipped_folders_are_acted_on() {
    let dir = Dir::new("skipped");
    std::fs::create_dir_all(dir.0.join(".ctx")).unwrap();
    let ctx = dir.0.join(".ctx").join("ctx.jsonld");
    std::fs::write(&ctx, r#"{"@context": {"name": "http://ex.org/name"}}"#).unwrap();
    let (mut s, _client) = server_at(&dir.0, Value::Null);
    let doc = path_to_uri(&dir.0.join("a.jsonld")).unwrap();
    s.ws.open_doc(
        doc.clone(),
        r#"{"@context": ".ctx/ctx.jsonld", "@id": "http://ex.org/a", "name": "A"}"#.into(),
        1,
    );
    assert_eq!(s.ws.analysis(&doc).unwrap().parsed.triples.len(), 1);
    std::fs::write(&ctx, r#"{"@context": {"name": null}}"#).unwrap();
    s.watched_files_changed(vec![event(&ctx, FileChangeType::CHANGED)]);
    assert_eq!(s.ws.analysis(&doc).unwrap().parsed.triples.len(), 0);

    for source in [
        dir.0.join(".ontologies").join("catalog-v001.xml"),
        dir.0.join("venv").join("onto.owl"),
        dir.0.join("node_modules").join("x.rdf"),
    ] {
        let before = crate::imports::RETRIES.with(|c| c.get());
        s.watched_files_changed(vec![event(&source, FileChangeType::CHANGED)]);
        assert_eq!(
            crate::imports::RETRIES.with(|c| c.get()) - before,
            1,
            "{source:?}"
        );
    }
}

/// Until the client confirms the file watchers' registration, the folders
/// are listed again for a query file made since the start, and once more
/// when it does, for one made since the last listing; after its `Ok`,
/// the watcher reports changes, and a file made with no event is not found
/// (as for any watching client). An error leaves the rescans on.
#[test]
fn queries_are_rescanned_until_the_client_confirms_its_watchers() {
    for confirmed in [true, false] {
        let dir = Dir::new(&format!("watchers-{confirmed}"));
        let ttl = "@prefix ex: <http://example.org/> .\nex:Thing a ex:Kind .\n";
        let data = dir.0.join("data.ttl");
        std::fs::write(&data, ttl).unwrap();
        let (here, host) = wire::memory();
        let root = path_to_uri(&dir.0).unwrap();
        let caps = json!({"workspace": {"didChangeWatchedFiles": {"dynamicRegistration": true}}});
        let (mut s, _, _) = Server::configure(
            here,
            json!({"capabilities": caps, "workspaceFolders": [{"uri": root, "name": "w"}]}),
            Spawn::Thread,
        )
        .unwrap();
        s.merge_index(Ok(Vec::new()));
        s.start();
        let asked = host
            .try_iter()
            .find_map(|m| match m {
                Message::Request(r) if r.method == "client/registerCapability" => Some(r.id),
                _ => None,
            })
            .expect("the watchers' registration");
        let uri = path_to_uri(&data).unwrap();
        s.handle(Message::Notification(Notification::new(
            "textDocument/didOpen".into(),
            json!({"textDocument": {"uri": uri, "languageId": "turtle", "version": 1, "text": ttl}}),
        )))
        .unwrap();
        let query = "PREFIX ex: <http://example.org/>\nASK { ex:Thing ?p ?o }\n";
        let users = |s: &mut Server| {
            let params = json!({"textDocument": {"uri": uri}, "position": {"line": 1, "character": 4}, "context": {"includeDeclaration": false}});
            let req = Request::new(9.into(), "textDocument/references".into(), params);
            let refs: Value = serde_json::from_str(&s.request(req).unwrap().unwrap()).unwrap();
            refs.as_array().map_or(0, |r| {
                r.iter()
                    .filter(|l| l["uri"].as_str().unwrap().ends_with(".rq"))
                    .count()
            })
        };
        // Made before the answer: found.
        std::fs::write(dir.0.join("q1.rq"), query).unwrap();
        assert_eq!(users(&mut s), 1);
        let answer = if confirmed {
            Response::new_ok(asked, Value::Null)
        } else {
            Response::new_err(asked, ErrorCode::InternalError as i32, "no".into())
        };
        // Made after the last listing, before the answer: found too.
        std::fs::write(dir.0.join("q2.rq"), query).unwrap();
        s.handle(Message::Response(answer)).unwrap();
        assert_eq!(users(&mut s), 2, "confirmed: {confirmed}");
        // Made after it, with no event: found only while rescanning.
        std::fs::write(dir.0.join("q3.rq"), query).unwrap();
        assert_eq!(
            users(&mut s),
            if confirmed { 2 } else { 3 },
            "confirmed: {confirmed}"
        );
    }
}
