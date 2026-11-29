//! The operations the toolbox asks for. `analyse` and `fix_all` run
//! [`turtle_lsp::batch`] on the input, every file named below
//! `file:///work/`; each call builds the workspace anew, as the input is a
//! handful of files and analysis is fast. `query` runs a SPARQL file over the
//! others with [`batch::query`]. The `lsp` operations drive the editor's
//! language server.

use lsp_server::Message;
use lsp_types::NumberOrString;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::time::Duration;
use turtle_lsp::batch::{self, BatchFile, Columns, FormatOutcome};
use turtle_lsp::clock::Instant;
use turtle_lsp::query::{Answer, Inferred, Limits, QueryError, render};
use turtle_lsp::server::Embedded;
use turtle_lsp::settings::{self, Layer, Reasoning, Settings};

pub fn handle(request: &str) -> String {
    let req: Value = match serde_json::from_str(request) {
        Ok(v) => v,
        Err(e) => return error(&format!("the request is not JSON: {e}")),
    };
    let files = || -> Result<Vec<BatchFile>, String> {
        let list = req["files"].as_array().ok_or("the request has no files")?;
        list.iter()
            .map(|f| match (f["name"].as_str(), f["text"].as_str()) {
                (Some(name), Some(text)) => Ok(BatchFile::named(
                    name,
                    text.to_string(),
                    f["context"].as_bool().unwrap_or(false),
                )),
                _ => Err("each file needs a name and a text".to_string()),
            })
            .collect()
    };
    let answer = match req["op"].as_str().unwrap_or("") {
        "version" => Ok(json!({ "version": turtle_lsp::VERSION })),
        "analyse" => settings_of(&req).and_then(|s| files().map(|f| analyse(&f, &s))),
        "fix_all" => settings_of(&req).and_then(|s| files().map(|f| fix_all(f, &s))),
        "query" => query_settings(&req).and_then(|s| files().and_then(|f| query(&f, &req, &s))),
        "lsp_start" => lsp_start(req["params"].clone()),
        "lsp" => lsp(&req["messages"]),
        "lsp_tick" => lsp_tick(),
        "codes" => codes(),
        op => Err(format!("unknown operation '{op}'")),
    };
    match answer {
        Ok(v) => json!({ "ok": v }).to_string(),
        Err(e) => error(&e),
    }
}

thread_local! {
    /// The editor's language server (see turtle_lsp::server::Embedded).
    static SERVER: RefCell<Option<Embedded>> = const { RefCell::new(None) };
}

/// A new language server for `initialize` params; its initialize response.
fn lsp_start(params: Value) -> Result<Value, String> {
    let (server, sent) = Embedded::start(params)?;
    let due = server.due_in_ms();
    SERVER.with(|s| *s.borrow_mut() = Some(server));
    Ok(json!({ "messages": sent, "due": due }))
}

/// Hand LSP messages to the language server; what it sent, and when its
/// next timer is due (milliseconds, or null).
fn lsp(messages: &Value) -> Result<Value, String> {
    let messages: Vec<Message> =
        serde_json::from_value(messages.clone()).map_err(|e| format!("bad LSP messages: {e}"))?;
    with_server(|s| s.handle(messages))
}

fn lsp_tick() -> Result<Value, String> {
    with_server(Embedded::tick)
}

fn with_server(f: impl FnOnce(&mut Embedded) -> Vec<Message>) -> Result<Value, String> {
    SERVER.with(|s| {
        let mut s = s.borrow_mut();
        let server = s
            .as_mut()
            .ok_or("the language server is not started (lsp_start)")?;
        let sent = f(server);
        Ok(json!({ "messages": sent, "due": server.due_in_ms() }))
    })
}

pub fn error(message: &str) -> String {
    json!({ "error": message }).to_string()
}

/// The user's settings: `req.settings`, an object read as the language server
/// reads `turtle.*` (nested or dotted keys, a leading `turtle` optional), so
/// the browser's operations behave as the editor does: a value out of range
/// is ignored there too. Without it, the defaults.
fn settings_of(req: &Value) -> Result<Settings, String> {
    let given = &req["settings"];
    match given {
        Value::Null => return Ok(Settings::default()),
        Value::Object(_) => {}
        _ => return Err("settings must be an object".into()),
    }
    Ok(Settings::from_layers([(Layer::Client, given)]))
}

/// The request's settings, with its `reasoning` as their `query.reasoning`
/// when it has one: one more layer, as the editor's configuration is.
fn query_settings(req: &Value) -> Result<Settings, String> {
    let settings = settings_of(req)?;
    let reasoning = match &req["reasoning"] {
        Value::Null => return Ok(settings),
        v => match v.as_str() {
            Some(r @ ("off" | "default" | "complete")) => r,
            _ => return Err(r#"reasoning must be "off", "default" or "complete""#.into()),
        },
    };
    let chosen = json!({ "query": { "reasoning": reasoning } });
    Ok(Settings::from_layers([
        (Layer::Client, &req["settings"]),
        (Layer::Client, &chosen),
    ]))
}

/// Positions in UTF-16 units, as JavaScript strings count them.
fn options() -> batch::Options {
    batch::Options {
        shacl: true,
        columns: Columns::Utf16,
        fixes: true,
        verdict: true,
        diagnostics: true,
    }
}

fn analyse(files: &[BatchFile], settings: &Settings) -> Value {
    let report = batch::analyse(files, settings, &options());
    let out: Vec<Value> = report
        .files
        .iter()
        .map(|f| {
            let diagnostics: Vec<Value> = f
                .problems
                .iter()
                .map(|p| {
                    let d = &p.diagnostic;
                    let code = match &d.code {
                        Some(NumberOrString::String(s)) => json!(s),
                        Some(NumberOrString::Number(n)) => json!(n.to_string()),
                        None => Value::Null,
                    };
                    let fixes: Vec<Value> = p.fixes.iter().map(fix_json).collect();
                    json!({
                        "range": d.range,
                        "severity": d.severity,
                        "code": code,
                        "message": d.message,
                        "fixes": fixes,
                    })
                })
                .collect();
            json!({
                "name": f.name,
                "kind": f.kind,
                "diagnostics": diagnostics,
                "format": f.format.as_ref().map_or(Value::Null, format_json),
            })
        })
        .collect();
    json!({ "files": out, "hasShapes": report.has_shapes })
}

fn fix_json(fix: &batch::Fix) -> Value {
    let edits: serde_json::Map<String, Value> = fix
        .edits
        .iter()
        .map(|(name, list)| (name.clone(), json!(list)))
        .collect();
    json!({ "title": fix.title, "preferred": fix.preferred, "edits": edits })
}

fn format_json(f: &batch::Formatted) -> Value {
    let guarantee = f.guarantee;
    match &f.outcome {
        FormatOutcome::Unchanged => json!({ "status": "unchanged", "guarantee": guarantee }),
        FormatOutcome::Changed(text) => {
            json!({ "status": "changed", "guarantee": guarantee, "text": text })
        }
        FormatOutcome::Refused(reason) => {
            json!({ "status": "refused", "guarantee": guarantee, "reason": reason })
        }
    }
}

/// Apply every preferred fix (see [`batch::fix_all`]), term renames included.
fn fix_all(files: Vec<BatchFile>, settings: &Settings) -> Value {
    let outcome = batch::fix_all(&files, settings, true);
    let files: Vec<Value> = outcome
        .files
        .iter()
        .map(|f| json!({ "name": f.name, "text": f.text }))
        .collect();
    json!({ "files": files, "applied": outcome.applied })
}

/// Run the file named `req.query` (one of `files`) over the others. The
/// limits are the settings' `query.timeoutSeconds` (default 30) and
/// `query.maxRows` (default 1000) unless the request has its own: `timeout`,
/// in seconds, and `maxRows`, a whole number; 0 for either means no limit, as
/// in the settings. A `timeout` that is not a finite number of seconds a
/// duration can hold, or a `maxRows` that is not a whole number, is a request
/// error. `reasoning` (`off`, `default` or `complete`; default the settings'
/// `query.reasoning`) runs it over TurbOWL's inferred triples too; any other
/// value is a request error. The answer is one of
/// `{kind: "select", variables, rows, total}` (each row a list of display
/// strings, null when unbound), `{kind: "ask", boolean}`,
/// `{kind: "construct", turtle, shown, total}` (the first `shown` triples) or
/// `{kind: "error", message, line, column}` (line and column 1-based, for a
/// syntax error only, else null); each with `elapsedMs`, and with `inferred`
/// when reasoning was on (see [`inferred`]). With `export` (see [`Export`]),
/// an answer that is not an error also has `export`: the answer as
/// `turtle-lsp query --format` prints it, its rows cut at the row limit.
fn query(files: &[BatchFile], req: &Value, settings: &Settings) -> Result<Value, String> {
    let name = req["query"].as_str().ok_or("the request has no query")?;
    let format = Export::parse(&req["export"])?;
    let q = files
        .iter()
        .find(|f| f.name == name)
        .ok_or_else(|| format!("no file is named '{name}'"))?;
    let timeout = match &req["timeout"] {
        Value::Null => settings.query_timeout,
        v => seconds(v)?,
    };
    let max_rows = match &req["maxRows"] {
        Value::Null => settings.query_max_rows,
        v => rows(v)?,
    };
    let limits = Limits {
        timeout,
        max_rows,
        max_buffered_rows: settings.query_max_buffered_rows,
        ..Default::default()
    };
    let max_rows = max_rows.unwrap_or(usize::MAX);
    let start = Instant::now();
    let outcome = batch::query(files, q, settings, &limits);
    let p = &outcome.prefixes;
    let mut out = match &outcome.answer {
        Ok(Answer::Solutions(s)) => {
            let rows: Vec<Vec<Option<String>>> = s
                .rows
                .iter()
                .take(max_rows)
                .map(|r| {
                    r.iter()
                        .map(|t| t.as_ref().map(|t| render::term(t, p)))
                        .collect()
                })
                .collect();
            json!({ "kind": "select", "variables": s.variables, "rows": rows, "total": s.total() })
        }
        Ok(Answer::Boolean(b)) => json!({ "kind": "ask", "boolean": b }),
        Ok(Answer::Triples(t)) => {
            let shown = t.len().min(max_rows);
            json!({
                "kind": "construct",
                "turtle": render::turtle(&t[..shown], p),
                "shown": shown,
                "total": t.len() + t.omitted,
            })
        }
        Err(QueryError::Syntax {
            message,
            line,
            column,
            ..
        }) => json!({ "kind": "error", "message": message, "line": line, "column": column }),
        Err(e) => {
            json!({ "kind": "error", "message": e.to_string(), "line": null, "column": null })
        }
    };
    if let (Some(format), Ok(answer)) = (format, &outcome.answer) {
        out["export"] = json!(export(answer, format, p)?);
    }
    let ms = Instant::now()
        .saturating_duration_since(start)
        .as_secs_f64()
        * 1000.0;
    if let Some(inferred) = inferred(&outcome.inferred) {
        out["inferred"] = inferred;
    }
    out["elapsedMs"] = json!(ms);
    Ok(out)
}

/// A request's `export`: a format of `turtle-lsp query --format` other than
/// its table.
#[derive(Clone, Copy)]
enum Export {
    Csv,
    Tsv,
    Json,
    Turtle,
}

impl Export {
    /// None when the request has no `export`; any value but the four names is
    /// a request error.
    fn parse(v: &Value) -> Result<Option<Export>, String> {
        if v.is_null() {
            return Ok(None);
        }
        Ok(Some(match v.as_str() {
            Some("csv") => Export::Csv,
            Some("tsv") => Export::Tsv,
            Some("json") => Export::Json,
            Some("turtle") => Export::Turtle,
            _ => {
                return Err(format!(
                    r#"export must be "csv", "tsv", "json" or "turtle", not {v}"#
                ));
            }
        }))
    }

    fn name(self) -> &'static str {
        match self {
            Export::Csv => "csv",
            Export::Tsv => "tsv",
            Export::Json => "json",
            Export::Turtle => "turtle",
        }
    }
}

/// `answer` in `format`, from the renderers `turtle-lsp query --format`
/// uses; a request error when the format does not fit the answer.
fn export(
    answer: &Answer,
    format: Export,
    prefixes: &turtle_lsp::syntax::PrefixMap,
) -> Result<String, String> {
    let misfit = |what: &str, fits: &str| {
        Err(format!(
            "export {} does not fit {what}; use {fits}",
            format.name()
        ))
    };
    match (answer, format) {
        (Answer::Solutions(s), Export::Csv) => Ok(render::csv(s)),
        (Answer::Solutions(s), Export::Tsv) => Ok(render::tsv(s)),
        (Answer::Solutions(_) | Answer::Boolean(_), Export::Json) => {
            render::json(answer).ok_or_else(|| "the answer cannot be written as JSON".into())
        }
        (Answer::Triples(t), Export::Turtle) => Ok(render::turtle(t, prefixes)),
        (Answer::Solutions(_), Export::Turtle) => misfit("a SELECT query", "csv, tsv or json"),
        (Answer::Boolean(_), Export::Csv | Export::Tsv | Export::Turtle) => {
            misfit("an ASK query", "json")
        }
        (Answer::Triples(_), Export::Csv | Export::Tsv | Export::Json) => {
            misfit("a CONSTRUCT or DESCRIBE query", "turtle")
        }
    }
}

/// What reasoning added to the query's data: `{rules, triples, findings}`,
/// `{skipped: {triples, limit}}` when the data has more triples than
/// `reasoning.maxTriples`, `{skipped: {inferred: true, limit}}` when TurbOWL
/// inferred more than it, or nothing when reasoning was off.
fn inferred(i: &Inferred) -> Option<Value> {
    match *i {
        Inferred::None => None,
        Inferred::Added {
            rules,
            triples,
            findings,
        } => {
            let rules = match rules {
                Reasoning::Default => "default",
                Reasoning::Complete => "complete",
                // `query::Inferred` never adds with the rules off.
                Reasoning::Off => "off",
            };
            Some(json!({ "rules": rules, "triples": triples, "findings": findings }))
        }
        Inferred::Skipped { triples, limit } => {
            Some(json!({ "skipped": { "triples": triples, "limit": limit } }))
        }
        Inferred::TooMany { limit } => {
            Some(json!({ "skipped": { "inferred": true, "limit": limit } }))
        }
    }
}

/// A request's `timeout`: seconds, none for 0, read as the settings read
/// `query.timeoutSeconds` ([`settings::seconds`]) but refused, not ignored,
/// when it is not one.
fn seconds(v: &Value) -> Result<Option<Duration>, String> {
    let n = v
        .as_f64()
        .filter(|n| n.is_finite() && *n >= 0.0)
        .ok_or("timeout must be a number of seconds, 0 or more")?;
    let d = settings::seconds(n).ok_or("timeout is too long")?;
    Ok((!d.is_zero()).then_some(d))
}

/// A request's `maxRows`: a whole number, none for 0. One beyond this
/// platform's `usize` (the browser's is 32 bits) is as good as no limit.
fn rows(v: &Value) -> Result<Option<usize>, String> {
    let n = v
        .as_u64()
        .ok_or("maxRows must be a whole number, 0 or more")?;
    Ok((n > 0).then(|| usize::try_from(n).unwrap_or(usize::MAX)))
}

/// Every diagnostic code, in the order of the code table, for the code pages:
/// `{site, codes: [{code, description, default, href, example}]}`. `site` is
/// the site's address, which every page is below; `default` is
/// `"on"` or `"off"` (an opt-in check), `href` the code's page, and `example`
/// the code's entry in `data/codes/examples.json` as it is written there
/// (`data/codes/README.md` has the format), or null for a code without one.
fn codes() -> Result<Value, String> {
    use turtle_lsp::diagnose::codes::{CODES, SITE, href, on_by_default};
    let examples: Value = serde_json::from_str(include_str!("../../../data/codes/examples.json"))
        .map_err(|e| format!("data/codes/examples.json: {e}"))?;
    let codes: Vec<Value> = CODES
        .iter()
        .map(|&(code, description)| {
            json!({
                "code": code,
                "description": description,
                "default": if on_by_default(code) { "on" } else { "off" },
                "href": href(code),
                "example": examples["codes"][code],
            })
        })
        .collect();
    Ok(json!({ "site": SITE, "codes": codes }))
}
