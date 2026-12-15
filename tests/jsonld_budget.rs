//! The JSON-LD performance budgets (docs/specs/jsonld.md), on a generated
//! 30,000-line document, the one `bench/jsonld-gen.mjs` writes (both read
//! `bench/jsonld-people.tpl`, through `tests/support/jsonld_people.rs`):
//! - open to diagnostics within 3x a Turtle document of the same length;
//! - keystroke to diagnostics under 10 ms, with the contexts cached.
//!
//! The test checks relative budgets only, and does not enforce the 10 ms
//! target: a fixed time means nothing across machines (the x86 CI runners
//! take 17-24 ms for the keystroke). `npm run bench` reports the time.
//!
//! Each step is what the server does for an open document: parse into an
//! [`Analysis`], put it in the [`Knowledge`], compute its diagnostics. The
//! times leave out the LSP transport; `npm run bench` measures end to end.
//!
//! A JSON-LD keystroke parses the whole document again, so it is the work
//! of an open. The test holds it to 1.5x a JSON-LD open (more means the
//! keystroke redoes something an open does not) and, directly, to 3.5x a
//! Turtle open, so the two margins do not multiply. On the x86 CI runners a
//! JSON-LD open, and so a keystroke, is 1.5-2.1x a Turtle open; an arm64
//! Mac has 1.0-1.5x. The parse alone is held to 4x Turtle's
//! (`jsonld::tests::timing_parses_30000_lines_within_4x_of_turtle`).
//!
//! The three times are taken back to back, round after round, and each
//! check is on the median of the rounds' ratios: load on a shared runner,
//! or a thread moved to a slower core, slows the three of a round alike,
//! and a slower path is slower in every round.
//!
//! Timings mean nothing in a debug build, so the test runs in release only:
//!
//!     cargo test --release --test jsonld_budget -- --nocapture
#![cfg(not(debug_assertions))]

// The server's allocator (src/main.rs), so the times are the server's.
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::sync::Arc;
use std::time::{Duration, Instant};
use turtle_lsp::analysis::{Analysis, Encoding};
use turtle_lsp::features::diagnostics::diagnostics;
use turtle_lsp::knowledge::{Knowledge, Source};
use turtle_lsp::syntax::{PrefixMap, Syntax};

const LINES: usize = 30_000;
const ROUNDS: usize = 15;

/// `bench/perf.mjs`'s Turtle document: 6 lines per person.
fn turtle(lines: usize, tag: &str) -> String {
    let n = lines / 6;
    let mut out = String::from(
        "@prefix ex: <http://example.org/> .\n\
         @prefix foaf: <http://xmlns.com/foaf/0.1/> .\n\
         @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
         @prefix schema: <https://schema.org/> .\n",
    );
    for i in 0..n {
        out += &format!(
            "\nex:p{tag}{i} a foaf:Person ;\n    foaf:name \"Person {i}\" ;\n    \
             rdfs:comment \"\"\"A longer\nmulti-line description {i}\"\"\" ;\n    \
             foaf:knows ex:p{tag}{} .\n",
            (i + 1) % n
        );
    }
    out
}

include!("support/jsonld_people.rs");

/// `bench/jsonld-gen.mjs`'s document: the same template, one `@graph` of
/// people under an inline `@context`, 20 lines per person.
fn jsonld(lines: usize, tag: &str) -> String {
    people_jsonld(lines, tag)
}

/// Parse, index and diagnose `text` as the open document `uri`; the number
/// of diagnostics.
fn check(k: &mut Knowledge, uri: &str, text: &str, syntax: Syntax) -> usize {
    let a = Arc::new(Analysis::with_syntax(
        uri.to_string(),
        text,
        Arc::new(PrefixMap::default()),
        true,
        syntax,
    ));
    k.set(uri, Source::Open, a.clone());
    diagnostics(&a, k, Encoding::Utf16).len()
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn median(mut xs: Vec<f64>) -> f64 {
    xs.sort_by(f64::total_cmp);
    xs[xs.len() / 2]
}

/// The time `f` takes.
fn time(f: impl FnOnce()) -> Duration {
    let t = Instant::now();
    f();
    t.elapsed()
}

/// The time to open a new document of `syntax`, with new IRIs in a fresh
/// workspace; the text is made before the clock starts.
fn open(syntax: Syntax, text: &str, uri: &str) -> Duration {
    let mut k = Knowledge::default();
    time(|| {
        check(&mut k, uri, text, syntax);
    })
}

#[test]
fn json_ld_meets_its_budgets_on_a_30000_line_document() {
    let doc = jsonld(LINES, "");
    assert!(
        doc.lines().count() >= LINES,
        "{} lines",
        doc.lines().count()
    );
    assert!(turtle(LINES, "").lines().count() >= LINES);

    // Warm up: the bundled vocabularies load on first use.
    check(
        &mut Knowledge::default(),
        "file:///bench/warm.ttl",
        &turtle(600, "w"),
        Syntax::Turtle,
    );
    check(
        &mut Knowledge::default(),
        "file:///bench/warm.jsonld",
        &jsonld(600, "w"),
        Syntax::JsonLd,
    );

    // Typing in a name, one character per keystroke.
    let uri = "file:///bench/big.jsonld";
    let mut k = Knowledge::default();
    let mut text = doc;
    check(&mut k, uri, &text, Syntax::JsonLd);
    // Per round: Turtle open, JSON-LD open, keystroke.
    let rounds: Vec<[Duration; 3]> = (0..ROUNDS)
        .map(|round| {
            let tag = format!("o{round}_");
            let ttl = turtle(LINES, &tag);
            let json = jsonld(LINES, &tag);
            text = text.replacen(
                &format!("\"Person {round}\""),
                &format!("\"Person {round}x\""),
                1,
            );
            [
                open(
                    Syntax::Turtle,
                    &ttl,
                    &format!("file:///bench/open{round}.ttl"),
                ),
                open(
                    Syntax::JsonLd,
                    &json,
                    &format!("file:///bench/open{round}.jsonld"),
                ),
                time(|| {
                    check(&mut k, uri, &text, Syntax::JsonLd);
                }),
            ]
        })
        .collect();
    let ratio = |a: usize, b: usize| {
        median(
            rounds
                .iter()
                .map(|r| r[a].as_secs_f64() / r[b].as_secs_f64())
                .collect(),
        )
    };
    let best = |i: usize| ms(rounds.iter().map(|r| r[i]).min().unwrap_or_default());
    let (open_ratio, keystroke_ratio, keystroke_turtle) = (ratio(1, 0), ratio(2, 1), ratio(2, 0));

    eprintln!(
        "{ROUNDS} rounds, best: open Turtle {:.1} ms, JSON-LD {:.1} ms, keystroke {:.1} ms (10 ms); \
         medians: JSON-LD open {open_ratio:.2}x Turtle's (budget 3x), \
         keystroke {keystroke_ratio:.2}x a JSON-LD open (budget 1.5x), \
         {keystroke_turtle:.2}x a Turtle open (budget 3.5x)",
        best(0),
        best(1),
        best(2),
    );
    assert!(
        open_ratio <= 3.0,
        "opening JSON-LD took {open_ratio:.2}x Turtle's time, over 3x"
    );
    // A keystroke is 0.9-1.1x an open: 1.5x leaves room for the old analysis
    // it replaces, and a keystroke that does twice an open's work fails.
    assert!(
        keystroke_ratio <= 1.5,
        "a JSON-LD keystroke took {keystroke_ratio:.2}x a JSON-LD open's time, over 1.5x"
    );
    assert!(
        keystroke_turtle <= 3.5,
        "a JSON-LD keystroke took {keystroke_turtle:.2}x a Turtle open's time, over 3.5x"
    );
}
