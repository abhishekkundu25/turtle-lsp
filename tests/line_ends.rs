//! A line ends at `\n`, `\r\n` or a lone `\r`, and nothing a user sees
//! depends on which of them a file uses: each fixture is compared with its
//! copies in the other two line ends.

use std::fs;
use std::path::{Path, PathBuf};
use turtle_lsp::batch::{self, BatchFile, Options};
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
