//! Randomized robustness test ("fuzzing" on stable Rust).
//!
//! Takes real Turtle, TriG, N-Triples and N-Quads files (SHACL shapes with
//! embedded SPARQL among them), JSON-LD, RDF/XML, OWL Functional and OWL/XML
//! documents and SPARQL queries and updates, mutates them thousands of times (cuts, unbalanced brackets, stray
//! quotes, multi-byte characters, CRLF and lone CR, truncation, repeated
//! brackets, huge tokens) and runs the parser and every editor feature on each
//! result at random positions in both position encodings. Any panic, and any
//! span outside the text, fails the test. An edit mode sends the same
//! mutations, and the hazards of the incremental parse, as LSP changes to the
//! previous text, and checks the edited document against a fresh open
//! (`turtle_lsp::oracle`). Deterministic: the corpus is read in
//! sorted order, the seed is fixed, and CHAOS_SEED / CHAOS_ITERS override it;
//! CHAOS_ONLY=<i> runs iteration i alone.
//!
//! A failure's input is saved under `CARGO_TARGET_TMPDIR` (CI discards the
//! system temp directory) and its start is in the panic message. An iteration
//! that runs past its budget is reported the same way by a watchdog, which
//! then exits the process.
//!
//! The mutations rarely build a 10,000-level nest or a megabyte token, so
//! the `pathological_*` tests write those down (for OWL/XML also entity
//! ladders, long values and bases, annotated n-ary axioms), each on a 2 MiB
//! thread, the smallest stack a host gives its threads.

use lsp_types::{
    CodeActionOrCommand, CodeActionParams, CompletionItem, CompletionItemKind, CompletionParams,
    CompletionResponse, Position, Range, TextDocumentContentChangeEvent, TextDocumentIdentifier,
    TextDocumentPositionParams, TextEdit, WorkspaceEdit,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use turtle_lsp::analysis::{Analysis, Encoding, ParsePath, SparqlAnalysis};
use turtle_lsp::batch;
use turtle_lsp::features::hierarchy;
use turtle_lsp::features::{
    completion, diagnostics, format, hover, inlay, navigation, quickfix, refactor, semantic,
    symbols,
};
use turtle_lsp::imports;
use turtle_lsp::jsonld;
use turtle_lsp::knowledge::{Knowledge, Source};
use turtle_lsp::oracle::{self, Batch};
use turtle_lsp::settings::{InlayLabels, Settings};
use turtle_lsp::sparql::{self, Document, Level, features as sparql_features, lexer::TokenKind};
use turtle_lsp::syntax::lexer::Kind;
use turtle_lsp::syntax::{
    Form, GraphName, Iri, Node, Parsed, PrefixMap, Severity, Syntax, parse, parse_with_base,
};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545F4914F6CDD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }
    /// The generator of iteration `i` of a run seeded `seed`: each iteration
    /// gets its own, so a shard starts anywhere in the range. The state goes
    /// through splitmix64, as neighbouring seeds give xorshift similar first
    /// outputs, and is never 0, where xorshift stays.
    fn at(seed: u64, i: usize) -> Rng {
        let mut z = seed.wrapping_add((i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        Rng((z ^ (z >> 31)) | 1)
    }
}

/// Each mutation loop runs as this many tests, which the harness runs in
/// parallel: at CHAOS_ITERS=30000 one unsplit loop set the time of the step.
const SHARDS: usize = 4;

/// The iterations shard `k` (0-based) runs: `k`/`SHARDS` of the way through
/// `0..iters` up to the start of the next shard, so the shards cover the range
/// once with no gap and no overlap.
fn shard(iters: usize, k: usize) -> std::ops::Range<usize> {
    iters * k / SHARDS..iters * (k + 1) / SHARDS
}

/// The iterations shard `k` runs: its range, or only `CHAOS_ONLY` when that
/// is set (nothing when another shard owns it).
fn iterations(iters: usize, k: usize) -> std::ops::Range<usize> {
    let all = shard(iters, k);
    match std::env::var("CHAOS_ONLY")
        .ok()
        .and_then(|s| s.parse().ok())
    {
        Some(i) if all.contains(&i) => i..i + 1,
        Some(_) => 0..0,
        None => all,
    }
}

/// How long one iteration may run before the watchdog fails the run;
/// `CHAOS_ITERATION_BUDGET_MS` overrides it. The slowest iteration over the
/// acceptance runs (5 x 200,000 per format, 2026-10-24, load about 3 on an
/// M-series Mac) took 2.77 s; the budget is about ten times that.
const ITERATION_BUDGET: Duration = Duration::from_secs(30);

/// The iteration a shard is running: its number, start, input and the
/// extension its input is saved under.
type Running = Option<(usize, Instant, Arc<str>, &'static str)>;

/// A shard's watchdog: a thread that wakes every second and, when the
/// iteration in the slot has run past the budget, reports it and exits the
/// process (a hang would otherwise end in a timeout that names no input).
/// Dropped, it prints the shard's five slowest iterations, how many XML
/// completion items the shard applied ([`XML_CHECKED`]), and how many
/// renames it tried ([`RENAMES_CHECKED`]).
struct Watchdog {
    slot: Arc<Mutex<Running>>,
    slowest: Vec<(Duration, usize)>,
    kind: &'static str,
}

impl Watchdog {
    fn new(kind: &'static str, seed: u64, iters: usize) -> Watchdog {
        let budget = Duration::from_millis(env_or(
            "CHAOS_ITERATION_BUDGET_MS",
            ITERATION_BUDGET.as_millis() as u64,
        ));
        XML_CHECKED.take();
        RENAMES_CHECKED.take();
        let slot: Arc<Mutex<Running>> = Arc::default();
        let weak = Arc::downgrade(&slot);
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let Some(slot) = weak.upgrade() else { return };
                let running = slot.lock().unwrap();
                let Some((i, started, text, ext)) = &*running else {
                    continue;
                };
                if started.elapsed() > budget {
                    let why = format!(
                        "still running after {:?} (budget {budget:?})",
                        started.elapsed()
                    );
                    let report = failure_report(kind, seed, iters, *i, ext, text, &why);
                    // libtest captures `eprintln!` from this thread too, and the exit drops it.
                    let _ = std::io::stderr()
                        .lock()
                        .write_all(format!("{report}\n").as_bytes());
                    std::process::exit(101);
                }
            }
        });
        Watchdog {
            slot,
            slowest: Vec::new(),
            kind,
        }
    }

    /// Iteration `i` starts on `text`.
    fn start(&mut self, i: usize, text: &str, ext: &'static str) {
        let next = Some((i, Instant::now(), text.into(), ext));
        let last = std::mem::replace(&mut *self.slot.lock().unwrap(), next);
        self.time(last);
    }

    fn time(&mut self, last: Running) {
        if let Some((i, started, _, _)) = last {
            self.slowest.push((started.elapsed(), i));
            self.slowest.sort_by(|a, b| b.cmp(a));
            self.slowest.truncate(5);
        }
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        let last = self.slot.lock().unwrap().take();
        self.time(last);
        let slowest: Vec<String> = self
            .slowest
            .iter()
            .map(|(took, i)| format!("{i} ({took:.2?})"))
            .collect();
        // Past libtest's capture, so a passing run's log has them too.
        let mut line = format!("{} slowest iterations: {}\n", self.kind, slowest.join(", "));
        let [values, names, declarations] = XML_CHECKED.take();
        if values + names + declarations > 0 {
            line += &format!(
                "{} completions applied: {values} values, {names} element names, {declarations} declarations\n",
                self.kind
            );
        }
        let [tried, edited, refused] = RENAMES_CHECKED.take();
        if tried > 0 {
            line += &format!(
                "{} renames: {tried} tried, {edited} with edits checked, {refused} refused\n",
                self.kind
            );
        }
        let _ = std::io::stderr().lock().write_all(line.as_bytes());
    }
}

/// The first line where `before` and `after` differ, with two lines of
/// context on each side, quoted so a `\r` shows.
fn first_difference(before: &str, after: &str) -> String {
    let (b, a): (Vec<&str>, Vec<&str>) =
        (before.split('\n').collect(), after.split('\n').collect());
    let n = b.iter().zip(&a).take_while(|(x, y)| x == y).count();
    let from = n.saturating_sub(2);
    let mut out = format!("first difference at line {}:", n + 1);
    for (sign, lines) in [("-", &b), ("+", &a)] {
        for l in lines.iter().skip(from).take(n - from + 3) {
            let l: String = l.chars().take(200).collect();
            out += &format!("\n  {sign} {l:?}");
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Token checks: what an edit may do to the tokens of a text.

/// A token: its kind (the lexer's enum as a number) and its byte range.
type Tok = (u8, usize, usize);

/// The lexer a token check reads a text with. TriG is Turtle's, with
/// graph blocks.
#[derive(Clone, Copy, PartialEq)]
enum Lexer {
    Turtle,
    TriG,
    Sparql,
    Json,
}

impl Lexer {
    fn of(syntax: Syntax) -> Lexer {
        match syntax {
            Syntax::JsonLd => Lexer::Json,
            Syntax::TriG => Lexer::TriG,
            _ => Lexer::Turtle,
        }
    }

    fn tokens(self, text: &str) -> Vec<Tok> {
        match self {
            Lexer::Turtle | Lexer::TriG => turtle_lsp::syntax::lexer::tokenize(text)
                .iter()
                .map(|t| (t.kind as u8, t.start as usize, t.end as usize))
                .collect(),
            Lexer::Sparql => sparql::lexer::tokenize(text)
                .iter()
                .map(|t| (t.kind as u8, t.span.start as usize, t.span.end as usize))
                .collect(),
            Lexer::Json => jsonld::json::tokens(text)
                .iter()
                .map(|t| (t.kind as u8, t.span.start as usize, t.span.end as usize))
                .collect(),
        }
    }

    fn comment(self, kind: u8) -> bool {
        kind == match self {
            Lexer::Turtle | Lexer::TriG => Kind::Comment as u8,
            Lexer::Sparql => TokenKind::Comment as u8,
            Lexer::Json => jsonld::json::TokenKind::Comment as u8,
        }
    }

    fn string(self, kind: u8) -> bool {
        kind == match self {
            Lexer::Turtle | Lexer::TriG => Kind::String as u8,
            Lexer::Sparql => TokenKind::String as u8,
            Lexer::Json => jsonld::json::TokenKind::String as u8,
        }
    }

    /// An IRI or a prefixed name.
    fn term(self, kind: u8) -> bool {
        match self {
            Lexer::Turtle | Lexer::TriG => kind == Kind::Iri as u8 || kind == Kind::PName as u8,
            Lexer::Sparql => kind == TokenKind::Iri as u8 || kind == TokenKind::PName as u8,
            Lexer::Json => false,
        }
    }

    /// Whether `t` starts a directive: `@prefix`, `PREFIX`, `@base`, `BASE`,
    /// `@version`, `VERSION`.
    fn directive(self, text: &str, t: Tok) -> bool {
        match self {
            Lexer::Turtle | Lexer::TriG => [
                Kind::PrefixDirective,
                Kind::BaseDirective,
                Kind::VersionDirective,
                Kind::SparqlPrefix,
                Kind::SparqlBase,
                Kind::SparqlVersion,
            ]
            .iter()
            .any(|k| *k as u8 == t.0),
            Lexer::Sparql => {
                t.0 == TokenKind::Keyword as u8
                    && ["PREFIX", "BASE", "VERSION"]
                        .iter()
                        .any(|k| text[t.1..t.2].eq_ignore_ascii_case(k))
            }
            Lexer::Json => false,
        }
    }
}

/// A text and its tokens: what the edits to it are checked against.
struct Lexed<'t> {
    text: &'t str,
    lex: Lexer,
    toks: Vec<Tok>,
    /// The spans of its TriG graph blocks, as the parser reads them.
    graphs: Vec<(usize, usize)>,
    /// What [`Lexed::splice`] said of each edit set: completions offer the
    /// same imports at every position, and a SPARQL check lexes the whole text.
    spliced: RefCell<HashMap<Spliced, Result<String, String>>>,
}

/// An edit set as [`Lexed::splice`] takes it, and its `keep`.
type Spliced = (Vec<(usize, usize, String)>, bool);

impl<'t> Lexed<'t> {
    /// Whether the string token `t` has no closing delimiter, as the
    /// product's lexer reads it (a Turtle or TriG text only).
    fn open_string(&self, t: &Tok) -> bool {
        matches!(self.lex, Lexer::Turtle | Lexer::TriG)
            && turtle_lsp::syntax::lexer::tokenize(&self.text[t.1..t.2])
                .first()
                .is_some_and(|t| t.is_open_string())
    }

    fn new(text: &'t str, lex: Lexer) -> Lexed<'t> {
        Lexed {
            text,
            lex,
            toks: lex.tokens(text),
            graphs: Vec::new(),
            spliced: RefCell::default(),
        }
    }

    /// Whether `toks[j]` ends a document-level directive or statement: a
    /// `.`, a TriG graph block's `}` or the last token of a `PREFIX`, `BASE`
    /// or `VERSION` line (or of an `@prefix` line without its `.`, which the
    /// parser takes as one) outside every graph block, or a SPARQL update's
    /// `;` outside every group. (A SPARQL `PREFIX` line inside braces is
    /// misplaced, but what follows it is still the end of the prologue.)
    fn ends_statement(&self, j: usize) -> bool {
        let (text, lex) = (self.text, self.lex);
        let word = |t: &Tok| &text[t.1..t.2];
        let mut back = self.toks[..=j].iter().rev().filter(|t| !lex.comment(t.0));
        let (t, b1, b2) = (self.toks[j], back.nth(1), back.next());
        let is = |b: Option<&Tok>, keyword: &str| {
            b.is_some_and(|b| {
                lex.directive(text, *b)
                    && word(b)
                        .trim_start_matches('@')
                        .eq_ignore_ascii_case(keyword)
            })
        };
        let directive = is(b2, "PREFIX") || is(b1, "BASE") || is(b1, "VERSION");
        match lex {
            Lexer::Turtle => directive || word(&t) == ".",
            Lexer::TriG => {
                let in_graph = self.graphs.iter().any(|g| g.0 <= t.1 && t.2 < g.1);
                !in_graph && (directive || matches!(word(&t), "." | "}"))
            }
            Lexer::Sparql => {
                let depth = self.toks[..=j].iter().fold(0usize, |d, t| match word(t) {
                    "{" => d + 1,
                    "}" => d.saturating_sub(1),
                    _ => d,
                });
                directive || depth == 0 && word(&t) == ";"
            }
            Lexer::Json => false,
        }
    }

    /// [`Lexed::splice`] for LSP edits, their positions read with `offset`;
    /// the edited text only when `keep`.
    fn edit(
        &self,
        edits: &[TextEdit],
        offset: impl Fn(Position) -> Option<u32>,
        keep: bool,
    ) -> Result<String, String> {
        let mut spans = Vec::with_capacity(edits.len());
        for e in edits {
            match (offset(e.range.start), offset(e.range.end)) {
                (Some(s), Some(t)) if s <= t => {
                    spans.push((s as usize, t as usize, e.new_text.as_str()))
                }
                _ => return Err(format!("has an edit outside the text: {e:?}")),
            }
        }
        self.splice(spans, keep)
            .map_err(|m| format!("{m}\n  edits: {edits:?}"))
    }

    /// The text with `edits` (byte ranges and their new texts) applied, if
    /// it lexes to the old tokens with those each edit replaces swapped for
    /// its new text's, lexed alone. An edit that cuts into tokens (the local
    /// name of `<http://e/a>`, the inside of a JSON string or of an embedded
    /// query) is widened to them, and their new text must lex to tokens of
    /// the same kinds; one that adds a directive may not, nor write one its
    /// old text did not hold into the token it joins. A directive an
    /// edit adds must follow a document-level statement or directive, or
    /// only comments. Else what is wrong, with the token and its offset.
    fn splice(&self, edits: Vec<(usize, usize, &str)>, keep: bool) -> Result<String, String> {
        let key = (
            edits.iter().map(|&(s, e, n)| (s, e, n.into())).collect(),
            keep,
        );
        if let Some(r) = self.spliced.borrow().get(&key) {
            return r.clone();
        }
        let r = self.splice_anew(edits, keep);
        self.spliced.borrow_mut().insert(key, r.clone());
        r
    }

    /// [`Lexed::splice`], not looked up.
    fn splice_anew(
        &self,
        mut edits: Vec<(usize, usize, &str)>,
        keep: bool,
    ) -> Result<String, String> {
        let (text, lex, toks) = (self.text, self.lex, &self.toks);
        let shown = |s: &str| format!("{:?}", s.chars().take(80).collect::<String>());
        edits.sort_by_key(|e| (e.0, e.1));
        if let Some(w) = edits.windows(2).find(|w| w[0].1 > w[1].0) {
            return Err(format!("has overlapping edits {:?} and {:?}", w[0], w[1]));
        }
        // The token `at` falls strictly inside.
        let inside = |at: usize| {
            toks.get(toks.partition_point(|t| t.2 <= at))
                .filter(|t| t.1 < at)
        };
        // (start, end, edits) of each stretch of the old text an edit set
        // replaces: an edit, widened to the tokens it cuts into.
        let mut regions: Vec<(usize, usize, std::ops::Range<usize>)> = Vec::new();
        for (i, &(s, e, new)) in edits.iter().enumerate() {
            let (mut rs, mut re) = (s, e);
            for t in inside(s).into_iter().chain(inside(e)) {
                (rs, re) = (rs.min(t.1), re.max(t.2));
            }
            // An insertion that fuses with a token it touches is what is left
            // of a rewrite of that token once the text both share is trimmed
            // (`sh:pat` to `sh:path` inserts `h`): it is part of that token.
            if s == e {
                let alone = lex.tokens(new).len();
                let edge = &toks[toks.partition_point(|t| t.2 < s)..];
                for t in edge.iter().take_while(|t| t.1 <= s) {
                    let joined = match (t.2 == s, t.1 == s) {
                        (true, _) => format!("{}{new}", &text[t.1..t.2]),
                        (_, true) => format!("{new}{}", &text[t.1..t.2]),
                        _ => continue,
                    };
                    if lex.tokens(&joined).len() == alone {
                        (rs, re) = (rs.min(t.1), re.max(t.2));
                    }
                }
            }
            match regions.last_mut() {
                Some(r) if rs < r.1 => {
                    r.1 = r.1.max(re);
                    r.2.end = i + 1;
                }
                _ => regions.push((rs, re, i..i + 1)),
            }
        }
        let (Some(first), Some(last)) = (regions.first(), regions.last()) else {
            return Ok(text.to_string());
        };
        // What is lexed again: from two old tokens before the edits to two
        // after them and the tokens that touch those (the Turtle and JSON
        // lexers look ahead, and not past a space: `@prefix0` is a language
        // tag and `0`), or the whole of a SPARQL query, whose lexer reads a
        // `<` by the tokens before it. The Turtle lexer reads a directive
        // word by the two tokens before it that are no comments (after a
        // string it is a tag, unless `VERSION` names the string): the window
        // starts at a `.` (or the text's start), after which a word is read
        // alone, as the whole text reads it.
        let (w0, w1) = if lex == Lexer::Sparql {
            (0, text.len())
        } else {
            let before = toks.partition_point(|t| t.2 <= first.0);
            let mut end = toks.partition_point(|t| t.1 < last.1) + 1;
            while toks.get(end + 1).is_some_and(|n| n.1 == toks[end].2) {
                end += 1;
            }
            let mut start = before.checked_sub(2);
            if let Some(i) = &mut start
                && matches!(lex, Lexer::Turtle | Lexer::TriG)
            {
                while *i > 0 && toks[*i].0 != Kind::Dot as u8 {
                    *i -= 1;
                }
            }
            let w0 = start.map_or(0, |i| toks[i].1);
            (w0, toks.get(end).map_or(text.len(), |t| t.2))
        };
        // The window's new text; offsets below are into it.
        let mut after = String::new();
        let mut want: Vec<Tok> = Vec::new();
        let (mut at, mut next) = (w0, toks.partition_point(|t| t.1 < w0));
        regions.push((w1, w1, edits.len()..edits.len()));
        for (rs, re, range) in regions {
            let base = after.len();
            while next < toks.len() && toks[next].2 <= rs {
                let t = toks[next];
                want.push((t.0, t.1 + base - at, t.2 + base - at));
                next += 1;
            }
            after += &text[at..rs];
            if range.is_empty() {
                break;
            }
            let mut region = String::new();
            let mut from = rs;
            for &(s, e, new) in &edits[range.clone()] {
                region += &text[from..s];
                region += new;
                from = e;
            }
            region += &text[from..re];
            let new = lex.tokens(&region);
            let old = &toks[next..next + toks[next..].partition_point(|t| t.1 < re)];
            let widened = rs < edits[range.start].0 || re > edits[range.end - 1].1;
            let like = |a: &Tok, b: &Tok| a.0 == b.0 || lex.term(a.0) && lex.term(b.0);
            let directives =
                |ts: &[Tok], src: &str| ts.iter().filter(|t| lex.directive(src, **t)).count();
            let adds = directives(&new, &region) > directives(old, text);
            // A directive written into a token it then joins (a string) is
            // seen in the edit's own text: a keyword and an IRI (`base` in
            // `http://e/base/x` or `prefix` in `sh:prefix` is none), from the
            // keyword to the IRI's end. The edit writes one when its new text
            // holds one the text it replaces, lexed alone too, did not (a
            // trim of a string that holds `@prefix q: <http://q/>` writes
            // none); an insertion replaces no text.
            fn directives_in(lex: Lexer, src: &str) -> Vec<&str> {
                let ts = lex.tokens(src);
                let iri = |k: usize| ts.get(k).filter(|t| src[t.1..].starts_with('<'));
                (0..ts.len())
                    .filter(|&j| lex.directive(src, ts[j]))
                    .filter_map(|j| iri(j + 1).or(iri(j + 2)).map(|i| &src[ts[j].1..i.2]))
                    .collect()
            }
            let written = edits[range.clone()].iter().any(|&(s, e, new)| {
                let mut had = directives_in(lex, &text[s..e]);
                directives_in(lex, new).into_iter().any(|d| {
                    let i = had.iter().position(|h| *h == d);
                    i.map(|i| had.swap_remove(i)).is_none()
                })
            });
            if widened
                && (adds
                    || written
                    || new.len() != old.len()
                    || !new.iter().zip(old).all(|(a, b)| like(a, b)))
            {
                return Err(format!(
                    "cuts into {} at byte {rs}, which becomes {}",
                    shown(&text[rs..re]),
                    shown(&region)
                ));
            }
            let code = toks[..next].iter().rposition(|t| !lex.comment(t.0));
            if adds
                && let Some(j) = code
                && !self.ends_statement(j)
            {
                let p = toks[j];
                return Err(format!(
                    "adds a directive at byte {rs}, after {} at byte {}, which ends no document-level statement or directive",
                    shown(&text[p.1..p.2]),
                    p.1
                ));
            }
            let base = after.len();
            want.extend(new.iter().map(|t| (t.0, t.1 + base, t.2 + base)));
            after += &region;
            next += old.len();
            at = re;
        }
        let got = lex.tokens(&after);
        let whole = || format!("{}{after}{}", &text[..w0], &text[w1..]);
        if let Some(i) = (0..got.len().max(want.len())).find(|&i| got.get(i) != want.get(i)) {
            let token = |t: Option<&Tok>| {
                t.map_or("the end".into(), |t| {
                    format!(
                        "{} (kind {}) at byte {}",
                        shown(&after[t.1..t.2]),
                        t.0,
                        t.1 + w0
                    )
                })
            };
            return Err(format!(
                "makes {} what {} was: {}",
                token(got.get(i)),
                token(want.get(i)),
                first_difference(text, &whole())
            ));
        }
        Ok(if keep { whole() } else { String::new() })
    }
}

/// The external prefixes one iteration in eight is analysed with, as a
/// project's prefixes file or the `turtle.prefixes` setting supplies them.
fn common_prefixes() -> PrefixMap {
    [
        ("rdf", "http://www.w3.org/1999/02/22-rdf-syntax-ns#"),
        ("rdfs", "http://www.w3.org/2000/01/rdf-schema#"),
        ("xsd", "http://www.w3.org/2001/XMLSchema#"),
        ("owl", "http://www.w3.org/2002/07/owl#"),
        ("sh", "http://www.w3.org/ns/shacl#"),
        ("ex", "http://example.org/"),
    ]
    .into_iter()
    .map(|(p, ns)| (p.to_string(), ns.to_string()))
    .collect()
}

/// New names for renames: empty, a local name that reads as a number's
/// exponent, ones ending in a digit, a word.
const RENAMES: [&str; 5] = ["", "e1", "e5", "x1", "renamed"];

/// The edits of `edit` to `uri`.
fn edits_to(edit: Option<&WorkspaceEdit>, uri: &str) -> Vec<TextEdit> {
    edit.and_then(|e| e.changes.as_ref())
        .into_iter()
        .flatten()
        .filter(|(u, _)| u.as_str() == uri)
        .flat_map(|(_, e)| e.iter().cloned())
        .collect()
}

/// The `additional_text_edits` of completion `items` (a prefix declared on
/// the way), each set once, keep the tokens. A completion at `at` inside a
/// string (an embedded query) edits that string; the SPARQL shard checks
/// those against the query's own tokens.
fn imports_keep_the_tokens(
    lexed: &Lexed,
    items: &[CompletionItem],
    offset: impl Fn(Position) -> Option<u32>,
    at: Position,
) {
    // The byte the product completes at: a position past a line's content
    // resolves to before its line break.
    let Some(at) = offset(at) else { return };
    let at = at as usize;
    let toks = &lexed.toks;
    // A string not yet closed holds its end too.
    let string = toks
        .get(toks.partition_point(|t| t.2 < at))
        .filter(|t| t.1 < at && lexed.lex.string(t.0) && (at < t.2 || lexed.open_string(t)));
    let mut seen: Vec<&Vec<TextEdit>> = Vec::new();
    for item in items {
        let Some(edits) = &item.additional_text_edits else {
            continue;
        };
        if seen.contains(&edits) {
            continue;
        }
        seen.push(edits);
        let within = |t: &Tok| {
            edits.iter().all(|e| {
                offset(e.range.start).is_some_and(|s| t.1 < s as usize && (s as usize) < t.2)
            })
        };
        if string.is_some_and(within) {
            continue;
        }
        if let Err(m) = lexed.edit(edits, &offset, false) {
            panic!("completion '{}' {m}", item.label);
        }
    }
}

/// The `additional_text_edits` of completion `items` in an OWL Functional
/// document `text` (a prefix declared on the way), each set once: one
/// insertion of one line, `Prefix(name:=<namespace>)`, after which the
/// document declares that prefix and every one it declared, with no error it
/// did not have (one fewer, `Undeclared prefix`, where it used the name).
fn functional_imports_declare(text: &str, a: &Analysis, items: &[CompletionItem], enc: Encoding) {
    let mut seen: Vec<&Vec<TextEdit>> = Vec::new();
    for item in items {
        let Some(edits) = &item.additional_text_edits else {
            continue;
        };
        if seen.contains(&edits) {
            continue;
        }
        seen.push(edits);
        let label = &item.label;
        let [e] = &edits[..] else {
            panic!("completion '{label}' adds {edits:?}");
        };
        let Some(at) = a
            .offset(enc, e.range.start)
            .filter(|_| e.range.start == e.range.end)
        else {
            panic!("completion '{label}' adds no insertion: {e:?}");
        };
        let line = e.new_text.trim_matches(['\r', '\n']);
        let declared = line
            .strip_prefix("Prefix(")
            .and_then(|r| r.strip_suffix(">)"))
            .and_then(|r| r.split_once(":=<"));
        let Some((name, ns)) = declared.filter(|_| !line.contains(['\r', '\n'])) else {
            panic!("completion '{label}' adds {:?}", e.new_text);
        };
        let at = at as usize;
        let after = format!("{}{}{}", &text[..at], e.new_text, &text[at..]);
        let re = Analysis::with_syntax(
            doc_uri(Syntax::OwlFunctional).into(),
            &after,
            Arc::default(),
            false,
            Syntax::OwlFunctional,
        );
        let why = |m: &str| {
            format!(
                "completion '{label}' adds {:?} at byte {at}: {m}",
                e.new_text
            )
        };
        let declares = |name: &str, ns: &str| {
            re.parsed
                .prefixes
                .iter()
                .any(|q| q.name == name && q.iri.as_str() == ns)
        };
        assert!(declares(name, ns), "{}", why("the prefix is not declared"));
        for p in &a.parsed.prefixes {
            let kept = declares(&p.name, p.iri.as_str());
            assert!(
                kept,
                "{}",
                why(&format!("'{}:' is declared no more", p.name))
            );
        }
        let mut before: Vec<&str> = a.parsed.errors.iter().map(|e| e.message()).collect();
        for err in &re.parsed.errors {
            match before.iter().position(|m| *m == err.message()) {
                Some(i) => {
                    before.swap_remove(i);
                }
                None => panic!("{}", why(&format!("a new error: {:?}", err.message()))),
            }
        }
    }
}

thread_local! {
    /// The XML completion items [`xml_completions_keep_the_parse`] applied
    /// on this thread (a shard): values, element names, and declarations.
    /// The shard's watchdog prints them, so a run shows the check ran.
    static XML_CHECKED: std::cell::Cell<[usize; 3]> = const { std::cell::Cell::new([0; 3]) };
}

/// Counts an item of class `k` in [`XML_CHECKED`].
fn checked(k: usize) {
    XML_CHECKED.with(|c| {
        let mut n = c.get();
        n[k] += 1;
        c.set(n);
    });
}

/// The RDF/XML error for a `parseType="Triple"` element with no triple.
const TRIPLE_HOLDS_ONE: &str = "rdf:parseType=\"Triple\" holds exactly one triple";

/// Completion `items` in an RDF/XML or OWL/XML document `text` (document
/// `a`), accepted: an item's text edit and its `additional_text_edits` do
/// not overlap, and applied together give a document with no more errors
/// (severity error) than before. Not the same errors: where the document
/// used a prefix undeclared, its elements now read otherwise, and the errors
/// are capped. A declaration added on the way is checked alone too
/// ([`xml_declares`]). Two kinds of new errors are allowed: the one of
/// `Triple` on an `rdf:parseType` with no node yet, and errors after the
/// edit when it removes an error in the text it replaces, because the
/// reader stops an element at its first error. Errors that the declaration
/// uncovers are the declaration's, not the item's.
///
/// An element name accepted without snippets (the public `complete` takes
/// none) on an incomplete or bare `<` start tag leaves the start tag open
/// while the user types on (`<` becomes `<Class`, one error more): such an
/// item's declaration is checked against the document with the name written
/// instead, and one with no declaration is skipped. When the original start
/// tag was already complete (had a name and closed with `>`), the edited
/// document is reparsed and checked against the original parse. A parse per
/// item would be up to 200 per completion: the items checked are the first
/// to add each declaration, and of the others the first, the middle and the
/// last.
fn xml_completions_keep_the_parse(
    syntax: Syntax,
    text: &str,
    a: &Analysis,
    items: &[CompletionItem],
    enc: Encoding,
) {
    let read = |t: &str| {
        let uri = doc_uri(syntax).into();
        Analysis::with_syntax(uri, t, a.external.clone(), false, syntax).parsed
    };
    let errors = |p: &Parsed| -> Vec<String> {
        let errors = p.errors.iter().filter(|e| e.severity == Severity::Error);
        errors.map(|e| e.message().to_string()).collect()
    };
    let before = errors(&a.parsed);
    let mut seen: Vec<&Vec<TextEdit>> = Vec::new();
    let last = items.len().saturating_sub(1);
    for (i, item) in items.iter().enumerate() {
        let label = &item.label;
        let added = item.additional_text_edits.as_ref();
        let first = added.is_some_and(|edits| !seen.contains(&edits));
        if !first && ![0, last / 2, last].contains(&i) {
            continue;
        }
        if let Some(edits) = added.filter(|_| first) {
            seen.push(edits);
            xml_declares(syntax, text, a, enc, label, edits);
        }
        let main = match &item.text_edit {
            Some(lsp_types::CompletionTextEdit::Edit(e)) => e.clone(),
            Some(lsp_types::CompletionTextEdit::InsertAndReplace(e)) => {
                TextEdit::new(e.replace, e.new_text.clone())
            }
            None => panic!("completion '{label}' has no text edit"),
        };
        // An element name follows the `<` of its start tag; a value, a quote
        // or the `>` of an `IRI` or `AbbreviatedIRI` element.
        let span = a
            .offset(enc, main.range.start)
            .zip(a.offset(enc, main.range.end));
        let name = span.is_some_and(|(s, _)| text[..s as usize].ends_with('<'));
        let end_tag = span.is_some_and(|(s, _)| text[..s as usize].ends_with("</"));
        let complete =
            name && span.is_some_and(|(s, e)| complete_start_tag(text, s as usize, e as usize));
        // An attribute-name edit without snippets writes `attr=""`: it is
        // checked with a value written in, as the user goes on to type one.
        let mut main = main;
        let attribute = item.kind == Some(lsp_types::CompletionItemKind::FIELD);
        if attribute {
            main.new_text = with_value(&main.new_text);
        }
        // In a tag still being typed (a `<` or the end of the text cuts it),
        // what follows is not its content yet (ticket 04): both sides are
        // read with the tag closed empty where it is cut.
        let close = span
            .map(|(_, e)| e as usize)
            .filter(|&e| attribute && !complete_start_tag(text, 0, e))
            .map(|e| {
                let cut = text[e..].find('<').map_or(text.len(), |i| e + i);
                let at = a.position(enc, cut as u32);
                // A `<` in a quoted value ends the value too, as the reader
                // takes it: the quote is closed first, or the `/>` would be
                // part of the value.
                let tag = text[..e].rfind('<').unwrap_or(0);
                let close = format!("{}/>", open_quote(&text[tag..cut]).unwrap_or_default());
                TextEdit::new(lsp_types::Range::new(at, at), close)
            });
        let mut edits = vec![main.clone()];
        edits.extend(added.into_iter().flatten().cloned());
        edits.extend(close.clone());
        let after = applied(a, text, enc, &edits)
            .unwrap_or_else(|m| panic!("completion '{label}' {m}: {edits:?}"));
        // Fixing a broken closing tag in an already-broken document can let
        // the reader resume past the unclosed element and report pre-existing
        // errors further down the file; still reparse to assert no panic, and
        // enforce 0 errors when `before` was error-free.
        if end_tag && !before.is_empty() {
            let _ = read(&after);
            continue;
        }
        let (was, original) = match (name, complete, added) {
            _ if close.is_some() => {
                let closed = applied(a, text, enc, close.as_slice()).unwrap();
                (errors(&read(&closed)), false)
            }
            (false, _, _) | (true, true, _) => (before.clone(), true),
            (true, false, None) => continue,
            (true, false, Some(_)) => (
                errors(&read(&applied(a, text, enc, &[main]).unwrap())),
                false,
            ),
        };
        checked(usize::from(name));
        let parsed = read(&after);
        let now = errors(&parsed);
        // Where the tag is cut is the check's own guess, from a scan that
        // can read a quote otherwise than the reader does (chaos, seed
        // 50269738476, RDF/XML iteration 164410: the `/>` went inside an
        // open value). The item's own edits giving the text as it is no
        // error it did not have are enough.
        if now.len() > was.len() && close.is_some() {
            let own = applied(a, text, enc, &edits[..edits.len() - 1]).unwrap();
            if none_new(&before, &errors(&read(&own))) {
                continue;
            }
        }
        // What the declaration alone uncovers is checked above
        // ([`xml_declares`]): the item's own edit is held against the
        // document with that declaration, error by error.
        let mut worse = now.len() > was.len();
        let mut was = was;
        if worse
            && original
            && let Some(edits) = added
        {
            was = errors(&read(&applied(a, text, enc, edits).unwrap()));
            worse = !none_new(&was, &now);
        }
        if worse {
            // The difference: the lists are long.
            let mut gone = was.clone();
            let mut new = Vec::new();
            for e in parsed
                .errors
                .iter()
                .filter(|e| e.severity == Severity::Error)
            {
                match gone.iter().position(|g| g == e.message()) {
                    Some(i) => drop(gone.swap_remove(i)),
                    None => new.push(e),
                }
            }
            // `Triple` on a property element with no body yet is offered
            // with its one node still to write: that element's error alone.
            let value = span.is_some_and(|(s, _)| parse_type_value(&text[..s as usize]));
            if value
                && label == "Triple"
                && matches!(&new[..], [e] if e.message() == TRIPLE_HOLDS_ONE)
            {
                continue;
            }
            // The reader stops an element at its first error: an error in
            // the text the edit replaces, gone, can uncover errors after the
            // edit that were never read.
            let replaced = span.is_some_and(|(s, e)| {
                original
                    && a.parsed.errors.iter().any(|g| {
                        g.severity == Severity::Error
                            && gone.iter().any(|m| m == g.message())
                            && overlaps((g.span.start, g.span.end), (s, e))
                    })
            });
            let end = span.map_or(usize::MAX, |(start, end)| {
                let added: Vec<_> = edits[1..]
                    .iter()
                    .filter_map(|e| {
                        let (s, t) = (a.offset(enc, e.range.start)?, a.offset(enc, e.range.end)?);
                        Some((s as usize, t as usize, e.new_text.len()))
                    })
                    .collect();
                edited_end(
                    (start as usize, end as usize, edits[0].new_text.len()),
                    &added,
                )
            });
            if replaced && new.iter().all(|e| e.span.start as usize >= end) {
                continue;
            }
            let new: Vec<&str> = new.iter().map(|e| e.message()).collect();
            let (from, to) = (was.len(), now.len());
            panic!(
                "completion '{label}' with {edits:?}: {from} errors become {to}; new {new:?}, gone {gone:?}"
            );
        }
    }
}

/// Whether each error of `now` is one of `was`, one for one.
fn none_new(was: &[String], now: &[String]) -> bool {
    let mut had = was.to_vec();
    now.iter().all(|e| {
        let i = had.iter().position(|h| h == e);
        i.map(|i| had.swap_remove(i)).is_some()
    })
}

/// The quote of the attribute value the start tag `tag`, cut short, ends
/// in, if it ends in one. A quote opens a value only after an `=`, as the
/// reader takes it; a stray one is a character it skips.
fn open_quote(tag: &str) -> Option<String> {
    let (mut quote, mut equals) = (None, false);
    for c in tag.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if equals && (c == '"' || c == '\'') => (quote, equals) = (Some(c), false),
            None if c == '=' => equals = true,
            None if c.is_ascii_whitespace() => {}
            None => equals = false,
        }
    }
    quote.map(String::from)
}

/// `written`, an attribute-name item's `attr=""`, with a value the
/// attribute takes: an IRI, a name, `Literal` for a `parseType`, a language
/// tag, or a literal.
fn with_value(written: &str) -> String {
    let empty = |q: &'static str| written.strip_suffix(q).map(|n| (n, &q[..1]));
    let Some((name, quote)) = empty("\"\"").or_else(|| empty("''")) else {
        return written.to_string();
    };
    let attr = name.trim_end_matches('=');
    let value = match attr.rsplit(':').next().unwrap_or(attr) {
        "about" | "resource" | "datatype" | "type" | "IRI" | "datatypeIRI" | "ontologyIRI"
        | "versionIRI" | "base" | "facet" => "http://example.org/x",
        "abbreviatedIRI" => "owl:Thing",
        "ID" | "nodeID" | "name" => "zz",
        // The one value that holds any content: the item is offered on a
        // property element with text or a node element in it.
        "parseType" => "Literal",
        "lang" => "en",
        "cardinality" => "1",
        _ => "x",
    };
    format!("{name}{quote}{value}{quote}")
}

/// Whether `before`, the text up to a value, ends in `parseType`, `=` and
/// a quote, with the white space XML allows around `=`.
fn parse_type_value(before: &str) -> bool {
    const WHITE: &[char] = &[' ', '\t', '\n', '\r'];
    before
        .strip_suffix(['"', '\''])
        .and_then(|b| b.trim_end_matches(WHITE).strip_suffix('='))
        .is_some_and(|b| b.trim_end_matches(WHITE).ends_with("parseType"))
}

/// Whether byte ranges `a` and `b` share a byte, or, when either is empty,
/// touch.
fn overlaps(a: (u32, u32), b: (u32, u32)) -> bool {
    if a.0 == a.1 || b.0 == b.1 {
        a.0 <= b.1 && a.1 >= b.0
    } else {
        a.0 < b.1 && a.1 > b.0
    }
}

/// Where the main edit `(start, end, written)` ends in the edited text, with
/// the `added` edits applied as `applied` does: those before it, and an
/// insertion at its start when it replaces text, which sorts first, move it.
fn edited_end(main: (usize, usize, usize), added: &[(usize, usize, usize)]) -> usize {
    let (start, end, written) = main;
    let moved: isize = added
        .iter()
        .filter(|&&(s, t, _)| s < start || (s == start && t == s && end > start))
        .map(|&(s, t, n)| n as isize - (t - s) as isize)
        .sum();
    (start as isize + moved) as usize + written
}

/// CI chaos (seed 1592590355, rdfxml iterations 1369 and 29968):
/// `rdf:parseType` is offered on a property element with text or a node
/// element in it (audit A1/A2/A2-07), where only some values hold that
/// content; the check writes `Literal`, which holds any, as the user would.
#[test]
fn a_parse_type_on_a_property_element_with_content_is_checked_with_literal() {
    for body in [
        "<ex:name xml:lang=\"ar\" |>\u{646}\u{635}</ex:name>",
        "<ex:says |>\n      <rdf:Description rdf:about=\"http://example.org/a\"/>\n    </ex:says>",
    ] {
        xml_check(
            Syntax::RdfXml,
            &rdf_xml(&format!("    {body}")),
            "rdf:parseType",
        );
    }
}

#[test]
fn a_parse_type_value_with_white_space_around_the_equals_sign() {
    assert!(parse_type_value("<ex:p rdf:parseType=\""));
    assert!(parse_type_value("<ex:p rdf:parseType='"));
    assert!(parse_type_value("<ex:p rdf:parseType = \""));
    assert!(parse_type_value("<ex:p rdf:parseType\n=\t'"));
    assert!(!parse_type_value("<ex:p rdf:about=\""));
    assert!(!parse_type_value("<ex:p rdf:parseType=\"Re"));
    assert!(!parse_type_value("<ex:p rdf:parseType "));
}

#[test]
fn ranges_overlap_on_a_shared_byte_or_where_an_empty_one_touches() {
    assert!(!overlaps((13, 14), (10, 13)));
    assert!(!overlaps((7, 10), (10, 13)));
    assert!(overlaps((12, 14), (10, 13)));
    assert!(overlaps((13, 13), (10, 13)));
    assert!(overlaps((10, 13), (13, 13)));
    assert!(!overlaps((14, 14), (10, 13)));
}

#[test]
fn the_edited_end_counts_an_insertion_at_the_start_of_a_replacement() {
    // `[10,13) -> "xy"` with five bytes inserted at 10: they go first.
    assert_eq!(edited_end((10, 13, 2), &[(10, 10, 5)]), 17);
    // Inserting at the same place as an insertion: the main edit goes first.
    assert_eq!(edited_end((10, 10, 2), &[(10, 10, 5)]), 12);
    assert_eq!(edited_end((10, 13, 2), &[(0, 4, 1), (20, 20, 9)]), 9);
}

/// Directive words as language tags and a failed directive in a TriG block:
/// edits around them give what a fresh open gives.
#[test]
fn directive_words_after_strings_and_a_failed_directive_in_a_block_match_a_fresh_open() {
    let tags = "<http://e/a> <http://e/p> \"x\" @basic .\n<http://e/b> <http://e/p> 2 @base .\n<http://e/c> <http://e/p> \"z\"@version .\n";
    let mut cases = Vec::new();
    for syntax in [
        Syntax::Turtle,
        Syntax::TriG,
        Syntax::NTriples,
        Syntax::NQuads,
    ] {
        for (find, put) in [("@basic", "@base"), ("2", "\"2\""), ("\"z\"", "z")] {
            cases.push((syntax, tags.to_string(), find, put));
        }
    }
    let version = "VERSION \"1.2\"\n@base <http://e/> .\n<a> <b> \"c\" # c\n@base .\n<d> <e> 2 # c\n@prefix .\n";
    for (find, put) in [
        ("VERSION", "x"),
        ("\"c\"", "VERSION \"c\""),
        ("2", "\"2\""),
        ("\"c\" #", "c #"),
    ] {
        cases.push((Syntax::Turtle, version.to_string(), find, put));
    }
    for directive in ["@base", "@prefix", "@prefix p:", "@version"] {
        let block = format!("{{ {directive}\np:x a <urn:T> . }}\n");
        cases.push((Syntax::TriG, block, "p:x", "<urn:x>"));
    }
    for (syntax, text, find, put) in cases {
        let at = text.find(find).unwrap();
        for enc in [Encoding::Utf8, Encoding::Utf16] {
            let batches = vec![Batch {
                changes: vec![oracle::change(&text, at..at + find.len(), put, enc)],
                analyse: true,
                companion: None,
            }];
            if let Err(diff) = oracle::check(syntax, &text, batches, enc) {
                panic!("{syntax:?} {text:?}, {find:?} to {put:?}: {diff}");
            }
        }
    }
}

/// [`xml_completions_keep_the_parse`] on `text`, completing at its `|`,
/// with the item `label` alone.
fn xml_check(syntax: Syntax, text: &str, label: &str) {
    xml_check_with(syntax, text, label, |_| {});
}

/// [`xml_check`], the item changed by `change` first, as a fault would.
fn xml_check_with(syntax: Syntax, text: &str, label: &str, change: fn(&mut CompletionItem)) {
    let at = text.find('|').expect("a cursor");
    let text = text.replacen('|', "", 1);
    let a = Analysis::with_syntax(
        doc_uri(syntax).into(),
        &text,
        Arc::new(PrefixMap::default()),
        true,
        syntax,
    );
    let k = Knowledge::default();
    let enc = Encoding::Utf8;
    let pos = a.position(enc, at as u32);
    let mut items: Vec<_> = completion_items(Some(completion::complete(&a, &k, enc, pos)))
        .into_iter()
        .filter(|i| i.label == label)
        .collect();
    assert_eq!(items.len(), 1, "no item {label}");
    change(&mut items[0]);
    xml_completions_keep_the_parse(syntax, &text, &a, &items, enc);
}

fn rdf_xml(body: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?>\n<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"\n         xmlns:ex=\"http://example.org/\">\n  <rdf:Description rdf:about=\"http://example.org/s\">\n{body}\n  </rdf:Description>\n</rdf:RDF>\n"
    )
}

#[test]
fn the_xml_check_allows_triple_with_white_space_around_the_equals_sign() {
    let text = rdf_xml("    <ex:p rdf:parseType = \"Tr|\"></ex:p>");
    xml_check(Syntax::RdfXml, &text, "Triple");
}

/// `Triple` on an empty property element in another `Triple` takes the
/// outer element's one triple away: two errors, one too many.
#[test]
#[should_panic(expected = "0 errors become 2")]
fn the_xml_check_refuses_triple_that_breaks_an_outer_triple() {
    let text = rdf_xml(
        "    <ex:outer rdf:parseType=\"Triple\"><rdf:Description>\n      <ex:inner rdf:parseType=\"Tr|\"></ex:inner>\n    </rdf:Description></ex:outer>",
    );
    xml_check(Syntax::RdfXml, &text, "Triple");
}

/// Mending the error that stopped an axiom uncovers two after the edit:
/// one error becomes two, and the check allows it.
#[test]
fn the_xml_check_allows_errors_that_mending_an_axiom_uncovers() {
    let text = "<?xml version=\"1.0\"?>\n<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\" ontologyIRI=\"http://example.org/o\">\n    <Prefix name=\"\" IRI=\"http://example.org/o#\"/>\n    <Prefix name=\"rdfs\" IRI=\"http://www.w3.org/2000/01/rdf-schema#\"/>\n    <AnnotationAssertion><AnnotationProperty abbreviatedIRI=\"rdfs:label\"/>\n    <AbbreviatedIRI> |x=\"y\":Pu</AbbreviatedIRI>\n    <Literal nodeID=\"n\" IRI=\"i\">s</Literal></AnnotationAssertion>\n</Ontology>\n";
    xml_check(Syntax::OwlXml, text, "rdfs:label");
}

/// An OWL/XML ontology that declares no `xsd:`, holding `axioms`.
fn owl_xml(axioms: &str) -> String {
    format!(
        "<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\" ontologyIRI=\"http://example.org/o\">\n    <Prefix name=\"\" IRI=\"http://example.org/o#\"/>\n{axioms}\n</Ontology>\n"
    )
}

/// An axiom that uses `value`, then has two wrong attributes.
fn two_wrong(value: &str) -> String {
    format!(
        "    <EquivalentClasses><DataSomeValuesFrom><DataProperty abbreviatedIRI=\":d\"/><Datatype abbreviatedIRI=\"{value}\"/></DataSomeValuesFrom><DataMinCardinality cardinality=\"1\"><DataProperty a=\"1\" b=\"2\" abbreviatedIRI=\":d\"/></DataMinCardinality></EquivalentClasses>\n"
    )
}

/// Chaos, seed 50783995867 (OWL/XML iteration 133504): the reader stops an
/// axiom at its undeclared `xsd:`, and declaring it uncovers the two wrong
/// attributes after it: one error becomes two.
#[test]
fn the_xml_check_allows_errors_that_a_declaration_uncovers() {
    let check = |axioms: &str| {
        let declares = |i: &mut CompletionItem| assert!(i.additional_text_edits.is_some());
        xml_check_with(Syntax::OwlXml, &owl_xml(axioms), "xsd:string", declares);
    };
    let axiom = two_wrong("xsd:str|ing");
    check(&axiom);
    // An axiom before it, one operand short: its error, uncovered too, is
    // at the name of `DataIntersectionOf`, before the first `xsd:`.
    let short = "    <DataPropertyRange><DataProperty abbreviatedIRI=\":d\"/><DataIntersectionOf><Datatype abbreviatedIRI=\"xsd:int\"/></DataIntersectionOf></DataPropertyRange>\n";
    check(&format!("{short}{axiom}"));
    // The declaration uncovers two errors before the edit, and the value,
    // mended, two after it.
    check(&(two_wrong("xsd:int") + &two_wrong("xsd:str|ing x")));
}

/// A bad value stops its axiom again and hides the errors there: fewer
/// errors than with the declaration alone, but one of them new.
#[test]
#[should_panic(expected = "is no abbreviated IRI")]
fn the_xml_check_refuses_a_bad_value_behind_uncovered_errors() {
    let text = owl_xml(&(two_wrong("xsd:int") + &two_wrong("xsd:str|ing")));
    xml_check_with(Syntax::OwlXml, &text, "xsd:string", |i| {
        let Some(lsp_types::CompletionTextEdit::Edit(e)) = &mut i.text_edit else {
            panic!("no plain edit: {i:?}");
        };
        e.new_text.push('!');
    });
}

/// What declaring a prefix does not uncover: an error in the declaration, a
/// second declaration, an expansion it breaks, an error in what was read
/// whole, and any error in a document that did not use it undeclared.
#[test]
fn the_xml_check_refuses_errors_that_a_declaration_adds() {
    let read = |t: &str| {
        let uri = doc_uri(Syntax::OwlXml).into();
        Analysis::with_syntax(uri, t, Arc::default(), false, Syntax::OwlXml).parsed
    };
    // `line` added before `mark`.
    let check = |text: &str, mark: &str, line: &str| {
        let at = text.find(mark).unwrap();
        let after = format!("{}{line}{}", &text[..at], &text[at..]);
        uncovered(&read(text), &read(&after), "xsd", at, line.len())
    };
    let used = owl_xml(&two_wrong("xsd:int"));
    let axioms = "    <Equivalent";
    let good = "<Prefix name=\"xsd\" IRI=\"http://www.w3.org/2001/XMLSchema#\"/>";
    assert!(check(&used, axioms, good));
    assert!(!check(&used.replace("xsd:int", ":int"), axioms, good));
    assert!(!check(&used, axioms, &good.replace("/>", " x=\"y\"/>")));
    assert!(!check(&used, axioms, &good.replace("xsd", "xs")));
    // `http://e:80int`: the port is no number.
    let port = "<Prefix name=\"xsd\" IRI=\"http://e:80\"/>";
    assert!(!check(&used, axioms, port));
    // Misplaced declarations after the axiom, now second ones.
    let late = used.replace("</Ontology>", &format!("{good}{good}</Ontology>"));
    assert!(!check(&late, axioms, good));
    // `:` declared before its own declaration, which was read whole.
    let empty = "<Prefix name=\"\" IRI=\"http://example.org/o#\"/>";
    assert!(!check(&used, empty, &format!("{good}{empty}")));
}

/// Chaos, seed 50269738476 (RDF/XML iteration 164410): the check closed
/// the start tag at the `<` inside its `xmlns:rdf` value, so its `/>` went
/// into the value and changed what `rdf:` names. `rdf:about` adds no error
/// to the text as it is. (Seed 2202, iteration 126088: a quote that opens
/// before the cursor; seed 3303, iteration 6219.)
#[test]
fn the_xml_check_closes_a_value_a_cut_ends() {
    assert_eq!(open_quote("<a b=\"x\" c='y"), Some("'".into()));
    assert_eq!(open_quote("<a xmlns:rdf=\"http://x#"), Some("\"".into()));
    assert_eq!(open_quote("<a b=\"it's\" "), None);
    // Chaos, seed 2202 (RDF/XML iteration 163448): a stray quote opens
    // nothing.
    assert_eq!(open_quote("<a x\"\n b = \"#C"), Some("\"".into()));
    // A quote after a closed value is stray too.
    assert_eq!(open_quote("<a b=\"x\" \""), None);
    assert_eq!(open_quote("<a b=\"x\" \" c=\"y"), Some("\"".into()));
}

#[test]
fn the_xml_check_reads_an_attribute_on_the_text_as_it_is() {
    let text = "<!DOCTYPE Ontology [\n    <!ENTITY xsd \"http://www.w3.org/2001/XMLSchema#<\" >\n    <!ENTITY rdf \"http://www.w3.or&e40;g/1999/02/22-rdf-syntax-ns#\" >\n]>\n<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\"\n  |   xml:base=\"http://example.org/onto/owlxml\"\n     xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#<ex:q rdf:resource=\"http://example.org/o\"/>\"\n";
    xml_check(Syntax::RdfXml, text, "rdf:about");
}

/// Whether the start tag whose name is `text[start..end]` already has a
/// name and closes with `>` before any `<` (ignoring `>` inside quotes).
fn complete_start_tag(text: &str, start: usize, end: usize) -> bool {
    if start >= end {
        return false;
    }
    let mut quote = None;
    for &b in &text.as_bytes()[end..] {
        match (quote, b) {
            (_, b'<') => return false,
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, c @ (b'"' | b'\'')) => quote = Some(c),
            (None, b'>') => return true,
            _ => {}
        }
    }
    false
}

/// The `additional_text_edits` of completion `label` in an RDF/XML or
/// OWL/XML document `text` (document `a`): one insertion of one
/// declaration, on one line (in RDF/XML an attribute,
/// `xmlns:name="namespace"`; in OWL/XML an element, `<Prefix name="name"
/// IRI="namespace"/>`, qualified as the root is), after which the document
/// has no more errors and warnings than before, but those the declaration
/// uncovers ([`uncovered`]).
fn xml_declares(
    syntax: Syntax,
    text: &str,
    a: &Analysis,
    enc: Encoding,
    label: &str,
    edits: &[TextEdit],
) {
    checked(2);
    let [e] = edits else {
        panic!("completion '{label}' adds {edits:?}");
    };
    let Some(at) = a
        .offset(enc, e.range.start)
        .filter(|_| e.range.start == e.range.end)
    else {
        panic!("completion '{label}' adds no insertion: {e:?}");
    };
    let added = e.new_text.trim_start_matches([' ', '\t', '\r', '\n']);
    let declared = if syntax == Syntax::RdfXml {
        added
            .strip_prefix("xmlns:")
            .and_then(|r| r.strip_suffix('"'))
            .and_then(|r| r.split_once("=\""))
    } else {
        // In the prefix form of the root's name: `<Prefix` or `<owl:Prefix`.
        added
            .strip_prefix('<')
            .and_then(|r| r.split_once("Prefix name=\""))
            .filter(|(owl, _)| {
                owl.is_empty()
                    || owl
                        .strip_suffix(':')
                        .is_some_and(|p| !p.contains([' ', ':', '<']))
            })
            .and_then(|(_, r)| r.strip_suffix("\"/>"))
            .and_then(|r| r.split_once("\" IRI=\""))
    };
    let Some((name, _)) = declared.filter(|_| !added.contains(['\r', '\n'])) else {
        panic!("completion '{label}' adds {:?}", e.new_text);
    };
    let at = at as usize;
    let after = format!("{}{}{}", &text[..at], e.new_text, &text[at..]);
    let re = Analysis::with_syntax(
        doc_uri(syntax).into(),
        &after,
        a.external.clone(),
        false,
        syntax,
    );
    if re.parsed.errors.len() > a.parsed.errors.len()
        && !uncovered(&a.parsed, &re.parsed, name, at, e.new_text.len())
    {
        let messages = |p: &Parsed| {
            p.errors
                .iter()
                .map(|e| e.message().to_string())
                .collect::<Vec<_>>()
        };
        panic!(
            "completion '{label}' adds {:?} at byte {at}: errors {:?} become {:?}",
            e.new_text,
            messages(&a.parsed),
            messages(&re.parsed)
        );
    }
}

/// Whether every error of `now` that `was` does not have is one that
/// declaring the prefix `name`, `len` bytes inserted at `at`, uncovers. The
/// reader stops an OWL/XML axiom at an abbreviated IRI whose prefix is not
/// declared, so what is wrong in the rest of it is reported only once the
/// prefix is declared. So the document used `name` undeclared and does no
/// more, and each new error is past the last declaration or axiom read whole
/// before the first such use, and is not in the declaration added, a second
/// declaration of `name`, or at such a use, whose IRI the declaration gives.
/// (RDF/XML reads on after an undeclared prefix.)
fn uncovered(was: &Parsed, now: &Parsed, name: &str, at: usize, len: usize) -> bool {
    let undeclared = format!("Undeclared prefix '{name}:'");
    let twice = format!("The prefix '{name}:' is declared twice");
    let uses = |p: &Parsed| -> Vec<usize> {
        let errors = p.errors.iter();
        let of_name = errors.filter(|e| e.message().starts_with(&undeclared));
        of_name.map(|e| e.span.start as usize).collect()
    };
    let used = uses(was);
    let Some(&first) = used.iter().min() else {
        return false;
    };
    if !uses(now).is_empty() {
        return false;
    }
    let declared = was.prefixes.iter().map(|p| p.span);
    let whole = declared.chain(was.statements.iter().map(|s| s.span));
    let ends = whole.map(|s| s.end as usize).filter(|&e| e <= first);
    let from = ends.max().unwrap_or(0);
    now.errors.iter().all(|e| {
        let start = e.span.start as usize;
        if (at..at + len).contains(&start) {
            return false;
        }
        let start = if start < at { start } else { start - len };
        let mut had = was.errors.iter();
        had.any(|w| w.span.start as usize == start && w.message() == e.message())
            || start >= from && !used.contains(&start) && !e.message().starts_with(&twice)
    })
}

fn completion_items(r: Option<CompletionResponse>) -> Vec<CompletionItem> {
    match r {
        Some(CompletionResponse::Array(v)) => v,
        Some(CompletionResponse::List(l)) => l.items,
        None => Vec::new(),
    }
}

/// The value of Turtle string token `token`: its content without the quotes,
/// escapes read. `None` for a malformed escape.
fn string_value(token: &str) -> Option<String> {
    let q = token.chars().next()?;
    // `get`: the first three bytes can end inside a character (`" é "`).
    let long = token.len() >= 6 && token.get(..3).is_some_and(|d| d.chars().all(|c| c == q));
    let delim = if long { 3 } else { 1 };
    let content = token.get(delim..token.len().checked_sub(delim)?)?;
    let mut out = String::new();
    let mut chars = content.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match chars.next()? {
            't' => '\t',
            'b' => '\u{8}',
            'n' => '\n',
            'r' => '\r',
            'f' => '\u{c}',
            u @ ('u' | 'U') => {
                let hex: String = chars.by_ref().take(if u == 'u' { 4 } else { 8 }).collect();
                char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?
            }
            e => e,
        });
    }
    Some(out)
}

#[test]
fn a_string_value_with_a_multibyte_character_near_the_quote() {
    assert_eq!(string_value("\" é \"").as_deref(), Some(" é "));
    assert_eq!(string_value("\" 日本\"").as_deref(), Some(" 日本"));
    assert_eq!(string_value("'''日本'''").as_deref(), Some("日本"));
}

/// `before` and `after` (the text `batch::fix_all` made of it) have the
/// same tokens outside their directives; with `unsafe_too`, a term may
/// have become another (a "Change to" fix), and a string may have lost the
/// whitespace at the ends of its value (the `label-whitespace` trim).
fn fixed_keeps_the_tokens(
    before: &str,
    after: &str,
    lex: Lexer,
    unsafe_too: bool,
) -> Result<(), String> {
    // Each `@prefix` or `PREFIX` line, its name, its IRI and a `.` after it
    // (the Turtle parser reads one after a SPARQL-style line into it too), with the
    // comments among them, left out; none when a keyword starts no such line.
    let outside = |text: &str| {
        let toks = lex.tokens(text);
        let word = |j: usize| toks.get(j).map_or("", |t: &Tok| &text[t.1..t.2]);
        let code = |j: usize| {
            (j..toks.len())
                .find(|&k| !lex.comment(toks[k].0))
                .unwrap_or(toks.len())
        };
        let (mut out, mut i) = (Vec::new(), 0);
        while i < toks.len() {
            let (name, iri) = (code(i + 1), code(code(i + 1) + 1));
            let prefix = word(i) == "@prefix" || word(i).eq_ignore_ascii_case("PREFIX");
            if !(lex.directive(text, toks[i]) && prefix) {
                out.push(toks[i]);
                i += 1;
            } else if word(name).ends_with(':')
                && word(iri).starts_with('<')
                && lex.term(toks[iri].0)
            {
                // `@prefix` ends at its own `.`; `PREFIX` has none.
                let turtle_style = word(i) == "@prefix";
                i = iri + 1;
                if turtle_style && word(code(i)) == "." {
                    i = code(i) + 1;
                }
                // shortcut: a stray `.` beside a directive belongs to whichever
                // statement the parser's recovery picks, which the tokens do not
                // show; such texts are not compared.
                if lex != Lexer::Sparql && word(code(i)) == "." {
                    return Err(true);
                }
            } else {
                return Err(false);
            }
        }
        // A `.` with no statement before it is an empty statement: no content,
        // and which directive the parser folds it into differs between texts.
        // Comments carry no data, and a removed directive may take or leave
        // one among its tokens; content swallowed into a comment still shows as
        // missing tokens.
        let mut prev_dot = true;
        out.retain(|t: &Tok| {
            if lex.comment(t.0) {
                return false;
            }
            let dot = &text[t.1..t.2] == ".";
            let keep = !(dot && prev_dot);
            prev_dot = dot;
            keep
        });
        Ok(out)
    };
    // shortcut: what a fix removes of a broken declaration is the parser's
    // reading of it, which the tokens do not show; such texts are not compared,
    // nor are texts where either side has a stray `.` beside a directive.
    let old = match outside(before) {
        Ok(old) => old,
        Err(_) => return Ok(()),
    };
    let new = match outside(after) {
        Ok(new) => new,
        Err(true) => return Ok(()),
        Err(false) => return Err("left a declaration that is not a whole line".into()),
    };
    let trimmed = |a: &Tok, b: &Tok| {
        let (old, new) = (&before[a.1..a.2], &after[b.1..b.2]);
        old.chars().next() == new.chars().next()
            && string_value(old)
                .zip(string_value(new))
                .is_some_and(|(o, n)| o.trim() == n)
    };
    let same = |a: &Tok, b: &Tok| {
        (a.0, &before[a.1..a.2]) == (b.0, &after[b.1..b.2])
            || unsafe_too && lex.term(a.0) && lex.term(b.0)
            || unsafe_too && lex.string(a.0) && lex.string(b.0) && trimmed(a, b)
    };
    let i = (0..old.len().max(new.len())).find(|&i| match (old.get(i), new.get(i)) {
        (Some(a), Some(b)) => !same(a, b),
        _ => true,
    });
    match i {
        None => Ok(()),
        Some(i) => {
            let token = |t: Option<&Tok>, s: &str| {
                t.map_or("the end".into(), |t| {
                    format!("{:?} at byte {}", &s[t.1..t.2], t.1)
                })
            };
            let near = |l: &[Tok], s: &str| {
                l[i.saturating_sub(4)..(i + 3).min(l.len())]
                    .iter()
                    .map(|t| s[t.1..t.2].to_string())
                    .collect::<Vec<_>>()
            };
            Err(format!(
                "changed token {i} outside the directives from {} to {} (before {:?}, after {:?}): {}",
                token(old.get(i), before),
                token(new.get(i), after),
                near(&old, before),
                near(&new, after),
                first_difference(before, after)
            ))
        }
    }
}

/// `batch::fix_all` on `text` alone as file `name`, for one input in four,
/// with unsafe fixes too or safe ones only: no token outside a directive
/// changes, a text without syntax errors (`clean` then tells whether a
/// fixed text has one) gets none, and a second run applies nothing. (Around garbage a fix leaves as it was,
/// the parser's recovery can count differently.) A JSON-LD fix adds
/// `@context` members, not directives: those are only checked for syntax
/// errors.
fn fix_all_keeps_the_tokens(
    rng: &mut Rng,
    name: &str,
    text: &str,
    lex: Lexer,
    clean: Option<&dyn Fn(&str) -> bool>,
) {
    // shortcut: each run costs a workspace (0.1 ms and up), and one on every
    // input would take the push-sized run past its time budget.
    let unsafe_too = match rng.below(8) {
        0 => false,
        1 => true,
        _ => return,
    };
    let file = batch::BatchFile::named(name, text.to_string(), false);
    let out = batch::fix_all(&[file], &Settings::default(), unsafe_too);
    let after = &out.files[0].text;
    let which = if unsafe_too { "unsafe" } else { "safe" };
    assert!(
        !clean.is_some_and(|f| f(after)),
        "fix all ({which}) added a syntax error: {}",
        first_difference(text, after)
    );
    // Fix twice equals fix once, for a run that ended by itself: one stopped
    // by the round cap leaves fixes for the next.
    let again = batch::fix_all(&out.files, &Settings::default(), unsafe_too);
    assert!(
        again.applied == 0 || out.capped,
        "fix all ({which}) applied {} more fixes on its own output: {}",
        again.applied,
        first_difference(after, &again.files[0].text)
    );
    if lex != Lexer::Json
        && let Err(m) = fixed_keeps_the_tokens(text, after, lex, unsafe_too)
    {
        panic!("fix all ({which}) {m}");
    }
}

/// `batch::fix_all` on `text` as the `.rdf` file `name`, for one input in
/// four: `fix_all` writes no RDF/XML, so a text whose content is RDF/XML (as
/// `Syntax::of` decides for the name) comes back byte for byte. A mutation
/// that made the text Turtle or JSON-LD is fixed as such, unchecked here.
fn fix_all_leaves_rdf_xml(rng: &mut Rng, name: &str, text: &str) {
    let unsafe_too = match rng.below(8) {
        0 => false,
        1 => true,
        _ => return,
    };
    let file = batch::BatchFile::named(name, text.to_string(), false);
    let out = batch::fix_all(&[file], &Settings::default(), unsafe_too);
    let syntax = Syntax::of(None, name, text);
    if matches!(
        syntax,
        Syntax::RdfXml | Syntax::OwlFunctional | Syntax::OwlXml
    ) {
        let after = &out.files[0].text;
        assert!(
            after == text,
            "fix all changed an {syntax:?} text: {}",
            first_difference(text, after)
        );
    }
}

/// `n` with IRI `from` read as `to`, in triple terms and datatypes too.
fn merged(n: &Node, (from, to): (Iri, Iri)) -> Node {
    match n {
        Node::Iri(i) if *i == from => Node::Iri(to),
        Node::Triple(t) => {
            let p = if t.1 == from { to } else { t.1 };
            Node::Triple(Box::new((
                merged(&t.0, (from, to)),
                p,
                merged(&t.2, (from, to)),
            )))
        }
        Node::Literal { datatype, .. } if *datatype == from => {
            let mut n = n.clone();
            if let Node::Literal { datatype, .. } = &mut n {
                *datatype = to;
            }
            n
        }
        n => n.clone(),
    }
}

/// The sorted triples of `p`, with IRI `merge.0` read as `merge.1`.
fn graph(p: &Parsed, merge: Option<(Iri, Iri)>) -> Vec<String> {
    let node = |n: &Node| merge.map_or_else(|| n.clone(), |m| merged(n, m));
    let iri = |i: Iri| merge.map_or(i, |(from, to)| if i == from { to } else { i });
    // A term rename renames a SHACL query inside its string. The oracle
    // reads such a value as SPARQL tokens with every IRI and prefixed name
    // as one placeholder: the rename may change those and nothing else (the
    // server checks the IRIs they name).
    let query = |p: Iri| {
        let local = p.as_str().strip_prefix("http://www.w3.org/ns/shacl#");
        merge.is_some()
            && local.is_some_and(|l| ["select", "ask", "construct", "update"].contains(&l))
    };
    let shape = |value: &str| -> String {
        let term = |k: sparql::lexer::TokenKind| {
            matches!(
                k,
                sparql::lexer::TokenKind::Iri | sparql::lexer::TokenKind::PName
            )
        };
        (sparql::lexer::tokenize(value).iter())
            .map(|t| match term(t.kind) {
                true => "TERM",
                false => &value[t.span.start as usize..t.span.end as usize],
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut v: Vec<String> = p
        .triples
        .iter()
        .map(|t| {
            let g = t.graph.map(|g| match g {
                GraphName::Iri(i) => GraphName::Iri(iri(i)),
                g => g,
            });
            let o = match &t.o {
                Node::Literal {
                    value,
                    datatype,
                    lang,
                    ..
                } if query(iri(t.p)) => {
                    format!("query {:?} {datatype:?} {lang:?}", shape(value))
                }
                o => format!("{:?}", node(o)),
            };
            format!("{:?} {:?} {o} {:?}", node(&t.s), iri(t.p), g)
        })
        .collect();
    v.sort();
    v
}

/// The IRI a rename at `off` changes and the IRI it becomes for local name
/// `name`, as `navigation::target_at` and `renamed_iri` pick them; none for
/// a prefix, whose rename keeps every IRI.
fn renamed(a: &Analysis, off: u32, name: &str) -> Option<(Iri, Iri)> {
    let inside = |s: turtle_lsp::syntax::Span| s.start <= off && off <= s.end;
    if a.parsed.prefixes.iter().any(|p| inside(p.name_span)) {
        return None;
    }
    let refs = &a.parsed.refs;
    let from = refs.partition_point(|r| r.span.end < off);
    let near = || refs[from..].iter().take_while(|r| r.span.start <= off);
    // Of two touching names, the one that starts at the offset is renamed;
    // one that ends there only when none starts there.
    let r = near()
        .find(|r| off < r.span.end)
        .or_else(|| near().find(|r| inside(r.span)))?;
    // In RDF/XML and the OWL syntaxes the prefix of a name is part of
    // the IRI a rename there changes.
    if let Form::PName { prefix_len } = r.form
        && off <= r.span.start + prefix_len
        && !matches!(
            a.parsed.syntax,
            Syntax::RdfXml | Syntax::OwlFunctional | Syntax::OwlXml
        )
    {
        return None;
    }
    let old = r.iri.as_str();
    let cut = old.rfind(['#', '/', ':']).map_or(0, |i| i + 1);
    Some((Iri::from(format!("{}{name}", &old[..cut]).as_str()), r.iri))
}

/// The `after` text of an edit to `text` (document `a`, parsed `before`)
/// parses without errors to the same graph, once `merge` reads a renamed
/// IRI as the old one: `a`, implied datatypes and a collection's
/// `rdf:first` keep the old IRI. In an OWL document a warning is no error:
/// it does not stop a rename there.
fn keeps_the_graph(
    a: &Analysis,
    text: &str,
    before: &Parsed,
    after: &str,
    merge: Option<(Iri, Iri)>,
) -> Result<(), String> {
    let base = a.parsed.document_base.as_deref();
    let reparsed = parse_doc(after, a.parsed.syntax, base, &a.external);
    let (old, new) = (graph(before, merge), graph(&reparsed, merge));
    let owl = matches!(a.parsed.syntax, Syntax::OwlFunctional | Syntax::OwlXml);
    let error = reparsed
        .errors
        .iter()
        .find(|e| !owl || e.severity == Severity::Error);
    let wrong = match error {
        Some(e) => format!("left the syntax error {:?}", e.message()),
        None if old != new => {
            let i = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
            format!("changed triple {:?} to {:?}", old.get(i), new.get(i))
        }
        None => return Ok(()),
    };
    Err(format!("{wrong}: {}", first_difference(text, after)))
}

/// `text` (document `a`) with `edits` applied as they are: XML is not
/// lexed as Turtle.
fn applied(a: &Analysis, text: &str, enc: Encoding, edits: &[TextEdit]) -> Result<String, String> {
    let mut spans = Vec::with_capacity(edits.len());
    for e in edits {
        match (a.offset(enc, e.range.start), a.offset(enc, e.range.end)) {
            (Some(s), Some(t)) if s <= t => spans.push((s as usize, t as usize, &e.new_text)),
            _ => return Err(format!("has an edit outside the text: {e:?}")),
        }
    }
    spans.sort_by_key(|e| (e.0, e.1));
    if let Some(w) = spans.windows(2).find(|w| w[0].1 > w[1].0) {
        return Err(format!("has overlapping edits {:?} and {:?}", w[0], w[1]));
    }
    let mut out = text.to_string();
    for (s, t, new) in spans.into_iter().rev() {
        out.replace_range(s..t, new);
    }
    Ok(out)
}

/// The `edits` of RDF/XML, OWL Functional or OWL/XML `text` (document `a`,
/// parsed `before`) by a rename that started in it and was not refused: it
/// started at a reference of the parse (`merge`, the new IRI and the old
/// one, is that reference's); it edits the document when the IRI changes;
/// none where `before` is `None`, an RDF/XML document with errors, which
/// is not edited; and the edited text parses with no error to the same
/// graph, once `merge` reads the new IRI as the old one. An OWL document
/// with an error is `before` too: it is edited only into one with none.
/// An OWL document gives that graph with the old IRI read as the new one,
/// too: it names the old IRI nowhere after the rename, as one use left
/// as it was would.
fn planned_rename_keeps_the_graph(
    a: &Analysis,
    text: &str,
    enc: Encoding,
    before: Option<&Parsed>,
    edits: &[TextEdit],
    merge: Option<(Iri, Iri)>,
) -> Result<(), String> {
    let Some((new, old)) = merge else {
        return Err("started where the parse has no reference".into());
    };
    if edits.is_empty() {
        return if new == old {
            Ok(())
        } else {
            Err(format!(
                "left the document it started in as it was (<{old}> to <{new}>)"
            ))
        };
    }
    let Some(before) = before else {
        return Err("edited an RDF/XML document with errors".into());
    };
    let after = applied(a, text, enc, edits)?;
    keeps_the_graph(a, text, before, &after, merge)?;
    if !matches!(a.parsed.syntax, Syntax::OwlFunctional | Syntax::OwlXml) {
        return Ok(());
    }
    let base = a.parsed.document_base.as_deref();
    let reparsed = parse_doc(&after, a.parsed.syntax, base, &a.external);
    let (want, got) = (graph(before, Some((old, new))), graph(&reparsed, None));
    match want.iter().zip(&got).position(|(w, g)| w != g) {
        None if want.len() == got.len() => Ok(()),
        i => {
            let i = i.unwrap_or(want.len().min(got.len()));
            Err(format!(
                "gave triple {:?} where <{new}> for <{old}> means {:?}: {}",
                got.get(i),
                want.get(i),
                first_difference(text, &after)
            ))
        }
    }
}

thread_local! {
    /// The renames [`renames_keep_the_graph`] made on this thread (a
    /// shard): tried, those with edits (checked against the graph), and
    /// those refused. The shard's watchdog
    /// prints them, so a run shows how many reached the graph check.
    static RENAMES_CHECKED: std::cell::Cell<[usize; 3]> = const { std::cell::Cell::new([0; 3]) };
}

/// Renames in `text` (RDF/XML, OWL Functional or OWL/XML, by `syntax`),
/// alone in a workspace, to names of [`RENAMES`], at its references and
/// anywhere: each one that is not refused started at a reference and keeps
/// the graph ([`planned_rename_keeps_the_graph`]). Mutated texts rarely
/// parse without errors, and a document with errors is never edited: the
/// RDF/XML loop gives these the unmutated seeds (the OWL syntaxes among
/// them), the OWL loops their mutated texts and their seeds.
fn renames_keep_the_graph(rng: &mut Rng, text: &str, syntax: Syntax) {
    let uri = doc_uri(syntax);
    let a = Arc::new(Analysis::with_syntax(
        uri.into(),
        text,
        Arc::default(),
        true,
        syntax,
    ));
    let mut k = Knowledge::default();
    k.set(uri, Source::Open, a.clone());
    let before = match syntax {
        Syntax::RdfXml => a.parsed.errors.is_empty().then_some(&a.parsed),
        _ => Some(&a.parsed),
    };
    let refs = &a.parsed.refs;
    for _ in 0..4 {
        let off = if !refs.is_empty() && rng.below(2) == 0 {
            let r = &refs[rng.below(refs.len())];
            r.span.start + rng.below((r.span.end - r.span.start) as usize + 1) as u32
        } else {
            char_boundary(text, rng.below(text.len() + 1)) as u32
        };
        let enc = if rng.below(2) == 0 {
            Encoding::Utf8
        } else {
            Encoding::Utf16
        };
        let pos = a.position(enc, off);
        let name = RENAMES[rng.below(RENAMES.len())];
        let scope = navigation::PrefixScope {
            file: None,
            file_of: &mut |_| None,
        };
        let rdfxml = navigation::RdfXml::Edit;
        let result = navigation::rename(&a, &k, enc, pos, name, scope, rdfxml);
        let edits = result.as_ref().map(|edit| edits_to(Some(edit), uri));
        RENAMES_CHECKED.with(|c| {
            let [tried, edited, refused] = c.get();
            c.set(match &edits {
                Ok(e) => [tried + 1, edited + usize::from(!e.is_empty()), refused],
                Err(_) => [tried + 1, edited, refused + 1],
            });
        });
        if let Ok(edits) = edits {
            let target = renamed(&a, off, name);
            planned_rename_keeps_the_graph(&a, text, enc, before, &edits, target).unwrap_or_else(
                |m| {
                    panic!(
                        "renaming to {name:?} at {off} {m}\n  edits: {edits:?}\n  text: {text:?}"
                    )
                },
            );
        }
    }
}

#[test]
fn the_shards_cover_every_iteration_once() {
    for iters in [0, 1, 3, 4, 5, 1199, 1200, 2000, 30_001] {
        let all: Vec<usize> = (0..SHARDS).flat_map(|k| shard(iters, k)).collect();
        assert_eq!(all, (0..iters).collect::<Vec<_>>(), "{iters} iterations");
    }
}

const SNIPPETS: &[&str] = &[
    "<",
    ">",
    "<<",
    ">>",
    "<<(",
    ")>>",
    "{|",
    "|}",
    "~",
    "\"",
    "'",
    "\"\"\"",
    "'''",
    "\\",
    "\\u00",
    "[",
    "]",
    "(",
    ")",
    ";",
    ",",
    ".",
    ":",
    "^^",
    "@",
    "@en",
    "@en--ltr",
    "_:",
    "_:b1",
    "#",
    "\n",
    "\r\n",
    "\r",
    "\t",
    " ",
    "a ",
    "true",
    "1.5e",
    "-.",
    "ex:",
    ":x",
    "@prefix ",
    "@prefix ex: <http://e/> .\n",
    "PREFIX ex: <http://e/>\n",
    "@base <http://b/> .\n",
    "é",
    "日本",
    "😀",
    "\u{200C}",
    "\u{FFFD}",
    "%4",
    "%41",
    "<http://x/ y>",
    "ex:a.b.",
    "VERSION \"1.2\"",
    "<http://example.org/x>",
    " a<http://xmlns.com/foaf/0.1/Person>",
    "<http://new.example/ns/y> ",
    "{",
    "}",
    "{ ",
    " }\n",
    "GRAPH ",
    "ex:g {\n",
    "_:g { ",
    "[] {",
    " <http://www.w3.org/ns/shacl#property> [ <http://www.w3.org/ns/shacl#minCount> -1 ] ",
    " <http://www.w3.org/ns/shacl#path> ( ",
    " <http://www.w3.org/ns/shacl#or> ( ",
    " <http://www.w3.org/ns/shacl#select> \"\"\"SELECT $this WHERE { ",
    "\"\"\" ; ",
    "$this ?p ?o . FILTER(",
    "SELECT ?x WHERE { ?x a ex:C } ",
    "FILTER NOT EXISTS { $this ex:p ?v } ",
    "\\\n",
    "\\\r",
    // A declaration's line with data on it, or a long string with a line break.
    "@prefix d: <http://d/> . d:s d:p d:o .\n",
    "@prefix q: <http://q/> . q:s q:p \"\"\"a\nb\"\"\" .\n",
    " ; # c\n .",
];

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The files directly in `dir` (all below it when `deep`), sorted by path: a
/// CI seed must pick the same file locally, and `read_dir` has no order.
fn sorted_files(dir: &Path, deep: bool) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    let mut files = Vec::new();
    for p in paths {
        if p.is_dir() {
            if deep {
                files.extend(sorted_files(&p, true));
            }
        } else {
            files.push(p);
        }
    }
    files
}

/// The Turtle, TriG, N-Triples and N-Quads inputs. JSON-LD has its own list.
fn corpus() -> Vec<(String, Syntax)> {
    let fixtures = root().join("test/fixtures");
    let mut out: Vec<(String, Syntax)> = ["", "@prefix", "ex:a ex:b ex:c"]
        .into_iter()
        .map(|t| (t.to_string(), Syntax::Turtle))
        .collect();
    out.push(("ex:g { ex:a ex:b ex:c }".into(), Syntax::TriG));
    out.push((
        "<http://e/a> <http://e/b> <http://e/c> .".into(),
        Syntax::NTriples,
    ));
    out.push((
        "<http://e/a> <http://e/b> <http://e/c> <http://e/g> .\n_:s <http://e/b> \"x\" _:g ."
            .into(),
        Syntax::NQuads,
    ));
    let mut files = Vec::new();
    for dir in [
        "workspace",
        "project",
        "project/core",
        "project/data",
        "project/shapes",
        "format",
        "datasets",
        "oracle",
        "shacl",
        "query",
        // Shapes with SPARQL in `sh:select`, `sh:ask`, `sh:construct`, `sh:update`.
        "chaos",
    ] {
        files.extend(sorted_files(&fixtures.join(dir), false));
    }
    // The SHACL-SPARQL suite: constraints, targets, pre-binding.
    files.extend(sorted_files(&root().join("tests/w3c/shacl/sparql"), true));
    for path in files {
        let name = path.to_string_lossy();
        match Syntax::from_extension(&name) {
            Some(Syntax::JsonLd) | None => {}
            Some(syntax) => out.push((fs::read_to_string(&path).unwrap(), syntax)),
        }
    }
    // The same files with every prefixed name written as a full IRI, so the
    // shorten and extract refactorings have work to do.
    let expanded: Vec<(String, Syntax)> = out
        .iter()
        .filter(|(_, syntax)| *syntax != Syntax::NTriples)
        .map(|(t, syntax)| {
            let p = parse(t, &PrefixMap::default(), *syntax);
            let mut s = t.clone();
            for r in p.refs.iter().rev() {
                if matches!(r.form, turtle_lsp::syntax::Form::PName { .. }) {
                    s.replace_range(
                        r.span.start as usize..r.span.end as usize,
                        &format!(" <{}> ", r.iri),
                    );
                }
            }
            (s, *syntax)
        })
        .collect();
    out.extend(expanded);
    out
}

/// JSON-LD inputs: the W3C toRdf test inputs and the fixtures' JSON-LD files.
fn jsonld_corpus() -> Vec<String> {
    let mut out: Vec<String> = [
        "",
        "{}",
        "[]",
        "null",
        "{\"@id\": \"http://e/a\", \"http://e/p\": 1}",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    let mut files = sorted_files(&root().join("tests/w3c/jsonld/toRdf"), false);
    files.retain(|p| p.to_string_lossy().ends_with("-in.jsonld"));
    files.extend(
        sorted_files(&root().join("test/fixtures"), true)
            .into_iter()
            .filter(|p| p.extension().is_some_and(|e| e == "jsonld")),
    );
    for p in files {
        out.push(fs::read_to_string(p).unwrap());
    }
    out
}

fn char_boundary(s: &str, mut i: usize) -> usize {
    i = i.min(s.len());
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Mutates `text` one to four times: inserts, cuts, copies, truncations,
/// squeezes, and now and then a bulk edit that reaches what single snippets
/// do not (a long run of one snippet is a deep nest or a long line, `\n` to a
/// lone `\r`, a huge token).
fn mutate_with(rng: &mut Rng, text: &str, snippets: &[&str], wide: bool, lex: Lexer) -> String {
    let mut e = Edited::new(text, None);
    for _ in 0..1 + rng.below(4) {
        mutation(rng, &mut e, snippets, wide, lex);
    }
    e.text
}

/// One mutation of [`mutate_with`].
fn mutation(rng: &mut Rng, e: &mut Edited, snippets: &[&str], wide: bool, lex: Lexer) {
    let len = e.text.len();
    let at = char_boundary(&e.text, rng.below(len + 1));
    match rng.below(60) {
        0..=11 => e.insert(at, snippets[rng.below(snippets.len())]),
        12..=17 => {
            let end = char_boundary(&e.text, at + rng.below(40));
            e.replace(at..end, "");
        }
        18..=23 => {
            let end = char_boundary(&e.text, at + rng.below(60));
            let chunk = e.text[at..end].to_string();
            let to = char_boundary(&e.text, rng.below(len + 1));
            e.insert(to, &chunk);
        }
        24..=29 => e.replace(at..len, ""),
        51..=56 => {
            let squeezed = squeeze(rng, &e.text, lex);
            e.rewrite(&squeezed);
        }
        30..=50 => {
            let n = rng.below(6);
            for _ in 0..n {
                let at = char_boundary(&e.text, rng.below(e.text.len() + 1));
                e.insert(at, snippets[rng.below(snippets.len())]);
            }
        }
        // 20 to 1,500 copies of one snippet: a deep nest, a long line.
        57 => {
            let snippet = snippets[rng.below(snippets.len())];
            e.insert(at, &snippet.repeat(20 + rng.below(1500)));
        }
        // Old Mac line ends, or none.
        58 => {
            let s = &e.text;
            let new = if rng.below(2) == 0 {
                s.replace("\r\n", "\n").replace('\n', "\r")
            } else {
                s.replace(['\n', '\r'], " ")
            };
            e.rewrite(&new);
        }
        // A token of tens of thousands of characters.
        _ => {
            let c = ["a", "0", "_", "-", "é"][rng.below(if wide { 5 } else { 4 })];
            e.insert(at, &c.repeat(1000 + rng.below(60_000)));
        }
    }
}

/// A text being mutated and, in the edit mode, each mutation as the LSP
/// change that makes it from the text before it.
struct Edited {
    text: String,
    /// The encoding of the changes' positions, and the changes since the
    /// last [`Edited::take`]; `None` when only the text counts.
    changes: Option<(Encoding, Vec<TextDocumentContentChangeEvent>)>,
}

impl Edited {
    fn new(text: &str, enc: Option<Encoding>) -> Edited {
        Edited {
            text: text.to_string(),
            changes: enc.map(|enc| (enc, Vec::new())),
        }
    }

    /// Replace the bytes `range`, on character boundaries, with `new`.
    fn replace(&mut self, range: std::ops::Range<usize>, new: &str) {
        if let Some((enc, changes)) = &mut self.changes {
            changes.push(oracle::change(&self.text, range.clone(), new, *enc));
        }
        self.text.replace_range(range, new);
    }

    fn insert(&mut self, at: usize, new: &str) {
        self.replace(at..at, new);
    }

    /// Make the text `new` with one ranged change over the part that differs.
    fn rewrite(&mut self, new: &str) {
        let (old, b) = (self.text.as_bytes(), new.as_bytes());
        let mut p = old.iter().zip(b).take_while(|(x, y)| x == y).count();
        while !self.text.is_char_boundary(p) || !new.is_char_boundary(p) {
            p -= 1;
        }
        let most = old.len().min(b.len()) - p;
        let same = old.iter().rev().zip(b.iter().rev()).take(most);
        let mut q = same.take_while(|(x, y)| x == y).count();
        while !self.text.is_char_boundary(old.len() - q) || !new.is_char_boundary(b.len() - q) {
            q -= 1;
        }
        let tail = self.text.len() - q;
        self.replace(p..tail, &new[p..new.len() - q]);
    }

    /// The whole text sent again, as a full-text change.
    fn resend(&mut self) {
        if let Some((_, changes)) = &mut self.changes {
            changes.push(TextDocumentContentChangeEvent {
                range: None,
                range_length: None,
                text: self.text.clone(),
            });
        }
    }

    /// The changes since the last call.
    fn take(&mut self) -> Vec<TextDocumentContentChangeEvent> {
        self.changes
            .as_mut()
            .map(|(_, c)| std::mem::take(c))
            .unwrap_or_default()
    }
}

fn mutate(rng: &mut Rng, text: &str) -> String {
    mutate_with(rng, text, SNIPPETS, true, Lexer::Turtle)
}

/// Deletes the whitespace between up to eight pairs of neighbouring tokens
/// that lex the same joined (`a<x>`, `ex:a.b.<x>`, `?p?<x>`): the adjacency
/// an edit must keep apart. Returns `s` unchanged when the whole text would
/// then lex differently.
fn squeeze(rng: &mut Rng, s: &str, lex: Lexer) -> String {
    let lexed = Lexed::new(s, lex);
    let toks = &lexed.toks;
    if toks.len() < 2 {
        return s.to_string();
    }
    let mut gaps: Vec<(usize, usize, &str)> = Vec::new();
    for _ in 0..8 {
        let i = rng.below(toks.len() - 1);
        let (l, r) = (toks[i], toks[i + 1]);
        let joined = format!("{}{}", &s[l.1..l.2], &s[r.1..r.2]);
        let n = l.2 - l.1;
        if l.2 < r.1 && lex.tokens(&joined) == [(l.0, 0, n), (r.0, n, joined.len())] {
            gaps.push((l.2, r.1, ""));
        }
    }
    gaps.sort();
    gaps.dedup();
    lexed.splice(gaps, true).unwrap_or_else(|_| s.to_string())
}

fn doc_uri(syntax: Syntax) -> &'static str {
    match syntax {
        Syntax::Turtle => "file:///chaos/doc.ttl",
        Syntax::TriG => "file:///chaos/doc.trig",
        Syntax::NTriples => "file:///chaos/doc.nt",
        Syntax::NQuads => "file:///chaos/doc.nq",
        Syntax::JsonLd => "file:///chaos/doc.jsonld",
        Syntax::RdfXml => "file:///chaos/doc.rdf",
        Syntax::OwlFunctional => "file:///chaos/doc.ofn",
        Syntax::OwlXml => "file:///chaos/doc.owx",
    }
}

/// How a span is wrong.
#[derive(Debug, PartialEq)]
enum SpanFault {
    /// Backwards, or past the end of the text.
    Bounds(String),
    /// An end inside a multi-byte character.
    SplitsChar(String),
}

/// Every span the parser reports, whichever field carries it, lies inside the
/// text on character boundaries and runs forwards; every index points at
/// something that exists.
fn span_fault(text: &str, p: &Parsed) -> Option<SpanFault> {
    let mut spans: Vec<(&str, u32, u32)> = Vec::new();
    for d in &p.prefixes {
        spans.push(("prefix declaration", d.span.start, d.span.end));
        spans.push(("prefix name", d.name_span.start, d.name_span.end));
        spans.push(("prefix IRI", d.iri_span.start, d.iri_span.end));
    }
    spans.extend(
        p.prefix_uses
            .iter()
            .map(|u| ("prefix use", u.span.start, u.span.end)),
    );
    spans.extend(
        p.refs
            .iter()
            .map(|r| ("reference", r.span.start, r.span.end)),
    );
    for st in &p.statements {
        spans.push(("statement", st.span.start, st.span.end));
        if let Some((_, s)) = &st.subject {
            spans.push(("statement subject", s.start, s.end));
        }
        if let Some((_, s)) = &st.graph {
            spans.push(("statement graph", s.start, s.end));
        }
    }
    for g in &p.graphs {
        spans.push(("graph block", g.span.start, g.span.end));
        if let Some(s) = g.name_span {
            spans.push(("graph name", s.start, s.end));
        }
        if g.statements.start > g.statements.end || g.statements.end as usize > p.statements.len() {
            return Some(SpanFault::Bounds(format!(
                "graph block statements {:?} outside the {} statements",
                g.statements,
                p.statements.len()
            )));
        }
    }
    for t in &p.triples {
        spans.push(("triple predicate", t.p_span.start, t.p_span.end));
        spans.push(("triple object", t.o_span.start, t.o_span.end));
        if t.statement as usize >= p.statements.len() {
            return Some(SpanFault::Bounds(format!(
                "triple points at statement {} of {}",
                t.statement,
                p.statements.len()
            )));
        }
    }
    spans.extend(p.errors.iter().map(|e| ("error", e.span.start, e.span.end)));
    spans.extend(p.comments.iter().map(|c| ("comment", c.start, c.end)));
    spans.extend(p.tokens.iter().map(|t| ("token", t.start, t.end)));
    for (what, start, end) in spans {
        if start > end || end as usize > text.len() {
            return Some(SpanFault::Bounds(format!(
                "{what} span {start}..{end} out of bounds (text is {} bytes)",
                text.len()
            )));
        }
        if !text.is_char_boundary(start as usize) || !text.is_char_boundary(end as usize) {
            return Some(SpanFault::SplitsChar(format!(
                "{what} span {start}..{end} splits a character"
            )));
        }
    }
    None
}

fn spans_are_inside(text: &str, p: &Parsed) {
    if let Some(SpanFault::Bounds(m) | SpanFault::SplitsChar(m)) = span_fault(text, p) {
        panic!("{m}");
    }
}

/// A byte offset in `text`: anywhere, or (half the time) within a few bytes of
/// a SPARQL keyword or variable, which is where an embedded query (`sh:select`)
/// has the features that differ from the Turtle ones.
fn pick_offset(rng: &mut Rng, text: &str) -> u32 {
    if rng.below(2) == 0 {
        const WORDS: [&str; 6] = ["SELECT", "WHERE", "FILTER", "$this", "?", "CONSTRUCT"];
        let word = WORDS[rng.below(WORDS.len())];
        let hits: Vec<usize> = text.match_indices(word).map(|(i, _)| i).collect();
        if !hits.is_empty() {
            let at = hits[rng.below(hits.len())] + rng.below(word.len() + 8);
            return char_boundary(text, at) as u32;
        }
    }
    char_boundary(text, rng.below(text.len() + 1)) as u32
}

/// `text` parsed with its own frontend: JSON-LD with no remote contexts,
/// RDF/XML, OWL Functional syntax and OWL/XML (through an analysis, against `base` or
/// the document's URL), the Turtle family with `prefixes` from outside.
fn parse_doc(text: &str, syntax: Syntax, base: Option<&str>, prefixes: &PrefixMap) -> Parsed {
    match syntax {
        Syntax::JsonLd => jsonld::parse(text, base, &jsonld::NoNetwork::default()),
        Syntax::RdfXml | Syntax::OwlFunctional | Syntax::OwlXml => {
            let uri = base.unwrap_or(doc_uri(syntax)).to_string();
            let external = Arc::new(prefixes.clone());
            Analysis::with_syntax(uri, text, external, false, syntax).parsed
        }
        _ => parse_with_base(text, prefixes, syntax, base),
    }
}

fn exercise(rng: &mut Rng, text: &str, syntax: Syntax, k: &mut Knowledge) {
    // The parser alone: every span must be inside the text and on char boundaries.
    let p = parse_doc(text, syntax, None, &PrefixMap::default());
    spans_are_inside(text, &p);
    // RDF/XML's blank nodes are numbered, not named at random: a second read
    // gives the same parse. So do OWL Functional syntax's and OWL/XML's.
    if matches!(
        syntax,
        Syntax::RdfXml | Syntax::OwlFunctional | Syntax::OwlXml
    ) {
        let again = parse_doc(text, syntax, None, &PrefixMap::default());
        assert!(p == again, "two reads of one {syntax:?} text differ");
    }
    // An OWL Functional or OWL/XML parse: its errors under its codes, and
    // the mapping's shape, which the features rely on: references in text
    // order, apart, each inside a statement; statements in order, apart,
    // each subject inside its own; every triple in a statement. Its triples
    // are RDF: they convert to N-Triples a line each, which read back.
    if matches!(syntax, Syntax::OwlFunctional | Syntax::OwlXml) {
        let codes: &[&str] = match syntax {
            Syntax::OwlXml => &["owx-syntax", "xml-syntax"],
            _ => &["ofn-syntax"],
        };
        assert!(
            p.errors.iter().all(|e| codes.contains(&e.code)),
            "{:?}",
            p.errors
        );
        assert!(p.refs.windows(2).all(|w| w[0].span.end <= w[1].span.start));
        let st = &p.statements;
        assert!(st.windows(2).all(|w| w[0].span.end <= w[1].span.start));
        for s in st {
            if let Some((_, span)) = s.subject {
                assert!(s.span.start <= span.start && span.end <= s.span.end);
            }
        }
        assert!(p.triples.iter().all(|t| (t.statement as usize) < st.len()));
        for r in &p.refs {
            let i = st.partition_point(|s| s.span.start <= r.span.start);
            assert!(i > 0 && r.span.end <= st[i - 1].span.end, "{r:?}");
        }
        if syntax == Syntax::OwlXml {
            // The scanner's errors and the reader's are one list.
            assert!(
                p.errors
                    .windows(2)
                    .all(|w| w[0].span.start <= w[1].span.start),
                "errors out of text order: {:?}",
                p.errors
            );
            owl_xml_converts(text);
        } else {
            let (nt, _) = imports::functional_to_ntriples(text.as_bytes(), CONVERSION_BASE)
                .unwrap_or_default();
            let back = parse_with_base(&nt, &PrefixMap::default(), Syntax::Turtle, None);
            assert!(back.errors.is_empty(), "converted: {:?}\n{nt}", back.errors);
            assert_eq!(back.triples.len(), nt.lines().count(), "converted:\n{nt}");
        }
    }

    // Import sources: catalogs and RDF/XML come from outside too.
    let _ = imports::parse_catalog(text, std::path::Path::new("/chaos"));
    let _ = imports::sniff(text.as_bytes());
    // What the converter gives for the import cache reads back as Turtle,
    // a triple a line.
    if let Ok((nt, _)) = imports::rdf_xml_to_ntriples(text.as_bytes(), "http://example.com/chaos") {
        let back = parse_with_base(&nt, &PrefixMap::default(), Syntax::Turtle, None);
        assert!(back.errors.is_empty(), "converted: {:?}\n{nt}", back.errors);
        assert_eq!(back.triples.len(), nt.lines().count(), "converted:\n{nt}");
    }

    let external = Arc::new(if rng.below(8) == 0 {
        common_prefixes()
    } else {
        PrefixMap::default()
    });
    let a = Arc::new(Analysis::with_syntax(
        doc_uri(syntax).into(),
        text,
        external.clone(),
        true,
        syntax,
    ));
    // JSON-LD is parsed by its own frontend: the analysis's spans, and those
    // of what processing dropped (the diagnostics are made of both).
    let dropped = a.dropped.iter().find_map(|d| {
        let (start, end) = (d.span.start as usize, d.span.end as usize);
        if start > end || end > text.len() {
            Some(SpanFault::Bounds(format!(
                "dropped span {start}..{end} out of bounds"
            )))
        } else if !text.is_char_boundary(start) || !text.is_char_boundary(end) {
            Some(SpanFault::SplitsChar(format!(
                "dropped span {start}..{end} splits a character"
            )))
        } else {
            None
        }
    });
    if let Some(SpanFault::Bounds(m) | SpanFault::SplitsChar(m)) =
        span_fault(text, &a.parsed).or(dropped)
    {
        panic!("{m}");
    }
    // The analysis's tokens and comments are the parser's, whether kept or
    // made on demand.
    let key = |t: &turtle_lsp::syntax::lexer::Token| (t.kind, t.start, t.end, t.error());
    let lean = Analysis::with_syntax(doc_uri(syntax).into(), text, external, false, syntax);
    for an in [&*a, &lean] {
        assert!(
            an.tokens().iter().map(key).eq(p.tokens.iter().map(key)),
            "the analysis's tokens differ from the parser's"
        );
        assert!(
            an.comments().eq(p.comments.iter().copied()),
            "the analysis's comments differ from the parser's"
        );
    }
    // The document joins the index (and leaves it again below), as an edited
    // open document does.
    k.set(doc_uri(syntax), Source::Open, a.clone());
    let docs = &*k;
    // Formatting: refused on errors, else a fixed point. JSON-LD is refused on
    // JSON syntax errors only (context problems do not stop it); an empty one
    // is its own text.
    let opts = format::Options::default();
    let formatted = format::format(text, &a.parsed, &a.external, &opts);
    // RDF/XML, OWL Functional syntax and OWL/XML are never formatted.
    let refused = match syntax {
        Syntax::JsonLd => a.parsed.errors.iter().any(|e| e.code == "json-syntax"),
        Syntax::RdfXml | Syntax::OwlFunctional | Syntax::OwlXml => true,
        _ => a
            .parsed
            .errors
            .iter()
            .any(|e| e.severity == Severity::Error),
    };
    if refused {
        assert!(
            formatted.is_none(),
            "formatted a document with syntax errors"
        );
    } else {
        let out = formatted.expect("formatter refused a document without syntax errors");
        // The editor's second Format Document: the same URI and external prefixes.
        let re = Analysis::with_syntax(
            doc_uri(syntax).into(),
            &out,
            a.external.clone(),
            true,
            syntax,
        );
        match format::format(&out, &re.parsed, &re.external, &opts) {
            None => {
                let errors: Vec<String> = re
                    .parsed
                    .errors
                    .iter()
                    .filter(|e| e.severity == Severity::Error)
                    .map(|e| {
                        let at = out.get(e.span.start as usize..e.span.end as usize);
                        format!("{} {:?} at {at:?}", e.code, e.message())
                    })
                    .collect();
                panic!("the formatted text is refused: {errors:?}\n  formatted: {out:?}");
            }
            Some(again) => assert!(
                again == out,
                "formatting is not idempotent: {}",
                first_difference(&out, &again)
            ),
        }
    }
    let mut lexed = Lexed::new(text, Lexer::of(syntax));
    let graphs = a.parsed.graphs.iter();
    lexed.graphs = graphs
        .map(|g| (g.span.start as usize, g.span.end as usize))
        .collect();
    // The text as the refactorings' and renames' graph checks read it.
    let before = a.parsed.errors.is_empty().then(|| {
        let base = a.parsed.document_base.as_deref();
        parse_doc(text, syntax, base, &a.external)
    });
    for enc in [Encoding::Utf8, Encoding::Utf16] {
        let _ = format::formatting(&a, enc, &opts);
        let diags = diagnostics::diagnostics(&a, docs, enc);
        let lint_off = diagnostics::Options {
            lint_undescribed_terms: false,
            ..diagnostics::Options::default()
        };
        let _ = diagnostics::diagnostics_with(&a, docs, enc, &lint_off);
        let unresolved = imports::Status::Unresolved("x".into());
        for d in imports::diagnostics_with(&a, enc, |_| Some(&unresolved), |_| true) {
            assert!(d.range.start <= d.range.end, "bad import diagnostic range");
        }
        let _ = symbols::document_symbols(&a, enc);
        let _ = symbols::folding_ranges(&a);
        let _ = symbols::workspace_symbols(docs, enc, "a");
        tokens_are_well_formed(text, enc, &semantic::full(&a, docs, enc).data);
        quick_fixes_keep_the_tokens(&a, docs, &lexed, enc, diags);
        for _ in 0..4 {
            let off = pick_offset(rng, text);
            let pos: Position = a.position(enc, off);
            let items = completion_items(Some(completion::complete(&a, docs, enc, pos)));
            if syntax == Syntax::OwlFunctional {
                functional_imports_declare(text, &a, &items, enc);
            } else if matches!(syntax, Syntax::RdfXml | Syntax::OwlXml) {
                xml_completions_keep_the_parse(syntax, text, &a, &items, enc);
            } else {
                imports_keep_the_tokens(&lexed, &items, |p| a.offset(enc, p), pos);
            }
            let _ = hover::hover(&a, docs, enc, pos);
            let _ = navigation::definition(&a, docs, enc, pos, None);
            let _ = navigation::type_definition(&a, docs, enc, pos);
            let _ = navigation::implementations(&a, docs, enc, pos);
            let _ = navigation::references(&a, docs, enc, pos, true);
            let _ = navigation::highlights(&a, enc, pos);
            for rdfxml in [navigation::RdfXml::Edit, navigation::RdfXml::Refuse] {
                let _ = navigation::prepare_rename(&a, enc, pos, rdfxml);
            }
            for item in hierarchy::prepare(&a, docs, enc, pos).into_iter().flatten() {
                for up in hierarchy::supertypes(&item, docs, enc, Some(&a)) {
                    let _ = hierarchy::subtypes(&up, docs, enc, None);
                }
                let _ = hierarchy::subtypes(&item, docs, enc, Some(&a));
            }
            let scope = navigation::PrefixScope {
                file: None,
                file_of: &mut |_| None,
            };
            let name = RENAMES[rng.below(RENAMES.len())];
            let rdfxml = navigation::RdfXml::Edit;
            if let Ok(edit) = navigation::rename(&a, docs, enc, pos, name, scope, rdfxml) {
                let edits = edits_to(Some(&edit), doc_uri(syntax));
                // The IRI renamed is the one at the offset the rename reads `pos` as.
                let target = a.offset(enc, pos).and_then(|at| renamed(&a, at, name));
                // An OWL document is edited from its parse, errors or not.
                let planned = match syntax {
                    Syntax::RdfXml => Some(before.as_ref()),
                    Syntax::OwlFunctional | Syntax::OwlXml => Some(Some(&a.parsed)),
                    _ => None,
                };
                if let Some(before) = planned {
                    planned_rename_keeps_the_graph(&a, text, enc, before, &edits, target)
                        .unwrap_or_else(|m| panic!("renaming to {name:?} {m}\n  edits: {edits:?}"));
                } else {
                    let graph = before.is_some() && syntax != Syntax::JsonLd;
                    let after = lexed
                        .edit(&edits, |p| a.offset(enc, p), graph)
                        .unwrap_or_else(|m| panic!("renaming to {name:?} {m}"));
                    if let Some(before) = before.as_ref().filter(|_| graph)
                        && let Err(m) = keeps_the_graph(&a, text, before, &after, target)
                    {
                        panic!("renaming to {name:?} {m}\n  edits: {edits:?}");
                    }
                }
            }
            // Positions past the end of a line or of the file, as clients sometimes send.
            let wild = Position::new(
                pos.line + rng.below(3) as u32,
                pos.character + rng.below(200) as u32,
            );
            let _ = completion::complete(&a, docs, enc, wild);
            let _ = hover::hover(&a, docs, enc, wild);
            let (from, to) = if rng.below(2) == 0 {
                (pos, wild)
            } else {
                (wild, pos)
            };
            let tokens = semantic::range(&a, docs, enc, Range::new(from, to)).data;
            tokens_are_well_formed(text, enc, &tokens);
            for mode in [InlayLabels::Opaque, InlayLabels::All, InlayLabels::Off] {
                let _ = inlay::inlay_hints(&a, docs, enc, Range::new(from, to), mode);
            }
            code_actions_keep_the_graph(
                &a,
                &lexed,
                enc,
                Range::new(from, to),
                rng.below(2) == 0,
                before.as_ref(),
            );
        }
    }
    let has_errors = |t: &str| {
        let p = parse_doc(t, syntax, None, &PrefixMap::default());
        p.errors.iter().any(|e| match syntax {
            Syntax::JsonLd => e.code == "json-syntax",
            _ => e.severity == Severity::Error,
        })
    };
    let clean = (!has_errors(text)).then_some(&has_errors as &dyn Fn(&str) -> bool);
    let name = format!("doc.{}", extension(syntax));
    if matches!(
        syntax,
        Syntax::RdfXml | Syntax::OwlFunctional | Syntax::OwlXml
    ) {
        fix_all_leaves_rdf_xml(rng, &name, text);
    } else {
        fix_all_keeps_the_tokens(rng, &name, text, lexed.lex, clean);
    }
    // SHACL validation of the document with the corpus, as on save.
    let job = turtle_lsp::features::shacl_validate::Job {
        generation: 1,
        docs: shacl_docs(rng, docs),
        max_triples: u64::MAX,
        enc: if rng.below(2) == 0 {
            Encoding::Utf8
        } else {
            Encoding::Utf16
        },
        unresolved: if rng.below(2) == 0 {
            vec![]
        } else {
            vec!["http://example.invalid/missing".into()]
        },
        soften: true,
    };
    let _ = turtle_lsp::features::shacl_validate::run(&job, &|| false);
    k.remove(doc_uri(syntax));
}

/// The document under test and eight others of the workspace: validating all
/// of them each time costs seconds, and any eight make a workspace.
fn shacl_docs(rng: &mut Rng, k: &Knowledge) -> Vec<(Source, Arc<Analysis>)> {
    let all: Vec<_> = k.docs().map(|(_, s, a)| (s, a.clone())).collect();
    let open = all.iter().position(|(s, _)| *s == Source::Open);
    let mut out: Vec<_> = open.map(|i| all[i].clone()).into_iter().collect();
    for _ in 0..8 {
        if !all.is_empty() {
            out.push(all[rng.below(all.len())].clone());
        }
    }
    out
}

/// Semantic tokens: sorted, non-empty, each inside one line, never overlapping.
fn tokens_are_well_formed(text: &str, enc: Encoding, data: &[lsp_types::SemanticToken]) {
    let lines: Vec<&str> = text
        .split("\r\n")
        .flat_map(|l| l.split(['\r', '\n']))
        .collect();
    let width = |l: &str| match enc {
        Encoding::Utf8 => l.len() as u32,
        Encoding::Utf16 => l.encode_utf16().count() as u32,
    };
    // The width of the line the previous token was on: a megabyte line with a
    // hundred thousand tokens is measured once, not once per token.
    let mut measured: Option<(u32, u32)> = None;
    let (mut line, mut col, mut prev_len) = (0u32, 0u32, 0u32);
    for (i, t) in data.iter().enumerate() {
        if t.delta_line > 0 || i == 0 {
            col = 0;
        } else {
            assert!(
                t.delta_start >= prev_len,
                "token {i} overlaps the previous one"
            );
        }
        line += t.delta_line;
        col += t.delta_start;
        assert!(t.length > 0, "empty token {i}");
        let line_width = match measured {
            Some((l, w)) if l == line => w,
            _ => {
                let l = lines.get(line as usize).expect("token past the last line");
                let w = width(l);
                measured = Some((line, w));
                w
            }
        };
        assert!(col + t.length <= line_width, "token {i} runs past its line");
        prev_len = t.length;
    }
}

/// The quick fixes of every diagnostic of the file (they do not depend on
/// the range asked for) keep the tokens they do not replace, and a
/// declaration one adds goes between document-level statements.
fn quick_fixes_keep_the_tokens(
    a: &Analysis,
    k: &Knowledge,
    lexed: &Lexed,
    enc: Encoding,
    diagnostics: Vec<lsp_types::Diagnostic>,
) {
    let params = CodeActionParams {
        text_document: TextDocumentIdentifier::new(doc_uri(a.parsed.syntax).parse().unwrap()),
        range: Range::default(),
        context: lsp_types::CodeActionContext {
            diagnostics,
            ..Default::default()
        },
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    };
    for c in quickfix::code_actions(a, k, enc, &params) {
        if let CodeActionOrCommand::CodeAction(c) = c
            && let Err(m) = lexed.edit(&refactor::edits_of(a, enc, &c), |p| a.offset(enc, p), false)
        {
            panic!("'{}' {m}", c.title);
        }
    }
}

/// Every refactoring keeps the tokens it does not replace; on a file
/// without syntax errors (parsed `before`), it also keeps the parsed
/// triples.
fn code_actions_keep_the_graph(
    a: &Analysis,
    lexed: &Lexed,
    enc: Encoding,
    range: Range,
    lazy: bool,
    before: Option<&Parsed>,
) {
    let params = CodeActionParams {
        text_document: TextDocumentIdentifier::new(doc_uri(a.parsed.syntax).parse().unwrap()),
        range,
        context: Default::default(),
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    };
    for c in refactor::code_actions(a, enc, &params, lazy) {
        let CodeActionOrCommand::CodeAction(c) = c else {
            continue;
        };
        let edits = refactor::edits_of(a, enc, &c);
        let after = lexed
            .edit(&edits, |p| a.offset(enc, p), before.is_some())
            .unwrap_or_else(|m| panic!("'{}' {m}", c.title));
        if let Some(before) = before
            && let Err(m) = keeps_the_graph(a, lexed.text, before, &after, None)
        {
            panic!("'{}' {m}\n  edits: {edits:?}", c.title);
        }
    }
}

fn env_or<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(default)
}

/// A failing input's report: where it went and its start. The input is saved
/// whole under `CARGO_TARGET_TMPDIR` (the system temp directory is discarded
/// by CI); the message carries the first characters so a CI log is enough to
/// start from.
fn failure_report(
    kind: &str,
    seed: u64,
    iters: usize,
    i: usize,
    ext: &str,
    text: &str,
    why: &str,
) -> String {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    fs::create_dir_all(dir).unwrap();
    let dump = dir.join(format!("chaos-{kind}-{seed}-{i}.{ext}"));
    fs::write(&dump, text).unwrap();
    let head: String = text.chars().take(300).collect();
    let more = if head.len() < text.len() { " ..." } else { "" };
    format!(
        "iteration {i} (seed {seed}, {kind}; replay with CHAOS_SEED={seed} CHAOS_ITERS={iters} CHAOS_ONLY={i}) failed: {why}\n  input ({} bytes): {head:?}{more}\n  saved to {}",
        text.len(),
        dump.display()
    )
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_else(|| "(not a string)".into())
}

/// The documents as a workspace's disk files, for cross-file features.
fn knowledge_of(docs: &[(String, Syntax)]) -> Knowledge {
    let mut k = Knowledge::default();
    for (i, (t, syntax)) in docs.iter().enumerate() {
        let uri = format!("file:///chaos/{i}.{}", extension(*syntax));
        let a = Analysis::with_syntax(
            uri.clone(),
            t,
            Arc::new(PrefixMap::default()),
            true,
            *syntax,
        );
        k.set(&uri, Source::Disk, Arc::new(a));
    }
    k
}

fn extension(syntax: Syntax) -> &'static str {
    match syntax {
        Syntax::Turtle => "ttl",
        Syntax::TriG => "trig",
        Syntax::NTriples => "nt",
        Syntax::NQuads => "nq",
        Syntax::JsonLd => "jsonld",
        Syntax::RdfXml => "rdf",
        Syntax::OwlFunctional => "ofn",
        Syntax::OwlXml => "owx",
    }
}

#[test]
fn mutated_turtle_never_panics_1() {
    mutated_turtle(0);
}

#[test]
fn mutated_turtle_never_panics_2() {
    mutated_turtle(1);
}

#[test]
fn mutated_turtle_never_panics_3() {
    mutated_turtle(2);
}

#[test]
fn mutated_turtle_never_panics_4() {
    mutated_turtle(3);
}

fn mutated_turtle(k: usize) {
    let seed = env_or("CHAOS_SEED", 0x5EED_0007_u64);
    let iters = env_or("CHAOS_ITERS", 2000usize);
    let corpus = corpus();
    let mut base = knowledge_of(&corpus);
    let mut dog = Watchdog::new("turtle", seed, iters);
    for i in iterations(iters, k) {
        let mut rng = Rng::at(seed, i);
        let pick = rng.below(corpus.len());
        let (source, syntax) = &corpus[pick];
        let mut syntax = *syntax;
        let text = mutate(&mut rng, source);
        // Turtle is nearly TriG: read some Turtle files as TriG too.
        if syntax == Syntax::Turtle && rng.below(4) == 0 {
            syntax = Syntax::TriG;
        }
        dog.start(i, &text, extension(syntax));
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            exercise(&mut Rng(seed ^ i as u64 ^ 0x9E37), &text, syntax, &mut base)
        }));
        if let Err(e) = r {
            let ext = extension(syntax);
            panic!(
                "{}",
                failure_report("turtle", seed, iters, i, ext, &text, &panic_message(&*e))
            );
        }
    }
}

/// What the statement splice must get right (see the incremental-keystroke
/// spec): each is inserted, or one of its occurrences deleted.
const HAZARDS: &[&str] = &[
    "\"\"\"",
    "\"",
    "#",
    "<",
    "@prefix ex: <x> .",
    "_:b",
    "{",
    "}",
];

/// One splice hazard: a [`HAZARDS`] entry inserted or deleted, a `.` after a
/// number (`1` then `1.`) inserted or deleted, or a line break before a
/// subject at the start of a line inserted or deleted.
fn hazard(rng: &mut Rng, e: &mut Edited) {
    let t = &e.text;
    let any = char_boundary(t, rng.below(t.len() + 1));
    let delete = rng.below(2) == 0;
    // Where `at` picks among `found`, or `None` when there is none.
    let pick = |rng: &mut Rng, found: Vec<usize>| match found.len() {
        0 => None,
        n => Some(found[rng.below(n)]),
    };
    match rng.below(HAZARDS.len() + 2) {
        n if n < HAZARDS.len() => {
            let h = HAZARDS[n];
            match pick(rng, t.match_indices(h).map(|(i, _)| i).collect()) {
                Some(at) if delete => e.replace(at..at + h.len(), ""),
                _ => e.insert(any, h),
            }
        }
        n if n == HAZARDS.len() => {
            let b = t.as_bytes();
            let digits = (1..=b.len())
                .filter(|&i| b[i - 1].is_ascii_digit())
                .collect();
            match pick(rng, digits) {
                Some(at) if delete && b.get(at) == Some(&b'.') => e.replace(at..at + 1, ""),
                Some(at) => e.insert(at, "."),
                None => e.insert(any, " 1."),
            }
        }
        _ => {
            let b = t.as_bytes();
            let starts = (0..b.len()).filter(|&i| {
                let line = i == 0 || b[i - 1] == b'\n' || (b[i - 1] == b'\r' && b[i] != b'\n');
                line && !b[i].is_ascii_whitespace() && b[i] != b'#'
            });
            match pick(rng, starts.collect()) {
                Some(at) if delete && at > 0 => {
                    let crlf = at > 1 && &b[at - 2..at] == b"\r\n";
                    e.replace(at - if crlf { 2 } else { 1 }..at, "");
                }
                Some(at) => e.insert(at, "\n"),
                None => e.insert(any, "\nex:s"),
            }
        }
    }
}

/// What [`flip`] puts before an `.owl` text: a line of Turtle, JSON-LD or
/// an OWL syntax, or XML again.
const FLIPS: &[&str] = &[
    "@prefix ex: <http://example.org/> .\n",
    "ex:a ex:b ex:c .\n",
    "<http://example.org/a> <http://example.org/b> <http://example.org/c> .\n",
    "{\"@id\": \"http://example.org/a\"}\n",
    "[{\"@id\": \"http://example.org/a\"}]",
    "Prefix(:=<http://example.org/>)\n",
    "Ontology: <http://example.org/o>\n",
    "<?xml version=\"1.0\"?>\n",
    "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
    "#",
    "<",
];

/// An edit of the first bytes of an `.owl` text, where its syntax is read:
/// a line of another syntax put before it, or its start cut.
fn flip(rng: &mut Rng, e: &mut Edited) {
    flip_with(rng, e, FLIPS);
}

/// [`flip`] with the lines `flips`.
fn flip_with(rng: &mut Rng, e: &mut Edited, flips: &[&str]) {
    if rng.below(3) == 0 {
        let end = char_boundary(&e.text, rng.below(40));
        e.replace(0..end, "");
    } else {
        e.insert(0, flips[rng.below(flips.len())]);
    }
}

#[test]
fn edits_match_a_fresh_open_1() {
    edits_match_a_fresh_open(0);
}

#[test]
fn edits_match_a_fresh_open_2() {
    edits_match_a_fresh_open(1);
}

#[test]
fn edits_match_a_fresh_open_3() {
    edits_match_a_fresh_open(2);
}

#[test]
fn edits_match_a_fresh_open_4() {
    edits_match_a_fresh_open(3);
}

/// The least share of the analyses after an edit that the statement splice
/// makes, per shard, so the fallbacks cannot quietly take every edit. The
/// fixture files are small, so most edits are near a directive (the window
/// reaches back to the statement before) and fall back; JSON-LD always
/// does. Measured 2026-10-29: the four shards of a run at CHAOS_ITERS=20000
/// spliced 21.5% to 22.8%; at the default 2,000 iterations, seeds 1 to 6
/// and the fixed one, 18.3% to 24.5% (spread about 1.5 points per shard).
const SPLICE_FLOOR: f64 = 0.15;

/// Shards with fewer analyses after an edit than this skip the floor (a
/// replay of one iteration, say).
const SPLICE_FLOOR_MIN: usize = 200;

/// The edit mode: the mutations, and the splice hazards, applied as LSP
/// changes to the previous text, one to four per batch, one to four
/// batches, with the analysis asked for after some of them; the
/// [`oracle`] then compares the edited document with a fresh open of the
/// text the changes leave, which must also be the text the mutations made.
/// Each shard prints how its analyses were parsed and checks the splice's
/// share against [`SPLICE_FLOOR`].
fn edits_match_a_fresh_open(k: usize) {
    let seed = env_or("CHAOS_SEED", 0x5EED_0019_u64);
    let iters = env_or("CHAOS_ITERS", 2000usize);
    let corpus = corpus();
    let json = jsonld_corpus();
    let xml = rdfxml_corpus();
    let mut dog = Watchdog::new("edits", seed, iters);
    let mut paths: std::collections::BTreeMap<String, usize> = Default::default();
    let (mut spliced, mut edited, mut xml_sessions) = (0, 0, 0);
    for i in iterations(iters, k) {
        let mut rng = Rng::at(seed, i);
        let (source, mut syntax) = match rng.below(16) {
            0 | 1 => (&json[rng.below(json.len())], Syntax::JsonLd),
            2 => (&xml[rng.below(xml.len())], Syntax::RdfXml),
            _ => {
                let (t, s) = &corpus[rng.below(corpus.len())];
                (t, *s)
            }
        };
        if syntax == Syntax::Turtle && rng.below(4) == 0 {
            syntax = Syntax::TriG;
        }
        let enc = [Encoding::Utf8, Encoding::Utf16][rng.below(2)];
        let (snippets, wide) = match syntax {
            Syntax::JsonLd => (JSON_SNIPPETS, false),
            Syntax::RdfXml => (RDFXML_SNIPPETS, true),
            _ => (SNIPPETS, true),
        };
        let mut e = Edited::new(source, Some(enc));
        let mut batches = Vec::new();
        for _ in 0..1 + rng.below(4) {
            for _ in 0..1 + rng.below(4) {
                if syntax == Syntax::RdfXml && rng.below(3) == 0 {
                    flip(&mut rng, &mut e);
                } else if matches!(syntax, Syntax::JsonLd | Syntax::RdfXml) || rng.below(2) == 0 {
                    mutation(&mut rng, &mut e, snippets, wide, Lexer::of(syntax));
                } else {
                    hazard(&mut rng, &mut e);
                }
            }
            if rng.below(16) == 0 {
                e.resend();
            }
            let analyse = rng.below(2) == 0;
            // One batch in four also edits the document beside it.
            let companion = (rng.below(4) == 0).then(|| rng.below(3) as u32);
            batches.push(Batch {
                changes: e.take(),
                analyse,
                companion,
            });
        }
        let ext = extension(syntax);
        dog.start(i, source, ext);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            oracle::check(syntax, source, batches, enc)
        }));
        let why = match r {
            Err(e) => panic_message(&*e),
            Ok(Err(diff)) => format!("differs from a fresh open ({enc:?}): {diff}"),
            Ok(Ok(report)) if report.text != e.text => format!(
                "the edits left another text than the mutations ({enc:?}): {}",
                first_difference(&e.text, &report.text)
            ),
            Ok(Ok(report)) => {
                // RDF/XML is never spliced: its analyses would only dilute
                // the share the floor checks.
                xml_sessions += usize::from(syntax == Syntax::RdfXml);
                if syntax != Syntax::RdfXml {
                    for p in report.paths {
                        *paths.entry(format!("{p:?}")).or_default() += 1;
                        spliced += usize::from(p == ParsePath::Spliced);
                        edited += usize::from(p != ParsePath::Whole);
                    }
                }
                continue;
            }
        };
        panic!(
            "{}",
            failure_report("edits", seed, iters, i, ext, source, &why)
        );
    }
    let share = spliced as f64 / edited.max(1) as f64;
    eprintln!(
        "edits shard {k}: spliced {spliced} of {edited} analyses after an edit ({:.1}%), \
         RDF/XML sessions apart: {xml_sessions}; {paths:?}",
        share * 100.0
    );
    assert!(
        edited < SPLICE_FLOOR_MIN || share >= SPLICE_FLOOR,
        "the splice made {:.1}% of the analyses after an edit, under the floor of {:.0}%: {paths:?}",
        share * 100.0,
        SPLICE_FLOOR * 100.0
    );
}

const JSON_SNIPPETS: &[&str] = &[
    "{",
    "}",
    "[",
    "]",
    ",",
    ":",
    "\"",
    "\\",
    "\\u00",
    "\\ud800",
    "\"@context\"",
    "\"@context\": {",
    "\"@context\": [",
    "\"@context\": null",
    "\"@context\": \"http://example.com/ctx\"",
    "\"@id\"",
    "\"@type\"",
    "\"@value\"",
    "\"@language\"",
    "\"@direction\": \"rtl\"",
    "\"@graph\"",
    "\"@list\"",
    "\"@set\"",
    "\"@reverse\"",
    "\"@nest\"",
    "\"@included\"",
    "\"@container\": \"@language\"",
    "\"@container\": [\"@graph\", \"@id\"]",
    "\"@vocab\": \"http://e/\"",
    "\"@base\": \"http://b/\"",
    "\"@protected\": true",
    "\"@propagate\": false",
    "\"@json\"",
    "\"@none\"",
    "\"@version\": 1.1",
    "\"@import\": \"http://e/i\"",
    "\"http://e/p\"",
    "\"ex:p\"",
    "\"ex\": \"http://e/\"",
    "null",
    "true",
    "false",
    "0",
    "-1.5e300",
    "1e999",
    "12345678901234567890",
    "\"\"",
    "{}",
    "[]",
    "{\"@id\": \"\"}",
    "[{",
    "}]",
    "\n",
    "\r\n",
    "\r",
    "\t",
    " ",
    "//",
    "/*",
    "*/",
    " <http://www.w3.org/ns/shacl#select> ",
];

#[test]
fn mutated_jsonld_never_panics_1() {
    mutated_jsonld(0);
}

#[test]
fn mutated_jsonld_never_panics_2() {
    mutated_jsonld(1);
}

#[test]
fn mutated_jsonld_never_panics_3() {
    mutated_jsonld(2);
}

#[test]
fn mutated_jsonld_never_panics_4() {
    mutated_jsonld(3);
}

fn mutated_jsonld(k: usize) {
    let seed = env_or("CHAOS_SEED", 0x5EED_0013_u64);
    let iters = env_or("CHAOS_ITERS", 1200usize);
    let seeds: Vec<String> = jsonld_corpus();
    // The workspace the JSON-LD document joins: the Turtle fixtures, and the
    // JSON-LD files themselves (those of the fixtures, not the W3C inputs).
    let mut docs: Vec<(String, Syntax)> = corpus()
        .into_iter()
        .filter(|(t, _)| t.len() < 20_000)
        .step_by(3)
        .collect();
    docs.extend(
        sorted_files(&root().join("test/fixtures"), true)
            .into_iter()
            .filter(|p| p.extension().is_some_and(|e| e == "jsonld"))
            .map(|p| (fs::read_to_string(p).unwrap(), Syntax::JsonLd)),
    );
    let mut base = knowledge_of(&docs);
    let mut dog = Watchdog::new("jsonld", seed, iters);
    for i in iterations(iters, k) {
        let mut rng = Rng::at(seed, i);
        let source = &seeds[rng.below(seeds.len())];
        let text = mutate_with(&mut rng, source, JSON_SNIPPETS, false, Lexer::Json);
        dog.start(i, &text, "jsonld");
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            exercise(
                &mut Rng(seed ^ i as u64 ^ 0x9E37),
                &text,
                Syntax::JsonLd,
                &mut base,
            )
        }));
        if let Err(e) = r {
            panic!(
                "{}",
                failure_report(
                    "jsonld",
                    seed,
                    iters,
                    i,
                    "jsonld",
                    &text,
                    &panic_message(&*e)
                )
            );
        }
    }
}

/// Half-typed JSON-LD for [`jsonld_completions_keep_the_document`], read at
/// every offset: the inputs of the completion bugs of the 2026-12-15 audit
/// (a key before its value, a key the object has, a value object, a `@json`
/// literal, a key after a missing comma, a key without quotes or with an
/// escape, a context that is escaped, written twice or not propagated).
const JSON_HALF_TYPED: &[&str] = &[
    r#"{"@context":{"name":"http://example.org/name"},na:123}"#,
    r#"{"@context":{"name":"http://example.org/name"},na:-1.5e+10}"#,
    r#"{"@context":{"name":"http://example.org/name"},na:true}"#,
    r#"{"@context":{"name":"http://example.org/name"},na:null}"#,
    r#"{"@context":{"name":"http://example.org/name"},na:"x"}"#,
    r#"{"@context":{"name":"http://example.org/name"},na: 123}"#,
    r#"{"@context":{"name":"http://example.org/name","na":"http://example.org/nameAlt"},"name":"one","na":"two"}"#,
    r#"{"@context":{"name":"http://example.org/name","val":"@value","lang":"@language"},"name":{"@value":"v","@language":"en"}}"#,
    r#"{"@context":{"name":"http://example.org/name"},"name":{"@value":"v","":"en"}}"#,
    r#"{"@context":{"rdfs":"http://www.w3.org/2000/01/rdf-schema#","data":{"@id":"http://example.org/data","@type":"@json"}},"data":{"@context":{"keep":1},"rdfs:lab":0}}"#,
    "{ \"@context\": {\"foaf\": \"http://xmlns.com/foaf/0.1/\"}, \"@id\": \"http://example.org/a\", \"foaf:mbox\": \"x\"\n \"foaf:na\" }",
    "{ \"@context\": {\"foaf\": \"http://xmlns.com/foaf/0.1/\"}, \"@type\": \"foaf:Person\"\n \"foaf:na\" }",
    r#"{ "@context": {"foaf": "http://xmlns.com/foaf/0.1/"}, "@id": "http://example.org/a", foaf:na }"#,
    r#"{ "@context": {"foaf": "http://xmlns.com/foaf/0.1/"}, "foaf:na": 1, "@type": "foaf:P" }"#,
    r#"{ "@context": {"@vocab": "http://xmlns.com/foaf/0.1/"}, "na": 1 }"#,
    r#"{ "@context": { "name": "urn:name" }, "rdfs:lab": 1 }"#,
    r#"{"@context": {"a": "http://a.example/"}, "@context": {"b": "http://b.example/"}, "@id": "http://example.org/a", "dcterms:tit": 1}"#,
    r#"{"@context":{"@propagate":false,"foaf":"http://example.org/","child":"http://example.org/child"},"child":{"foaf:na":"v"}}"#,
    r#"{"@context":{"@version":1.1,"@propagate":false},"http://example.org/c":{"foaf:na":"v"}}"#,
    r#"{"@context":{"\u0040vocab":"http://example.org/"},"child":{"foaf:na":"v"}}"#,
    r#"[{"rdfs:label":"a"},{"rdfs:lab":"b"}]"#,
    "{ \"a\": 1, /* \"na */ \"foaf:na\": 2 // na\n, \"na\": 3 }",
];

/// Whether an edit that replaces bytes `s..e` of a JSON text with tokens
/// `toks` replaces one word and nothing else: nothing, text inside one
/// string, or a word without quotes, which takes in a colon only when a word
/// that is no JSON value touches it on the right (`foaf:na`). A member's
/// separator and its value are never part of it.
fn replaces_one_word(toks: &[Tok], s: usize, e: usize) -> bool {
    use jsonld::json::TokenKind as J;
    if s == e {
        return true;
    }
    let mut run = toks[toks.partition_point(|t| t.2 <= s)..].iter();
    let Some(first) = run.next() else {
        return false;
    };
    if first.0 == J::String as u8 {
        return first.1 < s && e <= first.2;
    }
    let bare = [J::Number as u8, J::Literal as u8, J::Invalid as u8];
    if first.1 != s || !bare.contains(&first.0) {
        return false;
    }
    let mut end = first.2;
    while end < e {
        let (colon, word) = (run.next(), run.next());
        let joined =
            |c: &Tok, w: &Tok| (c.0, c.1, w.0, w.1) == (J::Colon as u8, end, J::Invalid as u8, c.2);
        match (colon, word) {
            (Some(c), Some(w)) if joined(c, w) => end = w.2,
            _ => return false,
        }
    }
    end == e
}

/// Completion `items` at byte `at` of JSON-LD `text` (document `a`),
/// accepted: the item's text edit with its `additional_text_edits`. Each
/// keeps the document:
///
/// 1. the edit replaces one word ([`replaces_one_word`]), so every member
///    keeps its separator and its value, and the edits keep every token
///    they do not replace ([`Lexed::edit`]);
/// 2. the result has no `json-duplicate-key` the text did not have, and is
///    JSON if the text was;
/// 3. a key of a value object is one of its keywords (`@type`, `@language`,
///    `@direction`, `@index`) or an alias of one: no property. Not a key of
///    an object inside it, which expansion does not read;
/// 4. the triple the word written is the predicate of (a key) or the object
///    of (a type), if there is one, has the IRI the item names;
/// 5. in a comment, and in the JSON of a `@json` literal, nothing is offered.
///
/// 2 and 4 are asked of an item that replaces a word of a text that is JSON
/// and whose contexts load. An item written where nothing was typed is a
/// member with no value yet, and what half-typed text reads as is not the
/// item's doing.
///
/// A parse per item would be up to 200 per offset: the items accepted are
/// the first to add each declaration, and the first, the middle and the
/// last. Returns how many.
fn jsonld_completions_keep_the_document(
    text: &str,
    a: &Analysis,
    lexed: &Lexed,
    enc: Encoding,
    at: usize,
    items: &[CompletionItem],
) -> usize {
    use jsonld::json::TokenKind as J;
    let labels = || items.iter().map(|i| &*i.label).take(8).collect::<Vec<_>>();
    // 5.
    let comment = lexed.toks.iter().any(|t| {
        let open = !text[t.1..t.2].starts_with("/*") || !text[t.1..t.2].ends_with("*/");
        t.0 == J::Comment as u8 && t.1 < at && (at < t.2 || at == t.2 && open)
    });
    assert!(
        !comment || items.is_empty(),
        "at {at}, in a comment: {:?}",
        labels()
    );
    // 3 and 5. The literal `at` is inside: its text, read as JSON, and its
    // value.
    let read = |t: &str| serde_json::from_str::<serde_json::Value>(t).ok();
    let literal = a.parsed.triples.iter().find_map(|t| {
        let Node::Literal {
            value, datatype, ..
        } = &t.o
        else {
            return None;
        };
        let (s, e) = (t.o_span.start as usize, t.o_span.end as usize);
        let json = datatype.as_str().ends_with("#JSON");
        // How many objects and arrays of the literal's text `at` is inside.
        let inside = lexed.toks.iter().filter(|t| s <= t.1 && t.2 <= at);
        let depth: i32 = inside
            .map(|t| {
                let is = |kinds: [J; 2]| i32::from(kinds.iter().any(|k| *k as u8 == t.0));
                is([J::LBrace, J::LBracket]) - is([J::RBrace, J::RBracket])
            })
            .sum();
        (s < at && at < e).then(|| (read(&text[s..e]), value, json, depth))
    });
    if let Some((Some(written), value, json, depth)) = literal {
        // A JSON literal's text is its JSON. Any other object is the value
        // object that holds the literal, and its keys are JSON-LD.
        if json && Some(&written) == read(value).as_ref() {
            assert!(
                items.is_empty(),
                "at {at}, in a JSON literal: {:?}",
                labels()
            );
        } else if let Some(object) = written.as_object() {
            // Not in the key of the value itself (`@value` or an alias): the
            // object is no value object without it.
            let holds = |v: &serde_json::Value| match v {
                serde_json::Value::String(s) => **s == **value,
                _ => true,
            };
            let key = lexed.toks.iter().find(|t| t.1 < at && at <= t.2);
            let key = key.and_then(|t| read(&text[t.1..t.2]));
            let key = key.as_ref().and_then(|k| k.as_str());
            let value_key = key.is_some_and(|k| object.get(k).is_some_and(holds));
            let fits = |i: &&CompletionItem| {
                let own = ["@type", "@language", "@direction", "@index"];
                let named = |s: Option<&str>| s.is_some_and(|s| own.contains(&s));
                match i.kind {
                    Some(CompletionItemKind::PROPERTY) => false,
                    Some(CompletionItemKind::KEYWORD) => {
                        named(Some(&i.label)) || named(i.detail.as_deref())
                    }
                    _ => true,
                }
            };
            let unfit: Vec<&str> = items
                .iter()
                .filter(|i| !fits(i))
                .map(|i| &*i.label)
                .collect();
            // Its own keys: an object or an array inside it is the value
            // of `@value` or `@type`, which have no key slot, or of a key
            // expansion drops with its value (JSON-LD 1.1 expansion, step
            // 13.4). That one is no part of the value object, which is
            // valid without it, and no node object: it is not read, and
            // what is offered in it is what any unread object is offered.
            assert!(
                value_key || depth != 1 || unfit.is_empty(),
                "at {at}, in a value object: {unfit:?}"
            );
        }
    }
    // 4 is not asked where a context of the document is `null` or holds
    // `null` (a reset): what a context reaches after one is not what the
    // text nests, and a context scoped to a type resets the object's own.
    let reset = lexed.toks.windows(3).enumerate().any(|(i, w)| {
        let null = |t: &Tok| t.0 == J::Literal as u8 && &text[t.1..t.2] == "null";
        let context = read(&text[w[0].1..w[0].2]).is_some_and(|k| k == "@context");
        let items = lexed.toks[i + 3..].iter().scan(1i32, |depth, t| {
            let (open, close) = ([J::LBrace, J::LBracket], [J::RBrace, J::RBracket]);
            *depth += i32::from(open.iter().any(|k| *k as u8 == t.0));
            *depth -= i32::from(close.iter().any(|k| *k as u8 == t.0));
            (*depth > 0).then_some((*depth, t))
        });
        let holds_null =
            w[2].0 == J::LBracket as u8 && items.into_iter().any(|(d, t)| d == 1 && null(t));
        context && w[1].0 == J::Colon as u8 && (null(&w[2]) || holds_null)
    });

    let codes = |p: &Parsed, code: &str| p.errors.iter().filter(|e| e.code == code).count();
    let offset = |p: Position| a.offset(enc, p);
    let mut picked = vec![0, items.len() / 2, items.len().saturating_sub(1)];
    let mut declared: Vec<&Vec<TextEdit>> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        if let Some(edits) = &item.additional_text_edits
            && !declared.contains(&edits)
        {
            declared.push(edits);
            picked.push(i);
        }
    }
    picked.sort_unstable();
    picked.dedup();
    let mut accepted = 0;
    for item in picked.into_iter().filter_map(|i| items.get(i)) {
        let Some(lsp_types::CompletionTextEdit::Edit(main)) = &item.text_edit else {
            panic!("at {at}, '{}' has no text edit", item.label);
        };
        let why = |m: &str| format!("at {at}, accepting '{}' {m}", item.label);
        let (Some(s), Some(e)) = (offset(main.range.start), offset(main.range.end)) else {
            panic!("{}", why("edits outside the text"));
        };
        let (s, e) = (s as usize, e as usize);
        // 1.
        assert!(
            replaces_one_word(&lexed.toks, s, e),
            "{}",
            why(&format!("replaces {:?}", &text[s..e]))
        );
        // Text written in a string rewrites that string, which stays one:
        // the edit is the string's, whole. (Typed at the end of a string
        // left open, the text is in it too.)
        let string = lexed
            .toks
            .iter()
            .find(|t| t.0 == J::String as u8 && t.1 < s && e <= t.2);
        let mut spans = match string {
            Some(t) => {
                let new = format!("{}{}{}", &text[t.1..s], main.new_text, &text[e..t.2]);
                let one = lexed.lex.tokens(&new);
                assert!(
                    one.len() == 1 && one[0].0 == J::String as u8,
                    "{}",
                    why(&format!("makes {:?} of {:?}", new, &text[t.1..t.2]))
                );
                vec![(t.1, t.2, new)]
            }
            None => vec![(s, e, main.new_text.clone())],
        };
        for x in item.additional_text_edits.iter().flatten() {
            match (offset(x.range.start), offset(x.range.end)) {
                (Some(from), Some(to)) => {
                    spans.push((from as usize, to as usize, x.new_text.clone()))
                }
                _ => panic!("{}", why("declares outside the text")),
            }
        }
        let spliced = spans
            .iter()
            .map(|(from, to, new)| (*from, *to, new.as_str()));
        let out = match lexed.splice(spliced.collect(), true) {
            Ok(out) => out,
            Err(m) => panic!("{}", why(&m)),
        };
        let syntax = Syntax::JsonLd;
        let re = Analysis::with_syntax(
            doc_uri(syntax).into(),
            &out,
            a.external.clone(),
            true,
            syntax,
        );
        let (before, after) = (&a.parsed, &re.parsed);
        let result = || format!("gives {out:?}");
        accepted += 1;
        // An item written where nothing was typed is a member with no value
        // yet, which takes what follows for its value: what the text then
        // reads as is not the item's doing. Nor is what a text that is not
        // JSON reads as.
        // Where a context of the document does not load or is wrong, no
        // term reads as written, and the prefixes it declares look missing.
        let read = codes(before, "json-syntax") + codes(before, "jsonld-context") == 0;
        if s == e || !read {
            continue;
        }
        // 2.
        assert!(
            codes(after, "json-duplicate-key") <= codes(before, "json-duplicate-key"),
            "{}",
            why(&format!("adds a duplicate key: {}", result()))
        );
        let errors: Vec<&str> = after.errors.iter().map(|e| e.message()).collect();
        assert!(
            codes(after, "json-syntax") == 0,
            "{}",
            why(&format!("breaks the JSON ({errors:?}): {}", result()))
        );
        // 4. The word is written at `s`, after what the other edits add
        // before it: the triple whose predicate (a key) or object (a type)
        // is written there has the item's IRI. Not asked of an item that
        // replaces the key `@context` or `@type`, which takes the context
        // (the one scoped to the type) away with it, or after a reset.
        let named = item.data.as_ref().and_then(|d| d["iri"].as_str());
        let scopes = ["@context", "@type"].contains(&&text[s..e]);
        if let Some(iri) = named.filter(|_| !scopes && !reset) {
            let moved: isize = spans[1..]
                .iter()
                .filter(|x| x.0 <= s)
                .map(|(from, to, new)| new.len() as isize - (to - from) as isize)
                .sum();
            let word = (s as isize + moved) as u32 + u32::from(main.new_text.starts_with('"'));
            // (A key of a type map is where its `rdf:type` triples are
            // written too: those are not the key's.)
            let wrote: Vec<&str> = after
                .triples
                .iter()
                .filter_map(|t| {
                    let types = t.p.as_str().ends_with("#type");
                    match &t.o {
                        _ if t.p_span.start == word && !types => Some(t.p.as_str()),
                        Node::Iri(o) if t.o_span.start == word && types => Some(o.as_str()),
                        _ => None,
                    }
                })
                .collect();
            assert!(
                wrote.is_empty() || wrote.contains(&iri),
                "{}",
                why(&format!("writes {wrote:?}, not <{iri}>: {}", result()))
            );
        }
    }
    accepted
}

/// [`jsonld_completions_keep_the_document`] on what completion offers at
/// the `|` of `marked`, or on `items` given in its place.
fn jsonld_completion_check(marked: &str, items: Option<Vec<CompletionItem>>) {
    let at = marked.find('|').unwrap();
    let text = marked.replacen('|', "", 1);
    let (syntax, enc) = (Syntax::JsonLd, Encoding::Utf8);
    let a = Analysis::with_syntax(doc_uri(syntax).into(), &text, Arc::default(), true, syntax);
    let k = Knowledge::default();
    let pos = a.position(enc, at as u32);
    let offered = || completion_items(Some(completion::complete(&a, &k, enc, pos)));
    let items = items.unwrap_or_else(offered);
    assert!(!items.is_empty(), "nothing is offered in {marked}");
    let lexed = Lexed::new(&text, Lexer::Json);
    jsonld_completions_keep_the_document(&text, &a, &lexed, enc, at, &items);
}

/// A property written at byte `at`, where nothing is typed.
fn property_item(text: &str, at: usize) -> CompletionItem {
    let before = &text[..at];
    let line = before.matches('\n').count() as u32;
    let character = (at - before.rfind('\n').map_or(0, |n| n + 1)) as u32;
    let here = Position { line, character };
    CompletionItem {
        label: "name".into(),
        kind: Some(CompletionItemKind::PROPERTY),
        text_edit: Some(lsp_types::CompletionTextEdit::Edit(TextEdit {
            range: Range::new(here, here),
            new_text: "name".into(),
        })),
        ..Default::default()
    }
}

/// The chaos input of iteration 10371, seed 278230440, reduced: an object
/// under a key of a value object that expansion drops (JSON-LD 1.1
/// expansion, step 13.4: a key that expands to no IRI and no keyword, with
/// its value). It is no part of the value object, which is valid without
/// it, and no node object: it is not read. Its keys are not the value
/// object's, so the check of those does not ask them, whatever is offered.
#[test]
fn the_value_object_check_asks_the_keys_of_the_value_object_only() {
    for dropped in ["@x.y", "x", "@unknown"] {
        let object = format!(r#"{{"@value":"v","{dropped}":{{"|":1,"@index":true}}}}"#);
        jsonld_completion_check(&format!(r#"{{"http://example.com/p":{object}}}"#), None);
    }
    // In an array under such a key, too.
    let marked = r#"{"http://example.com/p":{"@value":"v","x":[{"|":1}]}}"#;
    jsonld_completion_check(marked, None);
    let text = marked.replacen('|', "", 1);
    let item = property_item(&text, marked.find('|').unwrap());
    jsonld_completion_check(marked, Some(vec![item]));
}

/// A key of the value object itself is still asked: a property there fails
/// the check, beside an object the check does not ask.
#[test]
#[should_panic(expected = "in a value object: [\"name\"]")]
fn the_value_object_check_refuses_a_property_in_the_value_object() {
    let marked = r#"{"http://example.com/p":{"@value":"v","x":{"a":1},"|":"w"}}"#;
    let text = marked.replacen('|', "", 1);
    let item = property_item(&text, marked.find('|').unwrap());
    jsonld_completion_check(marked, Some(vec![item]));
}

#[test]
fn jsonld_completions_keep_the_document_1() {
    jsonld_completions(0);
}

#[test]
fn jsonld_completions_keep_the_document_2() {
    jsonld_completions(1);
}

#[test]
fn jsonld_completions_keep_the_document_3() {
    jsonld_completions(2);
}

#[test]
fn jsonld_completions_keep_the_document_4() {
    jsonld_completions(3);
}

/// How many offsets of a mutated text an iteration asks at.
const JSON_OFFSETS: usize = 16;

/// The sweep of [`jsonld_completions_keep_the_document`]. The first
/// iterations ask for completion at every offset on a character boundary of
/// one text each: the half-typed texts ([`JSON_HALF_TYPED`]), then the
/// JSON-LD corpus. The iterations after that pass, when `CHAOS_ITERS` asks
/// for more, each ask at [`JSON_OFFSETS`] offsets of a text of those,
/// mutated.
fn jsonld_completions(k: usize) {
    let seed = env_or("CHAOS_SEED", 0x5EED_0021_u64);
    let mut texts: Vec<String> = JSON_HALF_TYPED.iter().map(|t| t.to_string()).collect();
    texts.extend(jsonld_corpus().into_iter().filter(|t| t.len() < 20_000));
    let iters = env_or("CHAOS_ITERS", texts.len());
    let knowledge = Knowledge::default();
    let mut dog = Watchdog::new("jsonld-completion", seed, iters);
    let mut accepted = 0;
    for i in iterations(iters, k) {
        let mut rng = Rng::at(seed, i);
        let every = i < texts.len();
        let text = match texts.get(i) {
            Some(text) => text.clone(),
            None => {
                let source = &texts[rng.below(texts.len())];
                mutate_with(&mut rng, source, JSON_SNIPPETS, false, Lexer::Json)
            }
        };
        let text = &*text;
        dog.start(i, text, "jsonld");
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let syntax = Syntax::JsonLd;
            let a =
                Analysis::with_syntax(doc_uri(syntax).into(), text, Arc::default(), true, syntax);
            let lexed = Lexed::new(text, Lexer::Json);
            let enc = if rng.below(2) == 0 {
                Encoding::Utf16
            } else {
                Encoding::Utf8
            };
            let offsets: Vec<usize> = if every {
                let all = 0..=text.len();
                all.filter(|&o| text.is_char_boundary(o)).collect()
            } else {
                let pick = |_| char_boundary(text, rng.below(text.len() + 1));
                (0..JSON_OFFSETS).map(pick).collect()
            };
            let mut n = 0;
            for at in offsets {
                let pos = a.position(enc, at as u32);
                let items = completion_items(Some(completion::complete(&a, &knowledge, enc, pos)));
                n += jsonld_completions_keep_the_document(text, &a, &lexed, enc, at, &items);
            }
            n
        }));
        match r {
            Ok(n) => accepted += n,
            Err(e) => panic!(
                "{}",
                failure_report(
                    "jsonld-completion",
                    seed,
                    iters,
                    i,
                    "jsonld",
                    text,
                    &panic_message(&*e)
                )
            ),
        }
    }
    // The check ran: a shard of a whole pass accepts items. (With
    // `CHAOS_ONLY` a shard runs one iteration or none, so the replay line
    // of another shard's failure replays alone.)
    let whole = iterations(iters, k) == shard(iters, k) && iters >= texts.len();
    assert!(accepted > 0 || !whole, "no item was accepted");
}

const SPARQL_SNIPPETS: &[&str] = &[
    "{",
    "}",
    "(",
    ")",
    "[",
    "]",
    ".",
    ";",
    ",",
    "?",
    "$",
    "?x",
    "$x",
    "?x ",
    "<",
    ">",
    "<<",
    ">>",
    "<<(",
    ")>>",
    "{|",
    "|}",
    "~",
    "\"",
    "'",
    "\"\"\"",
    "'''",
    "\\",
    "\\u00",
    "#",
    "\n",
    "\r\n",
    "\t",
    " ",
    "a ",
    "ex:",
    ":x",
    "_:b",
    "[]",
    "()",
    "PREFIX ",
    "PREFIX ex: <http://e/>\n",
    "BASE <http://b/>\n",
    "VERSION \"1.2\"\n",
    "SELECT ",
    "SELECT * ",
    "WHERE ",
    "WHERE { ",
    "OPTIONAL { ",
    "FILTER(",
    "BIND(",
    " AS ?v)",
    "VALUES ?v { ",
    "UNION ",
    "MINUS { ",
    "GRAPH ?g { ",
    "SERVICE <http://s/> { ",
    "GROUP BY ",
    "ORDER BY ",
    "LIMIT 1",
    "OFFSET ",
    "HAVING(",
    "COUNT(*)",
    "COUNT(DISTINCT ?x)",
    "GROUP_CONCAT(?x; SEPARATOR=\",\")",
    "STR(",
    "REGEX(",
    "REGEX(REGEX(REGEX(",
    "!(",
    ":f(REGEX(",
    "EXISTS { ",
    "NOT EXISTS { ",
    "INSERT DATA { ",
    "DELETE WHERE { ",
    "INSERT { ",
    "DELETE { ",
    " ;\n",
    "LOAD <http://l/> ",
    "CLEAR ALL",
    "WITH <http://w/> ",
    "USING ",
    "/",
    "|",
    "^",
    "*",
    "+",
    "!",
    "&&",
    "||",
    "=",
    "!=",
    "<=",
    "1.5e",
    "-.",
    "true",
    "@en",
    "@en--ltr",
    "^^",
    "é",
    "日本",
    "😀",
    "\u{200C}",
    "\u{FFFD}",
    "%4",
    "%41",
];

fn sparql_corpus() -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut out: Vec<String> = ["", "SELECT", "SELECT * WHERE { ?s ?p ?o }"]
        .into_iter()
        .map(str::to_string)
        .collect();
    let mut dirs = vec![
        root.join("test/fixtures/query"),
        root.join("test/fixtures/format"),
    ];
    for suite in [
        "sparql11/syntax-query",
        "sparql11/syntax-update-1",
        "sparql12/syntax-triple-terms-positive",
        "sparql12/version",
    ] {
        dirs.push(root.join("tests/w3c/sparql-tests").join(suite));
    }
    for dir in dirs {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        let mut files: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        files.sort();
        for p in files {
            if p.extension().is_some_and(|e| e == "rq" || e == "ru") {
                out.push(fs::read_to_string(p).unwrap());
            }
        }
    }
    out
}

fn sparql_mutate(rng: &mut Rng, text: &str) -> String {
    mutate_with(rng, text, SPARQL_SNIPPETS, true, Lexer::Sparql)
}

/// Tokens and diagnostics stay inside the text and on character boundaries,
/// tokens never overlap, and formatted text is valid and formats to itself.
/// Then every `sparql::features` entry point runs at random positions, on the
/// query as a file and as the query inside an `sh:select` literal.
fn sparql_exercise(rng: &mut Rng, text: &str, k: &Knowledge) {
    let base = Some("http://example.com/chaos");
    let prefixes = PrefixMap::default();
    let doc = Document::parse(text, &prefixes, base);
    let mut prev_end = 0;
    for t in doc.tokens() {
        assert!(
            t.span.start < t.span.end && t.span.end as usize <= text.len(),
            "token {t:?} out of bounds or empty"
        );
        assert!(
            text.is_char_boundary(t.span.start as usize)
                && text.is_char_boundary(t.span.end as usize),
            "token {t:?} splits a character"
        );
        assert!(
            t.span.start >= prev_end,
            "token {t:?} overlaps the one before"
        );
        prev_end = t.span.end;
    }
    for d in doc.diagnostics() {
        assert!(
            d.span.start <= d.span.end && d.span.end as usize <= text.len(),
            "diagnostic {d:?} out of bounds"
        );
        assert!(
            text.is_char_boundary(d.span.start as usize)
                && text.is_char_boundary(d.span.end as usize),
            "diagnostic {d:?} splits a character"
        );
    }
    let _ = doc.is_update();
    let opts = format::Options::default();
    if let Ok(out) = sparql::format(text, &prefixes, base, &opts) {
        let again = Document::parse(&out, &prefixes, base);
        assert!(
            !again.diagnostics().iter().any(|d| d.level == Level::Error),
            "formatted text has errors:\n{out}"
        );
        let twice =
            sparql::format(&out, &prefixes, base, &opts).expect("formatted text formats again");
        assert!(
            twice == out,
            "formatting is not idempotent: {}",
            first_difference(&out, &twice)
        );
    }

    let external = Arc::new(if rng.below(8) == 0 {
        common_prefixes()
    } else {
        PrefixMap::default()
    });
    let error = |doc: &Document| doc.diagnostics().iter().any(|d| d.level == Level::Error);
    let has_errors = |t: &str| error(&Document::parse(t, &external, base));
    let had = if external.is_empty() {
        error(&doc)
    } else {
        has_errors(text)
    };
    let clean = (!had).then_some(&has_errors as &dyn Fn(&str) -> bool);
    let lexed = Lexed::new(text, Lexer::Sparql);
    let file = Arc::new(SparqlAnalysis::new(
        "file:///chaos/q.rq".into(),
        text,
        external.clone(),
    ));
    let embedded = Arc::new(SparqlAnalysis::embedded(
        "file:///chaos/shapes.ttl".into(),
        text,
        external.clone(),
    ));
    for q in [&file, &embedded] {
        for enc in [Encoding::Utf8, Encoding::Utf16] {
            sparql_features_at_random(rng, k, q, enc, &file, &lexed, clean);
        }
    }
    fix_all_keeps_the_tokens(rng, "q.rq", text, Lexer::Sparql, clean);
}

/// The features at random positions of `q` (the text `lexed`), each edit
/// checked against its tokens; `clean`, for a query without syntax errors,
/// tells whether an edited text has one.
fn sparql_features_at_random(
    rng: &mut Rng,
    k: &Knowledge,
    q: &Arc<SparqlAnalysis>,
    enc: Encoding,
    others: &Arc<SparqlAnalysis>,
    lexed: &Lexed,
    clean: Option<&dyn Fn(&str) -> bool>,
) {
    let text = lexed.text;
    let edited = |what: &str, edits: &[TextEdit]| {
        let after = lexed
            .edit(edits, |p| q.offset(enc, p), clean.is_some())
            .unwrap_or_else(|m| panic!("{what} {m}"));
        assert!(
            !clean.is_some_and(|f| f(&after)),
            "{what} left a syntax error in a query without one: {}\n  edits: {edits:?}",
            first_difference(text, &after)
        );
    };
    let others = std::slice::from_ref(others);
    let _ = sparql_features::document_symbols(q, enc);
    let _ = sparql_features::folding_ranges(q);
    let _ = sparql_features::formatting(q, enc, &format::Options::default());
    tokens_are_well_formed(
        text,
        enc,
        &sparql_features::semantic_tokens_full(q, k, enc).data,
    );
    let _ = sparql_features::term_references("http://example.com/chaos#x", true, others, enc);
    let mut edit = WorkspaceEdit::default();
    let _ = sparql_features::rdf_term_rename(
        "http://example.com/chaos#x",
        "http://example.com/chaos#y",
        others,
        enc,
        &mut edit,
    );
    for _ in 0..3 {
        let pos = q.position(enc, pick_offset(rng, text));
        // Past the end of a line or of the file, as clients sometimes send.
        let wild = Position::new(
            pos.line + rng.below(3) as u32,
            pos.character + rng.below(200) as u32,
        );
        for at in [pos, wild] {
            let params = CompletionParams {
                text_document_position: TextDocumentPositionParams::new(
                    TextDocumentIdentifier::new(q.uri.parse().unwrap()),
                    at,
                ),
                work_done_progress_params: Default::default(),
                partial_result_params: Default::default(),
                context: None,
            };
            let items = completion_items(sparql_features::completion(q, k, enc, &params));
            imports_keep_the_tokens(lexed, &items, |p| q.offset(enc, p), at);
            let _ = sparql_features::hover(q, k, enc, at);
            let _ = sparql_features::definition(q, k, enc, at, None);
            let _ = sparql_features::references(q, k, enc, at, true, others);
            let _ = sparql_features::highlights(q, enc, at);
            let _ = sparql_features::prepare_rename(q, enc, at);
            let name = RENAMES[rng.below(RENAMES.len())];
            let rdfxml = navigation::RdfXml::Edit;
            if let Ok(edit) = sparql_features::rename(q, k, enc, at, name, None, others, rdfxml) {
                edited(
                    &format!("renaming to {name:?}"),
                    &edits_to(Some(&edit), &q.uri),
                );
            }
        }
        let (from, to) = if rng.below(2) == 0 {
            (pos, wild)
        } else {
            (wild, pos)
        };
        let range = Range::new(from, to);
        tokens_are_well_formed(
            text,
            enc,
            &sparql_features::semantic_tokens_range(q, k, enc, range).data,
        );
        for mode in [InlayLabels::Opaque, InlayLabels::All, InlayLabels::Off] {
            let _ = sparql_features::inlay_hints(q, k, enc, range, mode);
        }
        let params = CodeActionParams {
            text_document: TextDocumentIdentifier::new(q.uri.parse().unwrap()),
            range,
            context: lsp_types::CodeActionContext {
                diagnostics: touching(
                    sparql_features::diagnostics(q, k, enc, &Default::default()),
                    range,
                ),
                ..Default::default()
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        let lazy = rng.below(2) == 0;
        for action in sparql_features::code_actions(q, k, enc, &params, lazy) {
            if let CodeActionOrCommand::CodeAction(a) = action {
                let a = sparql_features::resolve_code_action(q, enc, a);
                edited(
                    &format!("'{}'", a.title),
                    &edits_to(a.edit.as_ref(), &q.uri),
                );
            }
        }
    }
}

/// The diagnostics that touch `range` (either way round), as a client sends
/// them with a code action request: each one's fixes are applied and
/// parsed, so all of a file's would cost diagnostics times text.
fn touching(
    mut diagnostics: Vec<lsp_types::Diagnostic>,
    range: Range,
) -> Vec<lsp_types::Diagnostic> {
    let (lo, hi) = if range.start <= range.end {
        (range.start, range.end)
    } else {
        (range.end, range.start)
    };
    diagnostics.retain(|d| d.range.start <= hi && lo <= d.range.end);
    diagnostics
}

#[test]
fn code_actions_get_only_the_diagnostics_in_their_range() {
    let line = |l| Range::new(Position::new(l, 0), Position::new(l, 3));
    let [small, big] = [350, 1400].map(|n| {
        let text = "PREFIX ex: <http://e/>\n".repeat(n);
        let q = SparqlAnalysis::new("file:///q.rq".into(), &text, Default::default());
        let all = sparql_features::diagnostics(
            &q,
            &Knowledge::default(),
            Encoding::Utf8,
            &Default::default(),
        );
        assert!(all.len() >= n - 1, "{n} lines, {} diagnostics", all.len());
        touching(all, line(10)).len()
    });
    assert!(small > 0, "no diagnostic on line 10");
    assert_eq!(
        small, big,
        "a one-line range's diagnostics grow with the file"
    );
}

#[test]
fn mutated_sparql_never_panics_1() {
    mutated_sparql(0);
}

#[test]
fn mutated_sparql_never_panics_2() {
    mutated_sparql(1);
}

#[test]
fn mutated_sparql_never_panics_3() {
    mutated_sparql(2);
}

#[test]
fn mutated_sparql_never_panics_4() {
    mutated_sparql(3);
}

fn mutated_sparql(k: usize) {
    let seed = env_or("CHAOS_SEED", 0x5EED_0011_u64);
    let iters = env_or("CHAOS_ITERS", 2000usize);
    let corpus = sparql_corpus();
    // Names the queries can resolve: the Turtle fixtures.
    let docs: Vec<(String, Syntax)> = self::corpus().into_iter().step_by(2).collect();
    let known = knowledge_of(&docs);
    let mut dog = Watchdog::new("sparql", seed, iters);
    for i in iterations(iters, k) {
        let mut rng = Rng::at(seed, i);
        let pick = rng.below(corpus.len());
        let text = sparql_mutate(&mut rng, &corpus[pick]);
        // shortcut: an update is saved as .rq too; telling them apart parses, which can hang.
        dog.start(i, &text, "rq");
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            sparql_exercise(&mut Rng(seed ^ i as u64 ^ 0x9E37), &text, &known)
        }));
        if let Err(e) = r {
            let ext = if sparql::Document::parse(&text, &PrefixMap::default(), None).is_update() {
                "ru"
            } else {
                "rq"
            };
            panic!(
                "{}",
                failure_report("sparql", seed, iters, i, ext, &text, &panic_message(&*e))
            );
        }
    }
}

/// RDF/XML inputs: documents written here (Protégé-style with a DOCTYPE and
/// entities, `parseType` Resource, Collection, Literal and Triple, `rdf:li`,
/// nested and labelled blank nodes, `xml:lang`, a base direction) and the
/// fixtures' `.rdf` and `.owl` files. Only committed files: a seed picks the
/// same input on any machine ([`rdfxml_downloaded`] is apart).
fn rdfxml_corpus() -> Vec<String> {
    const RDF_NS: &str = "xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"";
    let mut out: Vec<String> = vec![
        String::new(),
        format!("<rdf:RDF {RDF_NS}/>"),
        format!(
            "\u{feff}<?xml version=\"1.0\"?>\n<rdf:RDF {RDF_NS} xmlns:ex=\"http://example.org/\">\n  <ex:A rdf:about=\"http://example.org/a\" ex:name=\"a\"/>\n</rdf:RDF>\n"
        ),
        format!(
            r##"<?xml version="1.0"?>
<!DOCTYPE rdf:RDF [
    <!ENTITY owl "http://www.w3.org/2002/07/owl#" >
    <!ENTITY xsd "http://www.w3.org/2001/XMLSchema#" >
    <!ENTITY rdfs "http://www.w3.org/2000/01/rdf-schema#" >
    <!ENTITY ex 'http://example.org/onto#' >
]>
<rdf:RDF xmlns="http://example.org/onto#"
     xml:base="http://example.org/onto"
     {RDF_NS}
     xmlns:owl="http://www.w3.org/2002/07/owl#"
     xmlns:xsd="http://www.w3.org/2001/XMLSchema#"
     xmlns:rdfs="http://www.w3.org/2000/01/rdf-schema#">
    <owl:Ontology rdf:about="http://example.org/onto">
        <owl:imports rdf:resource="http://example.org/other"/>
    </owl:Ontology>
    <!-- http://example.org/onto#partOf -->
    <owl:ObjectProperty rdf:about="&ex;partOf">
        <rdfs:domain rdf:resource="&ex;Part"/>
        <rdfs:range rdf:resource="&owl;Thing"/>
    </owl:ObjectProperty>
    <owl:DatatypeProperty rdf:about="#size">
        <rdfs:range rdf:resource="&xsd;integer"/>
    </owl:DatatypeProperty>
    <owl:Class rdf:about="&ex;Part">
        <rdfs:subClassOf>
            <owl:Restriction>
                <owl:onProperty rdf:resource="&ex;partOf"/>
                <owl:someValuesFrom rdf:resource="&ex;Whole"/>
            </owl:Restriction>
        </rdfs:subClassOf>
        <rdfs:label xml:lang="en">part</rdfs:label>
        <rdfs:comment rdf:datatype="&xsd;string">A part of a whole.</rdfs:comment>
    </owl:Class>
    <owl:Class rdf:about="&ex;Whole">
        <owl:equivalentClass>
            <owl:Class>
                <owl:unionOf rdf:parseType="Collection">
                    <rdf:Description rdf:about="&ex;Part"/>
                    <rdf:Description rdf:about="&ex;Other"/>
                </owl:unionOf>
            </owl:Class>
        </owl:equivalentClass>
    </owl:Class>
    <owl:NamedIndividual rdf:about="&ex;wheel">
        <rdf:type rdf:resource="&ex;Part"/>
        <size rdf:datatype="&xsd;integer">12</size>
    </owl:NamedIndividual>
</rdf:RDF>
"##
        ),
        format!(
            r##"<rdf:RDF {RDF_NS} xmlns:ex="http://example.org/" xml:lang="fr">
  <rdf:Description rdf:about="http://example.org/a" ex:title="Titre">
    <ex:address rdf:parseType="Resource">
      <ex:city xml:lang="en">Paris</ex:city>
      <ex:zip>75001</ex:zip>
    </ex:address>
    <ex:members>
      <rdf:Bag>
        <rdf:li rdf:resource="http://example.org/m1"/>
        <rdf:li>second</rdf:li>
        <rdf:li><ex:Person ex:name="Ann"/></rdf:li>
      </rdf:Bag>
    </ex:members>
    <ex:knows rdf:nodeID="k"/>
    <ex:note rdf:parseType="Literal"><b xmlns="http://www.w3.org/1999/xhtml">bold</b> text</ex:note>
    <ex:said rdf:ID="s1">hello</ex:said>
  </rdf:Description>
  <rdf:Description rdf:nodeID="k">
    <ex:name>Bob</ex:name>
    <ex:friend><rdf:Description><ex:friend><rdf:Description><ex:name>Deep</ex:name></rdf:Description></ex:friend></rdf:Description></ex:friend>
  </rdf:Description>
</rdf:RDF>
"##
        ),
        format!(
            r##"<rdf:RDF {RDF_NS} xmlns:its="http://www.w3.org/2005/11/its" xmlns:ex="http://example.org/" rdf:version="1.2" its:version="2.0">
  <rdf:Description rdf:about="http://example.org/s">
    <ex:says rdf:parseType="Triple">
      <rdf:Description rdf:about="http://example.org/a"><ex:p rdf:resource="http://example.org/b"/></rdf:Description>
    </ex:says>
    <ex:name xml:lang="ar" its:dir="rtl">نص</ex:name>
    <ex:p rdf:resource="http://example.org/o" rdf:annotation="http://example.org/r"/>
  </rdf:Description>
</rdf:RDF>
"##
        ),
        rdfxml_entity_shapes(),
    ];
    let files = sorted_files(&root().join("test/fixtures"), true)
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "rdf" || e == "owl"));
    for p in files {
        out.push(fs::read_to_string(p).unwrap());
    }
    out
}

/// Entities in the shapes that cost the scanner work: a ladder of 40
/// entities over an empty one (each expanding to two of the one below), used
/// low enough to stay cheap, so that a snippet `&e40;` dropped into it costs
/// 2^41 steps without a bound on expansion work; and runs of references to
/// markup entities (an element, a comment), which a scanner that searches
/// on from each reference reads in quadratic time.
fn rdfxml_entity_shapes() -> String {
    let mut ladder = String::from("<!ENTITY e0 \"\">");
    for i in 1..=40 {
        ladder += &format!("<!ENTITY e{i} \"&e{0};&e{0};\">", i - 1);
    }
    format!(
        r##"<!DOCTYPE rdf:RDF [{ladder}<!ENTITY m "<ex:q>v</ex:q>"><!ENTITY c "<!---->"><!ENTITY deep "<ex:r>&e8;</ex:r>">]>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/">
  <rdf:Description rdf:about="http://example.org/s" ex:p="a&e8;b">
    <ex:t>a&e8;b</ex:t>
    &deep;
    {}
    {}
  </rdf:Description>
</rdf:RDF>
"##,
        "&m;".repeat(500),
        "&c;".repeat(500),
    )
}

/// FOAF from `test/corpus`, when it was downloaded (`npm run corpus`).
fn rdfxml_downloaded() -> Option<String> {
    fs::read_to_string(root().join("test/corpus/foaf.rdf")).ok()
}

const RDFXML_SNIPPETS: &[&str] = &[
    "<",
    ">",
    "/>",
    "</",
    "\"",
    "'",
    "&",
    "&ex;",
    "&#35;",
    "&amp;",
    "<!--",
    "-->",
    "<![CDATA[",
    "]]>",
    "<?xml version=\"1.0\"?>",
    "<!DOCTYPE rdf:RDF [<!ENTITY ex 'http://example.org/'>]>",
    "<!ENTITY a \"&b;\">",
    "<!ENTITY % p \"x\">",
    "&e40;",
    " ex:p=\"&e40;\"",
    "&m;",
    "&c;",
    " rdf:about=\"#x\"",
    " rdf:about=\"&ex;y\"",
    " rdf:resource=\"\"",
    " rdf:resource=\"http://example.org/r\"",
    " rdf:parseType=\"Resource\"",
    " rdf:parseType=\"Collection\"",
    " rdf:parseType=\"Literal\"",
    " rdf:parseType=\"Triple\"",
    " rdf:nodeID=\"n\"",
    " rdf:ID=\"i\"",
    " rdf:datatype=\"http://www.w3.org/2001/XMLSchema#integer\"",
    " xml:lang=\"en\"",
    " xml:base=\"http://example.org/b/\"",
    " xmlns:ex=\"http://example.org/\"",
    " rdf:version=\"1.2\"",
    " its:dir=\"rtl\"",
    "<rdf:Description>",
    "</rdf:Description>",
    "<rdf:Description rdf:about=\"http://example.org/d\">",
    "<ex:p>",
    "</ex:p>",
    "<ex:p rdf:parseType=\"Triple\"><rdf:Description rdf:about=\"http://example.org/s\">",
    "<ex:q rdf:resource=\"http://example.org/o\"/>",
    "<rdf:li>",
    "</rdf:li>",
    "<owl:Class rdf:about=\"#C\"><rdfs:subClassOf><owl:Restriction>",
    "</owl:Restriction></rdfs:subClassOf></owl:Class>",
    "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
    "</rdf:RDF>",
    "\u{feff}",
    "é",
    "😀",
    "\n",
    "\r\n",
    "\t",
    " ",
    "Prefix(",
    "Ontology(",
];

#[test]
fn mutated_rdfxml_never_panics_1() {
    mutated_rdfxml(0);
}

#[test]
fn mutated_rdfxml_never_panics_2() {
    mutated_rdfxml(1);
}

#[test]
fn mutated_rdfxml_never_panics_3() {
    mutated_rdfxml(2);
}

#[test]
fn mutated_rdfxml_never_panics_4() {
    mutated_rdfxml(3);
}

fn mutated_rdfxml(k: usize) {
    let seed = env_or("CHAOS_SEED", 0x5EED_0019_u64);
    let iters = env_or("CHAOS_ITERS", 1200usize);
    let seeds = rdfxml_corpus();
    // Three times in four, a seed with triples: half the seeds have none on
    // purpose (an empty root, the OWL syntaxes), and mutations cut the rest.
    let readable: Vec<&String> = seeds
        .iter()
        .filter(|t| {
            !parse_doc(t, Syntax::RdfXml, None, &PrefixMap::default())
                .triples
                .is_empty()
        })
        .collect();
    // One iteration in eight mutates FOAF instead, when it was downloaded. The
    // draw is made either way, so every other iteration's input is the same
    // on a machine without it, and FOAF stays out of the workspace.
    let downloaded = rdfxml_downloaded();
    // The workspace the RDF/XML document joins: some of the Turtle fixtures,
    // and the RDF/XML inputs themselves.
    let mut docs: Vec<(String, Syntax)> = corpus()
        .into_iter()
        .filter(|(t, _)| t.len() < 20_000)
        .step_by(3)
        .collect();
    docs.extend(seeds.iter().map(|t| (t.clone(), Syntax::RdfXml)));
    let mut base = knowledge_of(&docs);
    let mut dog = Watchdog::new("rdfxml", seed, iters);
    for i in iterations(iters, k) {
        let mut rng = Rng::at(seed, i);
        let foaf = rng.below(8) == 0;
        let source = if rng.below(4) == 0 {
            &seeds[rng.below(seeds.len())]
        } else {
            readable[rng.below(readable.len())]
        };
        let source = match &downloaded {
            Some(text) if foaf => text,
            _ => source,
        };
        let text = mutate_with(&mut rng, source, RDFXML_SNIPPETS, true, Lexer::Turtle);
        dog.start(i, &text, "rdf");
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            exercise(
                &mut Rng(seed ^ i as u64 ^ 0x9E37),
                &text,
                Syntax::RdfXml,
                &mut base,
            );
            renames_keep_the_graph(&mut Rng(seed ^ i as u64 ^ 0x5A17), source, Syntax::RdfXml);
        }));
        if let Err(e) = r {
            panic!(
                "{}",
                failure_report("rdfxml", seed, iters, i, "rdf", &text, &panic_message(&*e))
            );
        }
    }
}

/// OWL Functional documents to mutate: a head as OWL API writes it with an
/// axiom of each kind, the W3C test inputs, and shapes the mutations cut.
fn functional_corpus() -> Vec<String> {
    let mut out: Vec<String> = [
        "",
        "Ontology()",
        "Prefix(:=<http://example.org/>)\nOntology(<http://example.org/o>\nDeclaration(Class(:A))\n)",
        "Ontology(SubClassOf(Annotation(Annotation(rdfs:comment \"why\") rdfs:label \"a\"@en) <http://example.org/A> ObjectComplementOf(ObjectComplementOf(<http://example.org/B>))))",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    out.push(FUNCTIONAL_AXIOMS.to_string());
    for path in sorted_files(&root().join("tests/w3c/owl2/fs"), false) {
        out.push(fs::read_to_string(path).unwrap());
    }
    out
}

/// One axiom of each kind, in the head OWL API writes.
const FUNCTIONAL_AXIOMS: &str = "Prefix(:=<http://example.org/o#>)
Prefix(owl:=<http://www.w3.org/2002/07/owl#>)
Prefix(rdf:=<http://www.w3.org/1999/02/22-rdf-syntax-ns#>)
Prefix(xml:=<http://www.w3.org/XML/1998/namespace>)
Prefix(xsd:=<http://www.w3.org/2001/XMLSchema#>)
Prefix(rdfs:=<http://www.w3.org/2000/01/rdf-schema#>)


Ontology(<http://example.org/o>
<http://example.org/o/1.0>
Import(<http://example.org/i>)
Annotation(rdfs:label \"o\"@en)

# Class: :A (a thing)

Declaration(Class(:A))
Declaration(ObjectProperty(:p))
Declaration(DataProperty(:dp))
Declaration(NamedIndividual(:i))
AnnotationAssertion(rdfs:label :A \"a \\\"thing\\\"\"@en)
SubClassOf(:A ObjectIntersectionOf(:B ObjectSomeValuesFrom(:p ObjectUnionOf(:C ObjectOneOf(:i _:j)))))
EquivalentClasses(:A ObjectMinCardinality(1 :p :B) DataHasValue(:dp \"1\"^^xsd:integer))
DisjointUnion(:A :B :C)
SubObjectPropertyOf(ObjectPropertyChain(:p ObjectInverseOf(:q)) :r)
DataPropertyRange(:dp DatatypeRestriction(xsd:integer xsd:minInclusive \"0\"^^xsd:integer))
DatatypeDefinition(:dt DataUnionOf(xsd:string DataOneOf(\"a\" \"b\")))
HasKey(:A (:p) (:dp))
ClassAssertion(:A :i)
NegativeDataPropertyAssertion(:dp :i \"x\")
DLSafeRule(Body(ClassAtom(:A Variable(:x)))Head(ClassAtom(:B Variable(:x))))
)
";

const FUNCTIONAL_SNIPPETS: &[&str] = &[
    "(",
    ")",
    "((",
    "))",
    "\"",
    "\\",
    "<",
    ">",
    "^^",
    "^",
    "@",
    "@en",
    "_:",
    ":",
    "=",
    "#",
    "Prefix(",
    "Ontology(",
    "SubClassOf(",
    "ObjectIntersectionOf(",
    "Annotation(",
    "DLSafeRule(Body(",
    "HasKey(:A () ())",
    "-1",
    "10abc",
    "é",
    "😀",
    "\n",
    "\r",
    " ",
];

#[test]
fn mutated_functional_never_panics_1() {
    mutated_functional(0);
}

#[test]
fn mutated_functional_never_panics_2() {
    mutated_functional(1);
}

#[test]
fn mutated_functional_never_panics_3() {
    mutated_functional(2);
}

#[test]
fn mutated_functional_never_panics_4() {
    mutated_functional(3);
}

#[test]
fn edits_match_a_fresh_open_functional_1() {
    edits_match_a_fresh_open_functional(0);
}

#[test]
fn edits_match_a_fresh_open_functional_2() {
    edits_match_a_fresh_open_functional(1);
}

#[test]
fn edits_match_a_fresh_open_functional_3() {
    edits_match_a_fresh_open_functional(2);
}

#[test]
fn edits_match_a_fresh_open_functional_4() {
    edits_match_a_fresh_open_functional(3);
}

/// The edit mode of [`edits_match_a_fresh_open`] on OWL Functional
/// documents: the mutations as LSP changes to the previous text, one to
/// four per batch, one to four batches, the analysis asked for after some;
/// the edited document against a fresh open of the text the changes leave.
/// One document in two is named `.owl`, and one edit in four there puts a
/// line of another syntax before it or cuts its start, so the syntax is
/// decided again at each change. The mapping is not spliced: each analysis
/// reads the whole text.
fn edits_match_a_fresh_open_functional(k: usize) {
    let syntax = Syntax::OwlFunctional;
    let seed = env_or("CHAOS_SEED", 0x5EED_0019_u64);
    let iters = env_or("CHAOS_ITERS", 2000usize);
    let seeds = functional_corpus();
    let mut dog = Watchdog::new("edits-functional", seed, iters);
    let mut owl = 0;
    let mut sessions = 0;
    for i in iterations(iters, k) {
        sessions += 1;
        let mut rng = Rng::at(seed, i ^ 0x0F17_0000);
        let source = &seeds[rng.below(seeds.len())];
        let as_owl = rng.below(2) == 0;
        owl += usize::from(as_owl);
        let enc = [Encoding::Utf8, Encoding::Utf16][rng.below(2)];
        let mut e = Edited::new(source, Some(enc));
        let mut batches = Vec::new();
        for _ in 0..1 + rng.below(4) {
            for _ in 0..1 + rng.below(4) {
                if as_owl && rng.below(4) == 0 {
                    flip(&mut rng, &mut e);
                } else {
                    mutation(&mut rng, &mut e, FUNCTIONAL_SNIPPETS, true, Lexer::Turtle);
                }
            }
            if rng.below(16) == 0 {
                e.resend();
            }
            let analyse = rng.below(2) == 0;
            batches.push(Batch {
                changes: e.take(),
                analyse,
                companion: None,
            });
        }
        // An `.owl` name: its syntax comes from its text at each change.
        let named = if as_owl { Syntax::RdfXml } else { syntax };
        let ext = if as_owl { "owl" } else { "ofn" };
        dog.start(i, source, ext);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            oracle::check(named, source, batches, enc)
        }));
        let why = match r {
            Err(e) => panic_message(&*e),
            Ok(Err(diff)) => format!("differs from a fresh open ({enc:?}): {diff}"),
            Ok(Ok(report)) if report.text != e.text => format!(
                "the edits left another text than the mutations ({enc:?}): {}",
                first_difference(&e.text, &report.text)
            ),
            // The workspace turns a panic in an analysis into a failed
            // analysis, which a fresh open fails alike: the final text is
            // analysed again outside it.
            Ok(Ok(report)) => match std::panic::catch_unwind(|| {
                let uri = format!("file:///chaos/doc.{ext}");
                Analysis::new(uri, &report.text, Arc::default(), false)
            }) {
                Ok(_) => continue,
                Err(e) => format!("the final text: {}", panic_message(&*e)),
            },
        };
        panic!(
            "{}",
            failure_report("edits-functional", seed, iters, i, ext, source, &why)
        );
    }
    eprintln!("functional edits shard {k}: {sessions} sessions, {owl} of them as .owl");
}

/// Mutated OWL Functional documents through every feature, as a `.ofn`
/// file, and renamed in it alone, as is its seed
/// ([`renames_keep_the_graph`]); one in four is also edited as LSP changes and checked against a
/// fresh open, with the document named `.owl` one time in two, so the
/// syntax its text gives is decided again at each change.
fn mutated_functional(k: usize) {
    let seed = env_or("CHAOS_SEED", 0x5EED_0019_u64);
    let iters = env_or("CHAOS_ITERS", 1200usize);
    let seeds = functional_corpus();
    // The workspace the document joins: some of the Turtle fixtures.
    let docs: Vec<(String, Syntax)> = corpus()
        .into_iter()
        .filter(|(t, _)| t.len() < 20_000)
        .step_by(3)
        .collect();
    let mut base = knowledge_of(&docs);
    let mut dog = Watchdog::new("functional", seed, iters);
    for i in iterations(iters, k) {
        let mut rng = Rng::at(seed, i);
        let source = &seeds[rng.below(seeds.len())];
        let text = mutate_with(&mut rng, source, FUNCTIONAL_SNIPPETS, true, Lexer::Turtle);
        let edits = rng.below(4) == 0;
        let as_owl = rng.below(2) == 0;
        dog.start(i, &text, "ofn");
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            exercise(
                &mut Rng(seed ^ i as u64 ^ 0x0F17),
                &text,
                Syntax::OwlFunctional,
                &mut base,
            );
            let mut renames = Rng(seed ^ i as u64 ^ 0x0F5A);
            renames_keep_the_graph(&mut renames, &text, Syntax::OwlFunctional);
            renames_keep_the_graph(&mut renames, source, Syntax::OwlFunctional);
            if !edits {
                return Ok(());
            }
            let enc = [Encoding::Utf8, Encoding::Utf16][rng.below(2)];
            let mut e = Edited::new(source, Some(enc));
            let mut batches = Vec::new();
            for _ in 0..1 + rng.below(4) {
                for _ in 0..1 + rng.below(4) {
                    mutation(&mut rng, &mut e, FUNCTIONAL_SNIPPETS, true, Lexer::Turtle);
                }
                let analyse = rng.below(2) == 0;
                batches.push(Batch {
                    changes: e.take(),
                    analyse,
                    companion: None,
                });
            }
            // An `.owl` name: its syntax comes from its text at each change.
            let syntax = if as_owl {
                Syntax::RdfXml
            } else {
                Syntax::OwlFunctional
            };
            match oracle::check(syntax, source, batches, enc) {
                Err(diff) => Err(format!("differs from a fresh open ({enc:?}): {diff}")),
                Ok(report) if report.text != e.text => Err(format!(
                    "the edits left another text than the mutations ({enc:?}): {}",
                    first_difference(&e.text, &report.text)
                )),
                Ok(_) => Ok(()),
            }
        }));
        let why = match r {
            Ok(Ok(())) => continue,
            Ok(Err(why)) => why,
            Err(e) => panic_message(&*e),
        };
        panic!(
            "{}",
            failure_report("functional", seed, iters, i, "ofn", &text, &why)
        );
    }
}

// ---------------------------------------------------------------------------
// OWL/XML: the OWL Functional shards' checks, on documents of the XML
// serialization.

/// OWL/XML documents to mutate, written for this test: one with every
/// family of construct (a DOCTYPE with entities, `xml:base` on the root and
/// inside, prefixes, imports, annotated and nested annotations, anonymous
/// individuals), the rows of the literal table, a namespace prefix on the
/// elements after a BOM with CRLF line ends, entities that cost the scanner
/// work, and a document with an error of each kind the mapping refuses
/// (SWRL among them). Then the fixtures' `.owx` files.
fn owlxml_corpus() -> Vec<String> {
    let mut out: Vec<String> = vec![
        String::new(),
        format!("<Ontology {OWL_NS}/>"),
        OWLXML_DOCUMENT.to_string(),
        OWLXML_LITERALS.to_string(),
        OWLXML_PREFIXED.to_string(),
        owlxml_entity_shapes(),
        OWLXML_ERRORS.to_string(),
    ];
    let files = sorted_files(&root().join("test/fixtures"), true)
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "owx"));
    for p in files {
        out.push(fs::read_to_string(p).unwrap());
    }
    out
}

/// The default namespace of an OWL/XML document.
const OWL_NS: &str = "xmlns=\"http://www.w3.org/2002/07/owl#\"";

/// The document level, an entity of each kind, a class expression, data
/// range and axiom of each family.
const OWLXML_DOCUMENT: &str = r##"<?xml version="1.0"?>
<!DOCTYPE Ontology [
    <!ENTITY o "http://example.org/o#" >
    <!ENTITY xsd "http://www.w3.org/2001/XMLSchema#" >
    <!ENTITY rdfs "http://www.w3.org/2000/01/rdf-schema#" >
]>
<Ontology xmlns="http://www.w3.org/2002/07/owl#"
     xml:base="http://example.org/o"
     xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
     xmlns:xsd="http://www.w3.org/2001/XMLSchema#"
     xmlns:rdfs="http://www.w3.org/2000/01/rdf-schema#"
     ontologyIRI="http://example.org/o"
     versionIRI="http://example.org/o/1.0">
    <Prefix name="" IRI="http://example.org/o#"/>
    <Prefix name="owl" IRI="http://www.w3.org/2002/07/owl#"/>
    <Prefix name="rdf" IRI="http://www.w3.org/1999/02/22-rdf-syntax-ns#"/>
    <Prefix name="xsd" IRI="&xsd;"/>
    <Prefix name="rdfs" IRI="&rdfs;"/>
    <Import>http://example.org/i</Import>
    <Import>
        other
    </Import>
    <Annotation>
        <Annotation>
            <AnnotationProperty abbreviatedIRI="rdfs:comment"/>
            <Literal>why</Literal>
        </Annotation>
        <AnnotationProperty abbreviatedIRI="rdfs:label"/>
        <Literal xml:lang="en">o</Literal>
    </Annotation>

    <!-- Declarations -->

    <Declaration>
        <Class IRI="#A"/>
    </Declaration>
    <Declaration>
        <Class abbreviatedIRI=":B"/>
    </Declaration>
    <Declaration xml:base="http://example.org/b/">
        <Class IRI="C"/>
    </Declaration>
    <Declaration>
        <ObjectProperty IRI="&o;p"/>
    </Declaration>
    <Declaration><ObjectProperty abbreviatedIRI=":q"/></Declaration>
    <Declaration><DataProperty abbreviatedIRI=":d"/></Declaration>
    <Declaration><AnnotationProperty abbreviatedIRI=":note"/></Declaration>
    <Declaration><NamedIndividual abbreviatedIRI=":i"/></Declaration>
    <Declaration><Datatype abbreviatedIRI=":dt"/></Declaration>

    <!-- Classes -->

    <SubClassOf>
        <Annotation>
            <Annotation>
                <AnnotationProperty abbreviatedIRI="rdfs:comment"/>
                <Literal>nested</Literal>
            </Annotation>
            <AnnotationProperty abbreviatedIRI="rdfs:label"/>
            <Literal xml:lang="en">annotated</Literal>
        </Annotation>
        <Class abbreviatedIRI=":A"/>
        <ObjectIntersectionOf>
            <Class abbreviatedIRI=":B"/>
            <ObjectSomeValuesFrom>
                <ObjectProperty abbreviatedIRI=":p"/>
                <ObjectUnionOf>
                    <Class IRI="http://example.org/b/C"/>
                    <ObjectOneOf>
                        <NamedIndividual abbreviatedIRI=":i"/>
                        <AnonymousIndividual nodeID="j"/>
                    </ObjectOneOf>
                </ObjectUnionOf>
            </ObjectSomeValuesFrom>
        </ObjectIntersectionOf>
    </SubClassOf>
    <SubClassOf>
        <Class abbreviatedIRI=":A"/>
        <ObjectAllValuesFrom>
            <ObjectInverseOf><ObjectProperty abbreviatedIRI=":q"/></ObjectInverseOf>
            <ObjectComplementOf><Class abbreviatedIRI=":B"/></ObjectComplementOf>
        </ObjectAllValuesFrom>
    </SubClassOf>
    <SubClassOf>
        <Class abbreviatedIRI=":A"/>
        <ObjectHasValue><ObjectProperty abbreviatedIRI=":p"/><NamedIndividual abbreviatedIRI=":i"/></ObjectHasValue>
    </SubClassOf>
    <SubClassOf>
        <Class abbreviatedIRI=":A"/>
        <ObjectHasSelf><ObjectProperty abbreviatedIRI=":p"/></ObjectHasSelf>
    </SubClassOf>
    <EquivalentClasses>
        <Class abbreviatedIRI=":A"/>
        <ObjectMinCardinality cardinality="1"><ObjectProperty abbreviatedIRI=":p"/><Class abbreviatedIRI=":B"/></ObjectMinCardinality>
        <ObjectMaxCardinality cardinality="2"><ObjectProperty abbreviatedIRI=":p"/></ObjectMaxCardinality>
        <ObjectExactCardinality cardinality=" 3 "><ObjectProperty abbreviatedIRI=":p"/><Class abbreviatedIRI=":B"/></ObjectExactCardinality>
    </EquivalentClasses>
    <EquivalentClasses>
        <Class abbreviatedIRI=":E"/>
        <DataSomeValuesFrom><DataProperty abbreviatedIRI=":d"/><Datatype abbreviatedIRI="xsd:integer"/></DataSomeValuesFrom>
        <DataAllValuesFrom><DataProperty abbreviatedIRI=":d"/><DataComplementOf><Datatype abbreviatedIRI="xsd:string"/></DataComplementOf></DataAllValuesFrom>
        <DataHasValue><DataProperty abbreviatedIRI=":d"/><Literal datatypeIRI="&xsd;integer">1</Literal></DataHasValue>
        <DataMinCardinality cardinality="0"><DataProperty abbreviatedIRI=":d"/></DataMinCardinality>
        <DataMaxCardinality cardinality="1"><DataProperty abbreviatedIRI=":d"/><Datatype abbreviatedIRI="xsd:string"/></DataMaxCardinality>
        <DataExactCardinality cardinality="1"><DataProperty abbreviatedIRI=":d"/></DataExactCardinality>
    </EquivalentClasses>
    <DisjointClasses><Class abbreviatedIRI=":A"/><Class abbreviatedIRI=":E"/></DisjointClasses>
    <DisjointUnion><Class abbreviatedIRI=":A"/><Class abbreviatedIRI=":B"/><Class abbreviatedIRI=":E"/></DisjointUnion>

    <!-- Object properties -->

    <SubObjectPropertyOf>
        <ObjectPropertyChain><ObjectProperty abbreviatedIRI=":p"/><ObjectInverseOf><ObjectProperty abbreviatedIRI=":q"/></ObjectInverseOf></ObjectPropertyChain>
        <ObjectProperty abbreviatedIRI=":r"/>
    </SubObjectPropertyOf>
    <SubObjectPropertyOf><ObjectProperty abbreviatedIRI=":q"/><ObjectProperty abbreviatedIRI=":r"/></SubObjectPropertyOf>
    <EquivalentObjectProperties><ObjectProperty abbreviatedIRI=":p"/><ObjectProperty abbreviatedIRI=":r"/></EquivalentObjectProperties>
    <DisjointObjectProperties><ObjectProperty abbreviatedIRI=":p"/><ObjectProperty abbreviatedIRI=":q"/></DisjointObjectProperties>
    <InverseObjectProperties><ObjectProperty abbreviatedIRI=":p"/><ObjectProperty abbreviatedIRI=":s"/></InverseObjectProperties>
    <ObjectPropertyDomain><ObjectProperty abbreviatedIRI=":p"/><Class abbreviatedIRI=":A"/></ObjectPropertyDomain>
    <ObjectPropertyRange><ObjectProperty abbreviatedIRI=":p"/><Class abbreviatedIRI=":B"/></ObjectPropertyRange>
    <FunctionalObjectProperty><ObjectProperty abbreviatedIRI=":p"/></FunctionalObjectProperty>
    <InverseFunctionalObjectProperty><ObjectProperty abbreviatedIRI=":q"/></InverseFunctionalObjectProperty>
    <ReflexiveObjectProperty><ObjectProperty abbreviatedIRI=":r"/></ReflexiveObjectProperty>
    <IrreflexiveObjectProperty><ObjectProperty abbreviatedIRI=":s"/></IrreflexiveObjectProperty>
    <SymmetricObjectProperty><ObjectProperty abbreviatedIRI=":r"/></SymmetricObjectProperty>
    <AsymmetricObjectProperty><ObjectProperty abbreviatedIRI=":s"/></AsymmetricObjectProperty>
    <TransitiveObjectProperty><ObjectInverseOf><ObjectProperty abbreviatedIRI=":r"/></ObjectInverseOf></TransitiveObjectProperty>

    <!-- Data properties and datatypes -->

    <SubDataPropertyOf><DataProperty abbreviatedIRI=":d"/><DataProperty abbreviatedIRI=":e"/></SubDataPropertyOf>
    <EquivalentDataProperties><DataProperty abbreviatedIRI=":d"/><DataProperty abbreviatedIRI=":f"/></EquivalentDataProperties>
    <DisjointDataProperties><DataProperty abbreviatedIRI=":e"/><DataProperty abbreviatedIRI=":g"/></DisjointDataProperties>
    <DataPropertyDomain><DataProperty abbreviatedIRI=":d"/><Class abbreviatedIRI=":A"/></DataPropertyDomain>
    <DataPropertyRange>
        <DataProperty abbreviatedIRI=":d"/>
        <DatatypeRestriction>
            <Datatype abbreviatedIRI="xsd:integer"/>
            <FacetRestriction facet="&xsd;minInclusive"><Literal datatypeIRI="&xsd;integer">0</Literal></FacetRestriction>
            <FacetRestriction facet="http://www.w3.org/2001/XMLSchema#maxExclusive"><Literal datatypeIRI="&xsd;integer">10</Literal></FacetRestriction>
        </DatatypeRestriction>
    </DataPropertyRange>
    <FunctionalDataProperty><DataProperty abbreviatedIRI=":d"/></FunctionalDataProperty>
    <DatatypeDefinition>
        <Datatype abbreviatedIRI=":dt"/>
        <DataUnionOf>
            <Datatype abbreviatedIRI="xsd:string"/>
            <DataOneOf><Literal>a</Literal><Literal xml:lang="en">b</Literal></DataOneOf>
            <DataIntersectionOf><Datatype abbreviatedIRI="xsd:integer"/><Datatype abbreviatedIRI="xsd:int"/></DataIntersectionOf>
        </DataUnionOf>
    </DatatypeDefinition>
    <HasKey>
        <Class abbreviatedIRI=":A"/>
        <ObjectProperty abbreviatedIRI=":p"/>
        <ObjectInverseOf><ObjectProperty abbreviatedIRI=":q"/></ObjectInverseOf>
        <DataProperty abbreviatedIRI=":d"/>
    </HasKey>

    <!-- Individuals -->

    <SameIndividual><NamedIndividual abbreviatedIRI=":i"/><NamedIndividual abbreviatedIRI=":k"/><AnonymousIndividual nodeID="j"/></SameIndividual>
    <DifferentIndividuals><NamedIndividual abbreviatedIRI=":i"/><NamedIndividual abbreviatedIRI=":m"/></DifferentIndividuals>
    <ClassAssertion><Class abbreviatedIRI=":A"/><NamedIndividual abbreviatedIRI=":i"/></ClassAssertion>
    <ClassAssertion><ObjectComplementOf><Class abbreviatedIRI=":B"/></ObjectComplementOf><AnonymousIndividual nodeID="j"/></ClassAssertion>
    <ObjectPropertyAssertion><ObjectProperty abbreviatedIRI=":p"/><NamedIndividual abbreviatedIRI=":i"/><AnonymousIndividual nodeID="j"/></ObjectPropertyAssertion>
    <NegativeObjectPropertyAssertion><ObjectProperty abbreviatedIRI=":p"/><NamedIndividual abbreviatedIRI=":i"/><NamedIndividual abbreviatedIRI=":k"/></NegativeObjectPropertyAssertion>
    <DataPropertyAssertion><DataProperty abbreviatedIRI=":d"/><NamedIndividual abbreviatedIRI=":i"/><Literal datatypeIRI="&xsd;integer">12</Literal></DataPropertyAssertion>
    <NegativeDataPropertyAssertion><DataProperty abbreviatedIRI=":d"/><NamedIndividual abbreviatedIRI=":i"/><Literal>x</Literal></NegativeDataPropertyAssertion>

    <!-- Annotations -->

    <AnnotationAssertion>
        <AnnotationProperty abbreviatedIRI="rdfs:label"/>
        <IRI>#A</IRI>
        <Literal xml:lang="en">a &quot;thing&quot;, &#233;t&#xE9; &amp; more</Literal>
    </AnnotationAssertion>
    <AnnotationAssertion>
        <AnnotationProperty abbreviatedIRI="rdfs:seeAlso"/>
        <AbbreviatedIRI>:A</AbbreviatedIRI>
        <IRI>http://example.org/elsewhere</IRI>
    </AnnotationAssertion>
    <AnnotationAssertion>
        <AnnotationProperty abbreviatedIRI=":note"/>
        <AnonymousIndividual nodeID="j"/>
        <AnonymousIndividual nodeID="k2"/>
    </AnnotationAssertion>
    <AnnotationAssertion>
        <AnnotationProperty abbreviatedIRI="rdfs:comment"/>
        <AbbreviatedIRI>:B</AbbreviatedIRI>
        <Literal><![CDATA[a <b> & c]]></Literal>
    </AnnotationAssertion>
    <SubAnnotationPropertyOf><AnnotationProperty abbreviatedIRI=":note"/><AnnotationProperty abbreviatedIRI="rdfs:comment"/></SubAnnotationPropertyOf>
    <AnnotationPropertyDomain><AnnotationProperty abbreviatedIRI=":note"/><IRI>#A</IRI></AnnotationPropertyDomain>
    <AnnotationPropertyRange><AnnotationProperty abbreviatedIRI=":note"/><AbbreviatedIRI>xsd:string</AbbreviatedIRI></AnnotationPropertyRange>
</Ontology>
"##;

/// A literal of each row of the spec's table (no datatype, with and without
/// a language in scope; `rdf:PlainLiteral` with a language, and without one
/// as `text@tag` and `text@`; another datatype with a language, which is
/// not used), `xml:lang` taken from the root and undone by an empty one,
/// and content with several scripts, kept spaces and a line break.
const OWLXML_LITERALS: &str = r##"<Ontology xmlns="http://www.w3.org/2002/07/owl#" ontologyIRI="http://example.org/lit" xml:lang="en">
    <Prefix name="" IRI="http://example.org/lit#"/>
    <Prefix name="rdfs" IRI="http://www.w3.org/2000/01/rdf-schema#"/>
    <AnnotationAssertion xml:lang="">
        <AnnotationProperty abbreviatedIRI="rdfs:label"/>
        <AbbreviatedIRI>:none</AbbreviatedIRI>
        <Literal>plain</Literal>
    </AnnotationAssertion>
    <AnnotationAssertion>
        <AnnotationProperty abbreviatedIRI="rdfs:label"/>
        <AbbreviatedIRI>:inherited</AbbreviatedIRI>
        <Literal>colour</Literal>
    </AnnotationAssertion>
    <AnnotationAssertion>
        <AnnotationProperty abbreviatedIRI="rdfs:label"/>
        <AbbreviatedIRI>:tagged</AbbreviatedIRI>
        <Literal xml:lang="fr-CA">couleur</Literal>
    </AnnotationAssertion>
    <AnnotationAssertion>
        <AnnotationProperty abbreviatedIRI="rdfs:label"/>
        <AbbreviatedIRI>:plainTagged</AbbreviatedIRI>
        <Literal xml:lang="de" datatypeIRI="http://www.w3.org/1999/02/22-rdf-syntax-ns#PlainLiteral">Farbe@whole</Literal>
    </AnnotationAssertion>
    <AnnotationAssertion xml:lang="">
        <AnnotationProperty abbreviatedIRI="rdfs:label"/>
        <AbbreviatedIRI>:plainAt</AbbreviatedIRI>
        <Literal datatypeIRI="http://www.w3.org/1999/02/22-rdf-syntax-ns#PlainLiteral">texte@fr</Literal>
    </AnnotationAssertion>
    <AnnotationAssertion xml:lang="">
        <AnnotationProperty abbreviatedIRI="rdfs:label"/>
        <AbbreviatedIRI>:plainEmpty</AbbreviatedIRI>
        <Literal datatypeIRI="http://www.w3.org/1999/02/22-rdf-syntax-ns#PlainLiteral">bare@</Literal>
    </AnnotationAssertion>
    <AnnotationAssertion>
        <AnnotationProperty abbreviatedIRI="rdfs:label"/>
        <AbbreviatedIRI>:typed</AbbreviatedIRI>
        <Literal xml:lang="en" datatypeIRI="http://www.w3.org/2001/XMLSchema#integer">42</Literal>
    </AnnotationAssertion>
    <AnnotationAssertion>
        <AnnotationProperty abbreviatedIRI="rdfs:label"/>
        <AbbreviatedIRI>:string</AbbreviatedIRI>
        <Literal datatypeIRI="http://www.w3.org/2001/XMLSchema#string">s</Literal>
    </AnnotationAssertion>
    <AnnotationAssertion>
        <AnnotationProperty abbreviatedIRI="rdfs:label"/>
        <AbbreviatedIRI>:scripts</AbbreviatedIRI>
        <Literal xml:lang="ja">日本 😀 é</Literal>
    </AnnotationAssertion>
    <AnnotationAssertion>
        <AnnotationProperty abbreviatedIRI="rdfs:comment"/>
        <AbbreviatedIRI>:spaces</AbbreviatedIRI>
        <Literal xml:space="preserve">  two  spaces
and a line  </Literal>
    </AnnotationAssertion>
</Ontology>
"##;

/// A namespace prefix on the elements (and the default namespace again
/// inside), after a BOM and an XML declaration, with CRLF line ends, the
/// version IRI written before the ontology IRI, an attribute of another
/// namespace, a processing instruction and IRIs with several scripts.
const OWLXML_PREFIXED: &str = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<owl:Ontology xmlns:owl=\"http://www.w3.org/2002/07/owl#\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:schemaLocation=\"http://www.w3.org/2002/07/owl# http://www.w3.org/2009/09/owl2-xml.xsd\" versionIRI=\"http://example.org/p/2\" ontologyIRI=\"http://example.org/p\">\r\n  <owl:Prefix name=\"ex\" IRI=\"http://example.org/\"/>\r\n  <?pi ignored?>\r\n  <owl:Declaration><owl:Class abbreviatedIRI=\"ex:Café\"/></owl:Declaration>\r\n  <owl:SubClassOf>\r\n    <owl:Class abbreviatedIRI=\"ex:Café\"/>\r\n    <owl:Class IRI=\"http://example.org/日本\"/>\r\n  </owl:SubClassOf>\r\n  <owl:ClassAssertion><owl:Class abbreviatedIRI=\"ex:Café\"/><owl:NamedIndividual IRI=\"http://example.org/x😀\"/></owl:ClassAssertion>\r\n  <Declaration xmlns=\"http://www.w3.org/2002/07/owl#\"><Class abbreviatedIRI=\"ex:D\"/></Declaration>\r\n</owl:Ontology>\r\n";

/// Entities in the shapes that cost the scanner work, as
/// [`rdfxml_entity_shapes`] has them for RDF/XML: a ladder of 40 over an
/// empty one, used low enough to stay cheap, so that a snippet `&e40;`
/// costs 2^41 steps without a bound; an entity that expands to an element;
/// and runs of references to markup entities.
fn owlxml_entity_shapes() -> String {
    let mut ladder = String::from("<!ENTITY e0 \"\">");
    for i in 1..=40 {
        ladder += &format!("<!ENTITY e{i} \"&e{0};&e{0};\">", i - 1);
    }
    format!(
        r##"<!DOCTYPE Ontology [{ladder}<!ENTITY m "<Class abbreviatedIRI=':A'/>"><!ENTITY c "<!---->"><!ENTITY o "http://example.org/e#">]>
<Ontology xmlns="http://www.w3.org/2002/07/owl#" ontologyIRI="&o;">
    <Prefix name="" IRI="&o;"/>
    <Declaration>&m;</Declaration>
    <DisjointClasses>{}</DisjointClasses>
    <Declaration>{}<Class IRI="&o;B&e8;"/></Declaration>
    <AnnotationAssertion><AnnotationProperty IRI="http://www.w3.org/2000/01/rdf-schema#label"/><IRI>&o;A</IRI><Literal>a&e8;b</Literal></AnnotationAssertion>
</Ontology>
"##,
        "&m;".repeat(500),
        "&c;".repeat(500),
    )
}

/// What the mapping refuses, beside what it reads: a header with a version
/// IRI and no ontology IRI, a prefix declared twice, a SWRL rule, an
/// undeclared prefix; and an `rdf:PlainLiteral` with no `@` and no
/// language, read with a warning.
const OWLXML_ERRORS: &str = r##"<Ontology xmlns="http://www.w3.org/2002/07/owl#" versionIRI="http://example.org/v">
    <Prefix name="" IRI="http://example.org/x#"/>
    <Prefix name="" IRI="http://example.org/twice#"/>
    <AnnotationAssertion>
        <AnnotationProperty IRI="http://www.w3.org/2000/01/rdf-schema#label"/>
        <AbbreviatedIRI>:A</AbbreviatedIRI>
        <Literal datatypeIRI="http://www.w3.org/1999/02/22-rdf-syntax-ns#PlainLiteral">no at sign</Literal>
    </AnnotationAssertion>
    <DLSafeRule>
        <Body><ClassAtom><Class abbreviatedIRI=":A"/><Variable IRI="urn:swrl#x"/></ClassAtom></Body>
        <Head><ClassAtom><Class abbreviatedIRI=":B"/><Variable IRI="urn:swrl#x"/></ClassAtom></Head>
    </DLSafeRule>
    <SubClassOf><Class abbreviatedIRI=":A"/><Class abbreviatedIRI="nope:B"/></SubClassOf>
    <SubClassOf><Class abbreviatedIRI=":A"/><Class abbreviatedIRI=":B"/></SubClassOf>
</Ontology>
"##;

/// What the mutations put into an OWL/XML document: element names, start
/// and end tags, attributes, entity and character references, CDATA,
/// comments, `xml:base`, `xml:lang`, namespace declarations, and a few
/// lines of the other syntaxes.
const OWLXML_SNIPPETS: &[&str] = &[
    "<",
    ">",
    "/>",
    "</",
    "\"",
    "'",
    "=",
    "&",
    "&o;",
    "&xsd;",
    "&#35;",
    "&#x1F600;",
    "&amp;",
    "&lt;",
    "&e40;",
    " IRI=\"&e40;\"",
    "&m;",
    "&c;",
    "<!--",
    "-->",
    "<!-- c -->",
    "<![CDATA[",
    "]]>",
    "<![CDATA[x]]>",
    "<?xml version=\"1.0\"?>",
    "<?pi x?>",
    "<!DOCTYPE Ontology [<!ENTITY o 'http://example.org/o#'>]>",
    "<!ENTITY a \"&b;\">",
    " IRI=\"#x\"",
    " IRI=\"\"",
    " IRI=\"http://example.org/z\"",
    " abbreviatedIRI=\":A\"",
    " abbreviatedIRI=\"nope:A\"",
    " abbreviatedIRI=\"x\"",
    " xml:base=\"http://example.org/b/\"",
    " xml:base=\"rel/\"",
    " xml:base=\"o o\"",
    " xml:lang=\"en\"",
    " xml:lang=\"\"",
    " xml:lang=\"not a tag\"",
    " xml:space=\"preserve\"",
    " xmlns=\"http://www.w3.org/2002/07/owl#\"",
    " xmlns:owl=\"http://www.w3.org/2002/07/owl#\"",
    " xmlns=\"http://example.org/other\"",
    " xmlns:x=\"\"",
    " datatypeIRI=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#PlainLiteral\"",
    " datatypeIRI=\"http://www.w3.org/2001/XMLSchema#integer\"",
    " datatypeIRI=\"&xsd;string\"",
    " cardinality=\"2\"",
    " cardinality=\"-1\"",
    " nodeID=\"n\"",
    " nodeID=\"1x\"",
    " facet=\"http://www.w3.org/2001/XMLSchema#minInclusive\"",
    " ontologyIRI=\"http://example.org/p\"",
    " versionIRI=\"v\"",
    " name=\"p\"",
    " unknown=\"u\"",
    "<Class IRI=\"http://example.org/C\"/>",
    "<Class abbreviatedIRI=\":A\"/>",
    "<owl:Class abbreviatedIRI=\":A\"/>",
    "<ObjectProperty abbreviatedIRI=\":p\"/>",
    "<DataProperty abbreviatedIRI=\":d\"/>",
    "<NamedIndividual abbreviatedIRI=\":i\"/>",
    "<AnonymousIndividual nodeID=\"b\"/>",
    "<Literal>",
    "</Literal>",
    "<Literal xml:lang=\"en\">x</Literal>",
    "<Literal datatypeIRI=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#PlainLiteral\">y@</Literal>",
    "<IRI>",
    "</IRI>",
    "<AbbreviatedIRI>:A</AbbreviatedIRI>",
    "<SubClassOf>",
    "</SubClassOf>",
    "<ObjectIntersectionOf>",
    "</ObjectIntersectionOf>",
    "<ObjectMinCardinality cardinality=\"1\">",
    "<DatatypeRestriction>",
    "<FacetRestriction facet=\"http://www.w3.org/2001/XMLSchema#length\">",
    "<HasKey>",
    "</HasKey>",
    "<SameIndividual>",
    "<Annotation>",
    "</Annotation>",
    "<Annotation><AnnotationProperty abbreviatedIRI=\"rdfs:label\"/><Literal>a</Literal></Annotation>",
    "<Declaration>",
    "</Declaration>",
    "<Prefix name=\"\" IRI=\"http://example.org/o#\"/>",
    "<Prefix name=\"p\" IRI=\"http://example.org/p#\"/>",
    "<Import>http://example.org/j</Import>",
    "<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\">",
    "</Ontology>",
    "<DLSafeRule>",
    "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
    "\u{feff}",
    "é",
    "😀",
    "\n",
    "\r\n",
    "\r",
    "\t",
    " ",
    "Prefix(",
    "@prefix ",
];

/// What [`flip_with`] puts before an `.owl` OWL/XML text: [`FLIPS`], and
/// an OWL/XML root, so that each of the four syntaxes comes and goes.
const OWLXML_FLIPS: &[&str] = &[
    "@prefix ex: <http://example.org/> .\n",
    "ex:a ex:b ex:c .\n",
    "<http://example.org/a> <http://example.org/b> <http://example.org/c> .\n",
    "{\"@id\": \"http://example.org/a\"}\n",
    "[{\"@id\": \"http://example.org/a\"}]",
    "Prefix(:=<http://example.org/>)\n",
    "Ontology: <http://example.org/o>\n",
    "<?xml version=\"1.0\"?>\n",
    "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
    "#",
    "<",
    "<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\">\n",
];

#[test]
fn mutated_owlxml_never_panics_1() {
    mutated_owlxml(0);
}

#[test]
fn mutated_owlxml_never_panics_2() {
    mutated_owlxml(1);
}

#[test]
fn mutated_owlxml_never_panics_3() {
    mutated_owlxml(2);
}

#[test]
fn mutated_owlxml_never_panics_4() {
    mutated_owlxml(3);
}

#[test]
fn edits_match_a_fresh_open_owlxml_1() {
    edits_match_a_fresh_open_owlxml(0);
}

#[test]
fn edits_match_a_fresh_open_owlxml_2() {
    edits_match_a_fresh_open_owlxml(1);
}

#[test]
fn edits_match_a_fresh_open_owlxml_3() {
    edits_match_a_fresh_open_owlxml(2);
}

#[test]
fn edits_match_a_fresh_open_owlxml_4() {
    edits_match_a_fresh_open_owlxml(3);
}

/// Mutated OWL/XML documents through every feature, as a `.owx` file, in a
/// workspace with the OWL/XML seeds on disk, and renamed in it alone, as
/// is its seed ([`renames_keep_the_graph`]); one in four is also edited as
/// LSP changes and checked against a fresh open, with the document named
/// `.owl` one time in two, so the syntax its text gives is decided again
/// at each change.
fn mutated_owlxml(k: usize) {
    let seed = env_or("CHAOS_SEED", 0x5EED_0019_u64);
    let iters = env_or("CHAOS_ITERS", 2000usize);
    let seeds = owlxml_corpus();
    // The workspace the document joins: some of the Turtle fixtures, and
    // the OWL/XML inputs themselves.
    let mut docs: Vec<(String, Syntax)> = corpus()
        .into_iter()
        .filter(|(t, _)| t.len() < 20_000)
        .step_by(3)
        .collect();
    docs.extend(seeds.iter().map(|t| (t.clone(), Syntax::OwlXml)));
    let mut base = knowledge_of(&docs);
    let mut dog = Watchdog::new("owlxml", seed, iters);
    for i in iterations(iters, k) {
        let mut rng = Rng::at(seed, i ^ 0x0E70_0000);
        let source = &seeds[rng.below(seeds.len())];
        let text = mutate_with(&mut rng, source, OWLXML_SNIPPETS, true, Lexer::Turtle);
        let edits = rng.below(4) == 0;
        let as_owl = rng.below(2) == 0;
        dog.start(i, &text, "owx");
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            exercise(
                &mut Rng(seed ^ i as u64 ^ 0x0E70),
                &text,
                Syntax::OwlXml,
                &mut base,
            );
            let mut renames = Rng(seed ^ i as u64 ^ 0x0E5A);
            renames_keep_the_graph(&mut renames, &text, Syntax::OwlXml);
            renames_keep_the_graph(&mut renames, source, Syntax::OwlXml);
            if !edits {
                return Ok(());
            }
            let enc = [Encoding::Utf8, Encoding::Utf16][rng.below(2)];
            let mut e = Edited::new(source, Some(enc));
            let mut batches = Vec::new();
            for _ in 0..1 + rng.below(4) {
                for _ in 0..1 + rng.below(4) {
                    mutation(&mut rng, &mut e, OWLXML_SNIPPETS, true, Lexer::Turtle);
                }
                let analyse = rng.below(2) == 0;
                batches.push(Batch {
                    changes: e.take(),
                    analyse,
                    companion: None,
                });
            }
            // An `.owl` name: its syntax comes from its text at each change.
            let syntax = if as_owl {
                Syntax::RdfXml
            } else {
                Syntax::OwlXml
            };
            match oracle::check(syntax, source, batches, enc) {
                Err(diff) => Err(format!("differs from a fresh open ({enc:?}): {diff}")),
                Ok(report) if report.text != e.text => Err(format!(
                    "the edits left another text than the mutations ({enc:?}): {}",
                    first_difference(&e.text, &report.text)
                )),
                Ok(_) => Ok(()),
            }
        }));
        let why = match r {
            Ok(Ok(())) => continue,
            Ok(Err(why)) => why,
            Err(e) => panic_message(&*e),
        };
        panic!(
            "{}",
            failure_report("owlxml", seed, iters, i, "owx", &text, &why)
        );
    }
}

/// [`edits_match_a_fresh_open_functional`] on OWL/XML documents: the
/// mutations as LSP changes, the edited document against a fresh open of
/// the text the changes leave. One document in two is named `.owl`, and
/// one edit in four there puts a line of another syntax before the text
/// ([`OWLXML_FLIPS`]) or cuts its start, so the syntax is decided again at
/// each change (RDF/XML, OWL/XML, Functional, Turtle).
fn edits_match_a_fresh_open_owlxml(k: usize) {
    let seed = env_or("CHAOS_SEED", 0x5EED_0019_u64);
    let iters = env_or("CHAOS_ITERS", 2000usize);
    let seeds = owlxml_corpus();
    let mut dog = Watchdog::new("edits-owlxml", seed, iters);
    let (mut owl, mut sessions) = (0, 0);
    for i in iterations(iters, k) {
        sessions += 1;
        let mut rng = Rng::at(seed, i ^ 0x0E71_0000);
        let source = &seeds[rng.below(seeds.len())];
        let as_owl = rng.below(2) == 0;
        owl += usize::from(as_owl);
        let enc = [Encoding::Utf8, Encoding::Utf16][rng.below(2)];
        let mut e = Edited::new(source, Some(enc));
        let mut batches = Vec::new();
        for _ in 0..1 + rng.below(4) {
            for _ in 0..1 + rng.below(4) {
                if as_owl && rng.below(4) == 0 {
                    flip_with(&mut rng, &mut e, OWLXML_FLIPS);
                } else {
                    mutation(&mut rng, &mut e, OWLXML_SNIPPETS, true, Lexer::Turtle);
                }
            }
            if rng.below(16) == 0 {
                e.resend();
            }
            let analyse = rng.below(2) == 0;
            batches.push(Batch {
                changes: e.take(),
                analyse,
                companion: None,
            });
        }
        // An `.owl` name: its syntax comes from its text at each change.
        let named = if as_owl {
            Syntax::RdfXml
        } else {
            Syntax::OwlXml
        };
        let ext = if as_owl { "owl" } else { "owx" };
        dog.start(i, source, ext);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            oracle::check(named, source, batches, enc)
        }));
        let why = match r {
            Err(e) => panic_message(&*e),
            Ok(Err(diff)) => format!("differs from a fresh open ({enc:?}): {diff}"),
            Ok(Ok(report)) if report.text != e.text => format!(
                "the edits left another text than the mutations ({enc:?}): {}",
                first_difference(&e.text, &report.text)
            ),
            // The final text analysed again outside the workspace, which
            // turns a panic into a failed analysis.
            Ok(Ok(report)) => match std::panic::catch_unwind(|| {
                let uri = format!("file:///chaos/doc.{ext}");
                Analysis::new(uri, &report.text, Arc::default(), false)
            }) {
                Ok(_) => continue,
                Err(e) => format!("the final text: {}", panic_message(&*e)),
            },
        };
        panic!(
            "{}",
            failure_report("edits-owlxml", seed, iters, i, ext, source, &why)
        );
    }
    eprintln!("OWL/XML edits shard {k}: {sessions} sessions, {owl} of them as .owl");
}

/// The base the import cache converts a fetched document against.
const CONVERSION_BASE: &str = "http://example.com/chaos";

/// The N-Triples text [`imports::owl_xml_to_ntriples`] writes for `text`
/// reads back as Turtle, a triple a line, to the triples the analysis has
/// against the same base, in order and up to blank-node labels, but for
/// those an error leaves N-Triples unable to hold. With errors and no
/// triple, it writes nothing and says why.
fn owl_xml_converts(text: &str) {
    let p = parse_doc(
        text,
        Syntax::OwlXml,
        Some(CONVERSION_BASE),
        &PrefixMap::default(),
    );
    let (nt, stop) = match imports::owl_xml_to_ntriples(text.as_bytes(), CONVERSION_BASE) {
        Ok(converted) => converted,
        Err(why) => {
            assert!(
                p.triples.is_empty() && !p.errors.is_empty(),
                "refused with {} triples: {why}",
                p.triples.len()
            );
            return;
        }
    };
    // A warning is no error: it stops nothing.
    let error = p.errors.iter().any(|e| e.severity == Severity::Error);
    assert_eq!(stop.is_some(), error, "{stop:?}");
    let back = parse_with_base(&nt, &PrefixMap::default(), Syntax::Turtle, None);
    assert!(back.errors.is_empty(), "converted: {:?}\n{nt}", back.errors);
    assert_eq!(back.triples.len(), nt.lines().count(), "converted:\n{nt}");
    let want: Vec<&turtle_lsp::syntax::Triple> = p
        .triples
        .iter()
        .filter(|t| !error || writable_triple(t))
        .collect();
    assert_eq!(want.len(), back.triples.len(), "converted:\n{nt}");
    let mut labels = (HashMap::new(), HashMap::new());
    for (w, g) in want.iter().zip(&back.triples) {
        assert!(
            w.p == g.p && same_term(&w.s, &g.s, &mut labels) && same_term(&w.o, &g.o, &mut labels),
            "the analysis has {:?} {:?} {:?}, the conversion {:?} {:?} {:?}",
            w.s,
            w.p,
            w.o,
            g.s,
            g.p,
            g.o
        );
    }
}

/// Whether N-Triples can hold triple `t`: its IRIs are absolute IRIs and
/// its language tags are language tags.
fn writable_triple(t: &turtle_lsp::syntax::Triple) -> bool {
    let iri = |i: Iri| oxiri::Iri::parse(i.as_str()).is_ok();
    fn node(n: &Node, iri: &dyn Fn(Iri) -> bool) -> bool {
        match n {
            Node::Iri(i) => iri(*i),
            Node::Blank(_) => true,
            Node::Literal { datatype, lang, .. } => {
                iri(*datatype)
                    && lang.is_none_or(|l| oxilangtag::LanguageTag::parse(l.as_str()).is_ok())
            }
            Node::Triple(t) => node(&t.0, iri) && iri(t.1) && node(&t.2, iri),
        }
    }
    iri(t.p) && node(&t.s, &iri) && node(&t.o, &iri)
}

/// `a` and `b` are the same term, a blank node of one always matched to
/// the same blank node of the other, both ways.
fn same_term(a: &Node, b: &Node, labels: &mut (HashMap<u32, u32>, HashMap<u32, u32>)) -> bool {
    match (a, b) {
        (Node::Blank(x), Node::Blank(y)) => {
            *labels.0.entry(x.0).or_insert(y.0) == y.0 && *labels.1.entry(y.0).or_insert(x.0) == x.0
        }
        (Node::Triple(x), Node::Triple(y)) => {
            x.1 == y.1 && same_term(&x.0, &y.0, labels) && same_term(&x.2, &y.2, labels)
        }
        _ => a == b,
    }
}

// ---------------------------------------------------------------------------
// Pathological inputs: written down, not found by chance.

/// Runs `work` on a thread with the 2 MiB stack the smallest host gives: a
/// missing depth guard aborts the process here, and a slow path is caught by
/// the caller's time bound. Returns how long it took.
fn on_small_stack(name: &str, work: impl FnOnce() + Send + 'static) -> Duration {
    let started = Instant::now();
    std::thread::Builder::new()
        .name(name.into())
        .stack_size(2 << 20)
        .spawn(work)
        .unwrap()
        .join()
        .unwrap_or_else(|e| panic!("{name} panicked: {}", panic_message(&*e)));
    started.elapsed()
}

/// The pipeline on one pathological text: the parser, the analysis, and every
/// feature at a few positions, ending with `Knowledge` empty again.
fn survive(name: &str, text: String, syntax: Syntax, bound: Duration) {
    let label = name.to_string();
    let took = on_small_stack(name, move || {
        exercise(&mut Rng(0xC0FFEE), &text, syntax, &mut Knowledge::default())
    });
    eprintln!("{label}: {took:?}");
    assert!(
        took < bound,
        "{label} took {took:?}, the bound is {bound:?}"
    );
}

/// The number of "Nested more than N levels deep" errors a parse reports.
fn depth_errors(text: &str, syntax: Syntax) -> usize {
    parse(text, &PrefixMap::default(), syntax)
        .errors
        .iter()
        .filter(|e| e.message().starts_with("Nested more than"))
        .count()
}

/// 10,000 levels of each bracket kind, `{|` among them, are one error each and
/// no stack overflow, in the parser and in everything built on it.
#[test]
fn pathological_turtle_nesting() {
    const N: usize = 10_000;
    let cases = [
        (
            "annotation",
            format!("<a> <p> <o> {}", "{| <p> <o> ".repeat(N)),
        ),
        ("blank node", format!("<a> <p> {}", "[ <p> ".repeat(N))),
        ("collection", format!("<a> <p> {}", "( ".repeat(N))),
        ("reified triple", format!("{}<p> <o> .", "<< ".repeat(N))),
        (
            "triple term",
            format!("<a> <p> {}", "<<( <a> <p> ".repeat(N)),
        ),
        (
            "closed blank node",
            format!("<a> <p> {}<o>{} .", "[ <p> ".repeat(N), " ]".repeat(N)),
        ),
    ];
    for (what, text) in cases {
        for syntax in [Syntax::Turtle, Syntax::TriG] {
            let t = text.clone();
            let found = std::thread::Builder::new()
                .stack_size(2 << 20)
                .spawn(move || depth_errors(&t, syntax))
                .unwrap()
                .join()
                .unwrap();
            assert_eq!(found, 1, "{what} ({syntax:?}): one depth error expected");
        }
        survive(what, text, Syntax::Turtle, Duration::from_secs(10));
    }
}

/// 100,000 tokens on one line, with a stray `)` in the middle: the parser
/// recovers, and nothing is quadratic in the line's length.
#[test]
fn pathological_trig_line() {
    let statements = 25_000; // four tokens each
    let half = "ex:a ex:b ex:c . ".repeat(statements / 2);
    let text = format!("@prefix ex: <http://e/> . ex:g {{ {half})  {half}}}");
    assert!(!text.contains('\n'));
    let p = parse(&text, &PrefixMap::default(), Syntax::TriG);
    assert!(p.tokens.len() >= 100_000, "{} tokens", p.tokens.len());
    assert!(!p.errors.is_empty(), "the stray ')' is an error");
    assert!(
        p.triples.len() >= statements - 2,
        "recovered after the stray ')': {} of {statements} triples",
        p.triples.len()
    );
    survive("one TriG line", text, Syntax::TriG, Duration::from_secs(10));
}

/// A file with `\r` line ends only (and `\r` ending its comments): all of it
/// is read, not just the part before the first comment.
#[test]
fn pathological_cr_only_text() {
    let lines = 5_000;
    let mut text = String::from("# header\r@prefix ex: <http://e/> .\r");
    for i in 0..lines {
        text.push_str(&format!(
            "# statement {i}\rex:s{i} ex:p ex:o ; # trailing\r    ex:q \"v\" .\r"
        ));
    }
    for syntax in [Syntax::Turtle, Syntax::TriG] {
        let p = parse(&text, &PrefixMap::default(), syntax);
        assert!(p.errors.is_empty(), "{syntax:?}: {:?}", p.errors.first());
        assert_eq!(p.triples.len(), 2 * lines, "{syntax:?}");
        assert_eq!(p.comments.len(), 1 + 2 * lines, "{syntax:?}");
    }
    survive(
        "CR-only text",
        text,
        Syntax::Turtle,
        Duration::from_secs(10),
    );
}

/// Tokens of a megabyte: the IRI closed and not, a string, a local name, a
/// language tag.
#[test]
fn pathological_huge_tokens() {
    let mb = 1 << 20;
    let long = "a".repeat(mb);
    let cases = [
        (
            "closed IRI",
            format!("<http://e/{long}> <http://e/p> <http://e/o> ."),
        ),
        (
            "unclosed IRI",
            format!("<http://e/p> <http://e/p> <http://e/{long}"),
        ),
        ("string", format!("<http://e/s> <http://e/p> \"{long}\" .")),
        (
            "long string",
            format!("<http://e/s> <http://e/p> \"\"\"{long}\"\"\" ."),
        ),
        (
            "unclosed string",
            format!("<http://e/s> <http://e/p> \"{long}"),
        ),
        (
            "local name",
            format!("@prefix ex: <http://e/> . ex:{long} ex:p ex:o ."),
        ),
        (
            "comment",
            format!("# {long}\n<http://e/s> <http://e/p> <http://e/o> ."),
        ),
        (
            "language tag",
            format!("<http://e/s> <http://e/p> \"x\"@{long} ."),
        ),
        (
            "blank node label",
            format!("_:{long} <http://e/p> <http://e/o> ."),
        ),
    ];
    for (what, text) in cases {
        survive(what, text, Syntax::Turtle, Duration::from_secs(10));
    }
    // The same token in the other syntaxes that have a token of its own.
    let nt = format!("<http://e/{long}> <http://e/p> <http://e/o> .\n");
    survive(
        "N-Triples IRI",
        nt,
        Syntax::NTriples,
        Duration::from_secs(10),
    );
    let json = format!("{{\"@id\": \"http://e/{long}\", \"http://e/p\": \"{long}\"}}");
    survive(
        "JSON-LD string",
        json,
        Syntax::JsonLd,
        Duration::from_secs(10),
    );
}

/// OWL Functional syntax: 100,000 levels of class expressions, of
/// annotations and of bare parentheses are one error each, and tokens of a
/// megabyte are read once, through the analysis and every feature.
#[test]
fn pathological_functional() {
    const N: usize = 100_000;
    let mb = 1 << 20;
    let long = "a".repeat(mb);
    let ontology = |body: String| format!("Prefix(:=<http://e/>)\nOntology({body}\n)\n");
    let cases = [
        (
            "nested class expressions",
            ontology(format!(
                "SubClassOf(:A {}:B{})",
                "ObjectComplementOf(".repeat(N),
                ")".repeat(N)
            )),
        ),
        (
            "nested annotations",
            ontology(format!(
                "SubClassOf({}rdfs:label \"x\"{} :A :B)",
                "Annotation(".repeat(N),
                ")".repeat(N)
            )),
        ),
        ("open parentheses", ontology("(".repeat(N))),
        (
            "closed parentheses",
            ontology(format!("{}{}", "(".repeat(N), ")".repeat(N))),
        ),
        (
            "unclosed axioms",
            ontology("SubClassOf(ObjectComplementOf(\n".repeat(N / 10)),
        ),
        ("IRI", ontology(format!("SubClassOf(<http://e/{long}> :B)"))),
        (
            "unclosed IRI",
            ontology(format!("SubClassOf(<http://e/{long}")),
        ),
        (
            "string",
            ontology(format!("AnnotationAssertion(rdfs:label :A \"{long}\")")),
        ),
        (
            "unclosed string",
            ontology(format!("AnnotationAssertion(rdfs:label :A \"{long}")),
        ),
        (
            "escapes",
            ontology(format!(
                "AnnotationAssertion(rdfs:label :A \"{}\")",
                "\\x".repeat(mb / 2)
            )),
        ),
        ("local name", ontology(format!("SubClassOf(:{long} :B)"))),
        ("word", ontology(long.clone())),
        (
            "language tag",
            ontology(format!("AnnotationAssertion(rdfs:label :A \"x\"@{long})")),
        ),
        (
            "comment",
            ontology(format!("# {long}\nDeclaration(Class(:A))")),
        ),
        ("node ID", ontology(format!("ClassAssertion(:A _:{long})"))),
        (
            "errors",
            ontology("SubClassOf(nope:A nope:B)\n".repeat(N / 4)),
        ),
    ];
    for (what, text) in cases {
        survive(what, text, Syntax::OwlFunctional, Duration::from_secs(10));
    }
}

/// [`survive`] for a SPARQL query.
fn survive_sparql(name: &str, text: String, bound: Duration) {
    let label = name.to_string();
    let known = knowledge_of(&[]);
    let took = on_small_stack(name, move || {
        sparql_exercise(&mut Rng(0xC0FFEE), &text, &known)
    });
    eprintln!("{label}: {took:?}");
    assert!(
        took < bound,
        "{label} took {took:?}, the bound is {bound:?}"
    );
}

/// 10,000 levels of every SPARQL bracket kind.
#[test]
fn pathological_sparql_nesting() {
    const N: usize = 10_000;
    let cases = [
        ("group", format!("SELECT * WHERE {}", "{ ".repeat(N))),
        (
            "closed groups",
            format!("SELECT * WHERE {}{}", "{ ".repeat(N), "} ".repeat(N)),
        ),
        (
            "optional",
            format!("SELECT * WHERE {}", "{ OPTIONAL ".repeat(N)),
        ),
        (
            "subquery",
            format!("SELECT * WHERE {}", "{ SELECT * WHERE ".repeat(N)),
        ),
        (
            "parentheses",
            format!("SELECT * WHERE {{ FILTER {} 1 }}", "( ".repeat(N)),
        ),
        (
            "function calls",
            format!("SELECT * WHERE {{ FILTER {} 1 }}", "STR(".repeat(N)),
        ),
        (
            "blank node",
            format!("SELECT * WHERE {{ ?s ?p {} }}", "[ ?q ".repeat(N)),
        ),
        (
            "collection",
            format!("SELECT * WHERE {{ ?s ?p {} }}", "( ".repeat(N)),
        ),
        (
            "triple term",
            format!("SELECT * WHERE {{ {} }}", "<<( ?a ?b ".repeat(N)),
        ),
        (
            "reified triple",
            format!("SELECT * WHERE {{ {} }}", "<< ?a ?b ".repeat(N)),
        ),
        (
            "annotation",
            format!("SELECT * WHERE {{ ?s ?p ?o {} }}", "{| ?q ?r ".repeat(N)),
        ),
        (
            "property path",
            format!("SELECT * WHERE {{ ?s {} ?o }}", "(<p>/".repeat(N)),
        ),
        (
            "negation",
            format!("SELECT * WHERE {{ FILTER {} ?x }}", "!".repeat(N)),
        ),
        // 200 levels, under `MAX_NESTING`: spargebra parses them.
        (
            "nested regex",
            format!("SELECT * WHERE {{ FILTER({}?x) }}", "REGEX(".repeat(200)),
        ),
        (
            "nested not",
            format!("SELECT * WHERE {{ FILTER({}?x) }}", "!(".repeat(200)),
        ),
        (
            "nested custom call",
            format!(
                "PREFIX : <http://example.org/>\nSELECT * WHERE {{ FILTER({}?x) }}",
                ":f(".repeat(200)
            ),
        ),
    ];
    for (what, text) in cases {
        survive_sparql(what, text, Duration::from_secs(10));
    }
}

/// 10,000 levels of JSON arrays and objects, closed and not, in the document
/// and in its `@context`.
#[test]
fn pathological_jsonld_nesting() {
    const N: usize = 10_000;
    let cases = [
        ("arrays", "[".repeat(N)),
        (
            "closed arrays",
            format!("{}{}", "[".repeat(N), "]".repeat(N)),
        ),
        ("objects", "{\"a\":".repeat(N)),
        (
            "closed objects",
            format!("{}1{}", "{\"a\":".repeat(N), "}".repeat(N)),
        ),
        (
            "graph objects",
            format!("{}1{}", "{\"@graph\":".repeat(N), "}".repeat(N)),
        ),
        (
            "list arrays",
            format!(
                "{{\"http://e/p\": {}1{}}}",
                "{\"@list\":[".repeat(N),
                "]}".repeat(N)
            ),
        ),
        (
            "contexts",
            format!("{}1{}", "{\"@context\":".repeat(N), "}".repeat(N)),
        ),
        (
            "scoped contexts",
            format!(
                "{{\"@context\": {}0{}}}",
                "{\"t\":{\"@id\":\"http://e/t\",\"@context\":".repeat(N),
                "}}".repeat(N)
            ),
        ),
        (
            "nested ids",
            format!(
                "{}1{}",
                "{\"@id\":\"http://e/a\",\"http://e/p\":".repeat(N / 4),
                "}".repeat(N / 4)
            ),
        ),
    ];
    for (what, text) in cases {
        survive(what, text, Syntax::JsonLd, Duration::from_secs(10));
    }
}

/// RDF/XML entities that cost work, at full size: a ladder of 200 entities
/// over an empty one used in an attribute value, in text and in markup
/// (2^200 steps unbounded), and a run of 300,000 references to a markup
/// entity (27 s when each one searched the rest of the run).
#[test]
fn pathological_rdfxml_entities() {
    let mut ladder = String::from("<!ENTITY e0 \"\">");
    for i in 1..200 {
        ladder += &format!("<!ENTITY e{i} \"&e{0};&e{0};\">", i - 1);
    }
    let head = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/"><rdf:Description rdf:about="http://example.org/s""#;
    let cases = [
        (
            "entity ladder",
            format!(
                r#"<!DOCTYPE rdf:RDF [{ladder}<!ENTITY m "<ex:q>&e199;</ex:q>">]>{head} ex:p="&e199;"><ex:t>&e199;</ex:t>&m;</rdf:Description></rdf:RDF>"#
            ),
        ),
        (
            "markup entity run",
            format!(
                r#"<!DOCTYPE rdf:RDF [<!ENTITY c "<!---->">]>{head}>{}</rdf:Description></rdf:RDF>"#,
                "&c;".repeat(300_000)
            ),
        ),
    ];
    for (what, text) in cases {
        survive(what, text, Syntax::RdfXml, Duration::from_secs(10));
    }
}

/// OWL/XML inputs that cost work, at full size, each through the analysis
/// and every feature within its time limit, with the error it should give
/// (or none): nesting past the scanner's depth limit; an entity bomb, and
/// entities that expand to markup; values of several megabytes; a long
/// `xml:base` and a long prefix IRI under many short IRIs (the IRI budget,
/// in time linear in the text); annotated n-ary axioms of thousands of
/// operands (the triple and literal budgets); a prefix declared thousands
/// of times; documents cut at each kind of place.
#[test]
fn pathological_owlxml() {
    const N: usize = 100_000;
    let mb = 1 << 20;
    let long = "a".repeat(4 * mb);
    let ontology = |body: &str| {
        format!(
            "<Ontology {OWL_NS} ontologyIRI=\"http://example.org/o\">\n<Prefix name=\"\" IRI=\"http://example.org/o#\"/>\n{body}\n</Ontology>\n"
        )
    };
    let operands = |n: usize| -> String {
        (0..n)
            .map(|i| format!("<NamedIndividual abbreviatedIRI=\":i{i}\"/>"))
            .collect()
    };
    let annotation = |value: &str| {
        format!(
            "<Annotation><AnnotationProperty IRI=\"http://www.w3.org/2000/01/rdf-schema#label\"/><Literal>{value}</Literal></Annotation>"
        )
    };
    let mut ladder = String::from("<!ENTITY e0 \"\">");
    for i in 1..200 {
        ladder += &format!("<!ENTITY e{i} \"&e{0};&e{0};\">", i - 1);
    }
    // Each error with its code: the scanner's, or the reader's and the
    // mapping's.
    const XML: &str = "xml-syntax";
    const OWX: &str = "owx-syntax";
    /// An error's code and a part of its message.
    type Error = (&'static str, &'static str);
    const DEEP: Error = (XML, "elements nest deeper than");
    const IRIS: Error = (OWX, "The IRIs are over");
    let cases: Vec<(&str, String, Option<Error>)> = vec![
        (
            "nested class expressions",
            ontology(&format!(
                "<SubClassOf><Class abbreviatedIRI=\":A\"/>{}<Class abbreviatedIRI=\":B\"/>{}</SubClassOf>",
                "<ObjectComplementOf>".repeat(N),
                "</ObjectComplementOf>".repeat(N)
            )),
            Some(DEEP),
        ),
        (
            "nested annotations",
            ontology(&format!(
                "<SubClassOf>{}<AnnotationProperty IRI=\"http://example.org/l\"/><Literal>x</Literal>{}<Class abbreviatedIRI=\":A\"/><Class abbreviatedIRI=\":B\"/></SubClassOf>",
                "<Annotation>".repeat(N),
                "</Annotation>".repeat(N)
            )),
            Some(DEEP),
        ),
        (
            "open elements",
            ontology(&"<SubClassOf>".repeat(N)),
            Some(DEEP),
        ),
        (
            "unclosed axioms",
            ontology(&"<SubClassOf><ObjectComplementOf>\n".repeat(N / 10)),
            Some(DEEP),
        ),
        (
            "entity bomb",
            format!(
                "<!DOCTYPE Ontology [{ladder}<!ENTITY m \"<Class IRI='http://example.org/&e199;'/>\">]>\n{}",
                ontology(
                    "<Declaration><Class IRI=\"http://example.org/&e199;\"/></Declaration>\n<AnnotationAssertion><AnnotationProperty abbreviatedIRI=\":l\"/><AbbreviatedIRI>:A</AbbreviatedIRI><Literal>&e199;</Literal></AnnotationAssertion>\n<Declaration>&m;</Declaration>"
                )
            ),
            Some((XML, "entity expansion is over its limit")),
        ),
        (
            "markup entity run",
            format!(
                "<!DOCTYPE Ontology [<!ENTITY m \"<Class abbreviatedIRI=':A'/>\">]>\n{}",
                ontology(&format!(
                    "<DisjointClasses>{}</DisjointClasses>",
                    "&m;".repeat(300_000)
                ))
            ),
            None,
        ),
        (
            "comment entity run",
            format!(
                "<!DOCTYPE Ontology [<!ENTITY c \"<!---->\">]>\n{}",
                ontology(&format!(
                    "<Declaration>{}<Class abbreviatedIRI=\":A\"/></Declaration>",
                    "&c;".repeat(300_000)
                ))
            ),
            None,
        ),
        (
            "attribute value",
            ontology(&format!(
                "<Declaration><Class IRI=\"http://example.org/{long}\"/></Declaration>"
            )),
            None,
        ),
        (
            "unclosed attribute value",
            ontology(&format!(
                "<Declaration><Class IRI=\"http://example.org/{long}"
            )),
            Some((XML, "`<` in an attribute value")),
        ),
        (
            "long base",
            format!(
                "<Ontology {OWL_NS} xml:base=\"http://example.org/{}/\" ontologyIRI=\"o\">\n{}\n</Ontology>\n",
                &long[..mb],
                (0..20_000)
                    .map(|i| format!("<Declaration><Class IRI=\"c{i}\"/></Declaration>\n"))
                    .collect::<String>()
            ),
            Some(IRIS),
        ),
        (
            "long prefix IRI",
            format!(
                "<Ontology {OWL_NS}>\n<Prefix name=\"\" IRI=\"http://example.org/{}#\"/>\n{}\n</Ontology>\n",
                &long[..mb],
                (0..20_000)
                    .map(|i| format!(
                        "<Declaration><Class abbreviatedIRI=\":c{i}\"/></Declaration>\n"
                    ))
                    .collect::<String>()
            ),
            Some(IRIS),
        ),
        (
            // 10,000 operands reach the triple budget as 50,000 did, in
            // about a third of the time (0.75 s against 2.2 s on a Mac): the
            // work to the budget grows with the text, and the 50,000-operand
            // text took 11.4 s on the Windows runner, over the 10 s bound.
            "annotated SameIndividual, many annotations",
            ontology(&format!(
                "<SameIndividual>{}{}</SameIndividual>",
                annotation("x").repeat(200),
                operands(10_000)
            )),
            Some((OWX, "triples per byte of text")),
        ),
        (
            "annotated SameIndividual, a long literal",
            ontology(&format!(
                "<SameIndividual>{}{}</SameIndividual>",
                annotation(&"v".repeat(2_000)),
                operands(20_000)
            )),
            Some((OWX, "literals are over")),
        ),
        (
            "annotated DifferentIndividuals",
            ontology(&format!(
                "<DifferentIndividuals>{}{}</DifferentIndividuals>",
                annotation(&"v".repeat(2_000)).repeat(200),
                operands(50_000)
            )),
            None,
        ),
        (
            "prefixes of one name",
            ontology(&"<Prefix name=\"p\" IRI=\"http://example.org/p#\"/>\n".repeat(N / 4)),
            Some((OWX, "is declared twice")),
        ),
        (
            "literal",
            ontology(&format!(
                "<AnnotationAssertion><AnnotationProperty IRI=\"http://www.w3.org/2000/01/rdf-schema#label\"/><IRI>http://example.org/a</IRI><Literal>{long}</Literal></AnnotationAssertion>"
            )),
            None,
        ),
        (
            "unclosed literal",
            ontology(&format!(
                "<AnnotationAssertion><AnnotationProperty IRI=\"http://www.w3.org/2000/01/rdf-schema#label\"/><IRI>http://example.org/a</IRI><Literal>{long}"
            )),
            Some((XML, "<Literal> is not closed")),
        ),
    ];
    // OWLXML_DOCUMENT cut inside each kind of markup: a start tag, an end
    // tag, an attribute value, an entity and a character reference, a CDATA
    // section and its opening, a comment, an entity declaration, the XML
    // declaration, a literal; each with the scanner's word for it.
    let cuts = [
        ("<SubClassOf", "the tag is not closed"),
        ("</SubClassOf", "the end tag does not end with `>`"),
        ("IRI=\"http://exa", "the attribute value is not closed"),
        ("&quo", "`&` starts no reference"),
        ("&#23", "`&` starts no reference"),
        ("&#xE", "`&` starts no reference"),
        ("<![CDATA[a <", "the CDATA section is not closed"),
        ("<![CDA", "unknown markup after `<!`"),
        ("<!-- Decl", "the comment is not closed"),
        (
            "<!ENTITY o \"http",
            "the entity declaration does not end with `>`",
        ),
        ("<?xml vers", "the processing instruction is not closed"),
        ("<Literal xml:lang=\"en\">annot", "<Literal> is not closed"),
    ];
    let mut cases = cases;
    for (cut, error) in cuts {
        let at = OWLXML_DOCUMENT
            .find(cut)
            .expect("the cut is in the document")
            + cut.len();
        let name = Box::leak(format!("cut after {cut:?}").into_boxed_str());
        cases.push((name, OWLXML_DOCUMENT[..at].to_string(), Some((XML, error))));
    }
    for (what, text, error) in cases {
        let p = parse_doc(&text, Syntax::OwlXml, None, &PrefixMap::default());
        match error {
            None => assert!(p.errors.is_empty(), "{what}: {:?}", p.errors),
            Some((code, m)) => assert!(
                p.errors
                    .iter()
                    .any(|e| e.code == code && e.message().contains(m)),
                "{what}: no {code} {m:?} in {:?}",
                p.errors
            ),
        }
        survive(what, text, Syntax::OwlXml, Duration::from_secs(10));
    }
    // And the document cut at each character: read without a panic, its
    // spans inside the cut text, an error until the root is closed.
    let closed = OWLXML_DOCUMENT.find("</Ontology>").unwrap() + "</Ontology>".len();
    for (at, _) in OWLXML_DOCUMENT.char_indices().skip(1) {
        let text = &OWLXML_DOCUMENT[..at];
        let p = parse_doc(text, Syntax::OwlXml, None, &PrefixMap::default());
        spans_are_inside(text, &p);
        assert!(at >= closed || !p.errors.is_empty(), "no error cut at {at}");
    }
}

// ---------------------------------------------------------------------------
// The harness itself.

#[test]
fn corpora_are_sorted_and_cover_every_input_family() {
    // `read_dir` has no order; the same seed must pick the same file anywhere.
    let dir = root().join("test/fixtures/format");
    let files = sorted_files(&dir, false);
    assert!(files.len() > 3, "{files:?}");
    assert!(files.windows(2).all(|w| w[0] < w[1]), "{files:?}");
    let deep = sorted_files(&root().join("tests/w3c/shacl/sparql"), true);
    assert!(deep.len() > 20 && deep.windows(2).all(|w| w[0] < w[1]));
    let first: Vec<_> = corpus().into_iter().map(|(t, s)| (t.len(), s)).collect();
    let second: Vec<_> = corpus().into_iter().map(|(t, s)| (t.len(), s)).collect();
    assert_eq!(first, second);

    // SPARQL inside SHACL shapes, from the suite and from the fixtures.
    let turtle: Vec<String> = corpus().into_iter().map(|(t, _)| t).collect();
    for needle in [
        "sh:select",
        "shacl#select",
        "sh:ask",
        "sh:construct",
        "sh:update",
    ] {
        assert!(
            turtle.iter().any(|t| t.contains(needle)),
            "no {needle} in the corpus"
        );
    }
    assert!(
        turtle
            .iter()
            .any(|t| t.contains("SPARQLConstraint") || t.contains("sparql-001")),
        "the SHACL-SPARQL suite is missing"
    );
    // JSON-LD: the W3C toRdf inputs and the fixtures'.
    let json = jsonld_corpus();
    assert!(json.len() > 400, "{} JSON-LD inputs", json.len());
    assert!(
        json.iter().any(|t| t.contains("sh:select")),
        "no JSON-LD shapes with sh:select"
    );
    assert!(json.iter().all(|t| !t.is_empty()) || json[0].is_empty());
    // RDF/XML: what Protégé writes, and each construct that places triples
    // apart.
    let xml = rdfxml_corpus();
    for needle in [
        "<!DOCTYPE",
        "<!ENTITY",
        "parseType=\"Resource\"",
        "parseType=\"Collection\"",
        "parseType=\"Literal\"",
        "parseType=\"Triple\"",
        "<rdf:li",
        "rdf:nodeID",
        "xml:lang",
        "its:dir",
        "<owl:Restriction>",
        "<!ENTITY e40 \"&e39;&e39;\">",
        "&m;&m;",
        "&c;&c;",
    ] {
        assert!(
            xml.iter().any(|t| t.contains(needle)),
            "no {needle} in the RDF/XML corpus"
        );
    }
    assert!(xml.len() >= 14, "{} RDF/XML inputs", xml.len());
    // The documents written above (after the empty text and the empty
    // root) read whole, so their mutations start from triples.
    for text in &xml[2..7] {
        let p = parse_doc(text, Syntax::RdfXml, None, &PrefixMap::default());
        assert!(p.errors.is_empty(), "{:?}\n{text}", p.errors);
        assert!(p.triples.len() >= 2, "{text}");
    }
    // OWL/XML: the document level, every family of construct, the literal
    // table, a prefix on the elements, the entity shapes.
    let owx = owlxml_corpus();
    for needle in [
        "<!DOCTYPE",
        "<!ENTITY",
        "xml:base=",
        "<Prefix ",
        "<Import>",
        "<Annotation>\n        <Annotation>",
        "<AnonymousIndividual",
        "<![CDATA[",
        "&#233;",
        "xml:lang=\"\"",
        "rdf-syntax-ns#PlainLiteral\">texte@fr",
        "rdf-syntax-ns#PlainLiteral\">no at sign",
        "<owl:Ontology",
        "\r\n",
        "\u{feff}",
        "<!ENTITY e40 \"&e39;&e39;\">",
        "&m;&m;",
        "&c;&c;",
        "<DLSafeRule>",
    ] {
        assert!(
            owx.iter().any(|t| t.contains(needle)),
            "no {needle:?} in the OWL/XML corpus"
        );
    }
    for family in [
        "ObjectIntersectionOf",
        "ObjectUnionOf",
        "ObjectComplementOf",
        "ObjectOneOf",
        "ObjectSomeValuesFrom",
        "ObjectAllValuesFrom",
        "ObjectHasValue",
        "ObjectHasSelf",
        "ObjectMinCardinality",
        "ObjectMaxCardinality",
        "ObjectExactCardinality",
        "DataSomeValuesFrom",
        "DataAllValuesFrom",
        "DataHasValue",
        "DataMinCardinality",
        "DataMaxCardinality",
        "DataExactCardinality",
        "ObjectInverseOf",
        "DataIntersectionOf",
        "DataUnionOf",
        "DataComplementOf",
        "DataOneOf",
        "DatatypeRestriction",
        "SubClassOf",
        "EquivalentClasses",
        "DisjointClasses",
        "DisjointUnion",
        "SubObjectPropertyOf",
        "ObjectPropertyChain",
        "EquivalentObjectProperties",
        "DisjointObjectProperties",
        "InverseObjectProperties",
        "ObjectPropertyDomain",
        "ObjectPropertyRange",
        "FunctionalObjectProperty",
        "InverseFunctionalObjectProperty",
        "ReflexiveObjectProperty",
        "IrreflexiveObjectProperty",
        "SymmetricObjectProperty",
        "AsymmetricObjectProperty",
        "TransitiveObjectProperty",
        "SubDataPropertyOf",
        "EquivalentDataProperties",
        "DisjointDataProperties",
        "DataPropertyDomain",
        "DataPropertyRange",
        "FunctionalDataProperty",
        "DatatypeDefinition",
        "HasKey",
        "SameIndividual",
        "DifferentIndividuals",
        "ClassAssertion",
        "ObjectPropertyAssertion",
        "NegativeObjectPropertyAssertion",
        "DataPropertyAssertion",
        "NegativeDataPropertyAssertion",
        "AnnotationAssertion",
        "SubAnnotationPropertyOf",
        "AnnotationPropertyDomain",
        "AnnotationPropertyRange",
    ] {
        assert!(
            [">", " "]
                .iter()
                .any(|end| OWLXML_DOCUMENT.contains(&format!("<{family}{end}"))),
            "no {family} in the OWL/XML document"
        );
    }
    // The documents written above (after the empty text and the empty
    // root, before the one with errors) read whole, so their mutations
    // start from triples; the one with errors reads in part. A relative
    // `Import` under `xml:base` that OWL API reads otherwise is a warning,
    // which breaks nothing.
    for text in &owx[2..6] {
        let p = parse_doc(text, Syntax::OwlXml, None, &PrefixMap::default());
        assert!(
            p.errors.iter().all(|e| e.severity == Severity::Warning
                && e.code == "owx-syntax"
                && e.message().contains("; OWL API reads <")),
            "{:?}\n{text}",
            p.errors
        );
        assert!(p.triples.len() >= 4, "{text}");
    }
    let p = parse_doc(&owx[6], Syntax::OwlXml, None, &PrefixMap::default());
    assert!(
        p.errors.len() >= 4 && !p.triples.is_empty(),
        "{:?}",
        p.errors
    );
}

#[test]
fn a_failure_is_saved_under_the_target_dir_and_its_input_is_in_the_message() {
    let input = format!("<a> <b> \"{}\" .", "x".repeat(5_000));
    let report = failure_report("turtle", 7, 2000, 3, "ttl", &input, "boom");
    let dump = Path::new(env!("CARGO_TARGET_TMPDIR")).join("chaos-turtle-7-3.ttl");
    assert_eq!(
        fs::read_to_string(&dump).unwrap(),
        input,
        "the whole input is saved"
    );
    fs::remove_file(&dump).unwrap();
    assert!(report.contains(&dump.display().to_string()), "{report}");
    assert!(
        report.contains("boom") && report.contains("5012 bytes"),
        "{report}"
    );
    assert!(
        report.contains("<a> <b> \\\"xxx"),
        "the start of the input: {report}"
    );
    assert!(
        report.len() < 800,
        "the message holds a bounded part of it: {} bytes",
        report.len()
    );
    assert!(!std::env::temp_dir().join("chaos-turtle-7-3.ttl").exists());
}

/// An iteration past its budget: the child (this test binary, run again on
/// this test) exits with 101 and writes the report to stderr, past libtest's
/// capture.
#[test]
fn a_hung_iteration_is_reported_and_exits_the_run() {
    if std::env::var_os("CHAOS_WATCHDOG_CHILD").is_some() {
        let mut dog = Watchdog::new("turtle", 7, 2000);
        dog.start(5, "<a> <b> <c> .", "ttl");
        std::thread::sleep(Duration::from_secs(30));
        panic!("the watchdog did not fire");
    }
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_hung_iteration_is_reported_and_exits_the_run"])
        .env("CHAOS_WATCHDOG_CHILD", "1")
        .env("CHAOS_ITERATION_BUDGET_MS", "100")
        .output()
        .unwrap();
    let dump = Path::new(env!("CARGO_TARGET_TMPDIR")).join("chaos-turtle-7-5.ttl");
    assert_eq!(fs::read_to_string(&dump).unwrap(), "<a> <b> <c> .");
    fs::remove_file(&dump).unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(101), "{stderr}");
    assert!(
        stderr.contains("iteration 5 ")
            && stderr.contains("CHAOS_SEED=7 CHAOS_ITERS=2000 CHAOS_ONLY=5")
            && stderr.contains("budget 100ms"),
        "{stderr}"
    );
}

/// `text` with `new` put in place of the first `old` (at its end when
/// `old` is empty and `after` is set), through the token check.
fn spliced(text: &str, lex: Lexer, old: &str, at: usize, new: &str) -> Result<String, String> {
    let s = text.find(old).expect("old is in the text") + at;
    let e = if at > 0 { s } else { s + old.len() };
    Lexed::new(text, lex).splice(vec![(s, e, new)], true)
}

/// CI chaos (seed 1592590355, turtle iterations 17727, 10576 and 29945 at
/// CHAOS_ITERS=30000): an edit near an `@prefix` that a `VERSION` string,
/// or a string and a comment, come before is checked with those in the
/// window, as the lexer reads the word by them.
#[test]
fn the_window_holds_what_a_directive_word_reads_by() {
    let text = "# header\nVERSION \"1.2\"@prefix ex: <http://e/> .\nex:a ex:b ex:c .\n";
    assert!(spliced(text, Lexer::Turtle, "ex:", 1, "1").is_ok());
    let text = "VERSION \"1.2\" # note\n@prefix ex: <http://e/> .\n";
    assert!(spliced(text, Lexer::Turtle, "ex:", 1, "1").is_ok());
    // The word after a string and a comment is a tag; a line removed after
    // it leaves it one.
    let text = "@prefix o: <http://e/o \"1.2\"#> .\n@prefix r: <http://e/r> .\n@prefix s: <http://e/s> .\n@prefix t: <http://e/t> .\n";
    assert!(spliced(text, Lexer::Turtle, "@prefix s: <http://e/s> .\n", 0, "").is_ok());
}

#[test]
fn a_declaration_goes_only_between_document_level_statements() {
    let text = "# header\nex:s ex:p \"\"\"x\ny\"\"\" .\nPREFIX a: <http://a/>\n";
    let decl = "@prefix b: <http://b/> .\n";
    // Into a long string: a cut, named with the string and where it starts.
    let m = spliced(text, Lexer::Turtle, "y\"", 0, &format!("{decl}y\"")).unwrap_err();
    assert!(
        m.contains("cuts into \"\\\"\\\"\\\"x\\ny\\\"\\\"\\\"\" at byte 19"),
        "{m}"
    );
    // After a subject: no statement ends there.
    let m = spliced(text, Lexer::Turtle, "ex:s", 4, &format!("\n{decl}")).unwrap_err();
    assert!(m.contains("after \"ex:s\" at byte 9, which ends no"), "{m}");
    // After the header, a `.` or a SPARQL-style line: fine.
    for (after, at) in [("# header\n", 9), (" .\n", 3), ("<http://a/>\n", 12)] {
        spliced(text, Lexer::Turtle, after, at, decl).unwrap();
    }
    // In TriG, not inside a graph block.
    let trig = "ex:g { ex:s ex:p ex:o . }\n";
    let mut lexed = Lexed::new(trig, Lexer::TriG);
    lexed.graphs = vec![(0, trig.len() - 1)];
    let inside = trig.find(" }").unwrap();
    assert!(
        lexed
            .splice(vec![(inside, inside, "\n@prefix b: <http://b/> .")], true)
            .is_err()
    );
    let end = trig.len();
    lexed.splice(vec![(end, end, decl)], true).unwrap();
    // SPARQL: after a PREFIX line, and not after a pattern's `;`.
    let q = "PREFIX a: <http://a/>\nSELECT * { ?s a:p 1 ; a:q 2 }";
    spliced(
        q,
        Lexer::Sparql,
        "<http://a/>\n",
        12,
        "PREFIX b: <http://b/>\n",
    )
    .unwrap();
    let m = spliced(q, Lexer::Sparql, "; ", 2, "PREFIX b: <http://b/>\n").unwrap_err();
    assert!(m.contains("after \";\" at byte"), "{m}");
    // A completion before the `\r` that ends an open string's first line is
    // inside the string: its import goes into the embedded query.
    let text = "ex:s ex:p \"\"\"SELECT\r";
    let a = Analysis::new("file:///t/a.ttl".into(), text, Arc::default(), true);
    let at = Position::new(0, 13);
    let item = CompletionItem {
        additional_text_edits: Some(vec![TextEdit::new(Range::new(at, at), decl.into())]),
        ..CompletionItem::default()
    };
    let end = a.position(Encoding::Utf8, text.len() as u32 - 1);
    let offset = |p| a.offset(Encoding::Utf8, p);
    imports_keep_the_tokens(&Lexed::new(text, Lexer::Turtle), &[item], offset, end);
    // Chaos, seed 50269738476 (Turtle iterations 7468, 53622, 100008 and
    // 152489): at the end of a text that ends in an open string, the
    // completion is still inside the string. A closed string's end is not.
    let text = "ex:s ex:p \"\"\"SELECT * WHERE { ex";
    let a = Analysis::new("file:///t/a.ttl".into(), text, Arc::default(), true);
    let item = CompletionItem {
        additional_text_edits: Some(vec![TextEdit::new(Range::new(at, at), decl.into())]),
        ..CompletionItem::default()
    };
    let end = a.position(Encoding::Utf8, text.len() as u32);
    let offset = |p| a.offset(Encoding::Utf8, p);
    let lexed = Lexed::new(text, Lexer::Turtle);
    imports_keep_the_tokens(&lexed, std::slice::from_ref(&item), offset, end);
    let closed = format!("{text}\"\"\"");
    let a = Analysis::new("file:///t/a.ttl".into(), &closed, Arc::default(), true);
    let end = a.position(Encoding::Utf8, closed.len() as u32);
    let offset = |p| a.offset(Encoding::Utf8, p);
    let lexed = Lexed::new(&closed, Lexer::Turtle);
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        imports_keep_the_tokens(&lexed, std::slice::from_ref(&item), offset, end)
    }));
    assert!(caught.is_err());
}

#[test]
fn a_rewrite_that_fuses_or_splits_tokens_names_the_token() {
    // `ex:o` before `.ex:t` is one name: the count of tokens drops by two.
    let text = "<http://e/s> <http://e/p> <http://e/o>.ex:t <http://e/p> 1 .";
    let m = spliced(text, Lexer::Turtle, "<http://e/o>", 0, "ex:o").unwrap_err();
    assert!(
        m.contains("makes \"ex:o.ex:t\" (kind 1) at byte 26 what \"ex:o\""),
        "{m}"
    );
    // A split and a fusion keep the count: the sequence still differs.
    let text = "ex:s ex:p ex:o , ex:q :x .";
    let (o, q) = (text.find("ex:o").unwrap(), text.find(" :x").unwrap());
    let edits = vec![(o, o + 4, "ex:o ex:x"), (q, q + 1, "")];
    let m = Lexed::new(text, Lexer::Turtle)
        .splice(edits, true)
        .unwrap_err();
    assert!(m.contains("makes \"ex:q:x\" (kind 1) at byte 22"), "{m}");
    // SPARQL: `ex:a` before `.5` is one name.
    let q = "SELECT * { ?s ?p <http://e/a>.5 }";
    let m = spliced(q, Lexer::Sparql, "<http://e/a>", 0, "ex:a").unwrap_err();
    assert!(m.contains("\"ex:a.5\""), "{m}");
    // A trimmed rewrite (`sh:pat` to `sh:path`) and a rename inside an IRI.
    spliced("ex:s sh:pat ex:o .", Lexer::Turtle, "sh:pat", 6, "h").unwrap();
    spliced(
        "ex:s ex:p <http://e/alice> .",
        Lexer::Turtle,
        "alice",
        0,
        "e1",
    )
    .unwrap();
    // JSON: a member written inside a string.
    let json = "{\"@context\": {\"a\": \"http://a/\"}}";
    let m = spliced(json, Lexer::Json, "//a/", 0, "\"ex\": \"http://e/\", ").unwrap_err();
    assert!(
        m.contains("cuts into \"\\\"http://a/\\\"\" at byte 19"),
        "{m}"
    );
}

#[test]
fn a_directive_already_in_a_string_is_not_written_by_a_rewrite_of_it() {
    // A trim of a label whose text already holds `@prefix q: <http://q/> .`
    // (the nightly run's seeds 45620489760 and 44731015760): it writes no
    // directive.
    let text = "ex:s rdfs:label \"\"\" m@prefix q: <http://q/> . q:s q:p \"\"\" .\n";
    let label = " m@prefix q: <http://q/> . q:s q:p ";
    assert_eq!(
        spliced(text, Lexer::Turtle, label, 0, label.trim()).unwrap(),
        "ex:s rdfs:label \"\"\"m@prefix q: <http://q/> . q:s q:p\"\"\" .\n"
    );
    // A rewrite that adds a second directive, swaps the one there for
    // another, or writes one over text that held none still cuts into the
    // string.
    let text = "ex:s rdfs:label \"\"\" @prefix q: <http://q/> . \"\"\" .\n";
    let old = " @prefix q: <http://q/> . ";
    for new in [
        "@prefix q: <http://q/> . @prefix r: <http://r/> .",
        "@prefix r: <http://r/> .",
        "@prefix q: <http://r/> .",
    ] {
        let m = spliced(text, Lexer::Turtle, old, 0, new).unwrap_err();
        assert!(
            m.contains(
                "cuts into \"\\\"\\\"\\\" @prefix q: <http://q/> . \\\"\\\"\\\"\" at byte 16"
            ),
            "{new}: {m}"
        );
    }
    let text = "ex:s rdfs:label \"\"\" a label \"\"\" .\n";
    let m = spliced(
        text,
        Lexer::Turtle,
        " a label ",
        0,
        " @prefix q: <http://q/> . ",
    )
    .unwrap_err();
    assert!(
        m.contains("cuts into \"\\\"\\\"\\\" a label \\\"\\\"\\\"\" at byte 16"),
        "{m}"
    );
}

#[test]
fn fix_all_may_change_only_the_directives() {
    let before = "ex:s ex:p ex:o , ex:q .\n";
    let fixed = "@prefix ex: <http://e/> .\nex:s ex:p ex:o , ex:q .\n";
    fixed_keeps_the_tokens(before, fixed, Lexer::Turtle, false).unwrap();
    let fused = "@prefix ex: <http://e/> .\nex:s ex:pex:o , ex:q .\n";
    let m = fixed_keeps_the_tokens(before, fused, Lexer::Turtle, false).unwrap_err();
    assert!(
        m.contains("from \"ex:p\" at byte 5 to \"ex:pex:o\" at byte 31"),
        "{m}"
    );
    // An unsafe fix may change a term to another.
    let changed = "ex:s ex:p <http://e/o> , ex:q .\n";
    fixed_keeps_the_tokens(before, changed, Lexer::Turtle, true).unwrap();
    assert!(fixed_keeps_the_tokens(before, changed, Lexer::Turtle, false).is_err());
    // A broken `<...>` lexes as an error and a comment `#> .`: not compared.
    let broken = "@prefix a: <http://x/a\t#> .\n@prefix b: <http://x/b#> .\n.\n";
    fixed_keeps_the_tokens(broken, ".\n", Lexer::Turtle, false).unwrap();
    // A PREFIX line put above a stray `.` takes it in; an empty statement
    // carries nothing, so the texts still compare equal.
    let stray = "# c\n.\n[ ex:a true ] .\n";
    let added = "# c\nPREFIX ex: <http://e/>\n.\n[ ex:a true ] .\n";
    fixed_keeps_the_tokens(stray, added, Lexer::Turtle, false).unwrap();
    // The same after another directive: a SPARQL-style line, then the stray `.`.
    let after_prefix = "PREFIX ex: <http://e/>\n.\n[ ex:a true ] .\n";
    let added = "PREFIX ex: <http://e/>\nPREFIX f: <http://f/>\n.\n[ ex:a true ] .\n";
    fixed_keeps_the_tokens(after_prefix, added, Lexer::Turtle, false).unwrap();
}

#[test]
fn a_rename_keeps_the_graph_but_for_the_new_iri() {
    let text = "@prefix ex: <http://e/> .\nex:a ex:p ex:b , \"1\"^^ex:a .\n";
    let a = Analysis::with_syntax(
        doc_uri(Syntax::Turtle).into(),
        text,
        Arc::new(PrefixMap::default()),
        true,
        Syntax::Turtle,
    );
    let base = a.parsed.document_base.as_deref();
    let before = parse_doc(text, Syntax::Turtle, base, &PrefixMap::default());
    let at = text.find("ex:a").unwrap() as u32 + 3;
    let target = renamed(&a, at, "e1");
    assert_eq!(
        target,
        Some((Iri::from("http://e/e1"), Iri::from("http://e/a")))
    );
    let good = text.replace("ex:a", "ex:e1");
    keeps_the_graph(&a, text, &before, &good, target).unwrap();
    let bad = good.replace("ex:b", "ex:c");
    let m = keeps_the_graph(&a, text, &before, &bad, target).unwrap_err();
    assert!(
        m.contains("changed triple") && m.contains("http://e/b"),
        "{m}"
    );
    // On the prefix, nothing is renamed.
    assert_eq!(renamed(&a, 9, "e1"), None);
}

#[test]
fn a_squeeze_keeps_the_tokens() {
    let text = "<http://e/s> <http://e/p> 1 , \"x\" ; <http://e/q> ex:o .";
    let toks = |t: &str| {
        let ts = Lexer::Turtle.tokens(t);
        ts.iter()
            .map(|x| (x.0, t[x.1..x.2].to_string()))
            .collect::<Vec<_>>()
    };
    let mut shorter = false;
    for seed in 1..50 {
        let out = squeeze(&mut Rng(seed), text, Lexer::Turtle);
        assert_eq!(toks(&out), toks(text), "{out:?}");
        shorter |= out.len() < text.len();
    }
    assert!(shorter, "no squeeze took");
}

/// A parse result with one bad span, whichever field it sits in: the check
/// must see each, on an empty parse and on an OWL/XML document's. (Past
/// `u32::MAX / 2` is outside any text here.)
#[test]
fn the_span_check_sees_every_span_field() {
    use turtle_lsp::syntax::{
        BlankId, GraphBlock, GraphName, Iri, Node, PrefixDecl, PrefixUse, Ref, Role, Statement,
        SyntaxError, Triple, lexer,
    };
    let text = "abc";
    let far = u32::MAX / 2;
    let bad = turtle_lsp::syntax::Span::new(0, far);
    let ok = turtle_lsp::syntax::Span::new(0, 1);
    let statement = |span, subject, graph| Statement {
        span,
        subject,
        graph,
    };
    let iri = Iri::from("http://e/x");
    type Fill = Box<dyn Fn(&mut Parsed)>;
    let cases: Vec<(&str, Fill)> = vec![
        (
            "prefix span",
            Box::new(move |p| {
                p.prefixes.push(PrefixDecl {
                    name: "a".into(),
                    iri,
                    span: bad,
                    name_span: ok,
                    iri_span: ok,
                })
            }),
        ),
        (
            "prefix name",
            Box::new(move |p| {
                p.prefixes.push(PrefixDecl {
                    name: "a".into(),
                    iri,
                    span: ok,
                    name_span: bad,
                    iri_span: ok,
                })
            }),
        ),
        (
            "prefix IRI",
            Box::new(move |p| {
                p.prefixes.push(PrefixDecl {
                    name: "a".into(),
                    iri,
                    span: ok,
                    name_span: ok,
                    iri_span: bad,
                })
            }),
        ),
        (
            "prefix use",
            Box::new(move |p| {
                p.prefix_uses.push(PrefixUse {
                    name: iri,
                    span: bad,
                    resolved: true,
                })
            }),
        ),
        (
            "reference",
            Box::new(move |p| {
                p.refs.push(Ref {
                    span: bad,
                    iri,
                    role: Role::Object,
                    form: turtle_lsp::syntax::Form::Iri,
                })
            }),
        ),
        (
            "statement",
            Box::new(move |p| p.statements.push(statement(bad, None, None))),
        ),
        (
            "statement subject",
            Box::new(move |p| p.statements.push(statement(ok, Some((iri, bad)), None))),
        ),
        (
            "statement graph",
            Box::new(move |p| {
                p.statements.push(statement(
                    ok,
                    None,
                    Some((GraphName::Blank(BlankId(0)), bad)),
                ))
            }),
        ),
        (
            "graph span",
            Box::new(move |p| {
                p.graphs.push(GraphBlock {
                    span: bad,
                    name: None,
                    name_span: None,
                    statements: 0..0,
                })
            }),
        ),
        (
            "graph name",
            Box::new(move |p| {
                p.graphs.push(GraphBlock {
                    span: ok,
                    name: None,
                    name_span: Some(bad),
                    statements: 0..0,
                })
            }),
        ),
        (
            "graph statements",
            Box::new(move |p| {
                p.graphs.push(GraphBlock {
                    span: ok,
                    name: None,
                    name_span: None,
                    statements: 0..far,
                })
            }),
        ),
        (
            "triple predicate",
            Box::new(move |p| {
                p.statements.push(statement(ok, None, None));
                p.triples.push(Triple {
                    s: Node::Iri(iri),
                    p: iri,
                    o: Node::Iri(iri),
                    p_span: bad,
                    o_span: ok,
                    statement: 0,
                    graph: None,
                    unresolved: false,
                })
            }),
        ),
        (
            "triple object",
            Box::new(move |p| {
                p.statements.push(statement(ok, None, None));
                p.triples.push(Triple {
                    s: Node::Iri(iri),
                    p: iri,
                    o: Node::Iri(iri),
                    p_span: ok,
                    o_span: bad,
                    statement: 0,
                    graph: None,
                    unresolved: false,
                })
            }),
        ),
        (
            "triple statement",
            Box::new(move |p| {
                p.triples.push(Triple {
                    s: Node::Iri(iri),
                    p: iri,
                    o: Node::Iri(iri),
                    p_span: ok,
                    o_span: ok,
                    statement: far,
                    graph: None,
                    unresolved: false,
                })
            }),
        ),
        (
            "error",
            Box::new(move |p| {
                p.errors
                    .push(SyntaxError::new(bad, "", Severity::Error, "syntax"))
            }),
        ),
        ("comment", Box::new(move |p| p.comments.push(bad))),
        (
            "token",
            Box::new(move |p| {
                p.tokens
                    .push(lexer::Token::new(lexer::Kind::Comment, 0, far))
            }),
        ),
        (
            "backwards",
            Box::new(move |p| p.comments.push(turtle_lsp::syntax::Span::new(2, 1))),
        ),
    ];
    for (what, make) in &cases {
        let mut p = Parsed::default();
        make(&mut p);
        assert!(span_fault(text, &p).is_some(), "a bad {what} went unseen");
    }
    // An OWL/XML document's parse has a span in each field the mapping
    // fills, all good; a bad one added to it is seen.
    for owx in [OWLXML_DOCUMENT, OWLXML_PREFIXED] {
        let parsed = parse_doc(owx, Syntax::OwlXml, None, &PrefixMap::default());
        assert!(
            !parsed.prefixes.is_empty()
                && !parsed.refs.is_empty()
                && !parsed.statements.is_empty()
                && !parsed.triples.is_empty(),
            "{parsed:?}"
        );
        assert_eq!(span_fault(owx, &parsed), None);
        for (what, make) in &cases {
            let mut p = parsed.clone();
            make(&mut p);
            assert!(span_fault(owx, &p).is_some(), "a bad {what} went unseen");
        }
    }
    // And a character split, on a text that has one.
    let mut p = Parsed::default();
    p.comments.push(turtle_lsp::syntax::Span::new(0, 1));
    assert!(matches!(
        span_fault("é", &p),
        Some(SpanFault::SplitsChar(_))
    ));
    assert!(span_fault(text, &Parsed::default()).is_none());
}

// ---------------------------------------------------------------------------
// Defects the chaos tests found, kept as fixed inputs. A new one is fixed,
// not ignored: no test in this file is `#[ignore]`d and no check has an
// exemption.

/// Malformed JSON-LD spans end on character boundaries: the diagnostics and
/// the semantic tokens convert them to positions without panicking.
#[test]
fn jsonld_spans_stay_on_character_boundaries() {
    let texts = [
        "{é\"b\":2}",
        "{\"a\":1,é\"b\":2}",
        "{\"@context\": {\"@vocab\":\"x\" \u{200c} \"c\"}}",
    ];
    for text in texts {
        let outcome = std::panic::catch_unwind(|| {
            let a = Analysis::with_syntax(
                "file:///chaos/doc.jsonld".into(),
                text,
                Arc::new(PrefixMap::default()),
                true,
                Syntax::JsonLd,
            );
            let k = Knowledge::default();
            for enc in [Encoding::Utf8, Encoding::Utf16] {
                let _ = diagnostics::diagnostics(&a, &k, enc);
                let _ = semantic::full(&a, &k, enc);
            }
        });
        assert!(outcome.is_ok(), "panicked on {text:?}");
    }
}

// ---------------------------------------------------------------------------
// Every request through the server: the mutated documents of the generators
// above, opened in `server::Embedded` under URIs that need care, and asked
// every method the server's request match knows, through its own decode,
// routing and encode (issue #97). `src/server/tests.rs` reads
// [`SERVER_METHODS`] from this file and fails when the server knows a
// method it does not hold.

/// Every request method the server answers, then every notification it
/// takes, in the order the sweep sends them.
const SERVER_METHODS: &[&str] = &[
    "textDocument/completion",
    "completionItem/resolve",
    "textDocument/hover",
    "textDocument/definition",
    "textDocument/typeDefinition",
    "textDocument/implementation",
    "textDocument/references",
    "textDocument/documentHighlight",
    "textDocument/prepareRename",
    "textDocument/rename",
    "textDocument/documentSymbol",
    "workspace/symbol",
    "textDocument/foldingRange",
    "textDocument/diagnostic",
    "textDocument/codeAction",
    "workspace/executeCommand",
    "codeAction/resolve",
    "textDocument/formatting",
    "textDocument/prepareTypeHierarchy",
    "typeHierarchy/supertypes",
    "typeHierarchy/subtypes",
    "textDocument/semanticTokens/full",
    "textDocument/semanticTokens/range",
    "textDocument/inlayHint",
    "textDocument/codeLens",
    "codeLens/resolve",
    "turtle/graph",
    "turtle/query",
    // Notifications.
    "textDocument/didChange",
    "textDocument/didSave",
    "workspace/didChangeConfiguration",
    "workspace/didChangeWatchedFiles",
    "textDocument/didClose",
];

/// The URI the sweep opens a document of extension `ext` under: one that
/// needs care (an escaped `~`, a drive letter written `c%3A`, an extension
/// in capitals) or a plain one.
fn sweep_uri(rng: &mut Rng, ext: &str) -> String {
    match rng.below(4) {
        0 => format!("file:///chaos/a%7Eb/doc.{ext}"),
        1 => format!("file:///c%3A/chaos/doc.{ext}"),
        2 => format!("file:///chaos/DOC.{}", ext.to_ascii_uppercase()),
        _ => format!("file:///chaos/doc.{ext}"),
    }
}

/// A request's answer is no internal error: the server turns a panic in a
/// handler into one ([`turtle_lsp::server`]'s guard), so this is where a
/// handler's panic shows. `None` when it is well formed.
fn ill_answered(method: &str, answer: Option<&lsp_server::Response>) -> Option<String> {
    let Some(r) = answer else {
        return Some(format!("{method}: no answer"));
    };
    match &r.response_result {
        Err(e) if e.code == lsp_server::ErrorCode::InternalError as i32 => {
            Some(format!("{method}: internal error: {}", e.message))
        }
        _ => None,
    }
}

/// A client's capabilities: each one the server reads (`src/server/caps.rs`)
/// on or off, code actions (which a client without literals is not
/// offered) on three times in four.
fn sweep_capabilities(rng: &mut Rng) -> serde_json::Value {
    use serde_json::json;
    let mut on = || rng.below(2) == 0;
    let formats = |plain: bool| match plain {
        true => json!(["plaintext"]),
        false => json!(["markdown", "plaintext"]),
    };
    let (snippets, plain_docs, plain_hover, tree) = (on(), on(), on(), on());
    let (resolve, annotations, watch) = (on(), on(), on());
    let actions = on() || on();
    let mut caps = json!({
        "textDocument": {
            "completion": {"completionItem": {"snippetSupport": snippets, "documentationFormat": formats(plain_docs)}},
            "hover": {"contentFormat": formats(plain_hover)},
            "documentSymbol": {"hierarchicalDocumentSymbolSupport": tree},
        },
        "workspace": {
            "workspaceEdit": {"documentChanges": true},
            "didChangeWatchedFiles": {"dynamicRegistration": watch},
        },
    });
    if actions {
        caps["textDocument"]["codeAction"] = json!({
            "codeActionLiteralSupport": {"codeActionKind": {"valueSet": ["", "quickfix", "refactor", "source"]}},
            "dataSupport": true,
            "resolveSupport": {"properties": if resolve { vec!["edit"] } else { vec![] }},
        });
    }
    if annotations {
        caps["workspace"]["workspaceEdit"]["changeAnnotationSupport"] = json!({});
    }
    caps
}

/// Open `text` as `uri` in a new embedded server and send it every method
/// of [`SERVER_METHODS`], with positions and ranges `rng` picks and items
/// the earlier answers gave; then a change, and every request again.
/// `Err` names the first request answered badly; `Ok` the methods that got
/// an answer with something in it.
fn sweep(rng: &mut Rng, uri: &str, text: &str, sparql: bool) -> Result<Vec<&'static str>, String> {
    use lsp_server::{Message, Notification, Request};
    use serde_json::{Value, json};
    let capabilities = sweep_capabilities(rng);
    let (mut server, _) = turtle_lsp::server::Embedded::start(
        json!({"processId": null, "rootUri": null, "capabilities": capabilities}),
    )?;
    let language = if sparql { "sparql" } else { "" };
    let notify = |server: &mut turtle_lsp::server::Embedded, method: &str, params: Value| {
        server.handle(vec![Message::Notification(Notification::new(
            method.into(),
            params,
        ))])
    };
    notify(
        &mut server,
        "textDocument/didOpen",
        json!({"textDocument": {"uri": uri, "languageId": language, "version": 1, "text": text}}),
    );
    let mut id = 0;
    let mut text = text.to_string();
    let mut answered = Vec::new();
    for round in 0..2 {
        // An LSP position anywhere in the text, past its end at times.
        let lines: Vec<&str> = text.split('\n').collect();
        let pos = |rng: &mut Rng| {
            let line = rng.below(lines.len() + 1);
            let width = lines.get(line).map_or(0, |l| l.encode_utf16().count());
            json!({"line": line, "character": rng.below(width + 2)})
        };
        let (p, q) = (pos(rng), pos(rng));
        let range = json!({"start": p, "end": q});
        let doc = json!({"uri": uri});
        let mut last: std::collections::HashMap<&str, Value> = Default::default();
        for &method in SERVER_METHODS {
            let params = match method {
                "textDocument/completion"
                | "textDocument/hover"
                | "textDocument/definition"
                | "textDocument/typeDefinition"
                | "textDocument/implementation"
                | "textDocument/documentHighlight"
                | "textDocument/prepareRename"
                | "textDocument/prepareTypeHierarchy" => {
                    json!({"textDocument": doc, "position": pos(rng)})
                }
                "textDocument/references" => json!({
                    "textDocument": doc, "position": pos(rng),
                    "context": {"includeDeclaration": rng.below(2) == 0}
                }),
                "textDocument/rename" => json!({
                    "textDocument": doc, "position": pos(rng),
                    "newName": (["renamed", "ex:renamed", "<http://example.org/r>", ""][rng.below(4)])
                }),
                "completionItem/resolve" => last
                    .get("textDocument/completion")
                    .and_then(|c| c.get("items").or(Some(c)))
                    .and_then(|items| items.as_array()?.first().cloned())
                    .unwrap_or_else(|| json!({"label": "x"})),
                "textDocument/documentSymbol"
                | "textDocument/foldingRange"
                | "textDocument/semanticTokens/full"
                | "textDocument/codeLens"
                | "textDocument/diagnostic" => json!({"textDocument": doc}),
                "workspace/symbol" => json!({"query": (["", "a", "ex:"][rng.below(3)])}),
                "textDocument/codeAction" => {
                    let diagnostics = last
                        .get("textDocument/diagnostic")
                        .and_then(|d| d.get("items").cloned())
                        .unwrap_or_else(|| json!([]));
                    json!({"textDocument": doc, "range": range, "context": {"diagnostics": diagnostics}})
                }
                "workspace/executeCommand" => {
                    let from_action = last
                        .get("textDocument/codeAction")
                        .and_then(|a| a.as_array()?.iter().find_map(|x| x.get("command").cloned()));
                    from_action
                        .filter(|c| c.get("command").is_some_and(Value::is_string))
                        .unwrap_or_else(|| {
                            json!({"command": "turtle.fetchImport", "arguments": ["urn:x:nowhere"]})
                        })
                }
                "codeAction/resolve" => last
                    .get("textDocument/codeAction")
                    .and_then(|a| a.as_array()?.first().cloned())
                    .filter(|a| a.get("title").is_some())
                    .unwrap_or_else(|| json!({"title": "x"})),
                "textDocument/formatting" => json!({
                    "textDocument": doc,
                    "options": {"tabSize": 1 + rng.below(8), "insertSpaces": rng.below(2) == 0}
                }),
                "typeHierarchy/supertypes" | "typeHierarchy/subtypes" => {
                    let item = last
                        .get("textDocument/prepareTypeHierarchy")
                        .and_then(|a| a.as_array()?.first().cloned());
                    match item {
                        Some(item) => json!({"item": item}),
                        None => json!({"item": {
                            "name": "x", "kind": 5, "uri": uri, "range": range, "selectionRange": range
                        }}),
                    }
                }
                "textDocument/semanticTokens/range" | "textDocument/inlayHint" => {
                    json!({"textDocument": doc, "range": range})
                }
                "codeLens/resolve" => last
                    .get("textDocument/codeLens")
                    .and_then(|a| a.as_array()?.first().cloned())
                    .unwrap_or_else(|| json!({"range": range})),
                "turtle/graph" => json!({"textDocument": doc}),
                "turtle/query" => json!({
                    "query": "SELECT * WHERE { ?s ?p ?o } LIMIT 3",
                    "files": [uri]
                }),
                // Sent after every request.
                "textDocument/didChange"
                | "textDocument/didSave"
                | "workspace/didChangeConfiguration"
                | "workspace/didChangeWatchedFiles"
                | "textDocument/didClose" => continue,
                other => panic!("the sweep has no params for {other}"),
            };
            id += 1;
            let request = Request::new(id.into(), method.into(), params);
            let mut sent = server.handle(vec![Message::Request(request)]);
            // An answer held for later comes with the timers.
            for _ in 0..3 {
                if sent
                    .iter()
                    .any(|m| matches!(m, Message::Response(r) if r.id == id.into()))
                {
                    break;
                }
                sent.extend(server.tick());
            }
            let answer = sent.iter().find_map(|m| match m {
                Message::Response(r) if r.id == id.into() => Some(r),
                _ => None,
            });
            if let Some(why) = ill_answered(method, answer) {
                return Err(format!("round {round}: {why}"));
            }
            if let Some(Ok(result)) = answer.map(|r| r.response_result.clone()) {
                if !result.is_null() && result.as_array().is_none_or(|a| !a.is_empty()) {
                    answered.push(method);
                }
                last.insert(method, result);
            }
        }
        if round == 1 {
            break;
        }
        // A change, a save, settings, a watched-file event; then again.
        let mut e = Edited::new(&text, None);
        let snippets = if sparql { SPARQL_SNIPPETS } else { SNIPPETS };
        mutation(rng, &mut e, snippets, true, Lexer::Turtle);
        text = e.text;
        notify(
            &mut server,
            "textDocument/didChange",
            json!({"textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": text}]}),
        );
        notify(
            &mut server,
            "textDocument/didSave",
            json!({"textDocument": {"uri": uri}}),
        );
        let settings = [
            json!({"turtle": {"reasoning": {"rules": "default", "diagnostics": true}}}),
            json!({"turtle": {"inlayHints": {"labels": "all"}, "lint": {"ignore": ["unused-prefix"]}}}),
            json!({"turtle": null}),
        ];
        notify(
            &mut server,
            "workspace/didChangeConfiguration",
            json!({"settings": settings[rng.below(settings.len())]}),
        );
        notify(
            &mut server,
            "workspace/didChangeWatchedFiles",
            json!({"changes": [{"uri": uri, "type": 1 + rng.below(3)}]}),
        );
        server.tick();
    }
    notify(
        &mut server,
        "textDocument/didClose",
        json!({"textDocument": {"uri": uri}}),
    );
    Ok(answered)
}

/// The mutated documents of every generator, each opened in its own
/// embedded server and sent every request the server knows.
fn every_request_is_answered(k: usize) {
    let seed = env_or("CHAOS_SEED", 0x5EED_0017_u64);
    // A session asks about thirty requests: a tenth of the iterations. The
    // replay line names the CHAOS_ITERS asked for.
    let asked = env_or("CHAOS_ITERS", 2000usize);
    let iters = asked / 10;
    let corpus = corpus();
    let (json, xml) = (jsonld_corpus(), rdfxml_corpus());
    let (functional, owlxml, queries) = (functional_corpus(), owlxml_corpus(), sparql_corpus());
    let mut dog = Watchdog::new("requests", seed, asked);
    for i in iterations(iters, k) {
        let mut rng = Rng::at(seed, i);
        let (source, syntax): (&str, Option<Syntax>) = match rng.below(12) {
            0 => (&json[rng.below(json.len())], Some(Syntax::JsonLd)),
            1 => (&xml[rng.below(xml.len())], Some(Syntax::RdfXml)),
            2 => (
                &functional[rng.below(functional.len())],
                Some(Syntax::OwlFunctional),
            ),
            3 => (&owlxml[rng.below(owlxml.len())], Some(Syntax::OwlXml)),
            4 => (&queries[rng.below(queries.len())], None),
            _ => {
                let (t, s) = &corpus[rng.below(corpus.len())];
                (t, Some(*s))
            }
        };
        let text = match syntax {
            None => sparql_mutate(&mut rng, source),
            Some(syntax) => {
                let snippets = match syntax {
                    Syntax::JsonLd => JSON_SNIPPETS,
                    Syntax::RdfXml => RDFXML_SNIPPETS,
                    Syntax::OwlFunctional => FUNCTIONAL_SNIPPETS,
                    Syntax::OwlXml => OWLXML_SNIPPETS,
                    _ => SNIPPETS,
                };
                let mut e = Edited::new(source, None);
                for _ in 0..1 + rng.below(3) {
                    mutation(&mut rng, &mut e, snippets, true, Lexer::of(syntax));
                }
                e.text
            }
        };
        let ext = syntax.map_or("rq", extension);
        let uri = sweep_uri(&mut rng, ext);
        dog.start(i, &text, ext);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            sweep(&mut rng, &uri, &text, syntax.is_none())
        }));
        let why = match r {
            Ok(Ok(_)) => continue,
            Ok(Err(why)) => format!("{uri}: {why}"),
            Err(e) => format!("{uri}: {}", panic_message(&*e)),
        };
        panic!(
            "{}",
            failure_report("requests", seed, asked, i, ext, &text, &why)
        );
    }
}

/// Neon review of PR 12, finding 6: the sweep's clients take code actions,
/// so the actions, their resolves and their commands are asked for.
#[test]
fn the_sweep_gets_code_actions() {
    let text = "@prefix ex: <http://example.org/> .\nex:a ex:p foaf:b .\n";
    let with_actions = (0..8)
        .filter(|&i| {
            let answered = sweep(&mut Rng::at(1, i), "file:///chaos/doc.ttl", text, false);
            answered.unwrap().contains(&"textDocument/codeAction")
        })
        .count();
    assert!(with_actions > 0);
}

#[test]
fn every_request_is_answered_on_mutated_documents_1() {
    every_request_is_answered(0);
}

#[test]
fn every_request_is_answered_on_mutated_documents_2() {
    every_request_is_answered(1);
}

#[test]
fn every_request_is_answered_on_mutated_documents_3() {
    every_request_is_answered(2);
}

#[test]
fn every_request_is_answered_on_mutated_documents_4() {
    every_request_is_answered(3);
}

/// The sweep's own check: an internal error, which a handler's panic
/// becomes, and a missing answer fail it; a JSON-RPC error of another kind
/// and a result do not.
#[test]
fn the_sweep_fails_on_an_internal_error_or_no_answer() {
    use lsp_server::{ErrorCode, Response};
    let id = lsp_server::RequestId::from(1);
    let panicked = Response::new_err(id.clone(), ErrorCode::InternalError as i32, "boom".into());
    assert!(ill_answered("m", Some(&panicked)).is_some());
    assert!(ill_answered("m", None).is_some());
    let invalid = Response::new_err(id.clone(), ErrorCode::InvalidParams as i32, "no".into());
    assert_eq!(ill_answered("m", Some(&invalid)), None);
    let ok = Response::new_ok(id, serde_json::Value::Null);
    assert_eq!(ill_answered("m", Some(&ok)), None);
}
