//! The fix oracle: fix twice equals fix once, no fix without a live
//! finding, and no fix changes what a file is read as.
//!
//! Inputs: every file of `test/fixtures` that "fix all" writes (Turtle,
//! TriG, JSON-LD, SPARQL; `test/fixtures/real/` when present), and the
//! texts of the findings of audit fix 08 ([`seeds`]). Each runs alone, as a
//! workspace of one file.
//!
//!     cargo test --release --test fix_oracle

use lsp_types::{
    CodeAction, CodeActionContext, CodeActionOrCommand, CodeActionParams, Diagnostic,
    DiagnosticSeverity, Position, Range, TextDocumentIdentifier, TextEdit,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use turtle_lsp::analysis::{Analysis, Encoding, SparqlAnalysis};
use turtle_lsp::batch::{self, BatchFile};
use turtle_lsp::features::{diagnostics, quickfix, refactor};
use turtle_lsp::knowledge::Knowledge;
use turtle_lsp::settings::Settings;
use turtle_lsp::sparql::features as sparql_features;
use turtle_lsp::syntax::Syntax;

const ENC: Encoding = Encoding::Utf8;

/// The texts of this PR's findings, by name: what the fixtures do not have.
fn seeds() -> Vec<(String, String)> {
    let prefixes = [
        "acl", "as", "bibo", "cc", "dcat", "dcterms", "doap", "foaf", "org", "owl", "prov", "qb",
        "rdfs", "schema", "sh", "sioc", "skos", "sosa", "time", "vann", "void", "dqv", "earl",
        "gr", "hydra", "ldp", "oa", "cnt", "csvw", "dash",
    ];
    let undeclared: String = prefixes
        .iter()
        .map(|p| format!("<http://example.org/s> <http://example.org/p> {p}:x .\n"))
        .collect();
    let context_members: String = prefixes[..15]
        .iter()
        .map(|p| format!(", \"{p}:x\": 1"))
        .collect();
    let labels: String = (0..50)
        .map(|i| format!("<http://example.org/s{i}> rdfs:label \" l{i} \" .\n"))
        .collect();
    let rdfs = "@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n";
    let unused = "@prefix ex: <http://example.org/> .\n<s> <p> <o> .\n";
    let dup = "@prefix ex: <http://example.org/> .\n";
    [
        // S10-2: 30 declarations at one place.
        ("undeclared.ttl", undeclared),
        // S10b-1: a context that does not load, or is invalid.
        (
            "remote.jsonld",
            r#"{"@context":"http://127.0.0.1:9/ctx.jsonld","rdfs:label":"x"}"#.into(),
        ),
        (
            "invalid.jsonld",
            r#"{"@context": {"foaf": 5}, "foaf:name": "x"}"#.into(),
        ),
        // One context member a round: 15 rounds (past the round cap, the
        // next run adds the rest).
        (
            "members.jsonld",
            format!("{{\"@context\": {{\"ex\": \"http://example.org/\"}}{context_members}}}\n"),
        ),
        // b2-T3-12: many independent label fixes.
        ("labels.ttl", format!("{rdfs}{labels}")),
        // b2-T3-6: Turtle kept in a file whose name allows RDF/XML.
        ("kind.rdf", unused.into()),
        ("kind.owl", unused.into()),
        (
            "blank.rdf",
            "@prefix a: <http://a/> .\n\n@prefix b: <http://b/> .\n<s> <p> <o> .\n".into(),
        ),
        // Equal fixes that wait a round.
        ("dup.ttl", format!("{dup}{dup}{dup}ex:a ex:b ex:c .\n")),
        (
            "typos.owl",
            format!("{rdfs}<http://x/a> rdfs:labl \"a\" .\n<http://x/b> rdfs:labl \"b\" .\n"),
        ),
        // A1-13, b2-T3-10: SPARQL spelling and prefix fixes.
        (
            "query.rq",
            "PREFIX s: <http://schema.org/>\nSELECT * WHERE { ?x s:nam ?n ; foaf:knows ?y ; rdfs:labl ?l }\n"
                .into(),
        ),
        // b2-T3-1, b2-T3-2, b2-T3-3: JSON-LD and prefixed spelling fixes.
        (
            "keys.jsonld",
            r#"{"@context": {"s": "http://schema.org/"}, "@id": "http://x/a", "s:nam": "a", "s:name": "b", "s:descriptio": "c"}"#.into(),
        ),
        (
            "start.ttl",
            "@prefix ex: <http://schema.org/Per> .\n<http://x/a> a ex:sonn .\n".into(),
        ),
        // A4-13: a label with spaces in JSON-LD.
        (
            "label.jsonld",
            r#"{"@context": {"label": "http://www.w3.org/2000/01/rdf-schema#label"}, "@id": "http://x/a", "label": " x "}"#.into(),
        ),
    ]
    .into_iter()
    .map(|(n, t)| (n.to_string(), t))
    .collect()
}

/// The fixtures "fix all" writes, by path from `test/fixtures`, and the
/// seeds.
fn inputs() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("test/fixtures");
    let mut paths = Vec::new();
    walk(&root, &mut paths);
    paths.sort();
    let mut out: Vec<(String, String)> = paths
        .into_iter()
        .filter_map(|p| {
            let text = fs::read_to_string(&p).ok()?;
            let name = p
                .strip_prefix(&root)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            Some((name, text))
        })
        .collect();
    out.extend(seeds());
    out
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if matches!(
            p.extension().and_then(|x| x.to_str()),
            Some("ttl" | "trig" | "jsonld" | "rq" | "sparql")
        ) {
            out.push(p);
        }
    }
}

fn is_sparql(name: &str) -> bool {
    name.ends_with(".rq") || name.ends_with(".sparql")
}

/// The URI the code-action tests give `name`.
fn uri_of(name: &str) -> String {
    format!("file:///oracle/{}", name.replace(' ', "%20"))
}

/// Convergence: a second "fix all" on the first one's output applies no
/// fix and returns the same text, with safe fixes and with all.
#[test]
fn a_second_fix_all_applies_nothing() {
    let settings = Settings::default();
    for (name, text) in inputs() {
        for unsafe_too in [false, true] {
            let file = BatchFile::named(&name, text.clone(), false);
            let once = batch::fix_all(&[file], &settings, unsafe_too);
            let twice = batch::fix_all(&once.files, &settings, unsafe_too);
            let which = if unsafe_too { "unsafe" } else { "safe" };
            assert_eq!(
                (twice.applied, &twice.files[0].text),
                (0, &once.files[0].text),
                "{name} ({which}): the second run applied fixes"
            );
        }
    }
}

/// A text, its diagnostics and its quick fixes for any of them.
struct Doc {
    name: String,
    text: String,
    k: Knowledge,
}

impl Doc {
    fn new(name: &str, text: &str) -> Doc {
        Doc {
            name: name.into(),
            text: text.into(),
            k: Knowledge::default(),
        }
    }

    fn diagnostics(&self) -> Vec<Diagnostic> {
        let uri = uri_of(&self.name);
        if is_sparql(&self.name) {
            let q = SparqlAnalysis::new(uri, &self.text, Arc::default());
            sparql_features::diagnostics(&q, &self.k, ENC, &Default::default())
        } else {
            let a = Analysis::new(uri, &self.text, Arc::default(), true);
            diagnostics::diagnostics(&a, &self.k, ENC)
        }
    }

    /// The code actions offered for `diags`, with their edits.
    fn actions(&self, diags: Vec<Diagnostic>) -> Vec<CodeAction> {
        let uri = uri_of(&self.name);
        let params = CodeActionParams {
            text_document: TextDocumentIdentifier::new(uri.parse().unwrap()),
            range: Range::default(),
            context: CodeActionContext {
                diagnostics: diags,
                ..Default::default()
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        let actions = if is_sparql(&self.name) {
            let q = SparqlAnalysis::new(uri, &self.text, Arc::default());
            sparql_features::code_actions(&q, &self.k, ENC, &params, true)
        } else {
            let a = Analysis::new(uri, &self.text, Arc::default(), true);
            quickfix::code_actions(&a, &self.k, ENC, &params)
        };
        actions
            .into_iter()
            .filter_map(|c| match c {
                CodeActionOrCommand::CodeAction(c) => Some(c),
                CodeActionOrCommand::Command(_) => None,
            })
            .collect()
    }

    /// The edits of each refactoring offered at the start of an RDF text
    /// (Organise prefixes, Shorten all, Extract prefix), resolved.
    fn refactorings(&self) -> Vec<(String, Vec<TextEdit>)> {
        if is_sparql(&self.name) {
            return Vec::new();
        }
        let uri = uri_of(&self.name);
        let a = Analysis::new(uri.clone(), &self.text, Arc::default(), true);
        let params = CodeActionParams {
            text_document: TextDocumentIdentifier::new(uri.parse().unwrap()),
            range: Range::default(),
            context: Default::default(),
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        refactor::code_actions(&a, ENC, &params, true)
            .into_iter()
            .filter_map(|c| match c {
                CodeActionOrCommand::CodeAction(c) => {
                    Some((c.title.clone(), refactor::edits_of(&a, ENC, &c)))
                }
                CodeActionOrCommand::Command(_) => None,
            })
            .collect()
    }

    /// The syntax the text is read as (none for a query), and its syntax
    /// errors.
    fn reading(&self) -> (Option<Syntax>, usize) {
        if is_sparql(&self.name) {
            let errors = self.diagnostics();
            let errors = errors
                .iter()
                .filter(|d| d.severity == Some(DiagnosticSeverity::ERROR));
            return (None, errors.count());
        }
        let a = Analysis::new(uri_of(&self.name), &self.text, Arc::default(), false);
        (Some(a.parsed.syntax), a.parsed.errors.len())
    }
}

/// The mutations of the stale replay: each gives the text an edit makes
/// before the client asks for the fixes of the diagnostics it has.
fn mutations(text: &str, diags: &[Diagnostic]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    // Delete the token a diagnostic is on, or put another of its length there.
    for d in diags.iter().take(20) {
        let (Some(s), Some(e)) = (offset(text, d.range.start), offset(text, d.range.end)) else {
            continue;
        };
        if s == e || !text.is_char_boundary(s) || !text.is_char_boundary(e) {
            continue;
        }
        let other: String = text[s..e]
            .chars()
            .map(|c| if c.is_alphanumeric() { 'q' } else { c })
            .collect();
        out.push((
            format!("delete {:?}", &text[s..e]),
            format!("{}{}", &text[..s], &text[e..]),
        ));
        out.push((
            format!("{:?} to {other:?}", &text[s..e]),
            format!("{}{other}{}", &text[..s], &text[e..]),
        ));
    }
    // Change a predicate and a JSON-LD key.
    if text.contains("label") {
        out.push(("label to comment".into(), text.replace("label", "comment")));
    }
    // Change the namespace of each declaration and context IRI.
    let moved: String = text
        .split_inclusive('\n')
        .map(|l| {
            let decl = l.trim_start().starts_with("@prefix")
                || l.trim_start().to_ascii_uppercase().starts_with("PREFIX");
            if decl {
                l.replacen("<http", "<http://moved.example/http", 1)
            } else {
                l.replace("\": \"http", "\": \"http://moved.example/http")
            }
        })
        .collect();
    if moved != text {
        out.push(("move the namespaces".into(), moved));
    }
    out
}

/// The byte offset of `p` (UTF-8 columns) in `text`.
fn offset(text: &str, p: Position) -> Option<usize> {
    let start: usize = text
        .split_inclusive('\n')
        .take(p.line as usize)
        .map(str::len)
        .sum();
    let line = text[start..].split('\n').next()?;
    (p.character as usize <= line.len()).then_some(start + p.character as usize)
}

/// The text after `edits` (UTF-8 columns), none overlapping.
fn apply(text: &str, edits: &[TextEdit]) -> String {
    let mut spans: Vec<(usize, usize, &str)> = edits
        .iter()
        .map(|e| {
            let s = offset(text, e.range.start).unwrap();
            (
                s,
                offset(text, e.range.end).unwrap().max(s),
                e.new_text.as_str(),
            )
        })
        .collect();
    spans.sort_by_key(|&(s, e, _)| (s, e));
    let mut out = String::new();
    let mut at = 0;
    for (s, e, t) in spans {
        out.push_str(&text[at..s]);
        out.push_str(t);
        at = e;
    }
    out.push_str(&text[at..]);
    out
}

/// Stale replay: the diagnostics of a text, sent with a code-action request
/// for a mutated text, get only actions that name a diagnostic the mutated
/// text has itself, with the same code, range and data.
#[test]
fn a_fix_needs_a_live_finding() {
    let mut offered = 0;
    for (name, text) in inputs() {
        let before = Doc::new(&name, &text).diagnostics();
        if before.is_empty() {
            continue;
        }
        for (how, mutated) in mutations(&text, &before) {
            let doc = Doc::new(&name, &mutated);
            let live = doc.diagnostics();
            for action in doc.actions(before.clone()) {
                offered += 1;
                for d in action.diagnostics.iter().flatten() {
                    assert!(
                        live.iter()
                            .any(|l| l.code == d.code && l.range == d.range && l.data == d.data),
                        "{name}, {how}: '{}' is offered for {:?} at {:?}, which the text no longer has",
                        action.title,
                        d.code,
                        d.range
                    );
                }
            }
        }
    }
    // The mutations leave many findings in place: their fixes are offered.
    assert!(offered > 100, "{offered} actions offered");
}

/// Each fix offered for a text's own diagnostics, and each refactoring,
/// applied alone, leaves a text read as the same syntax, with no more
/// syntax errors.
#[test]
fn a_fix_keeps_what_the_file_is_read_as() {
    let mut applied = 0;
    for (name, text) in inputs() {
        let doc = Doc::new(&name, &text);
        let (syntax, errors) = doc.reading();
        let uri = uri_of(&name);
        let fixes = doc
            .actions(doc.diagnostics())
            .into_iter()
            .filter_map(|action| {
                let changes = action.edit.as_ref()?.changes.as_ref()?;
                let edits = changes.iter().filter(|(u, _)| u.as_str() == uri);
                Some((
                    action.title.clone(),
                    edits.flat_map(|(_, e)| e.clone()).collect(),
                ))
            });
        let all: Vec<(String, Vec<TextEdit>)> = fixes.chain(doc.refactorings()).collect();
        for (title, edits) in all {
            if edits.is_empty() {
                continue;
            }
            let after = Doc::new(&name, &apply(&text, &edits));
            applied += 1;
            let (now, now_errors) = after.reading();
            assert_eq!(
                now, syntax,
                "{name}: '{title}' changes what the file is read as"
            );
            assert!(
                now_errors <= errors,
                "{name}: '{title}' adds syntax errors ({errors} to {now_errors}):\n{}",
                after.text
            );
        }
    }
    assert!(applied > 100, "{applied} fixes applied");
}
