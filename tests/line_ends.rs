//! A line ends at `\n`, `\r\n` or a lone `\r`, and nothing a user sees
//! depends on which of them a file uses: each fixture is compared with its
//! copies in the other two line ends.

use lsp_server::{Message, Notification, Request};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use turtle_lsp::batch::{self, BatchFile, Options};
use turtle_lsp::server::Embedded;
use turtle_lsp::settings::Settings;
use turtle_lsp::syntax::Syntax;

/// The three line ends, by name.
const ENDS: [(&str, &str); 3] = [("LF", "\n"), ("CRLF", "\r\n"), ("CR", "\r")];

/// Every file under `dir`, but the private fixtures.
fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            if !p.ends_with("real") {
                files(&p, out);
            }
        } else {
            out.push(p);
        }
    }
}

/// Each fixture `wanted` takes (by its name under `test/fixtures` and its
/// text), with its text in LF line ends.
fn fixtures(wanted: impl Fn(&str, &str) -> bool) -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("test/fixtures");
    let mut paths = Vec::new();
    files(&root, &mut paths);
    paths.sort();
    let mut found = Vec::new();
    for p in paths {
        let name = p
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let Ok(text) = fs::read_to_string(&p) else {
            continue;
        };
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        if wanted(&name, &text) {
            found.push((name, text));
        }
    }
    found
}

/// Whether a fixture is in the Turtle family, N-Triples, N-Quads, SPARQL or
/// OWL Functional syntax: the syntaxes whose own grammar says where a line
/// ends.
fn line_based(name: &str, text: &str) -> bool {
    let sparql = [".rq", ".ru", ".sparql"].iter().any(|e| name.ends_with(e));
    let rdf = Syntax::from_extension(name).is_some() || Syntax::by_content(name);
    let syntax = Syntax::of(None, name, text);
    sparql
        || rdf
            && matches!(
                syntax,
                Syntax::Turtle
                    | Syntax::TriG
                    | Syntax::NTriples
                    | Syntax::NQuads
                    | Syntax::OwlFunctional
            )
}

/// What `check` reports for the file: each problem's code, line and column.
fn problems(name: &str, text: &str) -> Vec<String> {
    let files = [BatchFile::named(name, text.to_string(), false)];
    let opts = Options {
        fixes: false,
        ..Options::default()
    };
    let report = batch::analyse(&files, &Settings::default(), &opts);
    let problems = report.files[0].problems.iter();
    problems
        .map(|p| {
            let (d, at) = (&p.diagnostic, p.diagnostic.range.start);
            format!("{:?} {}:{}", d.code, at.line + 1, at.character + 1)
        })
        .collect()
}

#[test]
fn diagnostics_do_not_depend_on_the_line_end() {
    let fixtures = fixtures(line_based);
    let mut differ = Vec::new();
    for (name, text) in &fixtures {
        let want = problems(name, text);
        for (end, eol) in &ENDS[1..] {
            let got = problems(name, &text.replace('\n', eol));
            if got != want {
                let at = (0..got.len().max(want.len())).find(|&i| got.get(i) != want.get(i));
                let at = at.unwrap();
                differ.push(format!(
                    "{name} ({end}): {} problems, {} with LF; first difference: {:?}, LF {:?}",
                    got.len(),
                    want.len(),
                    got.get(at),
                    want.get(at)
                ));
            }
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
    // Each syntax has fixtures, and some of them have problems to place.
    for ext in [".ttl", ".trig", ".nt", ".nq", ".rq", ".ru", ".owl"] {
        let n = fixtures.iter().filter(|(n, _)| n.ends_with(ext)).count();
        assert!(n >= 1, "no {ext} fixture");
    }
    assert!(fixtures.len() >= 40, "only {} fixtures", fixtures.len());
}

/// Whether a fixture is in one of the nine syntaxes the server reads.
fn read_by_the_server(name: &str, text: &str) -> bool {
    line_based(name, text)
        || Syntax::from_extension(name).is_some()
        || Syntax::by_content(name) && !text.trim_start().is_empty()
}

/// What an editor sees of `text` opened as `name`: the text after
/// "Format Document" with its line ends made `\n`, the folding ranges and
/// the document symbols.
fn seen(name: &str, text: &str) -> (String, Value, Value) {
    let (mut server, _) =
        Embedded::start(json!({"processId": null, "rootUri": null, "capabilities": {}})).unwrap();
    let uri = format!("file:///work/{name}");
    let sparql = [".rq", ".ru", ".sparql"].iter().any(|e| name.ends_with(e));
    let language = if sparql { "sparql" } else { "turtle" };
    server.handle(vec![Message::Notification(Notification::new(
        "textDocument/didOpen".into(),
        json!({"textDocument": {"uri": uri, "languageId": language, "version": 1, "text": text}}),
    ))]);
    let mut id = 0;
    let mut ask = |method: &str, params: Value| -> Value {
        id += 1;
        let request = Request::new(id.into(), method.into(), params);
        let sent = server.handle(vec![Message::Request(request)]);
        let answer = sent.into_iter().find_map(|m| match m {
            Message::Response(r) if r.id == id.into() => Some(r.response_result),
            _ => None,
        });
        match answer.unwrap_or_else(|| panic!("{name}: no response to {method}")) {
            Ok(v) => v,
            Err(e) => panic!("{name}: {method}: {}", e.message),
        }
    };
    let doc = json!({"uri": uri});
    let edits = ask(
        "textDocument/formatting",
        json!({"textDocument": doc, "options": {"tabSize": 4, "insertSpaces": true}}),
    );
    let folds = ask("textDocument/foldingRange", json!({"textDocument": doc}));
    let symbols = ask("textDocument/documentSymbol", json!({"textDocument": doc}));
    let formatted = edited(text, edits.as_array().map_or(&[][..], Vec::as_slice));
    (lf(&formatted), folds, symbols)
}

/// `text` with every line end made `\n`.
fn lf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// `text` after the server's `edits` (UTF-16 positions), found here line by
/// line and not with the server's own position code.
fn edited(text: &str, edits: &[Value]) -> String {
    // Where each line starts: after `\n`, and after a `\r` no `\n` follows.
    let mut starts = vec![0];
    let bytes = text.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\n' || b == b'\r' && bytes.get(i + 1) != Some(&b'\n') {
            starts.push(i + 1);
        }
    }
    let offset = |pos: &Value| -> usize {
        let line = pos["line"].as_u64().unwrap() as usize;
        let Some(&start) = starts.get(line) else {
            return text.len();
        };
        let end = starts.get(line + 1).map_or(text.len(), |&e| e);
        let content = text[start..end].trim_end_matches(['\n', '\r']);
        let mut units = pos["character"].as_u64().unwrap() as usize;
        for (at, c) in content.char_indices() {
            if units < c.len_utf16() {
                return start + at;
            }
            units -= c.len_utf16();
        }
        start + content.len()
    };
    let mut spans: Vec<(usize, usize, &str)> = edits
        .iter()
        .map(|e| {
            let range = &e["range"];
            let new = e["newText"].as_str().unwrap();
            (offset(&range["start"]), offset(&range["end"]), new)
        })
        .collect();
    spans.sort_by_key(|s| std::cmp::Reverse(s.0));
    let mut out = text.to_string();
    for (start, end, new) in spans {
        out.replace_range(start..end, new);
    }
    out
}

#[test]
fn format_folds_and_outline_do_not_depend_on_the_line_end() {
    let fixtures = fixtures(read_by_the_server);
    let mut differ = Vec::new();
    let (mut formatted, mut folded, mut outlined) = (0, 0, 0);
    for (name, text) in &fixtures {
        let want = seen(name, text);
        formatted += usize::from(want.0 != *text);
        folded += usize::from(want.1.as_array().is_some_and(|f| !f.is_empty()));
        outlined += usize::from(want.2.as_array().is_some_and(|s| !s.is_empty()));
        for (end, eol) in &ENDS[1..] {
            let got = seen(name, &text.replace('\n', eol));
            if got.0 != want.0 {
                let line = got.0.lines().zip(want.0.lines()).position(|(a, b)| a != b);
                let line = line.unwrap_or(got.0.lines().count().min(want.0.lines().count()));
                differ.push(format!(
                    "{name} ({end}): formatted text differs at line {}: {:?}, LF {:?}",
                    line + 1,
                    got.0.lines().nth(line),
                    want.0.lines().nth(line)
                ));
            }
            if got.1 != want.1 {
                differ.push(format!("{name} ({end}): folds {}, LF {}", got.1, want.1));
            }
            if got.2 != want.2 {
                differ.push(format!("{name} ({end}): the document symbols differ"));
            }
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
    // The comparison is of something: fixtures of each syntax, and files
    // that format, fold and have an outline.
    for ext in [
        ".ttl", ".trig", ".nt", ".nq", ".rq", ".ru", ".jsonld", ".owl", ".rdf",
    ] {
        let n = fixtures.iter().filter(|(n, _)| n.ends_with(ext)).count();
        assert!(n >= 1, "no {ext} fixture");
    }
    assert!(
        formatted >= 10 && folded >= 30 && outlined >= 30,
        "{formatted} formatted, {folded} folded, {outlined} outlined"
    );
}

/// The printer takes back a space it wrote before a line it then ended, in
/// SPARQL as in Turtle.
#[test]
fn no_formatted_line_ends_in_a_blank() {
    for (name, text) in [
        ("u.ru", "# c1\nDELETE \n# c2\nWHERE { <urn:s> <urn:p> 1 }\n"),
        ("q.rq", "SELECT *\n# c\nWHERE { ?s ?p\n# d\n?o }\n"),
        ("a.ttl", "<urn:s> <urn:p>\n# c\n<urn:o> .\n"),
    ] {
        for (end, eol) in ENDS {
            let (formatted, _, _) = seen(name, &text.replace('\n', eol));
            assert_ne!(formatted, text, "{name} ({end}): not formatted");
            let blank: Vec<&str> = formatted
                .lines()
                .filter(|l| l.ends_with([' ', '\t']))
                .collect();
            assert_eq!(blank, [""; 0], "{name} ({end}): {formatted:?}");
        }
    }
}
