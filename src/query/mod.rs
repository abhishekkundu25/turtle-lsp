//! Running a SPARQL query over documents: the engine behind `turtle-lsp
//! query`, the "Run query" code lens and the browser's Run button.
//!
//! [`run`] takes the documents (their analyses, as SHACL validation reads
//! them), the query text with its base and the prefixes it may use without
//! declaring them (prefixes.ttl and settings, as the editor gives a `.rq`
//! file), [`Limits`] and the [`Inference`] to run with. It returns an
//! [`Outcome`] (the [`Answer`], and what reasoning added, [`Inferred`]) or
//! a [`QueryError`].
//!
//! The dataset:
//!
//! - the default graph is the union of every triple of every document,
//!   named-graph triples included (TriG, N-Quads, JSON-LD), with blank nodes
//!   kept apart per document ([`crate::rdf::Graph`]);
//! - with inference on, plus every triple TurbOWL infers from those same
//!   documents (the callers add the imports to them), their blank nodes
//!   the documents' own ([`crate::reasoning::infer`]), and none when they
//!   are more than [`Inference::max_triples`] ([`Inferred::TooMany`]); the
//!   documents are then read by URI, as the reasoner reads them. Off,
//!   nothing is reasoned and the documents are read in the order given;
//! - there are no named graphs: `GRAPH` patterns and `FROM NAMED` match
//!   nothing;
//! - `FROM` is ignored (the default graph stays the union).
//!
//! Terms are `spargebra`'s (`oxrdf`'s) [`Term`]: an IRI, a blank node, a
//! literal or an RDF 1.2 triple term. Blank nodes of the data are labelled
//! `g<n>`, numbered across the graph; those a CONSTRUCT template makes get
//! fresh labels.
//!
//! The time limit and the cancellation flag are checked as the evaluator
//! reads the data (every quad it asks for), between results, and through the
//! evaluator's cancellation token, which its joins ask every thousand rows
//! they combine in memory (a patch of `spareval`, in vendor/spareval), so a
//! query that runs away stops at the limit. Reasoning stops partway through
//! too: natively between TurbOWL's rounds ([`infer_watched`]), and on every
//! platform as its inferred triples are read; the limits are checked again
//! once reasoning ends and once the query graph is built, and a query
//! stopped then is not evaluated. UPDATE is not run.
//!
//! The renderers are in [`render`].

pub mod render;

use crate::analysis::Analysis;
use crate::clock::Instant;
use crate::rdf::dataset::{Index, STerm};
use crate::rdf::graph::{Graph, NodeTriple};
use crate::reasoning::{Closure, Halt};
use crate::settings::Reasoning;
use crate::sparql::{Document, Level};
use crate::syntax::{PrefixMap, Triple as DocTriple, lines};
use rustc_hash::FxHashSet;
use spareval::{
    InternalQuad, QueryEvaluationError, QueryEvaluator, QueryResults, QueryableDataset,
};
use spargebra::term::{Term, Triple};
use spargebra::{Query, SparqlParser};
use std::fmt;
use std::hash::BuildHasher;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// What a query returned.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// SELECT.
    Solutions(Solutions),
    /// ASK.
    Boolean(bool),
    /// CONSTRUCT or DESCRIBE: the graph, each triple once, in the order the
    /// evaluator gave them.
    Triples(Triples),
}

/// The solutions of a SELECT query.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Solutions {
    /// The projected variables, in order, without `?`.
    pub variables: Vec<String>,
    /// One value per variable; `None` when unbound. At most
    /// [`Limits::max_rows`] of them.
    pub rows: Vec<Vec<Option<Term>>>,
    /// The rows counted past [`Limits::max_rows`] and not kept.
    pub(crate) omitted: usize,
}

impl Solutions {
    /// Every row the query returned, those not kept included.
    pub fn total(&self) -> usize {
        self.rows.len() + self.omitted
    }
}

/// The graph of a CONSTRUCT or DESCRIBE query. Derefs to its triples.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Triples {
    /// Each triple once, at most [`Limits::max_rows`] of them.
    pub(crate) triples: Vec<Triple>,
    /// The distinct triples counted past [`Limits::max_rows`] and not kept:
    /// approximately, as the count is of 64-bit hashes (two triples with one
    /// hash count once).
    pub omitted: usize,
}

impl Triples {
    /// Every distinct triple the query returned, those not kept included
    /// (approximately: see [`Triples::omitted`]).
    pub(crate) fn total(&self) -> usize {
        self.triples.len() + self.omitted
    }
}

impl From<Vec<Triple>> for Triples {
    fn from(triples: Vec<Triple>) -> Triples {
        Triples {
            triples,
            omitted: 0,
        }
    }
}

impl std::ops::Deref for Triples {
    type Target = [Triple];
    fn deref(&self) -> &[Triple] {
        &self.triples
    }
}

impl<'a> IntoIterator for &'a Triples {
    type Item = &'a Triple;
    type IntoIter = std::slice::Iter<'a, Triple>;
    fn into_iter(self) -> Self::IntoIter {
        self.triples.iter()
    }
}

/// Why a query gave no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryError {
    /// The text is not a query. `offset` is a byte offset into the text (its
    /// length when the text ends too early); `line` and `column` are 1-based,
    /// the column in characters.
    Syntax {
        message: String,
        offset: usize,
        line: u32,
        column: u32,
    },
    /// A form that is not run (UPDATE).
    Unsupported(String),
    /// The time limit passed.
    Timeout,
    /// The evaluation kept more than this many rows in memory.
    TooManyRows(usize),
    /// The caller's cancellation flag was set.
    Cancelled,
    /// The query joins too many patterns or path steps at once to plan (the
    /// message says how many and the most allowed, [`MAX_JOIN_WIDTH`](crate::sparql::spargebra_input::MAX_JOIN_WIDTH)).
    TooComplex(String),
    /// The evaluator failed (an unsupported custom function or `SERVICE`).
    Evaluation(String),
}

impl fmt::Display for QueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            QueryError::Syntax {
                message,
                line,
                column,
                ..
            } => write!(f, "syntax error at {line}:{column}: {message}"),
            QueryError::Unsupported(why) => f.write_str(why),
            QueryError::Timeout => f.write_str("the query was stopped at the time limit"),
            QueryError::TooManyRows(n) => write!(
                f,
                "the query was stopped: it kept more than {n} rows in memory"
            ),
            QueryError::Cancelled => f.write_str("the query was cancelled"),
            QueryError::TooComplex(why) => write!(f, "the query is too complex: {why}"),
            QueryError::Evaluation(why) => write!(f, "the query failed: {why}"),
        }
    }
}

impl std::error::Error for QueryError {}

/// When to stop a query, and how much of its answer to keep.
#[derive(Clone, Debug, Default)]
pub struct Limits {
    /// From the start of [`run`]; `None` for no limit.
    pub timeout: Option<Duration>,
    /// Stops the query when set (from another thread).
    pub cancel: Option<Arc<AtomicBool>>,
    /// Keep at most this many rows (or triples); the rest are counted, not
    /// kept ([`Solutions::omitted`], [`Triples::omitted`]). `None` keeps all.
    pub max_rows: Option<usize>,
    /// Stop once the evaluation keeps more than this many rows in memory (to
    /// sort, deduplicate, group or join them); `None` for no limit.
    pub max_buffered_rows: Option<usize>,
}

/// The inferred triples a query runs over: TurbOWL's, from the queried
/// documents. The default is off.
#[derive(Clone, Copy, Default)]
pub struct Inference {
    /// `Off` adds none and builds nothing: the query is as without it.
    pub rules: Reasoning,
    /// No reasoning when the queried documents have more triples than this
    /// (`turtle.reasoning.maxTriples`), and no inferred triples when
    /// TurbOWL infers more than this.
    pub max_triples: u64,
}

/// What a query added to its data by reasoning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inferred {
    /// Reasoning was off.
    None,
    /// TurbOWL's inferred triples, `triples` of them, were in the default
    /// graph; it reported `findings` (contradictions and the like), which do
    /// not stop the query. `rules` is never `Off`.
    Added {
        rules: Reasoning,
        triples: usize,
        findings: usize,
    },
    /// No reasoning: the data had `triples` triples, over the `limit`.
    Skipped { triples: u64, limit: u64 },
    /// No inferred triples: TurbOWL inferred more than `limit`, and they
    /// were left out.
    TooMany { limit: u64 },
}

impl Inferred {
    /// The note's text, as the command line and "▶ Run query" show it;
    /// none when reasoning was off.
    pub(crate) fn sentence(self) -> Option<String> {
        let count = |n: u64, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
        match self {
            Inferred::None => None,
            Inferred::Added {
                rules,
                triples,
                findings,
            } => {
                let mut line = format!(
                    "Includes {} (TurbOWL, {} rules).",
                    count(triples as u64, "inferred triple"),
                    rules_name(rules)
                );
                if findings > 0 {
                    line.push_str(&format!(
                        " TurbOWL reported {}.",
                        count(findings as u64, "finding")
                    ));
                }
                Some(line)
            }
            Inferred::Skipped { triples, limit } => Some(format!(
                "Inferred triples skipped: the workspace has {triples} triples, over the reasoning limit of {limit}."
            )),
            Inferred::TooMany { limit } => Some(format!(
                "Inferred triples skipped: TurbOWL inferred more than {}, over the reasoning limit.",
                count(limit, "triple")
            )),
        }
    }
}

/// The name of a rule set, as `reasoning` and `turtle.reasoning.rules`
/// write it.
pub(crate) fn rules_name(r: Reasoning) -> &'static str {
    match r {
        Reasoning::Off => "off",
        Reasoning::Default => "default",
        Reasoning::Complete => "complete",
    }
}

/// A query's answer, and what reasoning added to the data it ran over.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub answer: Answer,
    pub inferred: Inferred,
}

/// Runs `query` over the union of `docs`, and with `inference` on, over
/// what TurbOWL infers from them. `base` resolves relative
/// IRIs; `prefixes` are the prefixes the query may use without declaring
/// them.
pub fn run(
    docs: &[&Arc<Analysis>],
    query: &str,
    base: Option<&str>,
    prefixes: &PrefixMap,
    limits: &Limits,
    inference: &Inference,
) -> Result<Outcome, QueryError> {
    let watch = Arc::new(Watch::new(limits));
    let parsed = parse(query, base, prefixes)?;
    check_complexity(&parsed)?;
    // The graph build checks nothing: a query already stopped skips it.
    watch.check_now()?;
    let mut docs = docs.to_vec();
    if inference.rules != Reasoning::Off {
        crate::reasoning::base_order(&mut docs);
    }
    let (more, inferred) = reason(&docs, inference, &watch)?;
    let triples: Vec<&[DocTriple]> = docs.iter().map(|a| a.parsed.triples.as_slice()).collect();
    let graph = Graph::with_triples(&triples, &more);
    watch.check_now()?;
    let index = Index::new(&graph, None);
    watch.check_now()?;
    let answer = evaluate(&index, &parsed, &watch, limits)?;
    Ok(Outcome { answer, inferred })
}

/// The triples `inference` adds to `docs` (in base order), in the query
/// graph's terms, and the note that says so. Off reads nothing. The watch stops the run
/// partway through ([`infer_watched`]), and is checked before it and right
/// after it.
fn reason(
    docs: &[&Arc<Analysis>],
    inference: &Inference,
    watch: &Watch,
) -> Result<(Vec<NodeTriple>, Inferred), QueryError> {
    match inference.rules {
        Reasoning::Off => return Ok((Vec::new(), Inferred::None)),
        Reasoning::Default | Reasoning::Complete => {}
    }
    let triples: u64 = docs.iter().map(|a| a.parsed.triples.len() as u64).sum();
    if triples > inference.max_triples {
        let limit = inference.max_triples;
        return Ok((Vec::new(), Inferred::Skipped { triples, limit }));
    }
    watch.check_now()?;
    let closure = infer_watched(inference, docs, watch);
    #[cfg(test)]
    WHILE_REASONING.with(|h| h.borrow_mut().take().map(|f| f()));
    watch.check_now()?;
    let closure = match closure {
        Ok(c) => c,
        Err(Halt::TooMany) => {
            let limit = inference.max_triples;
            return Ok((Vec::new(), Inferred::TooMany { limit }));
        }
        // Only the watch stops the run, and it has not stopped.
        Err(Halt::Stopped) => return Err(Stop::Cancelled.into()),
    };
    let inferred = Inferred::Added {
        rules: inference.rules,
        triples: closure.triples.len(),
        findings: closure.findings,
    };
    Ok((closure.triples, inferred))
}

/// [`crate::reasoning::infer`], stopped partway through when `watch` stops
/// (its timeout or its cancel flag): as the inferred triples are read, and
/// natively also during the run, by a thread beside it that reads the
/// watch every few milliseconds and trips TurbOWL's cancel handle, which
/// the run checks before each round. In the browser, which has no threads,
/// TurbOWL's run itself is never stopped partway.
fn infer_watched(
    inference: &Inference,
    docs: &[&Arc<Analysis>],
    watch: &Watch,
) -> Result<Closure, Halt> {
    let cancel = turbowl::Cancel::new();
    let stopped = || watch.check_now().is_err();
    let infer = |cancel: &turbowl::Cancel| {
        let (rules, max) = (inference.rules, inference.max_triples);
        crate::reasoning::infer(rules, docs, max, cancel, &stopped)
    };
    #[cfg(target_arch = "wasm32")]
    {
        infer(&cancel)
    }
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::scope(|s| {
        let (done, ended) = std::sync::mpsc::channel::<()>();
        let cancel_on_stop = cancel.clone();
        s.spawn(move || {
            // Ends at once when the run ends (the sender is dropped).
            while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
                ended.recv_timeout(Duration::from_millis(5))
            {
                if watch.check_now().is_err() {
                    cancel_on_stop.cancel();
                    return;
                }
            }
        });
        let closure = infer(&cancel);
        drop(done);
        closure
    })
}

/// Refuses a query whose planning would run for seconds before the first
/// clock check ([`MAX_JOIN_WIDTH`](crate::sparql::spargebra_input::MAX_JOIN_WIDTH)).
fn check_complexity(query: &Query) -> Result<(), QueryError> {
    crate::sparql::spargebra_input::too_wide(query)
        .map_or(Ok(()), |why| Err(QueryError::TooComplex(why)))
}

/// The prefixes to show results with: `external` and the query's own
/// `PREFIX` declarations (the later ones win).
pub(crate) fn display_prefixes(query: &str, external: &PrefixMap) -> PrefixMap {
    let doc = Document::parse(query, external, None);
    let mut out = external.clone();
    for p in &doc.structure().prefixes {
        if let Some(ns) = &p.resolved {
            out.insert(p.name.clone(), ns.clone());
        }
    }
    out
}

/// `query` parses with `base` and `prefixes` (a SELECT, ASK, CONSTRUCT or
/// DESCRIBE without errors).
pub(crate) fn parses(query: &str, base: Option<&str>, prefixes: &PrefixMap) -> bool {
    parse(query, base, prefixes).is_ok()
}

/// Parses `text` as the editor checks it: the same diagnostics, the first
/// error reported.
fn parse(text: &str, base: Option<&str>, prefixes: &PrefixMap) -> Result<Query, QueryError> {
    let doc = Document::parse(text, prefixes, base);
    let first = doc.diagnostics().iter().find(|d| d.level == Level::Error);
    if doc.structure().operations.is_empty() && first.is_none() {
        return Err(QueryError::Unsupported(
            "there is no query to run: the text holds no SELECT, ASK, CONSTRUCT or DESCRIBE".into(),
        ));
    }
    if doc.is_update() {
        return Err(QueryError::Unsupported(
            "SPARQL UPDATE is not supported: only queries (SELECT, ASK, CONSTRUCT, DESCRIBE) run"
                .into(),
        ));
    }
    if let Some(d) = first {
        return Err(syntax_error(text, d.message.clone(), d.span.start as usize));
    }
    // A refused prefix is used nowhere: the diagnostics report each use.
    let (parser, _refused) = crate::sparql::spargebra_input::parser_with(
        base,
        prefixes.iter().map(|(k, v)| (k.as_str(), v.as_str())),
    );
    let fixed = crate::sparql::spargebra_input::text_for_spargebra(text, doc.tokens());
    // The diagnostics found nothing (they should have): locate it here.
    parser
        .clone()
        .parse_query(&fixed)
        .map_err(|_| located(text, doc.tokens(), parser))
}

/// The syntax error of `text` (tokenized as `tokens`), which `parser`
/// rejects, at its place in `text`: the parser is given a rewritten copy.
fn located(text: &str, tokens: &[crate::sparql::lexer::Token], parser: SparqlParser) -> QueryError {
    match crate::sparql::validate::check_tokens(text, tokens, parser, false) {
        Some(e) => {
            let (span, message) = crate::sparql::diagnostics::placed(text, tokens, &e);
            syntax_error(text, message, span.start as usize)
        }
        None => syntax_error(text, String::new(), text.len()),
    }
}

fn syntax_error(text: &str, message: String, offset: usize) -> QueryError {
    let offset = text.floor_char_boundary(offset.min(text.len()));
    let before = &text[..offset];
    QueryError::Syntax {
        message,
        offset,
        line: lines::count(before) as u32 + 1,
        column: before[lines::line_start(text, offset)..].chars().count() as u32 + 1,
    }
}

/// Evaluates `query`, stopped by `watch`. Natively a stop during a data read
/// unwinds out of the evaluator at once ([`halt`]): the evaluator keeps going
/// after a read error (a join or an aggregate collects errors and finishes
/// its input), so an error alone would not stop work already buffered.
fn evaluate(
    index: &Index,
    query: &Query,
    watch: &Arc<Watch>,
    limits: &Limits,
) -> Result<Answer, QueryError> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        evaluate_inner(index, query, watch, limits)
    })) {
        Ok(answer) => answer,
        Err(payload) => match payload.downcast_ref::<Stop>() {
            Some(s) => Err(QueryError::from(*s)),
            None => std::panic::resume_unwind(payload),
        },
    }
}

fn evaluate_inner(
    index: &Index,
    query: &Query,
    watch: &Arc<Watch>,
    limits: &Limits,
) -> Result<Answer, QueryError> {
    let max = limits.max_rows.unwrap_or(usize::MAX);
    let mut token = {
        let watch = watch.clone();
        spareval::CancellationToken::with_check(move || watch.check().is_err())
    };
    if let Some(n) = limits.max_buffered_rows {
        token = token.with_max_kept_tuples(n);
    }
    let evaluator = QueryEvaluator::new().with_cancellation_token(token.clone());
    let mut prepared = evaluator.prepare(query);
    // FROM and FROM NAMED are ignored: the default graph is the union.
    *prepared.dataset_mut() = spareval::QueryDatasetSpecification::new();
    let data = Watched { index, watch };
    let too_many = || QueryError::TooManyRows(limits.max_buffered_rows.unwrap_or(usize::MAX));
    let fail = |e: QueryEvaluationError| {
        if token.kept_too_many() {
            return too_many();
        }
        watch.stopped().unwrap_or_else(|| evaluation(e))
    };
    // Whether the evaluation was stopped, for whatever reason, and was not
    // told: the evaluator drops the errors of some inputs (MINUS ignores
    // those of its right side), so a result after a stop may depend on
    // rows that were never read. Never an answer then.
    let stopped = || {
        if token.kept_too_many() {
            return Err(too_many());
        }
        if let Some(e) = watch.stopped() {
            return Err(e);
        }
        if token.is_cancelled() {
            return Err(watch.stopped().unwrap_or(QueryError::Cancelled));
        }
        Ok(())
    };
    let results = prepared.execute(data).map_err(fail)?;
    stopped()?;
    let answer = match results {
        QueryResults::Solutions(solutions) => {
            let variables = solutions
                .variables()
                .iter()
                .map(|v| v.as_str().to_owned())
                .collect();
            let mut rows = Vec::new();
            let mut omitted = 0;
            for s in solutions {
                watch.check()?;
                let s = s.map_err(fail)?;
                if rows.len() < max {
                    rows.push(s.values().to_vec());
                    if limits.max_buffered_rows.is_some_and(|n| rows.len() > n) {
                        return Err(too_many());
                    }
                } else {
                    omitted += 1;
                }
            }
            Answer::Solutions(Solutions {
                variables,
                rows,
                omitted,
            })
        }
        QueryResults::Boolean(b) => Answer::Boolean(b),
        QueryResults::Graph(triples) => {
            // The triples kept, and a hash of each one past the cap: enough
            // to count distinct triples without keeping them. Both count
            // against the buffered rows.
            let mut seen = FxHashSet::default();
            let mut past = FxHashSet::default();
            let mut out = Vec::new();
            for t in triples {
                watch.check()?;
                let t = t.map_err(fail)?;
                if seen.contains(&t) {
                    continue;
                }
                if out.len() < max {
                    seen.insert(t.clone());
                    out.push(t);
                } else {
                    past.insert(rustc_hash::FxBuildHasher.hash_one(&t));
                }
                if limits
                    .max_buffered_rows
                    .is_some_and(|n| out.len() + past.len() > n)
                {
                    return Err(too_many());
                }
            }
            Answer::Triples(Triples {
                triples: out,
                omitted: past.len(),
            })
        }
    };
    // A stop whose error the evaluator dropped is not a partial answer: not
    // a boolean (ASK is decided by `execute`), not a row set.
    stopped()?;
    Ok(answer)
}

fn evaluation(e: QueryEvaluationError) -> QueryError {
    match e {
        QueryEvaluationError::Cancelled => QueryError::Cancelled,
        e => QueryError::Evaluation(e.to_string()),
    }
}

/// Why [`Watch`] stopped a query.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    Timeout,
    Cancelled,
}

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Stop::Timeout => "time limit",
            Stop::Cancelled => "cancelled",
        })
    }
}

impl std::error::Error for Stop {}

impl From<Stop> for QueryError {
    fn from(s: Stop) -> QueryError {
        match s {
            Stop::Timeout => QueryError::Timeout,
            Stop::Cancelled => QueryError::Cancelled,
        }
    }
}

/// The limits of one run, shared with the evaluator's cancellation token.
/// Once stopped, it stays stopped.
struct Watch {
    start: Instant,
    timeout: Option<Duration>,
    cancel: Option<Arc<AtomicBool>>,
    stopped: OnceLock<Stop>,
    checks: AtomicU32,
}

impl Watch {
    fn new(limits: &Limits) -> Watch {
        Watch {
            start: Instant::now(),
            timeout: limits.timeout,
            cancel: limits.cancel.clone(),
            stopped: OnceLock::new(),
            checks: AtomicU32::new(0),
        }
    }

    fn check(&self) -> Result<(), Stop> {
        if let Some(s) = self.stopped.get() {
            return Err(*s);
        }
        if self
            .cancel
            .as_ref()
            .is_some_and(|c| c.load(Ordering::Relaxed))
        {
            return self.stop(Stop::Cancelled);
        }
        // The clock at every 64th check: a check is a data read, a result or
        // a thousand rows a join combines, so checks come close together.
        if let Some(limit) = self.timeout
            && self
                .checks
                .fetch_add(1, Ordering::Relaxed)
                .is_multiple_of(64)
            && Instant::now().saturating_duration_since(self.start) >= limit
        {
            return self.stop(Stop::Timeout);
        }
        Ok(())
    }

    /// [`Watch::check`] with the clock read whatever the count of checks.
    fn check_now(&self) -> Result<(), Stop> {
        self.check()?;
        if let Some(limit) = self.timeout
            && Instant::now().saturating_duration_since(self.start) >= limit
        {
            return self.stop(Stop::Timeout);
        }
        Ok(())
    }

    fn stop(&self, s: Stop) -> Result<(), Stop> {
        Err(*self.stopped.get_or_init(|| s))
    }

    fn stopped(&self) -> Option<QueryError> {
        self.stopped.get().copied().map(QueryError::from)
    }
}

/// Stops evaluation at a data read: natively by unwinding to [`evaluate`]
/// (with the [`Stop`] as payload, not a panic: no panic hook runs); in the
/// browser build, which aborts on panic, by the read error (the evaluator then
/// finishes what it has buffered, reading nothing more).
fn halt(s: Stop) -> Stop {
    #[cfg(not(target_arch = "wasm32"))]
    std::panic::resume_unwind(Box::new(s));
    #[cfg(target_arch = "wasm32")]
    s
}

/// The [`Index`] with each quad read checked against the [`Watch`].
#[derive(Clone, Copy)]
struct Watched<'a> {
    index: &'a Index<'a>,
    watch: &'a Watch,
}

impl<'a> QueryableDataset<'a> for Watched<'a> {
    type InternalTerm = STerm;
    type Error = Stop;

    fn internal_quads_for_pattern(
        &self,
        subject: Option<&STerm>,
        predicate: Option<&STerm>,
        object: Option<&STerm>,
        graph_name: Option<Option<&STerm>>,
    ) -> impl Iterator<Item = Result<InternalQuad<STerm>, Stop>> + use<'a> {
        let watch = self.watch;
        let fail = watch.check().err();
        let quads = (fail.is_none()).then(|| {
            self.index
                .internal_quads_for_pattern(subject, predicate, object, graph_name)
        });
        fail.map(Err)
            .into_iter()
            .chain(quads.into_iter().flatten().map(move |q| {
                watch.check().map_err(halt)?;
                Ok(q.unwrap_or_else(|e| match e {}))
            }))
    }

    fn internal_named_graphs(&self) -> impl Iterator<Item = Result<STerm, Stop>> + use<'a> {
        self.index
            .internal_named_graphs()
            .map(|g| Ok(g.unwrap_or_else(|e| match e {})))
    }

    fn contains_internal_graph_name(&self, graph_name: &STerm) -> Result<bool, Stop> {
        Ok(self
            .index
            .contains_internal_graph_name(graph_name)
            .unwrap_or_else(|e| match e {}))
    }

    fn internalize_term(&self, term: Term) -> Result<STerm, Stop> {
        self.watch.check().map_err(halt)?;
        Ok(self.index.internal(&term))
    }

    fn externalize_term(&self, term: STerm) -> Result<Term, Stop> {
        Ok(self
            .index
            .externalize_term(term)
            .unwrap_or_else(|e| match e {}))
    }
}

#[cfg(test)]
thread_local! {
    /// Run while a query reasons, between the watch's two checks.
    static WHILE_REASONING: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
mod tests;
