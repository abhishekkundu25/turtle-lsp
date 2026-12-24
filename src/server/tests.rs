use super::*;
use crate::workspace::{PANIC_IN_ANALYSIS, PANIC_IN_FACTS, path_to_uri};
use serde_json::json;

const TTL: &str = "@prefix ex: <http://e.org/> .\nex:A a ex:B .\n";

/// Silence panic messages while `f` runs: the panics are the point. The
/// guard is shared with the other tests that silence panics, and
/// restores the hook even when `f` panics.
fn quietly<T>(f: impl FnOnce() -> T) -> T {
    let _quiet = crate::workspace::tests::QuietPanics::new();
    f()
}

fn embedded() -> Embedded {
    Embedded::start(json!({"processId": null, "rootUri": null, "capabilities": {}}))
        .unwrap()
        .0
}

fn notify(method: &str, params: Value) -> Message {
    Message::Notification(Notification::new(method.into(), params))
}

fn open(e: &mut Embedded, uri: &str, text: &str) -> Vec<Message> {
    e.handle(vec![notify(
        "textDocument/didOpen",
        json!({"textDocument": {"uri": uri, "languageId": "turtle", "version": 1, "text": text}}),
    )])
}

fn ask(e: &mut Embedded, id: i32, method: &str, params: Value) -> Value {
    let sent = e.handle(vec![Message::Request(Request::new(
        id.into(),
        method.into(),
        params,
    ))]);
    sent.into_iter()
        .find_map(|m| match m {
            Message::Response(r) if r.id == id.into() => Some(match r.response_result {
                Err(e) => json!({"error": e.message}),
                Ok(v) => v,
            }),
            _ => None,
        })
        .expect("a response")
}

/// The messages of the diagnostics published for `uri`.
fn published(sent: &[Message], uri: &str) -> Option<Vec<String>> {
    sent.iter().rev().find_map(|m| match m {
        Message::Notification(n) if n.method == "textDocument/publishDiagnostics" => {
            (n.params["uri"] == uri).then(|| {
                n.params["diagnostics"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|d| d["message"].as_str().unwrap().to_string())
                    .collect()
            })
        }
        _ => None,
    })
}

/// Embedded, a client that opts in (`registrations::OPT_IN`) and
/// registers formatting, rename, completion and code actions itself gets
/// them registered once it is initialized (the host sends `initialized`
/// after the result), not in the result. One that registers them itself
/// but does not opt in gets the result of a client that cannot, and no
/// registration.
#[test]
fn embedded_dynamic_features_are_registered_after_initialized() {
    let caps = json!({
        "formatting": {"dynamicRegistration": true},
        "rename": {"dynamicRegistration": true},
        "completion": {"dynamicRegistration": true},
        "codeAction": {"dynamicRegistration": true, "codeActionLiteralSupport": {"codeActionKind": {"valueSet": []}}},
    });
    let params = |options: Value| {
        json!({
            "processId": null,
            "rootUri": null,
            "capabilities": {"textDocument": caps},
            "initializationOptions": options,
        })
    };
    let result_of = |sent: &[Message]| {
        sent.iter()
            .find_map(|m| match m {
                Message::Response(r) => r.response_result.clone().ok(),
                _ => None,
            })
            .unwrap()
    };
    let (mut e, sent) = Embedded::start(params(json!({registrations::OPT_IN: true}))).unwrap();
    let result = result_of(&sent);
    for provider in [
        "documentFormattingProvider",
        "renameProvider",
        "completionProvider",
        "codeActionProvider",
    ] {
        assert!(result["capabilities"].get(provider).is_none(), "{provider}");
    }
    assert!(result["capabilities"]["hoverProvider"] == true);
    let registrations = |sent: &[Message]| -> Vec<Value> {
        sent.iter()
            .filter_map(|m| match m {
                Message::Request(r) if r.method == "client/registerCapability" => {
                    Some(r.params["registrations"].as_array().unwrap().clone())
                }
                _ => None,
            })
            .flatten()
            .collect()
    };
    assert!(registrations(&sent).is_empty());
    let sent = e.handle(vec![notify("initialized", json!({}))]);
    let regs = registrations(&sent);
    let methods: Vec<_> = regs.iter().map(|r| r["method"].as_str().unwrap()).collect();
    assert_eq!(
        methods,
        [
            "textDocument/formatting",
            "textDocument/rename",
            "textDocument/completion",
            "textDocument/completion",
            "textDocument/codeAction"
        ]
    );
    for r in &regs {
        let selector = r["registerOptions"]["documentSelector"].to_string();
        // Rename edits RDF/XML, OWL Functional and OWL/XML documents too, and
        // XML completion is registered separately for `.owl`, `.rdf` and
        // `.owx` with XML trigger characters.
        let rename = r["method"] == "textDocument/rename";
        let xml_completion = r["id"] == "turtle-xml-completion";
        assert!(
            selector.contains("turtle") == !xml_completion
                && selector.contains("owl") == (rename || xml_completion)
                && selector.contains("owx") == (rename || xml_completion),
            "{selector}"
        );
    }

    let mut plain = embedded();
    assert!(registrations(&plain.handle(vec![notify("initialized", json!({}))])).is_empty());

    // Dynamic registration without the opt-in: the static result.
    let literals =
        json!({"codeAction": {"codeActionLiteralSupport": {"codeActionKind": {"valueSet": []}}}});
    let (_, plain_sent) = Embedded::start(
        json!({"processId": null, "rootUri": null, "capabilities": {"textDocument": literals}}),
    )
    .unwrap();
    let (mut quiet, sent) = Embedded::start(params(json!({}))).unwrap();
    assert_eq!(result_of(&sent), result_of(&plain_sent));
    assert_eq!(
        result_of(&sent)["capabilities"]["renameProvider"],
        json!({"prepareProvider": true})
    );
    let sent = [sent, quiet.handle(vec![notify("initialized", json!({}))])].concat();
    assert!(registrations(&sent).is_empty());
}

/// An embedded server for a client that declares `capabilities`.
fn embedded_with(capabilities: Value) -> Embedded {
    Embedded::start(json!({"processId": null, "rootUri": null, "capabilities": capabilities}))
        .unwrap()
        .0
}

/// A document whose full IRIs its prefixes shorten.
const IRIS: &str =
    "@prefix ex: <http://ex.example/> .\n<http://ex.example/a> ex:p <http://ex.example/b> .\n";

/// The code action titled `title` at the start of `uri`.
fn action(e: &mut Embedded, id: i32, uri: &str, title: &str) -> Value {
    let pos = Position::new(1, 2);
    let actions = ask(
        e,
        id,
        "textDocument/codeAction",
        json!({"textDocument": {"uri": uri}, "range": Range::new(pos, pos), "context": {"diagnostics": []}}),
    );
    actions
        .as_array()
        .unwrap_or_else(|| panic!("{actions}"))
        .iter()
        .find(|a| a["title"] == title)
        .unwrap_or_else(|| panic!("no {title}: {actions}"))
        .clone()
}

/// A client that resolves edits lazily but does not send an action's
/// `data` back could not resolve one: it gets the edit at once.
#[test]
fn a_client_that_does_not_return_data_gets_the_edit_at_once() {
    let mut e = embedded_with(json!({"textDocument": {"codeAction": {
        "codeActionLiteralSupport": {"codeActionKind": {"valueSet": ["refactor.rewrite"]}},
        "resolveSupport": {"properties": ["edit"]},
        "dataSupport": false,
    }}}));
    let uri = "file:///w/iris.ttl";
    open(&mut e, uri, IRIS);
    let all = action(&mut e, 2, uri, "Shorten all IRIs in file");
    assert!(all.get("edit").is_some(), "{all}");
}

/// A described term: a label, a definition with names that hold `_` and
/// `*`, an IRI.
const DESCRIBED: &str = "@prefix ex: <http://e.org/> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\nex:Pump a rdfs:Class ;\n  rdfs:label \"Pump\" ;\n  rdfs:comment \"Moves water; see my_pumps.ttl, rdf:_3 and SELECT * .\" .\nex:p1 a ex:Pump .\n";

/// The hover on `ex:Pump` in `uri` and the documentation of the completion
/// item `ex:Pump` offers there: (kind, text) each.
fn documentation(e: &mut Embedded, uri: &str) -> [(String, String); 2] {
    open(e, uri, DESCRIBED);
    let at = json!({"textDocument": {"uri": uri}, "position": Position::new(5, 12)});
    let hover = ask(e, 2, "textDocument/hover", at.clone());
    let list = ask(e, 3, "textDocument/completion", at);
    let items = list
        .get("items")
        .unwrap_or(&list)
        .as_array()
        .unwrap()
        .clone();
    let item = items
        .into_iter()
        .find(|i| i["label"] == "ex:Pump" || i["label"] == "Pump")
        .unwrap_or_else(|| panic!("no ex:Pump in {list}"));
    let resolved = ask(e, 4, "completionItem/resolve", item);
    let pair = |v: &Value| {
        (
            v["kind"].as_str().unwrap_or_default().to_owned(),
            v["value"].as_str().unwrap_or_default().to_owned(),
        )
    };
    [pair(&hover["contents"]), pair(&resolved["documentation"])]
}

/// A client that reads only plain text gets plain text: the label, the IRI
/// and the definition, without Markdown's marks.
#[test]
fn a_plaintext_client_gets_plaintext_hover_and_completion_documentation() {
    let mut e = embedded_with(json!({"textDocument": {
        "hover": {"contentFormat": ["plaintext"]},
        "completion": {"completionItem": {"documentationFormat": ["plaintext"]}},
    }}));
    for (kind, text) in documentation(&mut e, "file:///w/d.ttl") {
        assert_eq!(kind, "plaintext", "{text}");
        for part in [
            "Pump",
            "http://e.org/Pump",
            "Moves water; see my_pumps.ttl, rdf:_3 and SELECT * .",
        ] {
            assert!(text.contains(part), "{part:?} not in {text:?}");
        }
        // The marks the builders write.
        for mark in ["**", "`", "](", " _", "_\n"] {
            assert!(!format!("{text}\n").contains(mark), "{mark:?} in {text:?}");
        }
    }
}

/// Hover on the start of every word of each small fixture of the nine
/// syntaxes and of the queries, for a client that reads plain text only:
/// each answer is plain text and holds no mark the builders write.
#[test]
fn no_plaintext_answer_holds_markdown() {
    let mut e = embedded_with(json!({"textDocument": {"hover": {"contentFormat": ["plaintext"]}}}));
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    let mut dirs = vec![
        root.join("test/fixtures"),
        root.join("editors/vscode/test/fixtures/web"),
    ];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().map(Result::unwrap) {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_none_or(|n| n != "real") {
                    dirs.push(path);
                }
            } else if path.metadata().unwrap().len() < 8 << 10
                && path.extension().is_some_and(|x| {
                    [
                        "ttl", "trig", "nt", "nq", "jsonld", "rdf", "owl", "owx", "ofn", "rq",
                    ]
                    .contains(&x.to_str().unwrap())
                })
            {
                files.push(path);
            }
        }
    }
    files.sort();
    let mut opened = Vec::new();
    for path in &files {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let uri = path_to_uri(path).unwrap();
        e.handle(vec![notify(
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri, "languageId": "", "version": 1, "text": text}}),
        )]);
        opened.push((path, uri, text));
    }
    // Reason over them all, so the answers hold what reasoning adds too.
    e.handle(vec![notify(
        "workspace/didChangeConfiguration",
        json!({"settings": {"turtle": {"reasoning": {"rules": "complete"}}}}),
    )]);
    // The marks the builders write (a vocabulary's own text may hold others),
    // and the `_` of their emphasis: at a line's start, after a list's `- `
    // or a `· `, and after a label's `:`.
    let marks = ["**", "`", "](", "~~", "_\n", "\n_", "- _", "· _", ":_ "];
    let (mut syntaxes, mut answers, mut inferred) = (std::collections::BTreeSet::new(), 0, 0);
    for (path, uri, text) in &opened {
        for (line, l) in text.lines().enumerate() {
            // Each word, and each quoted value (XML attributes).
            let starts = l.char_indices().filter(|&(i, c)| {
                !c.is_whitespace()
                    && (i == 0 || l[..i].ends_with(char::is_whitespace) || l[..i].ends_with('"'))
            });
            for (i, _) in starts {
                let character = l[..i].encode_utf16().count() as u32 + 1;
                let at = json!({"textDocument": {"uri": uri}, "position": Position::new(line as u32, character)});
                let hover = ask(&mut e, 2, "textDocument/hover", at);
                if hover.is_null() {
                    continue;
                }
                let (kind, value) = (
                    &hover["contents"]["kind"],
                    hover["contents"]["value"].as_str().unwrap(),
                );
                assert_eq!(kind, "plaintext", "{uri}:{line}:{character}: {hover}");
                for mark in marks {
                    assert!(
                        !format!("\n{value}\n").contains(mark),
                        "{mark:?} at {uri}:{line}:{character}: {value}"
                    );
                }
                syntaxes.insert(path.extension().unwrap().to_owned());
                answers += 1;
                inferred += usize::from(value.contains("From the built-in vocabulary"));
            }
        }
    }
    assert_eq!(syntaxes.len(), 10, "{syntaxes:?}");
    assert!(answers > 500, "{answers} answers");
    assert!(
        inferred > 0,
        "no answer names a type of the built-in vocabulary"
    );
}

/// A client without code-action literal support runs commands only: it is
/// offered no code actions, statically or by registration, and the request
/// answers none (open choice 04-C).
#[test]
fn a_client_without_code_action_literals_is_offered_no_code_actions() {
    let params = json!({
        "processId": null,
        "rootUri": null,
        "capabilities": {"textDocument": {"codeAction": {"dynamicRegistration": true}}},
        "initializationOptions": {registrations::OPT_IN: true},
    });
    let (mut e, sent) = Embedded::start(params).unwrap();
    let result = sent
        .iter()
        .find_map(|m| match m {
            Message::Response(r) => r.response_result.clone().ok(),
            _ => None,
        })
        .unwrap();
    assert!(
        result["capabilities"].get("codeActionProvider").is_none(),
        "{result}"
    );
    let sent = e.handle(vec![notify("initialized", json!({}))]);
    let registered = sent.iter().any(|m| {
        matches!(m, Message::Request(r) if r.method == "client/registerCapability"
            && r.params.to_string().contains("textDocument/codeAction"))
    });
    assert!(!registered, "{sent:?}");
    let uri = "file:///w/iris.ttl";
    open(&mut e, uri, IRIS);
    let pos = Position::new(1, 2);
    let actions = ask(
        &mut e,
        2,
        "textDocument/codeAction",
        json!({"textDocument": {"uri": uri}, "range": Range::new(pos, pos), "context": {"diagnostics": []}}),
    );
    assert_eq!(actions, json!([]));
}

/// Documents with symbols nested in others, one per syntax that has some.
const NESTED: [(&str, &str, &str); 4] = [
    (
        "file:///w/n.ttl",
        "turtle",
        "@prefix ex: <http://e.org/> .\nex:A a ex:B ;\n  ex:p [ ex:q 1 ] .\n",
    ),
    (
        "file:///w/n.trig",
        "trig",
        "@prefix ex: <http://e.org/> .\nex:g { ex:A ex:p 1 . }\n",
    ),
    (
        "file:///w/n.rq",
        "sparql",
        "PREFIX ex: <http://e.org/>\nSELECT ?s WHERE { ?s ex:p ?o . OPTIONAL { ?o ex:q 1 } }\n",
    ),
    (
        "file:///w/n.rdf",
        "xml",
        "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:ex=\"http://e.org/\">\n  <rdf:Description rdf:about=\"http://e.org/A\"><ex:p><rdf:Description rdf:about=\"http://e.org/B\"><ex:q>1</ex:q></rdf:Description></ex:p></rdf:Description>\n</rdf:RDF>\n",
    ),
];

/// The symbols of `uri`, depth first: (name, kind, range, parent's name).
fn walked(
    symbols: &Value,
    parent: Option<&str>,
    out: &mut Vec<(Value, Value, Value, Option<String>)>,
) {
    for s in symbols.as_array().unwrap() {
        out.push((
            s["name"].clone(),
            s["kind"].clone(),
            s["range"].clone(),
            parent.map(str::to_owned),
        ));
        if let Some(children) = s.get("children") {
            walked(children, s["name"].as_str(), out);
        }
    }
}

/// A client that does not declare hierarchical document symbols gets them
/// flat, each with its location and its parent's name: the same symbols in
/// the order of a depth-first walk of the tree another client gets.
#[test]
fn a_client_without_hierarchical_symbols_gets_flat_ones_with_locations() {
    let mut flat = embedded();
    let mut nested = embedded_with(
        json!({"textDocument": {"documentSymbol": {"hierarchicalDocumentSymbolSupport": true}}}),
    );
    for (uri, language, text) in NESTED {
        let open = notify(
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri, "languageId": language, "version": 1, "text": text}}),
        );
        flat.handle(vec![open.clone()]);
        nested.handle(vec![open]);
        let params = json!({"textDocument": {"uri": uri}});
        let tree = ask(
            &mut nested,
            2,
            "textDocument/documentSymbol",
            params.clone(),
        );
        let list = ask(&mut flat, 2, "textDocument/documentSymbol", params);
        let mut expected = Vec::new();
        walked(&tree, None, &mut expected);
        // RDF/XML has no nested symbols; the others do.
        assert_eq!(
            expected.iter().any(|e| e.3.is_some()),
            language != "xml",
            "{uri}: {tree}"
        );
        let items = list.as_array().unwrap();
        let with_location = items
            .iter()
            .filter(|s| s["location"]["uri"] == uri && s["location"]["range"].is_object())
            .count();
        assert_eq!(
            with_location,
            items.len(),
            "{uri}: with location {with_location} of {list}"
        );
        assert!(items.iter().all(|s| s.get("children").is_none()), "{list}");
        let got: Vec<_> = items
            .iter()
            .map(|s| {
                let container = s["containerName"].as_str().map(str::to_owned);
                (
                    s["name"].clone(),
                    s["kind"].clone(),
                    s["location"]["range"].clone(),
                    container,
                )
            })
            .collect();
        assert_eq!(got, expected, "{uri}");
    }
}

/// The capability matrix: for each set of capabilities a client declares,
/// each answer uses only the shapes the client said it accepts. Each row
/// names the capabilities; each check is written by hand for its request.
#[test]
fn every_answer_fits_what_the_client_said_it_accepts() {
    /// `b` merged into `a`, objects key by key.
    fn merge(a: &mut Value, b: &Value) {
        match (a, b) {
            (Value::Object(a), Value::Object(b)) => {
                for (k, v) in b {
                    merge(a.entry(k.clone()).or_insert(Value::Null), v);
                }
            }
            (a, b) => *a = b.clone(),
        }
    }
    // Each capability the answers below depend on, by name.
    let parts = [
        (
            "resolveSupport",
            json!({"textDocument": {"codeAction": {"resolveSupport": {"properties": ["edit"]}}}}),
        ),
        (
            "dataSupport",
            json!({"textDocument": {"codeAction": {"dataSupport": true}}}),
        ),
        (
            "plaintext hover",
            json!({"textDocument": {"hover": {"contentFormat": ["plaintext"]}}}),
        ),
        (
            "hierarchicalDocumentSymbolSupport",
            json!({"textDocument": {"documentSymbol": {"hierarchicalDocumentSymbolSupport": true}}}),
        ),
        (
            "plaintext documentation",
            json!({"textDocument": {"completion": {"completionItem": {"documentationFormat": ["plaintext"]}}}}),
        ),
    ];
    let names: Vec<&str> = parts.iter().map(|(n, _)| *n).collect();
    // Nothing; each alone; the two of lazy edits; all.
    let mut rows: Vec<Vec<&str>> = vec![Vec::new()];
    rows.extend(names.iter().map(|n| vec![*n]));
    rows.push(vec!["resolveSupport", "dataSupport"]);
    rows.push(names.clone());
    let uri = "file:///w/iris.ttl";
    for row in rows {
        let mut capabilities = json!({"textDocument": {"codeAction": {
            "codeActionLiteralSupport": {"codeActionKind": {"valueSet": ["refactor.rewrite"]}}
        }}});
        for (name, part) in &parts {
            if row.contains(name) {
                merge(&mut capabilities, part);
            }
        }
        let has = |name: &str| row.contains(&name);
        let mut e = embedded_with(capabilities);
        open(&mut e, uri, IRIS);
        // Code action: an edit the client cannot resolve comes with the action.
        let all = action(&mut e, 2, uri, "Shorten all IRIs in file");
        let lazy = has("resolveSupport") && has("dataSupport");
        assert_eq!(all.get("edit").is_none(), lazy, "{row:?}: {all}");
        // Code action resolve: the action comes back with its edit.
        let resolved = ask(&mut e, 3, "codeAction/resolve", all);
        assert!(resolved["edit"].is_object(), "{row:?}: {resolved}");
        // Hover and completion resolve: Markdown unless the client reads
        // plain text only.
        let [(hover, _), (documentation, _)] = documentation(&mut e, "file:///w/d.ttl");
        let kind = |plain: bool| if plain { "plaintext" } else { "markdown" };
        assert_eq!(hover, kind(has("plaintext hover")), "{row:?}");
        assert_eq!(
            documentation,
            kind(has("plaintext documentation")),
            "{row:?}"
        );
        // Document symbol: a tree only for a client that shows one, else
        // located items.
        let symbols = ask(
            &mut e,
            5,
            "textDocument/documentSymbol",
            json!({"textDocument": {"uri": uri}}),
        );
        for s in symbols.as_array().unwrap() {
            let tree = has("hierarchicalDocumentSymbolSupport");
            assert_eq!(s.get("selectionRange").is_some(), tree, "{row:?}: {s}");
            assert_eq!(s.get("location").is_some(), !tree, "{row:?}: {s}");
        }
    }
}

fn symbols(e: &mut Embedded, id: i32, uri: &str) -> usize {
    let r = ask(
        e,
        id,
        "textDocument/documentSymbol",
        json!({"textDocument": {"uri": uri}}),
    );
    r.as_array().unwrap_or_else(|| panic!("{r}")).len()
}

/// Embedded, reasoning runs inline; turning it on creates its state,
/// turning it off drops the state and the findings.
#[test]
fn reasoning_turned_on_and_off_by_the_settings() {
    const DISJOINT: &str = "@prefix ex: <http://example.org/> .\n\
            @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
            ex:Cat owl:disjointWith ex:Dog .\n\
            ex:tom a ex:Cat , ex:Dog .\n";
    let uri = "file:///w/a.ttl";
    let found = |sent: &[Message]| {
        published(sent, uri).map(|m| m.iter().any(|m| m.contains("which are disjoint")))
    };
    let rules = |r: &str| {
        notify(
            "workspace/didChangeConfiguration",
            json!({"settings": {"turtle": {"reasoning": {"rules": r, "diagnostics": true}}}}),
        )
    };
    let mut e = embedded();
    // On by default: the state is there, and findings stay off.
    assert!(e.server.reasoning.is_some());
    e.handle(vec![rules("off")]);
    let sent = open(&mut e, uri, DISJOINT);
    assert_eq!(found(&sent), Some(false));
    assert!(e.server.reasoning.is_none());
    assert!(!e.server.timers.is_set(Timer::ReasoningTyping));

    let sent = e.handle(vec![rules("default")]);
    assert_eq!(found(&sent), Some(true));
    // An edit reasons again once typing pauses.
    e.handle(vec![notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": DISJOINT}]}),
    )]);
    assert!(e.server.timers.is_set(Timer::ReasoningTyping));
    // Another rule set reruns over the same state.
    let shared = e.server.reasoning.clone().unwrap();
    let sent = e.handle(vec![rules("complete")]);
    assert!(Arc::ptr_eq(&shared, e.server.reasoning.as_ref().unwrap()));
    assert_eq!(found(&sent), Some(true));

    let sent = e.handle(vec![rules("off")]);
    assert_eq!(found(&sent), Some(false));
    assert!(e.server.reasoning.is_none());
    assert!(!e.server.timers.is_set(Timer::ReasoningTyping));
    assert!(e.server.reasoning_runs.diagnostics().is_empty());
}

/// The `query.*` settings are read only when a query runs: changing only
/// them stores them and reasons, validates and checks nothing again.
/// Any other change still does.
#[test]
fn a_change_to_query_settings_alone_reruns_nothing() {
    const DATA: &str = "@prefix ex: <http://example.org/> .\n\
            @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
            @prefix sh: <http://www.w3.org/ns/shacl#> .\n\
            ex:Cat owl:disjointWith ex:Dog .\n\
            ex:tom a ex:Cat , ex:Dog .\n\
            ex:S a sh:NodeShape ; sh:targetNode ex:tom ; sh:property [ sh:path ex:name ; sh:minCount 1 ] .\n";
    let uri = "file:///w/a.ttl";
    let configure = |e: &mut Embedded, rules: &str, query: Value| {
        e.handle(vec![notify(
            "workspace/didChangeConfiguration",
            json!({"settings": {"turtle": {
                "reasoning": {"rules": rules, "diagnostics": true},
                "query": query,
            }}}),
        )])
    };
    let generations = |e: &Embedded| {
        (
            e.server.reasoning_runs.generation(),
            e.server.shacl.generation(),
        )
    };
    let mut e = embedded();
    open(&mut e, uri, DATA);
    let sent = configure(&mut e, "default", json!({"reasoning": "off"}));
    assert!(published(&sent, uri).is_some());
    let before = generations(&e);

    let sent = configure(
        &mut e,
        "default",
        json!({"reasoning": "default", "maxRows": 5, "timeoutSeconds": 3}),
    );
    assert_eq!(published(&sent, uri), None, "nothing is checked again");
    assert_eq!(generations(&e), before, "no reasoning run, no validation");
    let s = e.server.layers.settings();
    assert_eq!(s.query_reasoning, crate::settings::Reasoning::Default);
    assert_eq!(s.query_max_rows, Some(5));
    assert_eq!(s.query_timeout, Some(Duration::from_secs(3)));
    assert!(e.server.dirty.is_empty());

    let sent = configure(
        &mut e,
        "complete",
        json!({"reasoning": "default", "maxRows": 5, "timeoutSeconds": 3}),
    );
    assert!(published(&sent, uri).is_some());
    let after = generations(&e);
    assert!(
        after.0 > before.0 && after.1 > before.1,
        "{before:?} {after:?}"
    );
}

/// A run over text since edited (on the thread, it finished just as the
/// edit came, before the edit's cancel reached it) lands after the edit:
/// neither its findings nor the state it wrote are shown. Had the
/// cancel reached it first, it would have stopped.
#[test]
fn a_run_that_lands_after_an_edit_shows_nothing() {
    const AXIOMS: &str = "@prefix ex: <http://example.org/> .\n\
            @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
            @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
            ex:Cat owl:disjointWith ex:Dog .\n\
            ex:Kitten rdfs:subClassOf ex:Cat .\n";
    let clean = format!("{AXIOMS}ex:tom a ex:Dog .\n");
    let clash = format!("{AXIOMS}ex:tom a ex:Kitten , ex:Dog .\n");
    let uri = "file:///w/a.ttl";
    let change = |version: i32, text: &str| {
        notify(
            "textDocument/didChange",
            json!({"textDocument": {"uri": uri, "version": version}, "contentChanges": [{"text": text}]}),
        )
    };
    let hover = |e: &mut Embedded, id: i32| {
        let r = ask(
            e,
            id,
            "textDocument/hover",
            json!({"textDocument": {"uri": uri}, "position": {"line": 5, "character": 4}}),
        );
        r["contents"]["value"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    };
    let mut e = embedded();
    open(&mut e, uri, &clean);
    e.handle(vec![notify(
        "workspace/didChangeConfiguration",
        json!({"settings": {"turtle": {"reasoning": {"rules": "default", "diagnostics": true}}}}),
    )]);
    assert!(e.server.reasoning_runs.diagnostics().is_empty());
    // The run that starts once typing pauses after the first edit.
    e.handle(vec![change(2, &clash)]);
    let docs: Vec<_> = e
        .server
        .ws
        .knowledge()
        .docs()
        .map(|(_, s, a)| (s, a.clone()))
        .collect();
    let old = e
        .server
        .reasoning_runs
        .job(docs, e.server.layers.settings(), e.server.enc);
    let shared = e.server.reasoning.clone().unwrap();
    // It finishes as the text changes back; then it lands.
    let landed = crate::reasoning::run_inline(&shared, &old);
    assert!(!landed.diagnostics.is_empty(), "the old text has a finding");
    e.handle(vec![change(3, &clean)]);
    assert!(old.cancel.is_cancelled(), "the edit stops the run");
    let again = crate::reasoning::run_inline(&shared, &old);
    assert_eq!(again.stopped, Some(crate::reasoning::Stopped::Superseded));
    e.server.reasoning_outcome(landed);
    assert!(
        e.server.reasoning_runs.diagnostics().is_empty(),
        "{:?}",
        e.server.reasoning_runs.diagnostics()
    );
    let md = hover(&mut e, 10);
    assert!(!md.contains("ex:Cat"), "{md}");
    // The run once typing pauses shows what the text says.
    e.server.reason();
    assert!(e.server.reasoning_runs.diagnostics().is_empty());
    let md = hover(&mut e, 11);
    assert!(!md.contains("Inferred"), "{md}");
}

/// A SPARQL document adds no triples: opening, editing and closing one
/// supersedes no run and schedules none. An RDF document does.
#[test]
fn a_sparql_document_does_not_rerun_reasoning() {
    let mut e = embedded();
    open(&mut e, "file:///w/a.ttl", TTL);
    assert!(e.server.timers.is_set(Timer::ReasoningTyping));
    e.server.timers.clear(Timer::ReasoningTyping);
    let before = e.server.reasoning_runs.generation();
    let q = "file:///w/q.rq";
    e.handle(vec![
            notify(
                "textDocument/didOpen",
                json!({"textDocument": {"uri": q, "languageId": "sparql", "version": 1, "text": "SELECT * { ?s ?p ?o }"}}),
            ),
            notify(
                "textDocument/didChange",
                json!({"textDocument": {"uri": q, "version": 2}, "contentChanges": [{"text": "ASK { ?s ?p ?o }"}]}),
            ),
            notify(
                "textDocument/didClose",
                json!({"textDocument": {"uri": q}}),
            ),
        ]);
    assert_eq!(e.server.reasoning_runs.generation(), before);
    assert!(!e.server.timers.is_set(Timer::ReasoningTyping));
    e.handle(vec![notify(
            "textDocument/didChange",
            json!({"textDocument": {"uri": "file:///w/a.ttl", "version": 2}, "contentChanges": [{"text": TTL}]}),
        )]);
    assert!(e.server.reasoning_runs.generation() > before);
    assert!(e.server.timers.is_set(Timer::ReasoningTyping));
}

/// A SPARQL document adds no triples to validate either: with
/// `shacl.onType` on (the default), editing one schedules no validation
/// and starts none. An RDF document does.
#[test]
fn a_sparql_edit_does_not_validate_again() {
    let mut e = embedded();
    open(&mut e, "file:///w/a.ttl", TTL);
    let q = "file:///w/q.rq";
    e.handle(vec![notify(
        "textDocument/didOpen",
        json!({"textDocument": {"uri": q, "languageId": "sparql", "version": 1, "text": "SELECT * { ?s ?p ?o }"}}),
    )]);
    e.server.timers.clear(Timer::ShaclTyping);
    let before = e.server.shacl.generation();
    e.handle(vec![notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": q, "version": 2}, "contentChanges": [{"text": "ASK { ?s ?p ?o }"}]}),
    )]);
    assert!(!e.server.timers.is_set(Timer::ShaclTyping));
    assert_eq!(e.server.shacl.generation(), before);
    e.handle(vec![notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": "file:///w/a.ttl", "version": 2}, "contentChanges": [{"text": TTL}]}),
    )]);
    assert!(e.server.timers.is_set(Timer::ShaclTyping));
}

/// A server on threads, with progress, and its client's end.
fn threaded() -> (Server, wire::Outbox) {
    let (here, host) = wire::memory();
    let (server, _, _) = Server::configure(
        here,
        json!({"capabilities": {"window": {"workDoneProgress": true}}}),
        Spawn::Thread,
    )
    .unwrap();
    (server, host)
}

/// A reasoning job over nothing, submitted to the thread with its
/// progress begun, as `reason` does.
fn submitted(server: &mut Server) -> u64 {
    let job = server
        .reasoning_runs
        .job(Vec::new(), server.layers.settings(), server.enc);
    let generation = job.generation;
    let shared = server.reasoning.clone().unwrap();
    server.reasoning_runs.submit(job, &shared).unwrap();
    if !server.progress.is_shown(Work::Reasoning) {
        server
            .progress
            .begin(&mut server.client, Work::Reasoning, REASONING_TITLE);
    }
    generation
}

fn outcome(
    generation: u64,
    stopped: Option<crate::reasoning::Stopped>,
) -> crate::reasoning::Outcome {
    crate::reasoning::Outcome {
        generation,
        diagnostics: Default::default(),
        docs: Vec::new(),
        stopped,
    }
}

#[test]
fn a_dropped_outcome_ends_the_progress_unless_a_newer_run_is_going_on() {
    use crate::reasoning::Stopped;
    let (mut server, _host) = threaded();
    // An edit stops the run; the next starts once typing pauses.
    let first = submitted(&mut server);
    server.reasoning_runs.invalidate();
    server.reasoning_outcome(outcome(first, Some(Stopped::Superseded)));
    assert!(!server.progress.is_shown(Work::Reasoning));
    assert!(!server.timers.is_set(Timer::ReasoningProgress));
    // A run that finished before the edit's cancel reached it.
    let second = submitted(&mut server);
    server.reasoning_runs.invalidate();
    server.reasoning_outcome(outcome(second, None));
    assert!(!server.progress.is_shown(Work::Reasoning));
    // A newer run is going on: its progress goes on.
    let third = submitted(&mut server);
    let fourth = submitted(&mut server);
    server.reasoning_outcome(outcome(third, Some(Stopped::Superseded)));
    assert!(server.progress.is_shown(Work::Reasoning));
    server.reasoning_outcome(outcome(fourth, None));
    assert!(!server.progress.is_shown(Work::Reasoning));
}

#[test]
fn a_run_stopped_at_its_time_limit_keeps_the_findings_and_warns_once_until_one_finishes() {
    use crate::reasoning::Stopped;
    let (mut server, host) = threaded();
    let uri = "file:///w/a.ttl".to_string();
    let finding = Diagnostic {
        message: "ex:tom is both a ex:Cat and a ex:Dog, which are disjoint.".into(),
        ..Default::default()
    };
    let findings: crate::reasoning::ByUri = [(uri.clone(), vec![finding])].into_iter().collect();
    let first = submitted(&mut server);
    server.reasoning_outcome(crate::reasoning::Outcome {
        diagnostics: findings.clone(),
        ..outcome(first, None)
    });
    let messages = |host: &wire::Outbox| {
        let mut shown = Vec::new();
        let mut logged = Vec::new();
        for m in host.try_iter() {
            if let Message::Notification(n) = m {
                let text = n.params["message"].as_str().unwrap_or_default().to_string();
                match n.method.as_str() {
                    "window/showMessage" => shown.push(text),
                    "window/logMessage" => logged.push(text),
                    _ => {}
                }
            }
        }
        (shown, logged)
    };
    messages(&host);
    let stop = |server: &mut Server| {
        let g = submitted(server);
        let limit = Duration::from_secs(10);
        server.reasoning_outcome(outcome(
            g,
            Some(Stopped::TimeLimit {
                limit,
                kept: Some(first),
            }),
        ));
        assert!(!server.progress.is_shown(Work::Reasoning));
        assert_eq!(server.reasoning_runs.diagnostics(), &findings);
    };
    stop(&mut server);
    let (shown, logged) = messages(&host);
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(shown[0].contains("time limit of 10 s"), "{shown:?}");
    assert!(shown[0].contains("turtle.reasoning.rules"), "{shown:?}");
    assert_eq!(logged, shown);
    // Each stop after it is logged only.
    stop(&mut server);
    let (shown, logged) = messages(&host);
    assert!(shown.is_empty(), "{shown:?}");
    assert_eq!(logged.len(), 1);
    // Once a run finishes, the next stop is shown again.
    let g = submitted(&mut server);
    server.reasoning_outcome(crate::reasoning::Outcome {
        diagnostics: findings.clone(),
        ..outcome(g, None)
    });
    stop(&mut server);
    assert_eq!(messages(&host).0.len(), 1);
}

#[test]
fn an_embedded_server_that_has_ended_has_no_timer_due() {
    let mut e = embedded();
    open(&mut e, "file:///w/a.ttl", "ex:s ex:p ex:o .\n");
    assert!(
        e.due_in_ms().is_some(),
        "an open document has a timer pending"
    );
    ask(&mut e, 1, "shutdown", Value::Null);
    assert!(e.ended);
    assert_eq!(e.due_in_ms(), None);
    assert!(e.tick().is_empty());
}

#[test]
fn a_panic_after_a_batch_does_not_end_the_session_or_skip_the_phases_after_it() {
    let mut e = embedded();
    e.server.fault = true;
    let sent = quietly(|| open(&mut e, "file:///w/a.ttl", "ex:s ex:p ex:o .\n"));
    assert!(!e.ended);
    let shown = published(&sent, "file:///w/a.ttl").expect("diagnostics still went out");
    assert!(shown.iter().any(|m| m.contains("ex")), "{shown:?}");
    assert!(!e.server.fault, "the fault fired");
    symbols(&mut e, 2, "file:///w/a.ttl");
}

#[test]
fn a_document_whose_analysis_panics_shows_an_internal_error_and_the_server_goes_on() {
    for marker in [PANIC_IN_ANALYSIS, PANIC_IN_FACTS] {
        let mut e = embedded();
        let (bad, good) = ("file:///w/bad.ttl", "file:///w/good.ttl");
        let sent = quietly(|| {
            open(&mut e, good, TTL);
            open(&mut e, bad, &format!("# {marker}\n{TTL}"))
        });
        assert!(!e.ended, "{marker}");
        let shown = published(&sent, bad).expect("the bad document gets its diagnostics");
        assert!(
            shown
                .iter()
                .any(|m| m.contains("internal error") && m.contains("report")),
            "{marker}: {shown:?}"
        );
        // Every other document and request still works.
        assert!(symbols(&mut e, 2, good) > 0, "{marker}");
        let sent = quietly(|| {
            e.handle(vec![notify(
                "textDocument/didChange",
                json!({"textDocument": {"uri": good, "version": 2},
                           "contentChanges": [{"text": format!("# {marker}\n")}]}),
            )])
        });
        let shown = published(&sent, good).unwrap();
        assert!(
            shown.iter().any(|m| m.contains("internal error")),
            "{marker}: {shown:?}"
        );
        // The fix clears it.
        let sent = e.handle(vec![notify(
            "textDocument/didChange",
            json!({"textDocument": {"uri": good, "version": 3}, "contentChanges": [{"text": TTL}]}),
        )]);
        assert!(
            published(&sent, good)
                .unwrap()
                .iter()
                .all(|m| !m.contains("internal error"))
        );
    }
}

#[test]
fn a_pulled_report_for_a_document_whose_analysis_panics_has_the_error_too() {
    let mut e = Embedded::start(json!({
            "capabilities": {"textDocument": {"diagnostic": {}}, "workspace": {"diagnostics": {"refreshSupport": true}}},
        }))
        .unwrap()
        .0;
    let uri = "file:///w/bad.ttl";
    quietly(|| {
        open(&mut e, uri, &format!("# {PANIC_IN_ANALYSIS}\n{TTL}"));
        let r = ask(
            &mut e,
            2,
            "textDocument/diagnostic",
            json!({"textDocument": {"uri": uri}}),
        );
        assert!(r.to_string().contains("internal error"), "{r}");
    });
}

/// A document closed and opened again at the same version with new text
/// gets a full report: the result id of the first open does not match.
#[test]
fn a_pulled_report_after_close_and_reopen_is_full() {
    let mut e = Embedded::start(json!({
            "capabilities": {"textDocument": {"diagnostic": {}}, "workspace": {"diagnostics": {"refreshSupport": true}}},
        }))
        .unwrap()
        .0;
    let uri = "file:///w/q.rq";
    let open_query = |e: &mut Embedded, text: &str| {
        e.handle(vec![notify(
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri, "languageId": "sparql", "version": 1, "text": text}}),
        )]);
    };
    open_query(&mut e, "SELECT * WHERE {");
    let first = ask(
        &mut e,
        2,
        "textDocument/diagnostic",
        json!({"textDocument": {"uri": uri}}),
    );
    assert_eq!(first["kind"], "full", "{first}");
    assert!(!first["items"].as_array().unwrap().is_empty(), "{first}");
    e.handle(vec![notify(
        "textDocument/didClose",
        json!({"textDocument": {"uri": uri}}),
    )]);
    open_query(&mut e, "SELECT * WHERE { ?s ?p ?o }");
    let again = ask(
        &mut e,
        3,
        "textDocument/diagnostic",
        json!({"textDocument": {"uri": uri}, "previousResultId": first["resultId"]}),
    );
    assert_eq!(again["kind"], "full", "{again}");
    assert_eq!(again["items"], json!([]), "{again}");
}

/// A folder of files with an embedded server that pulls diagnostics over
/// it. Embedded, a file enters the index when the watcher reports it.
struct Pulled {
    dir: std::path::PathBuf,
    e: Embedded,
    id: i32,
}

impl Pulled {
    fn new(dir: &std::path::Path) -> Pulled {
        let root = path_to_uri(dir).unwrap();
        let e = Embedded::start(json!({
            "capabilities": {"textDocument": {"diagnostic": {}}, "workspace": {"diagnostics": {"refreshSupport": true}}},
            "workspaceFolders": [{"uri": root, "name": "w"}],
        }))
        .unwrap()
        .0;
        Pulled {
            dir: dir.to_path_buf(),
            e,
            id: 1,
        }
    }

    fn uri(&self, name: &str) -> String {
        path_to_uri(&self.dir.join(name)).unwrap()
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.e.handle(vec![notify(method, params)]);
    }

    /// Write `name` and report it as the watcher does.
    fn write(&mut self, name: &str, text: &str) {
        std::fs::write(self.dir.join(name), text).unwrap();
        self.notify(
            "workspace/didChangeWatchedFiles",
            json!({"changes": [{"uri": self.uri(name), "type": 2}]}),
        );
    }

    fn open(&mut self, name: &str, text: &str) {
        let language = if name.ends_with(".rq") {
            "sparql"
        } else {
            "turtle"
        };
        self.notify(
            "textDocument/didOpen",
            json!({"textDocument": {"uri": self.uri(name), "languageId": language, "version": 1, "text": text}}),
        );
    }

    fn change(&mut self, name: &str, version: i32, text: &str) {
        self.notify(
            "textDocument/didChange",
            json!({"textDocument": {"uri": self.uri(name), "version": version}, "contentChanges": [{"text": text}]}),
        );
    }

    fn on(&mut self, method: &str, name: &str) {
        self.notify(method, json!({"textDocument": {"uri": self.uri(name)}}));
    }

    fn pull(&mut self, name: &str, previous: Option<&Value>) -> Value {
        self.id += 1;
        let params = json!({"textDocument": {"uri": self.uri(name)}, "previousResultId": previous});
        ask(&mut self.e, self.id, "textDocument/diagnostic", params)
    }
}

/// A temp folder for a test, made empty; the caller removes it.
fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("turtle-lsp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    crate::workspace::real(&dir)
}

/// A file opened, changed, saved and closed is another text on disk, and
/// the watcher's event for it came while it was open (and was skipped): the
/// result id of the closed file before all that does not match.
#[test]
fn a_closed_file_saved_with_new_errors_is_not_reported_unchanged() {
    let dir = temp_dir("disk-id");
    let mut p = Pulled::new(&dir);
    // Neither text describes a term: nothing another document reads moves.
    p.write("a.ttl", "# good\n");
    let first = p.pull("a.ttl", None);
    assert_eq!(first["kind"], "full", "{first}");
    assert_eq!(first["items"], json!([]), "{first}");
    // With nothing changed, the id still stands.
    let same = p.pull("a.ttl", Some(&first["resultId"]));
    assert_eq!(same["kind"], "unchanged", "{same}");

    p.open("a.ttl", "# good\n");
    p.change("a.ttl", 2, "bad");
    p.write("a.ttl", "bad");
    p.on("textDocument/didSave", "a.ttl");
    p.on("textDocument/didClose", "a.ttl");
    let again = p.pull("a.ttl", Some(&first["resultId"]));
    assert_eq!(again["kind"], "full", "{again}");
    assert!(!again["items"].as_array().unwrap().is_empty(), "{again}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Between two pulls of one document, whatever happens: the second is
/// `unchanged` only when a fresh server reports what the first pull did,
/// and a full report is the fresh server's. `a.ttl` is the document, open
/// or closed; its one finding is a term that `b.ttl` can describe.
#[test]
fn unchanged_is_answered_only_for_the_text_and_knowledge_the_id_was_made_for() {
    const PRE: &str = "@prefix ex: <http://e.org/> .\n";
    let a = format!("{PRE}ex:a ex:p ex:missing .\n");
    let a2 = format!("{PRE}ex:a ex:p ex:other .\n");
    let b = format!("{PRE}ex:b ex:p 1 . ex:c ex:p 1 . ex:p ex:p 1 .\n");
    let b_fixes = format!("{b}ex:missing ex:p 2 .\n");
    let b_comment = format!("{b}# a comment\n");
    #[derive(Debug, Clone, Copy)]
    enum Step {
        Nothing,
        Edit,
        EditAndUndo,
        Save,
        Close,
        Reopen,
        OtherFixesIt,
        OtherChangesNothing,
    }
    use Step::*;
    // Per step, whether the second pull is `unchanged` for the open and
    // for the closed document. `false` beside a report that did not
    // change is the price of an id that names versions, not texts: an
    // undone edit is a new version, and any change of the index is a new
    // counter for every closed file.
    let table = [
        (Nothing, true, true),
        (Edit, false, false),
        (EditAndUndo, false, false),
        (Save, true, false),
        (Close, false, false),
        (Reopen, false, false),
        (OtherFixesIt, false, false),
        (OtherChangesNothing, true, false),
    ];
    for (step, open_unchanged, closed_unchanged) in table {
        for (is_open, unchanged) in [(true, open_unchanged), (false, closed_unchanged)] {
            let dir = temp_dir("result-id");
            let mut p = Pulled::new(&dir);
            // What a fresh server is given at the end: the open documents.
            let mut open: Vec<(&str, String)> = Vec::new();
            p.write("a.ttl", &a);
            p.write("b.ttl", &b);
            if is_open {
                p.open("a.ttl", &a);
                p.open("b.ttl", &b);
                open = vec![("a.ttl", a.clone()), ("b.ttl", b.clone())];
            }
            let first = p.pull("a.ttl", None);
            let what = format!("{step:?}, open: {is_open}");
            assert_eq!(
                first["items"].as_array().unwrap().len(),
                1,
                "{what}: {first}"
            );
            let other = |p: &mut Pulled, open: &mut Vec<(&str, String)>, text: &str| {
                if is_open {
                    p.change("b.ttl", 2, text);
                    open[1].1 = text.to_string();
                } else {
                    p.write("b.ttl", text);
                }
            };
            match (step, is_open) {
                (Nothing, _) => {}
                (Edit, true) => {
                    p.change("a.ttl", 2, &a2);
                    open[0].1 = a2.clone();
                }
                (Edit, false) => p.write("a.ttl", &a2),
                (EditAndUndo, true) => {
                    p.change("a.ttl", 2, &a2);
                    p.change("a.ttl", 3, &a);
                }
                (EditAndUndo, false) => {
                    p.write("a.ttl", &a2);
                    p.write("a.ttl", &a);
                }
                (Save, true) => {
                    p.write("a.ttl", &a);
                    p.on("textDocument/didSave", "a.ttl");
                }
                // Opened, changed, saved and closed: the watcher's event
                // comes while the file is open.
                (Save, false) => {
                    p.open("a.ttl", &a);
                    p.change("a.ttl", 2, &a2);
                    p.write("a.ttl", &a2);
                    p.on("textDocument/didSave", "a.ttl");
                    p.on("textDocument/didClose", "a.ttl");
                }
                (Close, true) => {
                    p.on("textDocument/didClose", "a.ttl");
                    open.remove(0);
                }
                // Closed already: opened and closed with no edit.
                (Close, false) => {
                    p.open("a.ttl", &a);
                    p.on("textDocument/didClose", "a.ttl");
                }
                (Reopen, true) => {
                    p.on("textDocument/didClose", "a.ttl");
                    p.open("a.ttl", &a);
                }
                (Reopen, false) => {
                    p.open("a.ttl", &a);
                    open.push(("a.ttl", a.clone()));
                }
                (OtherFixesIt, _) => other(&mut p, &mut open, &b_fixes),
                (OtherChangesNothing, _) => other(&mut p, &mut open, &b_comment),
            }
            let second = p.pull("a.ttl", Some(&first["resultId"]));
            let mut fresh = Pulled::new(&dir);
            for name in ["a.ttl", "b.ttl"] {
                let text = std::fs::read_to_string(dir.join(name)).unwrap();
                fresh.write(name, &text);
            }
            for (name, text) in open {
                fresh.open(name, &text);
            }
            let fresh = fresh.pull("a.ttl", None);
            if second["kind"] == "unchanged" {
                assert_eq!(
                    first["items"], fresh["items"],
                    "{what}: unchanged, but it changed"
                );
            } else {
                assert_eq!(second["items"], fresh["items"], "{what}");
            }
            assert_eq!(second["kind"] == "unchanged", unchanged, "{what}: {second}");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }
}

#[test]
fn a_failed_initial_index_is_reported_and_the_server_works_without_it() {
    let (here, host) = wire::memory();
    let (mut server, _, _) = Server::configure(
        here,
        json!({"capabilities": {"window": {"workDoneProgress": true}}}),
        Spawn::Thread,
    )
    .unwrap();
    assert!(!server.index.merged());
    server.index_arrived(Fed::Got(Err(
        "turtle-lsp internal error in index: boom".into()
    )));
    assert!(server.index.merged());
    let sent: Vec<Message> = host.try_iter().collect();
    let warned = sent.iter().any(|m| {
        matches!(m,
            Message::Notification(n) if n.method == "window/showMessage"
                && n.params["message"].as_str().unwrap().contains("boom")
                && n.params["message"].as_str().unwrap().contains("not indexed"))
    });
    assert!(warned, "{sent:?}");
    // A thread that ended without a word is a failure too, not 0 files.
    let (here, host) = wire::memory();
    let (mut server, _, _) =
        Server::configure(here, json!({"capabilities": {}}), Spawn::Thread).unwrap();
    server.index_arrived(Fed::Gone);
    assert!(server.index.merged());
    let sent: Vec<Message> = host.try_iter().collect();
    assert!(
        sent.iter()
            .any(|m| matches!(m, Message::Notification(n) if n.method == "window/showMessage"))
    );
}

#[test]
fn a_change_on_disk_before_the_initial_index_lands_is_not_undone_by_it() {
    let dir = std::env::temp_dir().join(format!("turtle-lsp-premerge-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("folder")).unwrap();
    let dir = crate::workspace::real(&dir);
    let (kept, gone, in_folder) = (
        dir.join("kept.ttl"),
        dir.join("gone.ttl"),
        dir.join("folder/f.ttl"),
    );
    for f in [&kept, &gone, &in_folder] {
        std::fs::write(f, TTL).unwrap();
    }
    let (here, _host) = wire::memory();
    let root = path_to_uri(&dir).unwrap();
    let (mut server, _, roots) = Server::configure(
        here,
        json!({"capabilities": {}, "workspaceFolders": [{"uri": root, "name": "w"}]}),
        Spawn::Thread,
    )
    .unwrap();
    server.ws.expect_initial_index();
    let mut reader = Workspace::new(roots.clone(), Default::default());
    let files = reader.parse_paths(Workspace::scan_roots(&roots));
    assert_eq!(files.len(), 3);
    // The disk changes while the index is on its way.
    std::fs::remove_file(&gone).unwrap();
    std::fs::remove_dir_all(dir.join("folder")).unwrap();
    let event = |p: &std::path::Path| FileEvent {
        uri: path_to_uri(p).unwrap().parse().unwrap(),
        typ: FileChangeType::DELETED,
    };
    server.watched_files_changed(vec![event(&gone), event(&dir.join("folder"))]);
    server.index_arrived(Fed::Got(Ok(files)));
    let indexed = |p: &std::path::Path| server.ws.is_indexed(&path_to_uri(p).unwrap());
    assert!(indexed(&kept));
    assert!(!indexed(&gone), "a deleted file came back");
    assert!(!indexed(&in_folder), "a file of a deleted folder came back");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A notification of many changed files indexes them in one parallel pass
/// (it parsed them one at a time, a pass each), and tells the SPARQL
/// index of the queries among them.
#[test]
fn a_notification_of_many_changes_is_indexed_in_one_pass() {
    let dir = std::env::temp_dir().join(format!("turtle-lsp-batch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = crate::workspace::real(&dir);
    let (here, _host) = wire::memory();
    let root = path_to_uri(&dir).unwrap();
    let (mut server, _, _) = Server::configure(
        here,
        json!({"capabilities": {}, "workspaceFolders": [{"uri": root, "name": "w"}]}),
        Spawn::Thread,
    )
    .unwrap();
    let event = |p: &std::path::Path, typ| FileEvent {
        uri: path_to_uri(p).unwrap().parse().unwrap(),
        typ,
    };
    let first = dir.join("first.rq");
    std::fs::write(&first, "SELECT * WHERE { ?s ?p ?o }\n").unwrap();
    assert_eq!(server.ws.sparql_documents().len(), 1);
    let files: Vec<std::path::PathBuf> = (0..120).map(|i| dir.join(format!("f{i}.ttl"))).collect();
    for f in &files {
        std::fs::write(f, TTL).unwrap();
    }
    let second = dir.join("second.rq");
    std::fs::write(&second, "SELECT * WHERE { ?s ?p ?o }\n").unwrap();
    std::fs::remove_file(&first).unwrap();
    let mut changes: Vec<FileEvent> = files
        .iter()
        .map(|f| event(f, FileChangeType::CHANGED))
        .collect();
    changes.push(event(&files[0], FileChangeType::CHANGED));
    changes.push(event(&second, FileChangeType::CREATED));
    changes.push(event(&first, FileChangeType::DELETED));
    let before = crate::workspace::INDEX_PASSES.with(|c| c.get());
    server.watched_files_changed(changes);
    assert_eq!(crate::workspace::INDEX_PASSES.with(|c| c.get()) - before, 1);
    assert_eq!(server.ws.indexed_count(), 120);
    let queries = server.ws.sparql_documents();
    assert_eq!(queries.len(), 1);
    assert_eq!(queries[0].uri, path_to_uri(&second).unwrap());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Opening or closing a buffer whose text is not the file's changes the
/// data: SHACL validates it and reasoning runs over it once, at once, and
/// what typing scheduled is superseded. A buffer equal to the file changes
/// no data: only reasoning runs again, for the documents its notes go on.
#[test]
fn opening_or_closing_a_changed_buffer_validates_and_reasons_once() {
    const PREFIXES: &str = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
            @prefix ex: <http://example.org/> .\n";
    let shapes_on = |path: &str| {
        format!(
            "{PREFIXES}ex:S a sh:NodeShape ; sh:targetNode ex:n ; \
             sh:property [ sh:path ex:{path} ; sh:minCount 1 ] .\n"
        )
    };
    let dir = std::env::temp_dir().join(format!("turtle-lsp-open-close-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = crate::workspace::real(&dir);
    let data_text = format!("{PREFIXES}ex:n ex:p 1 .\n");
    std::fs::write(dir.join("shapes.ttl"), shapes_on("p")).unwrap();
    std::fs::write(dir.join("data.ttl"), &data_text).unwrap();
    let (shapes, data) = (
        path_to_uri(&dir.join("shapes.ttl")).unwrap(),
        path_to_uri(&dir.join("data.ttl")).unwrap(),
    );
    let (here, _host) = wire::memory();
    let root = path_to_uri(&dir).unwrap();
    let (mut server, _, roots) = Server::configure(
        here,
        json!({"capabilities": {}, "workspaceFolders": [{"uri": root, "name": "w"}]}),
        Spawn::Thread,
    )
    .unwrap();
    server.notification(Notification::new(
        "workspace/didChangeConfiguration".into(),
        json!({"settings": {"turtle": {"reasoning": {"rules": "default"}}}}),
    ));
    let mut reader = Workspace::new(roots.clone(), Default::default());
    server.merge_index(Ok(reader.parse_paths(Workspace::scan_roots(&roots))));
    // The latest validation's results, once they land.
    let settle = |server: &mut Server| loop {
        let o = server
            .shacl
            .rx()
            .recv_timeout(Duration::from_secs(10))
            .expect("a SHACL outcome");
        if server.shacl.is_current(&o) {
            server.shacl_outcome(o);
            return;
        }
    };
    let fails = |server: &Server| {
        server
            .shacl
            .diagnostics()
            .get(&data)
            .is_some_and(|d| !d.is_empty())
    };
    let generations = |server: &Server| {
        (
            server.shacl.generation(),
            server.reasoning_runs.generation(),
        )
    };
    let open = |server: &mut Server, uri: &str, text: &str| {
        server.notification(Notification::new(
            "textDocument/didOpen".into(),
            json!({"textDocument": {"uri": uri, "languageId": "turtle", "version": 1, "text": text}}),
        ));
    };
    let edit = |server: &mut Server, version: i32, text: &str| {
        server.notification(Notification::new(
            "textDocument/didChange".into(),
            json!({"textDocument": {"uri": shapes, "version": version}, "contentChanges": [{"text": text}]}),
        ));
    };
    settle(&mut server);
    assert!(!fails(&server));

    // Buffers equal to the files: no validation, one reasoning run each.
    let before = generations(&server);
    open(&mut server, &data, &data_text);
    open(&mut server, &shapes, &shapes_on("p"));
    assert_eq!(generations(&server), (before.0, before.1 + 2));

    // An edit, validated once typing pauses, makes the data fail.
    edit(&mut server, 2, &shapes_on("q"));
    server.timers.clear(Timer::ShaclTyping);
    server.validate_shacl();
    settle(&mut server);
    assert!(fails(&server), "the edited shape fails the data");
    // Another edit, its validation and reasoning pending; then the edits
    // are discarded.
    edit(&mut server, 3, &format!("{}# more\n", shapes_on("q")));
    assert!(server.timers.is_set(Timer::ShaclTyping));
    assert!(server.timers.is_set(Timer::ReasoningTyping));
    let before = generations(&server);
    server.notification(Notification::new(
        "textDocument/didClose".into(),
        json!({"textDocument": {"uri": shapes}}),
    ));
    assert_eq!(generations(&server), (before.0 + 1, before.1 + 1));
    assert!(!server.timers.is_set(Timer::ShaclTyping));
    assert!(!server.timers.is_set(Timer::ReasoningTyping));
    settle(&mut server);
    assert!(!fails(&server), "the data follows the shape on disk");

    // The unsaved buffer opened again is validated at once.
    let before = generations(&server);
    open(&mut server, &shapes, &shapes_on("q"));
    assert_eq!(generations(&server), (before.0 + 1, before.1 + 1));
    settle(&mut server);
    assert!(fails(&server), "the open buffer's shape fails the data");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Embedded, the open documents are the whole workspace: opening or
/// closing one validates and reasons once the host pauses, not at once.
#[test]
fn an_embedded_open_or_close_validates_once_the_host_pauses() {
    let mut e = embedded();
    e.handle(vec![notify(
        "workspace/didChangeConfiguration",
        json!({"settings": {"turtle": {"reasoning": {"rules": "default"}}}}),
    )]);
    e.server.timers.clear(Timer::ShaclTyping);
    e.server.timers.clear(Timer::ReasoningTyping);
    let shacl = e.server.shacl.generation();
    // No validation yet, both runs pending; then none pending.
    let waits = |e: &mut Embedded| {
        assert_eq!(e.server.shacl.generation(), shacl);
        assert!(e.server.timers.is_set(Timer::ShaclTyping));
        assert!(e.server.timers.is_set(Timer::ReasoningTyping));
        e.server.timers.clear(Timer::ShaclTyping);
        e.server.timers.clear(Timer::ReasoningTyping);
    };
    open(&mut e, "file:///w/a.ttl", TTL);
    waits(&mut e);
    e.handle(vec![notify(
        "textDocument/didClose",
        json!({"textDocument": {"uri": "file:///w/a.ttl"}}),
    )]);
    waits(&mut e);
}

/// Two nodes that break a shape, `ex:a` on line 3 and `ex:b` on line 4.
const BROKEN: &str = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n@prefix ex: <http://e.org/> .\n\
    ex:S a sh:NodeShape ; sh:targetClass ex:T ; sh:property [ sh:path ex:p ; sh:minCount 1 ] .\n\
    ex:a a ex:T .\nex:b a ex:T .\n";

/// The lines of the SHACL results last published for `uri` in `sent`.
fn shacl_lines(sent: &[Message], uri: &str) -> Option<Vec<u64>> {
    sent.iter().rev().find_map(|m| match m {
        Message::Notification(n)
            if n.method == "textDocument/publishDiagnostics" && n.params["uri"] == uri =>
        {
            let all = n.params["diagnostics"].as_array().unwrap().iter();
            let shacl = all.filter(|d| d["code"] == "shacl-violation");
            Some(
                shacl
                    .map(|d| d["range"]["start"]["line"].as_u64().unwrap())
                    .collect(),
            )
        }
        _ => None,
    })
}

fn change(uri: &str, version: i32, change: Value) -> Message {
    notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": uri, "version": version}, "contentChanges": [change]}),
    )
}

/// One line, `text`, inserted before line `line`.
fn line_inserted(line: u32, text: &str) -> Value {
    let at = json!({"line": line, "character": 0});
    json!({"range": {"start": at, "end": at}, "text": text})
}

/// The results of the last validation stay on their statements while the
/// text changes, edit after edit; one whose text an edit changed is left
/// out, and the next validation brings it back.
#[test]
fn shacl_results_move_with_the_text_until_the_next_validation() {
    let mut e = embedded();
    let uri = "file:///w/a.ttl";
    open(&mut e, uri, BROKEN);
    e.server.validate_shacl();
    assert_eq!(shacl_lines(&e.handle(vec![]), uri), Some(vec![3, 4]));
    e.server.timers.clear(Timer::ShaclTyping);

    // A line above, then a line below, in two steps far apart: the
    // results between them stay.
    let sent = e.handle(vec![change(uri, 2, line_inserted(0, "# above\n"))]);
    assert_eq!(shacl_lines(&sent, uri), Some(vec![4, 5]));
    let sent = e.handle(vec![change(uri, 3, line_inserted(6, "# below\n"))]);
    assert_eq!(shacl_lines(&sent, uri), Some(vec![4, 5]));
    // A client that sends the whole text: what it changed is found. One
    // more line above, and `ex:a` renamed.
    let text = format!("# first\n# above\n{BROKEN}# below\n").replace("ex:a a", "ex:aa a");
    let sent = e.handle(vec![change(uri, 4, json!({"text": text}))]);
    assert_eq!(shacl_lines(&sent, uri), Some(vec![6]), "ex:b alone");
    // The same text again changes nothing.
    let sent = e.handle(vec![change(uri, 5, json!({"text": text}))]);
    assert_eq!(shacl_lines(&sent, uri), Some(vec![6]));
    // No validation ran meanwhile; the next one has both again.
    e.server.validate_shacl();
    assert_eq!(shacl_lines(&e.handle(vec![]), uri), Some(vec![5, 6]));
}

/// A validation reads the text as it is when it starts. Its results land
/// after an edit made while it ran: they are shown on the text as it is now.
#[test]
fn results_that_land_after_an_edit_are_shown_where_the_text_is_now() {
    let (here, host) = wire::memory();
    let (mut server, _, _) =
        Server::configure(here, json!({"capabilities": {}}), Spawn::Thread).unwrap();
    server.merge_index(Ok(Vec::new()));
    let uri = "file:///w/a.ttl";
    let open =
        json!({"textDocument": {"uri": uri, "languageId": "turtle", "version": 1, "text": BROKEN}});
    server.handle(notify("textDocument/didOpen", open)).unwrap();
    // The validation that the open scheduled, as it would run on its thread.
    let docs: Vec<_> = (server.ws.knowledge().docs())
        .map(|(_, s, a)| (s, a.clone()))
        .collect();
    let job = (server.shacl)
        .job(docs, server.layers.settings(), server.enc, Vec::new)
        .expect("shapes to validate");
    server
        .handle(change(uri, 2, line_inserted(0, "# above\n# above\n")))
        .unwrap();
    server.shacl_outcome(shacl::run_inline(job));
    server.step(None).unwrap();
    let sent: Vec<Message> = host.try_iter().collect();
    assert_eq!(shacl_lines(&sent, uri), Some(vec![5, 6]));
}

/// Results for a file that is not open are placed on the text on disk. The
/// file is opened with another text: they are shown where that text has
/// their statements.
#[test]
fn results_of_a_closed_file_move_to_the_text_it_is_opened_with() {
    let dir = temp_dir("results-open");
    let root = path_to_uri(&dir).unwrap();
    let mut e = Embedded::start(json!({
        "capabilities": {},
        "workspaceFolders": [{"uri": root, "name": "w"}],
    }))
    .unwrap()
    .0;
    std::fs::write(dir.join("a.ttl"), BROKEN).unwrap();
    let uri = path_to_uri(&dir.join("a.ttl")).unwrap();
    e.handle(vec![notify(
        "workspace/didChangeWatchedFiles",
        json!({"changes": [{"uri": uri, "type": 1}]}),
    )]);
    e.server.validate_shacl();
    assert_eq!(e.server.shacl.diagnostics()[&uri].len(), 2);
    let sent = open(&mut e, &uri, &format!("# unsaved\n{BROKEN}"));
    assert_eq!(shacl_lines(&sent, &uri), Some(vec![4, 5]));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn shutdown_waits_for_exit_and_says_how_it_ended() {
    let ended = |messages: Vec<Message>, wait_ms: u64, drop_inbox: bool| {
        let (here, _host) = wire::memory();
        let (mut server, _, _) =
            Server::configure(here, json!({"capabilities": {}}), Spawn::Thread).unwrap();
        let (tx, rx) = unbounded();
        server.inbox = rx;
        for m in messages {
            tx.send(m).unwrap();
        }
        if drop_inbox {
            drop(tx);
        } else {
            // Keep the sender alive: only the clock ends the wait.
            std::mem::forget(tx);
        }
        let req = Request::new(1.into(), "shutdown".into(), Value::Null);
        server
            .shutdown(req, std::iter::empty(), Duration::from_millis(wait_ms))
            .unwrap()
    };
    let exit = || notify("exit", Value::Null);
    assert_eq!(ended(vec![exit()], 5000, false), Ended::Exit);
    assert_eq!(ended(vec![], 50, false), Ended::ShutdownTimedOut);
    assert_eq!(ended(vec![], 5000, true), Ended::ClientGone);
    // Requests meanwhile are refused, and exit still ends it.
    let hover = Message::Request(Request::new(
        2.into(),
        "textDocument/hover".into(),
        Value::Null,
    ));
    assert_eq!(ended(vec![hover, exit()], 5000, false), Ended::Exit);
    assert!(Ended::Exit.clean());
    for not in [
        Ended::ExitWithoutShutdown,
        Ended::ClientGone,
        Ended::ClientProcessGone,
        Ended::ShutdownTimedOut,
    ] {
        assert!(!not.clean());
    }
}

/// The responses in `sent`, by request id, in order: `Ok` or the error code.
fn responses(sent: &[Message]) -> Vec<(RequestId, Result<(), i32>)> {
    sent.iter()
        .filter_map(|m| match m {
            Message::Response(r) => Some((
                r.id.clone(),
                r.response_result.as_ref().map(|_| ()).map_err(|e| e.code),
            )),
            _ => None,
        })
        .collect()
}

fn request(id: i32, method: &str, params: Value) -> Message {
    Message::Request(Request::new(id.into(), method.into(), params))
}

fn cancel(id: i32) -> Message {
    notify("$/cancelRequest", json!({ "id": id }))
}

/// A cancel for a request already answered does not cancel a later request
/// that takes the same id: a cancel reaches only the requests before it.
#[test]
fn a_cancel_does_not_reach_a_later_request_with_the_same_id() {
    let (mut server, host) = threaded();
    server.merge_index(Ok(Vec::new()));
    let uri = "file:///w/a.ttl";
    server
        .handle(notify(
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri, "languageId": "turtle", "version": 1, "text": TTL}}),
        ))
        .unwrap();
    let _ = host.try_iter().count();
    let (tx, rx) = unbounded();
    server.inbox = rx;
    // Answered in one batch; its cancel comes in the next, before the id is
    // used again.
    tx.send(request(7, "workspace/symbol", json!({"query": ""})))
        .unwrap();
    server.step(None).unwrap();
    for m in [
        cancel(7),
        request(
            7,
            "textDocument/documentSymbol",
            json!({"textDocument": {"uri": uri}}),
        ),
    ] {
        tx.send(m).unwrap();
    }
    server.step(None).unwrap();
    let sent: Vec<Message> = host.try_iter().collect();
    assert_eq!(
        responses(&sent),
        [(7.into(), Ok(())), (7.into(), Ok(()))],
        "{sent:?}"
    );
}

/// Each request of a batch gets exactly one response, cancelled only where
/// a cancel for its id follows it; a shutdown answers the running query and
/// the held hover before itself.
#[test]
fn every_request_in_a_batch_gets_exactly_one_response() {
    const CANCELLED: i32 = ErrorCode::RequestCanceled as i32;
    const INTERNAL: i32 = ErrorCode::InternalError as i32;
    let q = "file:///w/q.rq";
    let symbols = |id: i32| request(id, "workspace/symbol", json!({"query": ""}));
    let command = |id: i32, command: &str| {
        request(
            id,
            "workspace/executeCommand",
            json!({"command": command, "arguments": [q]}),
        )
    };
    let shutdown = |id: i32| request(id, "shutdown", Value::Null);
    let exit = || notify("exit", Value::Null);
    // (what, the batch, a hover held before it, thread starts fail, the
    // responses in order)
    #[allow(clippy::type_complexity)]
    let table: Vec<(
        &str,
        Vec<Message>,
        Option<i32>,
        bool,
        Vec<(i32, Result<(), i32>)>,
    )> = vec![
        (
            "a cancel after",
            vec![symbols(1), cancel(1)],
            None,
            false,
            vec![(1, Err(CANCELLED))],
        ),
        (
            "a cancel before",
            vec![cancel(1), symbols(1)],
            None,
            false,
            vec![(1, Ok(()))],
        ),
        (
            "a cancel between two uses of an id",
            vec![symbols(1), cancel(1), symbols(1)],
            None,
            false,
            vec![(1, Err(CANCELLED)), (1, Ok(()))],
        ),
        (
            "a cancel after two uses of an id",
            vec![symbols(1), symbols(1), cancel(1)],
            None,
            false,
            vec![(1, Err(CANCELLED)), (1, Err(CANCELLED))],
        ),
        (
            "a cancel for an unknown id",
            vec![cancel(9), symbols(1)],
            None,
            false,
            vec![(1, Ok(()))],
        ),
        (
            "a running query, then shutdown",
            vec![command(1, run_query::RUN_QUERY), shutdown(2), exit()],
            None,
            false,
            vec![(1, Ok(())), (2, Ok(()))],
        ),
        (
            "a held hover, then shutdown",
            vec![shutdown(2), exit()],
            Some(3),
            false,
            vec![(3, Err(CANCELLED)), (2, Ok(()))],
        ),
        (
            "a query whose thread cannot start, then its cancel",
            vec![
                command(1, run_query::RUN_QUERY),
                command(2, run_query::CANCEL_QUERY),
            ],
            None,
            true,
            vec![(1, Err(INTERNAL)), (2, Ok(()))],
        ),
    ];
    for (what, batch, held, failing, expected) in table {
        let (here, host) = wire::memory();
        // Results as an object: no results document is written.
        let caps = json!({"capabilities": {"experimental": {"turtle/queryResults": true}}});
        let (mut server, _, _) = Server::configure(here, caps, Spawn::Thread).unwrap();
        server.merge_index(Ok(Vec::new()));
        server
            .handle(notify(
                "textDocument/didOpen",
                json!({"textDocument": {"uri": q, "languageId": "sparql", "version": 1, "text": "ASK {}"}}),
            ))
            .unwrap();
        // A hover held until its search ends, which it does not here.
        let (searching, ended) = crossbeam_channel::bounded::<()>(0);
        if let Some(id) = held {
            let held = hovers::Held {
                uri: q.into(),
                pos: Position::default(),
                deadline: Instant::now() + Duration::from_secs(5),
            };
            assert!(server.hovers.hold(id.into(), held, ended));
        }
        let _ = host.try_iter().count();
        let (tx, rx) = unbounded();
        server.inbox = rx;
        for m in batch {
            tx.send(m).unwrap();
        }
        if failing {
            worker::failing_starts(|| server.step(None)).unwrap();
        } else {
            server.step(None).unwrap();
        }
        drop(searching);
        let expected: Vec<_> = expected.into_iter().map(|(id, r)| (id.into(), r)).collect();
        let sent: Vec<Message> = host.try_iter().collect();
        assert_eq!(responses(&sent), expected, "{what}: {sent:?}");
    }
}

#[test]
fn after_a_shutdown_timeout_the_reader_is_not_joined() {
    // The reader of a client that sent `shutdown` and went quiet blocks
    // on stdin for good: joining it would keep the process alive.
    let join = |ended| {
        let mut joined = false;
        let clean = end_session(ended, || {
            joined = true;
            Ok::<(), std::io::Error>(())
        })
        .unwrap();
        (joined, clean)
    };
    assert_eq!(join(Ended::ShutdownTimedOut), (false, false));
    // So does the reader of a client whose process is gone behind a bridge.
    assert_eq!(join(Ended::ClientProcessGone), (false, false));
    assert_eq!(join(Ended::Exit), (true, true));
    assert_eq!(join(Ended::ExitWithoutShutdown), (true, false));
    assert_eq!(join(Ended::ClientGone), (true, false));
}

/// A SHACL thread that cannot start ends the validation going on with
/// "Validation stopped" and says why, instead of panicking; the next
/// validation starts one.
#[test]
fn a_shacl_thread_that_cannot_start_stops_the_validation_and_says_why() {
    let (here, host) = wire::memory();
    let (mut server, _, _) = Server::configure(
        here,
        json!({"capabilities": {"window": {"workDoneProgress": true}}}),
        Spawn::Thread,
    )
    .unwrap();
    server.merge_index(Ok(Vec::new()));
    let shapes = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n@prefix ex: <http://e.org/> .\nex:S a sh:NodeShape ; sh:targetNode ex:n ; sh:property [ sh:path ex:p ; sh:minCount 1 ] .\n";
    let _ = server
        .ws
        .open_doc("file:///w/shapes.ttl".into(), shapes.into(), 1);
    // A validation going on, its progress shown.
    server
        .progress
        .begin(&mut server.client, Work::Shacl, "Validating");
    let token = host
        .try_iter()
        .find_map(|m| match m {
            Message::Request(r) if r.method == "window/workDoneProgress/create" => Some(r.id),
            _ => None,
        })
        .expect("a progress token asked for");
    server.progress.accepted(&server.client, &token, true);
    let _ = host.try_iter().count();

    worker::failing_starts(|| server.validate_shacl());
    let sent: Vec<Message> = host.try_iter().collect();
    let warned = sent.iter().any(|m| {
            matches!(m, Message::Notification(n) if n.method == "window/showMessage"
                && n.params["message"].as_str().unwrap().contains("could not start its SHACL validation thread"))
        });
    assert!(warned, "{sent:?}");
    let stopped = sent.iter().any(|m| {
        matches!(m, Message::Notification(n) if n.method == "$/progress"
                && n.params["value"]["kind"] == "end"
                && n.params["value"]["message"] == "Validation stopped")
    });
    assert!(stopped, "{sent:?}");
    assert!(!server.progress.is_shown(Work::Shacl));
    assert!(!server.timers.is_set(Timer::ShaclProgress));

    // The next validation starts the thread and gets its answer.
    server.validate_shacl();
    let outcome = server
        .shacl
        .rx()
        .recv_timeout(Duration::from_secs(10))
        .expect("an outcome from the thread");
    assert!(server.shacl.is_current(&outcome));
}

/// A query run whose thread cannot start is answered once, with the
/// error: its progress ends, its lens runs the query again, and a cancel
/// after it answers nothing more.
#[test]
fn a_query_thread_that_cannot_start_answers_its_request_once() {
    let (here, host) = wire::memory();
    let (mut server, _, _) = Server::configure(
        here,
        json!({"capabilities": {
            "window": {"workDoneProgress": true},
            "workspace": {"codeLens": {"refreshSupport": true}}
        }}),
        Spawn::Thread,
    )
    .unwrap();
    server.merge_index(Ok(Vec::new()));
    let uri = "file:///w/q.rq";
    server
        .handle(notify(
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri, "languageId": "sparql", "version": 1, "text": "ASK {}"}}),
        ))
        .unwrap();
    let command = |id: i32, command: &str| {
        Message::Request(Request::new(
            id.into(),
            "workspace/executeCommand".into(),
            json!({"command": command, "arguments": [uri]}),
        ))
    };
    worker::failing_starts(|| server.handle(command(1, run_query::RUN_QUERY))).unwrap();
    server.handle(command(2, run_query::CANCEL_QUERY)).unwrap();
    let sent: Vec<Message> = host.try_iter().collect();
    let answers = sent
        .iter()
        .filter(|m| matches!(m, Message::Response(r) if r.id == 1.into()))
        .count();
    assert_eq!(answers, 1, "{sent:?}");
    let mut lenses = [CodeLens {
        range: Range::default(),
        command: Some(lsp_types::Command::new(
            run_query::RUN_QUERY_TITLE.into(),
            run_query::RUN_QUERY.into(),
            None,
        )),
        data: None,
    }];
    server.queries.lenses(uri, &mut lenses);
    assert_eq!(
        lenses[0].command.as_ref().unwrap().command,
        run_query::RUN_QUERY
    );
}

/// What a client sees of `server`'s settings: the diagnostics of `uri`
/// (code: message), its formatted text, and the warnings shown, from
/// `sent` and a formatting request. `root` is cut from the warnings.
fn seen(
    server: &mut Server,
    sent: &[Message],
    uri: &str,
    root: &str,
) -> (Vec<String>, String, Vec<String>) {
    let diagnostics = published(sent, uri).unwrap_or_default();
    let codes = sent
        .iter()
        .rev()
        .find_map(|m| match m {
            Message::Notification(n)
                if n.method == "textDocument/publishDiagnostics" && n.params["uri"] == uri =>
            {
                Some(n.params["diagnostics"].as_array().unwrap().clone())
            }
            _ => None,
        })
        .unwrap_or_default()
        .iter()
        .map(|d| {
            format!(
                "{}: {}",
                d["code"].as_str().unwrap_or_default(),
                d["message"]
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(codes.len(), diagnostics.len());
    let warnings = sent
        .iter()
        .filter_map(|m| match m {
            Message::Notification(n) if n.method == "window/showMessage" => {
                Some(n.params["message"].as_str().unwrap().replace(root, ""))
            }
            _ => None,
        })
        .collect();
    let params =
        json!({"textDocument": {"uri": uri}, "options": {"tabSize": 2, "insertSpaces": true}});
    let req = Request::new(99.into(), "textDocument/formatting".into(), params);
    let formatted = server.request(req).unwrap().unwrap_or_default();
    (codes, formatted, warnings)
}

/// The browser's `turtle-lsp.json`, handed to an embedded server, reads as
/// the file on disk reads for a server on threads: for each file, the same
/// diagnostics on one probe, the same formatting and the same warnings.
#[test]
fn an_embedded_settings_file_reads_as_the_file_on_disk_does() {
    let probe = "@prefix un: <http://example.org/unused#> .\n@prefix ex: <http://e.org/> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\nex:a rdfs:label \"A\" ; ex:p ex:o1, ex:o2, ex:o3, ex:o4, ex:o5, ex:o6, ex:o7 .\nex:b rdfs:label \"A\" ; rdfs:labl \"B\" .\n";
    let big = format!("{{\"pad\": \"{}\"}}", "x".repeat(1 << 20));
    let files: Vec<Option<Vec<u8>>> = [
        None,
        Some(r#"{"lint": {"ignore": ["unused-prefix"]}}"#),
        Some(r#"{"lint.ignore": ["unused-prefix"]}"#),
        Some(r#"{"turtle": {"lint": {"ignore": ["unused-prefix"]}}}"#),
        Some(r#"{"turtle.lint.ignore": ["unused-prefix"]}"#),
        Some(r#"{"lint": {"ignore": ["unused-prefix"]}, "lint.ignore": ["unknown-term"]}"#),
        Some(r#"{"lint": {"enable": ["missing-definition"], "undescribedTerms": false}}"#),
        Some(r#"{"format": {"lineWidth": 30}}"#),
        Some(r#"{"format.lineWidth": 30, "prefixes": {"zz": "http://zz.example/"}}"#),
        Some(r#"{"shacl": {"maxTriples": 0}, "reasoning": {"maxTriples": 0}}"#),
        Some(r#"{"query": {"maxRows": 0, "maxBufferedRows": 0, "timeoutSeconds": 0}}"#),
        Some(r#"{"shacl.maxTriples": 99999999999, "query.maxRows": -1}"#),
        Some(r#"{"query": {"timeoutSeconds": 1e300}, "imports": {"network": true}}"#),
        Some("\u{feff}{\"format.lineWidth\": 30}"),
        Some("[1, 2]"),
        Some("{ broken"),
    ]
    .into_iter()
    .map(|f| f.map(|f| f.as_bytes().to_vec()))
    .chain([Some(big.into_bytes()), Some(b"{\"x\": \"\xff\"}".to_vec())])
    .collect();
    for (row, file) in files.into_iter().enumerate() {
        let dir = std::env::temp_dir().join(format!(
            "turtle-lsp-settings-file-{}-{row}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(text) = &file {
            std::fs::write(dir.join("turtle-lsp.json"), text).unwrap();
        }
        let root = path_to_uri(&dir).unwrap();
        let uri = format!("{root}/probe.ttl");
        let open = notify(
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri, "languageId": "turtle", "version": 1, "text": probe}}),
        );

        // On threads, the file on disk at the root.
        let (here, host) = wire::memory();
        let params = json!({"processId": null, "rootUri": root, "capabilities": {}});
        let (mut threaded, _, _) = Server::configure(here, params, Spawn::Thread).unwrap();
        threaded.merge_index(Ok(Vec::new()));
        threaded.start();
        threaded.handle(open.clone()).unwrap();
        threaded.step(None).unwrap();
        let sent: Vec<Message> = host.try_iter().collect();
        let on_disk = seen(
            &mut threaded,
            &sent,
            &uri,
            &format!("{}{}", dir.display(), std::path::MAIN_SEPARATOR),
        );

        // Embedded, the file handed over.
        let mut e = embedded();
        let mut sent = e.set_settings_file(file.clone());
        sent.extend(e.handle(vec![open]));
        let handed = seen(&mut e.server, &sent, &uri, "");
        assert_eq!(handed, on_disk, "{file:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// JSON text, read only to find an object that holds one key twice: a parsed
/// `Value` keeps the last of the two and hides the other.
struct UniqueKeys;

impl<'de> serde::Deserialize<'de> for UniqueKeys {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<UniqueKeys, D::Error> {
        d.deserialize_any(UniqueKeys)
    }
}

impl<'de> serde::de::Visitor<'de> for UniqueKeys {
    type Value = UniqueKeys;
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("JSON")
    }
    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<UniqueKeys, A::Error> {
        let mut keys = FxHashSet::default();
        while let Some((key, UniqueKeys)) = map.next_entry::<String, _>()? {
            if !keys.insert(key.clone()) {
                return Err(serde::de::Error::custom(format!("{key:?} twice")));
            }
        }
        Ok(self)
    }
    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<UniqueKeys, A::Error> {
        while let Some(UniqueKeys) = seq.next_element()? {}
        Ok(self)
    }
    fn visit_unit<E>(self) -> Result<UniqueKeys, E> {
        Ok(self)
    }
    fn visit_bool<E>(self, _: bool) -> Result<UniqueKeys, E> {
        Ok(self)
    }
    fn visit_i64<E>(self, _: i64) -> Result<UniqueKeys, E> {
        Ok(self)
    }
    fn visit_u64<E>(self, _: u64) -> Result<UniqueKeys, E> {
        Ok(self)
    }
    fn visit_f64<E>(self, _: f64) -> Result<UniqueKeys, E> {
        Ok(self)
    }
    fn visit_str<E>(self, _: &str) -> Result<UniqueKeys, E> {
        Ok(self)
    }
}

/// The value of the JSON `text`, in which no object holds one key twice.
#[track_caller]
fn unique_keys(text: &str) -> Value {
    if let Err(e) = serde_json::from_str::<UniqueKeys>(text) {
        panic!("{e}: {text}");
    }
    serde_json::from_str(text).unwrap()
}

#[test]
fn a_key_written_twice_in_one_object_is_found() {
    let twice = |text: &str| serde_json::from_str::<UniqueKeys>(text).is_err();
    assert!(twice(r#"[1, {"a": {"b": -1, "c": "x", "b": null}}]"#));
    assert!(!twice(r#"[{"a": {"a": 1.5}, "b": [true]}, {"a": 2}]"#));
}

/// Each answer holds the members and values of its result: the result
/// itself, not wrapped, and no key twice.
#[test]
fn an_answer_is_the_text_of_its_result_as_a_value() {
    let mut e = embedded();
    let uri = "file:///w/a.ttl";
    let text =
        "@prefix ex: <http://e.org/> .\nex:A a ex:B ;\n  ex:p \"x\u{e9}\" .\nex:B ex:q ex:A .\n";
    open(&mut e, uri, text);
    let other = "@prefix ex: <http://e.org/> .\nex:C ex:q ex:A .\n";
    open(&mut e, "file:///w/b.ttl", other);
    let doc = json!({"textDocument": {"uri": uri}});
    let pos = Position::new(1, 1);
    let at = json!({"textDocument": {"uri": uri}, "position": pos});
    let options = FormattingOptions {
        tab_size: 2,
        insert_spaces: true,
        ..Default::default()
    };
    let range = Range::new(Position::new(0, 0), Position::new(9, 0));
    let completion: CompletionParams = serde_json::from_value(
        json!({"textDocument": {"uri": uri}, "position": {"line": 3, "character": 4}}),
    )
    .unwrap();
    let value = |v: serde_json::Result<Value>| v.unwrap();
    let pull = serde_json::from_value(doc.clone()).unwrap();
    let pulled = e.server.pull_diagnostics(pull);
    let mut s = e.server.session();
    let name = Position::new(1, 3);
    let renamed = s.rename(uri, name, "ex:Z").unwrap();
    let files = renamed.as_ref().and_then(|r| r.changes.as_ref());
    assert_eq!(files.map(|c| c.len()), Some(2));
    let cases = [
        (
            "textDocument/diagnostic",
            doc.clone(),
            value(serde_json::to_value(pulled)),
        ),
        (
            "textDocument/rename",
            json!({"textDocument": {"uri": uri}, "position": name, "newName": "ex:Z"}),
            value(serde_json::to_value(renamed)),
        ),
        (
            "textDocument/documentSymbol",
            doc.clone(),
            value(serde_json::to_value(
                // Flat: the client does not take a tree.
                s.flat_document_symbols(&uri.parse().unwrap())
                    .map(DocumentSymbolResponse::Flat),
            )),
        ),
        (
            "textDocument/hover",
            at.clone(),
            value(serde_json::to_value(s.hover(uri, pos))),
        ),
        (
            "textDocument/definition",
            at.clone(),
            value(serde_json::to_value(
                s.definition(uri, pos).map(GotoDefinitionResponse::Array),
            )),
        ),
        (
            "textDocument/references",
            json!({"textDocument": {"uri": uri}, "position": pos, "context": {"includeDeclaration": true}}),
            value(serde_json::to_value(s.references(uri, pos, true))),
        ),
        (
            "textDocument/foldingRange",
            doc.clone(),
            value(serde_json::to_value(s.folding_ranges(uri))),
        ),
        (
            "textDocument/semanticTokens/full",
            doc.clone(),
            value(serde_json::to_value(s.semantic_tokens_full(uri))),
        ),
        (
            "textDocument/formatting",
            json!({"textDocument": {"uri": uri}, "options": options}),
            value(serde_json::to_value(s.formatting(uri, &options))),
        ),
        (
            "textDocument/inlayHint",
            json!({"textDocument": {"uri": uri}, "range": range}),
            value(serde_json::to_value(s.inlay_hints(uri, range))),
        ),
        (
            "textDocument/completion",
            serde_json::to_value(&completion).unwrap(),
            value(serde_json::to_value(s.completion(&completion))),
        ),
    ];
    for (method, params, expected) in cases {
        let req = Request::new(1.into(), method.into(), params);
        let got = e.server.request(req).unwrap().unwrap();
        assert_eq!(unique_keys(&got), expected, "{method}");
    }
}

/// The Run query commands take one document URI, and are advertised.
#[test]
fn run_query_commands_take_a_uri_and_options() {
    let mut e = embedded();
    let run = |e: &mut Embedded, command: &str, arguments: Value| {
        let params = json!({ "command": command, "arguments": arguments });
        let req = Request::new(1.into(), "workspace/executeCommand".into(), params);
        e.server.request(req)
    };
    let Err((code, msg)) = run(&mut e, run_query::RUN_QUERY, json!([])) else {
        panic!("accepted")
    };
    assert_eq!(code as i32, ErrorCode::InvalidParams as i32);
    assert!(
        msg.starts_with("turtle.runQuery takes a document URI, then"),
        "{msg}"
    );
    let q = "file:///w/q.rq";
    for bad in [
        json!([q, { "reasoning": "on" }]),
        json!([q, {}, {}]),
        json!([q, "off"]),
    ] {
        let Err((code, _)) = run(&mut e, run_query::RUN_QUERY, bad.clone()) else {
            panic!("accepted {bad}")
        };
        assert_eq!(code as i32, ErrorCode::InvalidParams as i32, "{bad}");
    }
    assert!(run(&mut e, run_query::CANCEL_QUERY, json!([1])).is_err());
    assert!(run(&mut e, run_query::CANCEL_QUERY, json!([q, {}])).is_err());
    let cancelled = run(&mut e, run_query::CANCEL_QUERY, json!(["file:///w/q.rq"]));
    assert!(matches!(cancelled, Ok(Some(n)) if n == "null"));
    let commands =
        capabilities(Encoding::Utf16, false, Default::default(), true).execute_command_provider;
    assert_eq!(
        commands.unwrap().commands,
        [
            "turtle.fetchImport",
            "turtle.runQuery",
            "turtle.cancelQuery"
        ]
    );
}

/// The `initialize` result is lsp-types' result with
/// `typeHierarchyProvider` set in it, and no key twice: when lsp-types has a
/// field for it, ours has to go.
#[test]
fn the_initialize_result_adds_type_hierarchy_and_no_key_twice() {
    let all = registrations::Dynamic {
        formatting: true,
        rename: true,
        completion: true,
        code_action: true,
    };
    for enc in [Encoding::Utf8, Encoding::Utf16] {
        for (pull, dynamic) in [
            (false, Default::default()),
            (true, Default::default()),
            (false, all),
        ] {
            let result = InitializeResult {
                capabilities: capabilities(enc, pull, dynamic, true),
                server_info: Some(ServerInfo {
                    name: "turtle-lsp".into(),
                    version: Some(crate::VERSION.into()),
                }),
            };
            let mut value = serde_json::to_value(result).unwrap();
            value["capabilities"]["typeHierarchyProvider"] = Value::Bool(true);
            let ours =
                serde_json::to_string(&Initialized::new(capabilities(enc, pull, dynamic, true)))
                    .unwrap();
            assert_eq!(unique_keys(&ours), value);
        }
    }
}

#[test]
fn guard_turns_a_panic_into_an_error() {
    let r: Result<(), String> = quietly(|| guard("hover", || panic!("boom")));
    let msg = r.unwrap_err();
    assert!(msg.contains("hover") && msg.contains("boom"), "{msg}");
    assert_eq!(guard("x", || 7), Ok(7));
}

/// b2-T6-7: an editor opens two revisions of one file as two buffers, under
/// URIs that differ in the query. Each is its own document.
#[test]
fn one_revision_is_formatted_with_its_own_text() {
    let mut e = embedded();
    let (one, two) = ("file:///w/a.ttl?revision=1", "file:///w/a.ttl?revision=2");
    open(
        &mut e,
        one,
        "<http://example.org/first> <http://example.org/p> 1 .",
    );
    open(
        &mut e,
        two,
        "<http://example.org/other> <http://example.org/p>  2.",
    );
    let names = |e: &mut Embedded, id, uri: &str| {
        let symbols = ask(
            e,
            id,
            "textDocument/documentSymbol",
            json!({"textDocument": {"uri": uri}}),
        );
        let names = symbols.as_array().into_iter().flatten();
        names
            .map(|s| s["name"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&mut e, 1, one), ["<http://example.org/first>"]);
    assert_eq!(names(&mut e, 2, two), ["<http://example.org/other>"]);
    let options = json!({"tabSize": 2, "insertSpaces": true});
    let edits = ask(
        &mut e,
        3,
        "textDocument/formatting",
        json!({"textDocument": {"uri": one}, "options": options}),
    );
    for edit in edits.as_array().unwrap() {
        let new = edit["newText"].as_str().unwrap();
        assert!(
            !new.contains("other") && !new.contains('2'),
            "the other revision's text: {new}"
        );
    }
    let edits = ask(
        &mut e,
        4,
        "textDocument/formatting",
        json!({"textDocument": {"uri": two}, "options": options}),
    );
    let new: Vec<_> = edits
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["newText"].as_str().unwrap())
        .collect();
    assert_eq!(
        new.concat(),
        "<http://example.org/other> <http://example.org/p> 2 .\n"
    );

    // Closing one leaves the other open.
    e.handle(vec![notify(
        "textDocument/didClose",
        json!({"textDocument": {"uri": two}}),
    )]);
    assert_eq!(names(&mut e, 5, one), ["<http://example.org/first>"]);
    let position = json!({"textDocument": {"uri": one}, "position": {"line": 0, "character": 3}});
    let hover = ask(&mut e, 6, "textDocument/hover", position);
    assert!(
        hover.to_string().contains("http://example.org/first"),
        "{hover}"
    );
}

/// The diagnostics of a document are published under the URI the client
/// opened it with, whatever one spelling the server keys it by.
#[test]
fn a_revision_is_answered_under_the_clients_spelling() {
    let mut e = embedded();
    let uri = "file:///c%3A/x/a.ttl?r=1";
    let sent = open(&mut e, uri, "<urn:a> <urn:p> .\n");
    let errors = published(&sent, uri).expect("diagnostics under the client's URI");
    assert!(!errors.is_empty());
}

/// b2-T1-11: a file the index holds as RDF is opened as SPARQL, and a
/// query is typed into it. The buffer is the file's one source: a rename
/// elsewhere plans no edit at the offsets of the saved triples, which would
/// land in the query. Its triples leave the workspace (one validation and
/// one reasoning run) and are back when the buffer closes.
#[test]
fn a_file_open_as_sparql_gets_no_edits_of_its_saved_rdf() {
    let dir =
        std::env::temp_dir().join(format!("turtle-lsp-open-as-sparql-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = crate::workspace::real(&dir);
    let disk = "<urn:A> <urn:p> <urn:o> .\n";
    std::fs::write(dir.join("saved.ttl"), disk).unwrap();
    std::fs::write(dir.join("other.ttl"), "<urn:s> a <urn:A> .\n").unwrap();
    std::fs::write(dir.join("q.rq"), "SELECT * { ?s ?p ?o }").unwrap();
    let uri = |name: &str| path_to_uri(&dir.join(name)).unwrap();
    let (saved, other, query) = (uri("saved.ttl"), uri("other.ttl"), uri("q.rq"));
    let (here, _host) = wire::memory();
    let root = path_to_uri(&dir).unwrap();
    let (mut server, _, roots) = Server::configure(
        here,
        json!({"capabilities": {}, "workspaceFolders": [{"uri": root, "name": "w"}]}),
        Spawn::Thread,
    )
    .unwrap();
    server.notification(Notification::new(
        "workspace/didChangeConfiguration".into(),
        json!({"settings": {"turtle": {"reasoning": {"rules": "default"}}}}),
    ));
    let mut reader = Workspace::new(roots.clone(), Default::default());
    server.merge_index(Ok(reader.parse_paths(Workspace::scan_roots(&roots))));

    let ask = |server: &mut Server, method: &str, more: Value| -> Value {
        let mut params =
            json!({"textDocument": {"uri": other}, "position": {"line": 0, "character": 13}});
        params
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        let answer = server.request(Request::new(1.into(), method.into(), params));
        serde_json::from_str(&answer.unwrap().unwrap()).unwrap()
    };
    // The files a rename of `urn:A` in other.ttl edits, and those its references are in.
    let renamed = |server: &mut Server| {
        let edit = ask(server, "textDocument/rename", json!({"newName": "Long"}));
        let mut files: Vec<String> = edit["changes"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        files.sort();
        files
    };
    let referenced = |server: &mut Server| {
        let context = json!({"context": {"includeDeclaration": true}});
        let found = ask(server, "textDocument/references", context);
        let mut files: Vec<String> = found
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["uri"].as_str().unwrap().to_string())
            .collect();
        files.sort();
        files
    };
    let notify = |server: &mut Server, method: &str, text_document: Value, more: Value| {
        let mut params = json!({ "textDocument": text_document });
        params
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        server.notification(Notification::new(method.into(), params));
    };
    let generations = |server: &Server| {
        (
            server.shacl.generation(),
            server.reasoning_runs.generation(),
        )
    };
    let both = [other.clone(), saved.clone()];
    assert_eq!(renamed(&mut server), both);
    assert_eq!(referenced(&mut server), both);

    let before = generations(&server);
    let opened = json!({"uri": saved, "languageId": "sparql", "version": 1, "text": disk});
    notify(&mut server, "textDocument/didOpen", opened, json!({}));
    assert_eq!(
        generations(&server),
        (before.0 + 1, before.1 + 1),
        "the triples left"
    );
    let typed =
        json!({"contentChanges": [{"text": "SELECT ?person WHERE { ?person <urn:name> ?name }"}]});
    notify(
        &mut server,
        "textDocument/didChange",
        json!({"uri": saved, "version": 2}),
        typed,
    );
    assert_eq!(renamed(&mut server), std::slice::from_ref(&other));
    assert_eq!(referenced(&mut server), std::slice::from_ref(&other));
    assert_eq!(generations(&server), (before.0 + 1, before.1 + 1));

    // A query file the index never held: no data comes or goes.
    let opened =
        json!({"uri": query, "languageId": "sparql", "version": 1, "text": "ASK { ?s ?p ?o }"});
    notify(&mut server, "textDocument/didOpen", opened, json!({}));
    notify(
        &mut server,
        "textDocument/didClose",
        json!({"uri": query}),
        json!({}),
    );
    assert_eq!(generations(&server), (before.0 + 1, before.1 + 1));

    notify(
        &mut server,
        "textDocument/didClose",
        json!({"uri": saved}),
        json!({}),
    );
    assert_eq!(
        generations(&server),
        (before.0 + 2, before.1 + 2),
        "the triples are back"
    );
    assert_eq!(renamed(&mut server), both);
    assert_eq!(referenced(&mut server), both);
    std::fs::remove_dir_all(&dir).unwrap();
}

// ---- the cross-file barrier ----

const OLD_PREFIXES: &str = "@prefix ex: <http://example.org/old#> .\n";
const NEW_PREFIXES: &str = "@prefix ex: <http://example.org/new#> .\n";
/// The open document of [`Barrier`]: it names the term that closed `a.ttl`
/// describes once `ex:` is the new namespace.
const NAMES_THING: &str = "<http://example.org/new#Thing> a <http://example.org/C> .\n";

/// A server on threads over a folder with a prefixes.ttl, closed `a.ttl`
/// (`ex:Thing a ex:Class .`) and open `b.ttl` ([`NAMES_THING`]), indexed.
struct Barrier {
    server: Server,
    _host: wire::Outbox,
    dir: PathBuf,
}

/// A reparse in flight that the test holds back.
struct HeldReparse {
    /// Let it go: its result is sent after this long.
    go: crossbeam_channel::Sender<Duration>,
    /// The result was sent (set just before).
    released: Arc<std::sync::atomic::AtomicBool>,
}

impl HeldReparse {
    fn released(&self) -> bool {
        self.released.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl Barrier {
    fn new(name: &str) -> Barrier {
        let dir = std::env::temp_dir().join(format!("turtle-lsp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = crate::workspace::real(&dir);
        std::fs::write(dir.join("prefixes.ttl"), OLD_PREFIXES).unwrap();
        std::fs::write(dir.join("a.ttl"), "ex:Thing a ex:Class .\n").unwrap();
        let (here, host) = wire::memory();
        let root = path_to_uri(&dir).unwrap();
        let (mut server, _, roots) = Server::configure(
            here,
            json!({"capabilities": {}, "workspaceFolders": [{"uri": root, "name": "w"}]}),
            Spawn::Thread,
        )
        .unwrap();
        let mut reader = Workspace::new(roots.clone(), Default::default());
        server.merge_index(Ok(reader.parse_paths(Workspace::scan_roots(&roots))));
        let mut barrier = Barrier {
            server,
            _host: host,
            dir,
        };
        let b = barrier.uri("b.ttl");
        let fx = barrier.server.ws.open_doc(b, NAMES_THING.into(), 1);
        barrier.server.apply(fx);
        barrier
    }

    fn uri(&self, name: &str) -> String {
        path_to_uri(&self.dir.join(name)).unwrap()
    }

    /// Start a reparse as `reindex_in_background` does, whose thread sends
    /// what `result` returns once the test lets it go (or after 10 s, so
    /// that a request that waits where it must not fails its test instead
    /// of hanging it).
    fn hold(&mut self, result: impl FnOnce() -> index::Reparsed + Send + 'static) -> HeldReparse {
        let tx = self.server.index.reparse_started();
        let (go, let_go) = crossbeam_channel::bounded::<Duration>(1);
        let released = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = released.clone();
        std::thread::spawn(move || {
            if let Ok(after) = let_go.recv_timeout(Duration::from_secs(10)) {
                std::thread::sleep(after);
            }
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            let _ = tx.send(result());
        });
        HeldReparse { go, released }
    }

    /// prefixes.ttl changes on disk to [`NEW_PREFIXES`], and the reparse of
    /// `a.ttl` that follows is held.
    fn hold_the_prefix_reparse(&mut self) -> HeldReparse {
        let prefixes = self.dir.join("prefixes.ttl");
        std::fs::write(&prefixes, NEW_PREFIXES).unwrap();
        let fx = self.server.ws.files_changed(&[(prefixes, Change::Changed)]);
        assert_eq!(fx.reparse, [self.dir.join("a.ttl")]);
        let jobs = self.server.ws.prefix_jobs(fx.reparse);
        let reader = self.server.ws.reader();
        self.hold(move || Ok(reader.parse(jobs)))
    }

    /// The answer to `method`, asked at the term in `b.ttl` with every
    /// field any of the server's requests reads.
    fn ask(&mut self, method: &str) -> Result<Option<Value>, String> {
        let b = self.uri("b.ttl");
        let range =
            json!({"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 5}});
        let params = json!({
            "textDocument": {"uri": b},
            "position": {"line": 0, "character": 5},
            "range": range,
            "context": {"includeDeclaration": true, "diagnostics": [], "triggerKind": 1},
            "newName": "http://example.org/new#Renamed",
            "query": "",
            "options": {"tabSize": 2, "insertSpaces": true},
            "label": "x",
            "title": "x",
            "command": "none",
            "item": {"name": "x", "kind": 5, "uri": b, "range": range, "selectionRange": range},
        });
        let answer = self
            .server
            .request(Request::new(1.into(), method.into(), params));
        match answer {
            Ok(text) => Ok(text.map(|t| serde_json::from_str(&t).unwrap())),
            Err((_, message)) => Err(message),
        }
    }
}

impl Drop for Barrier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A1/S9/S9-8: while the closed files are parsed again after a change of
/// prefixes.ttl, a hover, a completion and a document-symbol request are
/// answered at once; a rename is answered only when the parse has landed,
/// and it edits the closed file that names the term with the new prefixes.
#[test]
fn a_hover_during_a_prefix_reparse_does_not_wait() {
    use lsp_types::request::*;
    let mut barrier = Barrier::new("barrier-hover");
    let held = barrier.hold_the_prefix_reparse();
    for method in [
        HoverRequest::METHOD,
        Completion::METHOD,
        DocumentSymbolRequest::METHOD,
    ] {
        barrier.ask(method).unwrap();
        assert!(!held.released(), "{method} waited for the reparse");
    }
    held.go.send(Duration::from_millis(50)).unwrap();
    let edit = barrier.ask(Rename::METHOD).unwrap().unwrap();
    assert!(held.released(), "rename did not wait for the reparse");
    let mut files: Vec<&String> = edit["changes"].as_object().unwrap().keys().collect();
    files.sort();
    assert_eq!(files, [&barrier.uri("a.ttl"), &barrier.uri("b.ttl")]);
}

#[test]
fn references_and_definition_wait_for_a_prefix_reparse_too() {
    use lsp_types::request::*;
    for method in [References::METHOD, GotoDefinition::METHOD] {
        let mut barrier = Barrier::new("barrier-references");
        let held = barrier.hold_the_prefix_reparse();
        held.go.send(Duration::from_millis(50)).unwrap();
        let found = barrier.ask(method).unwrap().unwrap();
        assert!(held.released(), "{method} did not wait for the reparse");
        let in_a = barrier.uri("a.ttl");
        let found = found.as_array().unwrap();
        assert!(
            found.iter().any(|l| l["uri"] == in_a.as_str()),
            "{method}: {found:?}"
        );
    }
}

/// The class of A1/S9/S9-8: every request the server answers is in this
/// table, marked by hand as one that reads other files or not. With a
/// reparse held, exactly the marked ones wait for it. A request added to
/// `Server::request` is added here, or this test fails.
#[test]
fn every_request_that_reads_other_files_settles_first() {
    use lsp_types::request::*;
    macro_rules! row {
        ($request:ident, $reads_other_files:expr) => {
            (stringify!($request), $request::METHOD, $reads_other_files)
        };
    }
    let table = [
        row!(Completion, false),
        row!(ResolveCompletionItem, false),
        row!(HoverRequest, false),
        row!(GotoDefinition, true),
        row!(GotoTypeDefinition, true),
        row!(GotoImplementation, true),
        row!(References, true),
        row!(DocumentHighlightRequest, false),
        row!(PrepareRenameRequest, true),
        row!(Rename, true),
        row!(DocumentSymbolRequest, false),
        row!(WorkspaceSymbolRequest, true),
        row!(FoldingRangeRequest, false),
        row!(DocumentDiagnosticRequest, false),
        row!(CodeActionRequest, false),
        row!(ExecuteCommand, false),
        row!(CodeActionResolveRequest, false),
        row!(Formatting, false),
        row!(TypeHierarchyPrepare, true),
        row!(TypeHierarchySupertypes, true),
        row!(TypeHierarchySubtypes, true),
        row!(SemanticTokensFullRequest, false),
        row!(SemanticTokensRangeRequest, false),
        row!(InlayHintRequest, false),
        row!(CodeLensRequest, false),
        row!(CodeLensResolve, false),
    ];
    // The table names every request `Server::request` matches.
    let source = include_str!("../server.rs");
    let from = source.find("    fn request(&mut self").unwrap();
    let to = from + source[from..].find("\n    }\n").unwrap();
    let mut before: Vec<&str> = source[from..to].split("::METHOD").collect();
    before.pop(); // what follows the last one
    let mut matched: Vec<&str> = before
        .iter()
        .filter_map(|text| text.rsplit(|c: char| !c.is_alphanumeric()).next())
        .collect();
    matched.sort_unstable();
    matched.dedup();
    let mut listed: Vec<&str> = table.iter().map(|(name, ..)| *name).collect();
    listed.sort_unstable();
    assert_eq!(listed, matched, "add the request to the table");

    let mut barrier = Barrier::new("barrier-table");
    for (name, method, reads_other_files) in table {
        let held = barrier.hold(|| Ok(Vec::new()));
        if reads_other_files {
            held.go.send(Duration::from_millis(30)).unwrap();
            let _ = barrier.ask(method);
            assert!(held.released(), "{name} did not wait for the reparse");
        } else {
            let _ = barrier.ask(method);
            assert!(!held.released(), "{name} waited for the reparse");
            held.go.send(Duration::ZERO).unwrap();
            barrier.server.settle_cross_file();
        }
    }
}

/// The request sweep of `tests/chaos.rs` asks every method of its table
/// `SERVER_METHODS`: every method of the request match in
/// [`Server::request`] and every extension request must be in it, so a new
/// request is swept from the day it is added.
#[test]
fn the_chaos_sweep_asks_every_request_the_server_answers() {
    use lsp_types::request::*;
    let chaos = include_str!("../../tests/chaos.rs");
    let table = chaos
        .split_once("const SERVER_METHODS: &[&str] = &[")
        .and_then(|(_, rest)| rest.split_once("];"))
        .expect("the table in tests/chaos.rs")
        .0;
    let swept: Vec<&str> = table
        .lines()
        .filter_map(|l| l.trim().strip_prefix('"')?.split_once('"'))
        .map(|(m, _)| m)
        .collect();
    // The type names the request match names, as `T::METHOD`.
    let source = include_str!("../server.rs");
    let arms = source
        .split_once("let answer = match req.method.as_str() {")
        .and_then(|(_, rest)| rest.split_once("m if extensions::handles(m)"))
        .expect("the request match in src/server.rs")
        .0;
    let names: Vec<&str> = arms
        .split("::METHOD")
        .filter_map(|piece| {
            let start = piece.rfind(|c: char| !c.is_alphanumeric() && c != '_')? + 1;
            Some(&piece[start..]).filter(|n| !n.is_empty())
        })
        .collect();
    macro_rules! method_of {
        ($name:expr, $($t:ident),*) => {
            match $name {
                $(stringify!($t) => <$t as Request>::METHOD,)*
                other => panic!("add {other} to this test's list of request types"),
            }
        };
    }
    let mut known: Vec<String> = names
        .iter()
        .map(|n| {
            method_of!(
                *n,
                Completion,
                ResolveCompletionItem,
                HoverRequest,
                GotoDefinition,
                GotoTypeDefinition,
                GotoImplementation,
                References,
                DocumentHighlightRequest,
                PrepareRenameRequest,
                Rename,
                DocumentSymbolRequest,
                WorkspaceSymbolRequest,
                FoldingRangeRequest,
                DocumentDiagnosticRequest,
                CodeActionRequest,
                ExecuteCommand,
                CodeActionResolveRequest,
                Formatting,
                TypeHierarchyPrepare,
                TypeHierarchySupertypes,
                TypeHierarchySubtypes,
                SemanticTokensFullRequest,
                SemanticTokensRangeRequest,
                InlayHintRequest,
                CodeLensRequest,
                CodeLensResolve
            )
            .to_string()
        })
        .collect();
    assert!(known.len() > 20, "{names:?}");
    let extensions = crate::extensions::capabilities();
    known.extend(extensions.as_object().expect("by method").keys().cloned());
    let missing: Vec<&String> = known
        .iter()
        .filter(|m| !swept.contains(&m.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "not in SERVER_METHODS of tests/chaos.rs: {missing:?}"
    );
}
