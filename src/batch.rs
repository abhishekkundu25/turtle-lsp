//! Batch analysis: a set of files analysed as one editor workspace, without
//! the server's event loop. The browser toolbox (web/engine) and the
//! command-line `check`, `format` and `query` use it.
//!
//! Every file is opened in a fresh [`Workspace`], so knowledge crosses files
//! as it does in an editor. Files marked context inform the others but are
//! not fixed and not returned by [`fix_all`]. SHACL runs synchronously.
//! In the browser imports are never loaded: an import the files do not
//! declare themselves is reported as unresolved. On disk ([`Disk`]) they are
//! loaded as the editor loads them.
//!
//! A file has a `name`, which keys the results and the edits of fixes, and a
//! `uri`, at which it is opened. [`BatchFile::named`] places a name below
//! `file:///work/` (the browser's convention); [`BatchFile::at_path`] opens a
//! file on disk at its own `file:` URI.

use crate::analysis::{Analysis, Encoding, LineIndex, SparqlAnalysis, offset_in};
use crate::diagnose::{self, DiagnosticInputs, Doc};
use crate::features::quickfix::Fixer;
use crate::features::shacl_validate;
use crate::features::{self, curation, diagnostics, format, lint};
use crate::imports;
use crate::knowledge::Source;
use crate::layout;
use crate::query::{self, Answer, Inference, Inferred, Limits, QueryError};
use crate::reasoning;
use crate::settings::{Reasoning, Settings};
use crate::sparql::features as sparql_features;
use crate::syntax::sniff::SNIFF_BYTES;
use crate::syntax::{PrefixMap, Severity, Syntax};
use crate::worker::Spawn;
use crate::workspace::{DocKind, Workspace};
use lsp_types::{
    CodeAction, CodeActionKind, Diagnostic, DiagnosticSeverity, Position, Range, TextEdit, Uri,
};
use rustc_hash::{FxHashMap, FxHashSet, FxHasher};
use std::cell::OnceCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

/// Rounds of [`fix_all`] before giving up on fixes that keep producing fixes.
const MAX_FIX_ROUNDS: usize = 20;

#[cfg(test)]
thread_local! {
    /// The work of [`fix_all`]'s rounds on this thread: the taken edits an
    /// edit is compared with, and the bytes of the texts built. A clock
    /// cannot tell it from a slow machine.
    static FIX_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Diagnostic codes whose fixes rename a term to a "did you mean" candidate.
/// The rename may change what the data says, so these fixes are unsafe.
const RENAME_CODES: [&str; 2] = ["unknown-term", lint::CODE];

/// Diagnostic codes whose fixes rewrite a literal's value, so are unsafe too.
const VALUE_CODES: [&str; 1] = [curation::LABEL_WHITESPACE];

/// Diagnostic codes whose fixes give a name already written another IRI: a
/// prefix added to a JSON-LD context turns a compact IRI of a valid
/// document, an IRI with the prefix as its scheme, into another IRI.
const REBIND_CODES: [&str; 1] = [crate::jsonld::lint::UNDEFINED_PREFIX];

/// Why a file in a syntax no formatter writes ([`features::writes`]) is
/// not formatted: the syntax's name. Only a rename and completion write
/// RDF/XML, and only completion OWL Functional syntax or OWL/XML.
fn not_formatted(syntax: Syntax) -> &'static str {
    match syntax {
        Syntax::OwlFunctional => "OWL Functional syntax",
        Syntax::OwlXml => "OWL/XML",
        Syntax::Turtle
        | Syntax::TriG
        | Syntax::NTriples
        | Syntax::NQuads
        | Syntax::JsonLd
        | Syntax::RdfXml => "RDF/XML",
    }
}

/// One input file.
#[derive(Clone, Debug)]
pub struct BatchFile {
    /// What results and fix edits call the file. Unique within a batch.
    pub name: String,
    /// The URI the file is opened at.
    pub(crate) uri: String,
    pub text: String,
    /// Context only: what the file says counts, but [`fix_all`] neither
    /// fixes it nor returns it.
    pub(crate) context: bool,
}

impl BatchFile {
    /// A file named by a '/'-separated relative path (e.g. `shapes/a.ttl`),
    /// opened at that path below `file:///work/`.
    pub fn named(name: &str, text: String, context: bool) -> BatchFile {
        BatchFile {
            name: name.to_string(),
            uri: work_uri(name),
            text,
            context,
        }
    }

    /// A file on disk, opened at the `file:` URI of `path` (absolute) and
    /// called `name` in the results. None when `path` has no `file:` URI
    /// (a relative path, or the browser build, which has no file system).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn at_path(
        path: &Path,
        name: &str,
        text: String,
        context: bool,
    ) -> Option<BatchFile> {
        Some(BatchFile {
            name: name.to_string(),
            uri: crate::workspace::path_to_uri(path)?,
            text,
            context,
        })
    }
}

/// How positions in results count columns. Lines start at 0 in all three.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Columns {
    /// UTF-8 bytes.
    Utf8,
    /// UTF-16 code units, as the LSP and JavaScript count.
    Utf16,
    /// Unicode code points, as command-line tools count.
    CodePoints,
}

impl Columns {
    /// The encoding the analysis runs in; code points are converted from
    /// UTF-8 afterwards.
    fn encoding(self) -> Encoding {
        match self {
            Columns::Utf16 => Encoding::Utf16,
            Columns::Utf8 | Columns::CodePoints => Encoding::Utf8,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Run SHACL validation (also subject to `Settings::shacl_enabled`).
    pub shacl: bool,
    pub columns: Columns,
    /// Work out the quick fixes of each problem ([`Problem::fixes`]). Off,
    /// they are empty: nothing is computed for them. [`fix_all`] finds its
    /// own either way.
    pub fixes: bool,
    /// Give the formatter's verdict on each file ([`FileReport::format`]).
    /// Off, it is None: the formatter does not run.
    pub verdict: bool,
    /// Find each file's problems ([`FileReport::problems`]). Off, they are
    /// empty: no diagnostics, fixes or SHACL, and imports are not loaded.
    pub diagnostics: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            shacl: true,
            columns: Columns::Utf16,
            fixes: true,
            verdict: true,
            diagnostics: true,
        }
    }
}

/// A workspace on disk (the command line), where the browser has none.
#[derive(Clone, Debug, Default)]
pub(crate) struct Disk {
    /// The workspace roots: a file's `prefixes.ttl` is looked for up to its
    /// root, and import catalogs under them.
    pub(crate) roots: Vec<PathBuf>,
    /// Fetch imports that are not in the import cache.
    pub(crate) network: bool,
}

/// What [`analyse`] found.
#[derive(Clone, Debug)]
pub struct Report {
    /// One per input file, in input order (context files included).
    pub files: Vec<FileReport>,
    /// Whether some file declares SHACL shapes.
    pub has_shapes: bool,
}

#[derive(Clone, Debug)]
pub struct FileReport {
    pub name: String,
    /// `turtle`, `trig`, `ntriples`, `nquads`, `jsonld`, `rdfxml`, `ofn` or
    /// `sparql`.
    pub kind: &'static str,
    /// The file's diagnostics, SHACL results last.
    pub problems: Vec<Problem>,
    /// None when the file could not be analysed, or no verdict was asked
    /// for ([`Options::verdict`]).
    pub format: Option<Formatted>,
}

/// A diagnostic and its quick fixes.
#[derive(Clone, Debug)]
pub struct Problem {
    pub diagnostic: Diagnostic,
    /// Preferred fixes first; empty unless [`Options::fixes`].
    pub fixes: Vec<Fix>,
}

impl Problem {
    /// Its code ([`code_of`]).
    pub fn code(&self) -> Option<&str> {
        code_of(&self.diagnostic)
    }
}

/// The code of `d`: turtle-lsp writes no numeric code.
pub(crate) fn code_of(d: &Diagnostic) -> Option<&str> {
    match &d.code {
        Some(lsp_types::NumberOrString::String(s)) => Some(s),
        Some(lsp_types::NumberOrString::Number(_)) | None => None,
    }
}

#[derive(Clone, Debug)]
pub struct Fix {
    pub title: String,
    pub preferred: bool,
    /// Preferred and neither a term rename ([`RENAME_CODES`]), a new
    /// literal value ([`VALUE_CODES`]) nor a new prefix for names already
    /// written ([`REBIND_CODES`]): applying it does not change what the data
    /// means. A prefix added to a JSON-LD `@context` is not safe: in a valid
    /// document the compact IRIs that use it already name another IRI.
    /// `check --fix` applies only safe fixes unless `--unsafe-fixes`.
    pub(crate) safe: bool,
    /// The edits per file, in input order of the files: the file's index in
    /// the input, its name, and its edits. Files are told apart by index; two
    /// can share a name.
    pub edits: Vec<(usize, String, Vec<TextEdit>)>,
}

/// The formatter's verdict on a file.
#[derive(Clone, Debug)]
pub struct Formatted {
    /// What formatting preserves: "same graph" or "same SPARQL algebra".
    pub guarantee: &'static str,
    pub outcome: FormatOutcome,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormatOutcome {
    Unchanged,
    /// The formatted text.
    Changed(String),
    /// Why the file is not formatted.
    Refused(String),
}

/// What [`fix_all`] did.
#[derive(Clone, Debug)]
pub struct FixOutcome {
    /// The files not marked context, in input order, with their new texts.
    pub files: Vec<BatchFile>,
    /// How many fixes were applied.
    pub applied: usize,
    /// How many fixes were still offered when the run stopped: those that
    /// did not remove their diagnostic when applied (they are left out),
    /// and those a stop at [`MAX_FIX_ROUNDS`] left.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) left: usize,
    /// Whether the run stopped at [`MAX_FIX_ROUNDS`] with fixes still to
    /// apply: a second run applies them.
    pub capped: bool,
}

/// Analyse `files` as one workspace: per file its diagnostics with their
/// fixes, and the formatter's verdict. A document shows at most 1,000
/// syntax errors (`diagnostics::MAX_SYNTAX_ERRORS`), as in the editor.
pub fn analyse(files: &[BatchFile], settings: &Settings, opts: &Options) -> Report {
    let max_syntax_errors = Some(diagnostics::MAX_SYNTAX_ERRORS);
    analyse_in(files, settings, opts, None, max_syntax_errors)
}

/// [`analyse`] for files on disk (the command line): project prefixes come
/// from `prefixes.ttl` up to the roots, and `owl:imports` are loaded as the
/// editor loads them. Every syntax error is reported. A context file gets
/// only its SHACL results, without fixes, and no formatter verdict.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn analyse_on_disk(
    files: &[BatchFile],
    settings: &Settings,
    opts: &Options,
    disk: &Disk,
) -> Report {
    analyse_in(files, settings, opts, Some(disk), None)
}

fn analyse_in(
    files: &[BatchFile],
    settings: &Settings,
    opts: &Options,
    disk: Option<&Disk>,
    max_syntax_errors: Option<usize>,
) -> Report {
    let enc = opts.columns.encoding();
    let mut input = Input::new(files, settings, enc, disk, None, opts.diagnostics);
    input.max_syntax_errors = max_syntax_errors;
    let (has_shapes, mut shacl) = input.shacl(opts.shacl && opts.diagnostics);
    input.reasoning = input.reason(opts.diagnostics);
    let mut out = Vec::with_capacity(files.len());
    for f in files {
        let uri = &f.uri;
        if disk.is_some() && f.context {
            let mut problems = shacl.remove(uri).unwrap_or_default();
            problems.extend(input.reasoning.remove(uri).unwrap_or_default());
            out.push(FileReport {
                name: f.name.clone(),
                kind: input.kind(uri),
                problems: problems
                    .into_iter()
                    .filter(|d| diagnose::shown(settings, d))
                    .map(|diagnostic| Problem {
                        diagnostic,
                        fixes: Vec::new(),
                    })
                    .collect(),
                format: None,
            });
            continue;
        }
        let own_shacl = shacl.remove(uri).unwrap_or_default();
        let diags = if opts.diagnostics {
            input.diagnostics(uri, &own_shacl)
        } else {
            Vec::new()
        };
        let mut fixes = if opts.fixes {
            input.fixes(uri, &diags)
        } else {
            Vec::new()
        };
        fixes.resize_with(diags.len(), Vec::new);
        let problems = diags
            .into_iter()
            .zip(fixes)
            .map(|(diagnostic, fixes)| Problem { diagnostic, fixes })
            .collect();
        out.push(FileReport {
            name: f.name.clone(),
            kind: input.kind(uri),
            problems,
            format: if opts.verdict {
                input.format(uri)
            } else {
                None
            },
        });
    }
    if opts.columns == Columns::CodePoints {
        let held = files.iter().map(|f| input.held(&f.uri)).collect();
        let lines = LineIndexes::with_held(files, held);
        for (i, report) in out.iter_mut().enumerate() {
            to_code_points(report, i, &lines);
        }
    }
    Report {
        files: out,
        has_shapes,
    }
}

/// What [`query`] gave.
#[derive(Clone, Debug)]
pub struct QueryOutcome {
    pub answer: Result<Answer, QueryError>,
    /// What reasoning added to the data (`query.reasoning`); `None` when
    /// the query failed.
    pub inferred: Inferred,
    /// The prefixes to show the results with: the project's (prefixes.ttl and
    /// the `prefixes` setting, as the query sees them) and the query's own
    /// `PREFIX` lines.
    pub prefixes: PrefixMap,
}

/// Run the query `q` over `files` as one workspace: the default graph is the
/// union of the RDF files' triples. SPARQL files, and a file at the query's
/// own URI, are not data. The query and headerless data files get the
/// project's prefixes as the editor gives them; `q.uri` is the query's base.
pub fn query(
    files: &[BatchFile],
    q: &BatchFile,
    settings: &Settings,
    limits: &Limits,
) -> QueryOutcome {
    query_in(files, q, settings, limits, None)
}

/// [`query`] for files on disk: project prefixes come from `prefixes.ttl` up
/// to the roots. Imports are not loaded: the data is the files given.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn query_on_disk(
    files: &[BatchFile],
    q: &BatchFile,
    settings: &Settings,
    limits: &Limits,
    disk: &Disk,
) -> QueryOutcome {
    query_in(files, q, settings, limits, Some(disk))
}

fn query_in(
    files: &[BatchFile],
    q: &BatchFile,
    settings: &Settings,
    limits: &Limits,
    disk: Option<&Disk>,
) -> QueryOutcome {
    let roots = disk.map(|d| d.roots.clone()).unwrap_or_default();
    let mut ws = Workspace::new(roots, settings.prefixes.clone());
    ws.set_network(disk.is_some_and(|d| d.network));
    // Each file is analyzed once: tokens are made only if a feature asks.
    ws.set_keep_tokens(false);
    let data: Vec<&BatchFile> = files
        .iter()
        .filter(|f| f.uri != q.uri && DocKind::of(None, &f.uri, &f.text) != DocKind::Sparql)
        .collect();
    for f in &data {
        ws.open_doc(f.uri.clone(), f.text.clone(), 1);
    }
    ws.open_doc_as(q.uri.clone(), q.text.clone(), 1, DocKind::Sparql);
    let sparql = ws.sparql(&q.uri).expect("the query was just opened");
    let analyses: Vec<Arc<Analysis>> = data.iter().filter_map(|f| ws.analysis(&f.uri)).collect();
    let docs: Vec<&Arc<Analysis>> = analyses.iter().collect();
    // The files given are the data: no imports are loaded.
    let inference = Inference {
        rules: settings.query_reasoning,
        max_triples: settings.reasoning_max_triples,
    };
    let ran = query::run(
        &docs,
        &q.text,
        Some(sparql.base()),
        &sparql.external,
        limits,
        &inference,
    );
    let (answer, inferred) = match ran {
        Ok(o) => (Ok(o.answer), o.inferred),
        Err(e) => (Err(e), Inferred::None),
    };
    QueryOutcome {
        answer,
        inferred,
        prefixes: query::display_prefixes(&q.text, &sparql.external),
    }
}

/// Apply every preferred fix, round after round, until none is left; unsafe
/// ones only with `include_unsafe`. A fix with an edit that overlaps or
/// abuts an edit another fix of the round took waits for the next round,
/// analysed afresh: each fix's edits keep token boundaries only against the
/// text it was computed on. Whole lines inserted at one offset (prefix
/// declarations) go in together, in the order of their diagnostics. After
/// [`MAX_FIX_ROUNDS`] rounds the run stops and [`FixOutcome::left`] counts
/// the fixes it could still apply. A fix whose diagnostic is still where it
/// was in the next round changed nothing that diagnostic reads: that round
/// is taken again without that kind of fix (and counts), so a second run
/// applies nothing.
///
/// Files marked context are part of the workspace but are not fixed: their
/// own problems are skipped, a fix that would edit one is not applied, and
/// they are left out of the outcome. RDF/XML files are not fixed either,
/// in the same way, and come back as they were given.
pub fn fix_all(files: &[BatchFile], settings: &Settings, include_unsafe: bool) -> FixOutcome {
    fix_all_in(files, settings, include_unsafe, None, &|_| true)
}

/// [`fix_all`] for files on disk, as [`analyse_on_disk`] sees them, for
/// the diagnostics `wanted` keeps: the others' fixes are not applied.
/// Imports are loaded once, before the first round.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn fix_all_on_disk(
    files: &[BatchFile],
    settings: &Settings,
    include_unsafe: bool,
    disk: &Disk,
    wanted: &dyn Fn(&Diagnostic) -> bool,
) -> FixOutcome {
    fix_all_in(files, settings, include_unsafe, Some(disk), wanted)
}

fn fix_all_in(
    files: &[BatchFile],
    settings: &Settings,
    include_unsafe: bool,
    disk: Option<&Disk>,
    wanted: &dyn Fn(&Diagnostic) -> bool,
) -> FixOutcome {
    // Any encoding works here; edits are mapped back to byte offsets.
    let enc = Encoding::Utf16;
    let start = files;
    let mut files = start.to_vec();
    let (mut applied, mut left, mut capped) = (0, 0, false);
    let mut loaded = None;
    // The fixes taken in the round before, by their finding and where it
    // starts now, unless an edit rewrote the text there. A finding still
    // there was not removed by its fix.
    let mut before = Taken::default();
    // The kinds of fix found stuck. Such a fix changed nothing its
    // finding reads, and a second run would apply it again: the round that
    // took it is taken again without it, so none is written.
    let mut stuck_kinds: FxHashSet<FixKind> = FxHashSet::default();
    let mut undo: Option<Undo> = None;
    // One round past the cap only counts what the last one left.
    let mut round = 0;
    while round <= MAX_FIX_ROUNDS {
        let mut input = Input::new(&files, settings, enc, disk, loaded.take(), true);
        loaded = input.imports.clone();
        let mut round_edits = EditTransaction::new(&files);
        let (mut taken, mut waiting, mut stuck) = (0, 0, 0);
        let mut newly = 0;
        let lines = LineIndexes::new(&files);
        // No fix writes RDF/XML (only an editor's rename does), OWL
        // Functional syntax or OWL/XML (nothing does): such a file is neither
        // fixed nor edited by another file's fix.
        let read_only: Vec<bool> = files.iter().map(|f| input.is_read_only(&f.uri)).collect();
        let mut offered: Vec<(FixKind, Finding, u64, usize, usize, _)> = Vec::new();
        for (n, f) in files.iter().enumerate() {
            if f.context || read_only[n] {
                continue;
            }
            let mut diags = input.diagnostics(&f.uri, &[]);
            diags.retain(|d| wanted(d));
            let codes = before.codes.get(&n).map_or(&[][..], Vec::as_slice);
            let finding = |d: &Diagnostic| {
                let mut h = FxHasher::default();
                (n, &d.code, &d.message).hash(&mut h);
                (h.finish(), lines.offset(n, enc, d.range.start))
            };
            // Whether it is offered a fix again or not. A diagnostic with
            // a code no fix of the file had is not hashed; one that is keeps
            // its finding for its fix.
            let mut found_at = vec![None; if codes.is_empty() { 0 } else { diags.len() }];
            for (d, slot) in diags.iter().zip(&mut found_at) {
                if !codes.contains(&code_key(d)) {
                    continue;
                }
                let (found, at) = finding(d);
                *slot = Some((found, at));
                if let Some(&kind) = before.at.get(&(n, at, found)) {
                    newly += usize::from(stuck_kinds.insert(kind));
                }
            }
            if newly > 0 {
                continue;
            }
            let fixes = input.fixes(&f.uri, &diags);
            for (j, (d, fixes)) in diags.iter().zip(fixes).enumerate() {
                let Some(fix) = fixes
                    .into_iter()
                    .find(|x| x.preferred && (x.safe || include_unsafe))
                else {
                    continue;
                };
                let Some(edits) = edits_of(&fix, &lines, enc) else {
                    continue;
                };
                if edits
                    .iter()
                    .any(|(i, ..)| files[*i].context || read_only[*i])
                {
                    continue;
                }
                let (found, at) = found_at
                    .get(j)
                    .copied()
                    .flatten()
                    .unwrap_or_else(|| finding(d));
                let mut kind = FxHasher::default();
                found.hash(&mut kind);
                for (i, s, e, new) in &edits {
                    (i, files[*i].text.get(*s..*e), new).hash(&mut kind);
                }
                offered.push((kind.finish(), found, code_key(d), n, at, edits));
            }
        }
        if newly > 0 {
            // Back to the texts the last round started from, to take it
            // again without the stuck kinds. The round counts.
            // What the round taken back had still to do: its stuck fixes
            // (in `left`), what it applied and what waited.
            let mut pending = 0;
            match undo.take() {
                Some(last) => {
                    for (i, text) in last.texts {
                        files[i].text = text;
                    }
                    (before, applied) = (last.before, applied - last.applied);
                    pending = last.applied + last.waiting;
                }
                None => {
                    files = start.to_vec();
                    (before, applied) = (Taken::default(), 0);
                }
            }
            if round == MAX_FIX_ROUNDS {
                // Fixes besides the stuck ones are a second run's.
                (left, capped) = (left + pending, pending > newly);
                break;
            }
            round += 1;
            continue;
        }
        let mut kept = Vec::new();
        for (kind, found, code, n, at, edits) in offered {
            if stuck_kinds.contains(&kind) {
                stuck += 1;
                continue;
            }
            match round_edits.add(edits) {
                Added::Taken => {
                    taken += 1;
                    kept.push((kind, found, code, n, at));
                }
                Added::Shared => kept.push((kind, found, code, n, at)),
                Added::Waits => waiting += 1,
                Added::Nothing => {}
            }
        }
        let moves = round_edits.moves();
        let used = std::mem::take(&mut before);
        for (kind, found, code, n, at) in kept {
            if let Some(at) = moved(&moves[n], at) {
                before.at.insert((n, at, found), kind);
                let codes = before.codes.entry(n).or_default();
                if !codes.contains(&code) {
                    codes.push(code);
                }
            }
        }
        left = stuck;
        if round == MAX_FIX_ROUNDS {
            left += taken + waiting;
            capped = taken + waiting > 0;
        }
        if taken == 0 || round == MAX_FIX_ROUNDS {
            break;
        }
        applied += taken;
        let texts = round_edits.commit();
        let mut old = Vec::new();
        for (i, (f, text)) in files.iter_mut().zip(texts).enumerate() {
            if let Some(text) = text {
                old.push((i, std::mem::replace(&mut f.text, text)));
            }
        }
        undo = Some(Undo {
            texts: old,
            before: used,
            applied: taken,
            waiting,
        });
        round += 1;
    }
    files.retain(|f| !f.context);
    FixOutcome {
        files,
        applied,
        left,
        capped,
    }
}

/// Where offset `at` of a file is after the round whose edits there are
/// `moves` ([`EditTransaction::moves`]), past what is inserted at it; none
/// when an edit replaces the text there.
fn moved(moves: &[(usize, usize, usize, usize)], at: usize) -> Option<usize> {
    let i = moves.partition_point(|m| m.0 <= at);
    match i.checked_sub(1).map(|i| moves[i]) {
        None => Some(at),
        Some((_, end, ..)) if at < end => None,
        Some((_, end, _, to)) => Some(to + (at - end)),
    }
}

/// A kind of fix in [`fix_all`], hashed: its [`Finding`], and the texts its
/// edits replace and write (by file index).
type FixKind = u64;

/// A finding in [`fix_all`], hashed: the index of its file, its code and
/// its message.
type Finding = u64;

/// The fixes a round of [`fix_all`] took.
#[derive(Default)]
struct Taken {
    /// Their [`FixKind`], by file, the offset where their [`Finding`]
    /// starts in the text the round leaves, and the finding.
    at: FxHashMap<(usize, usize, Finding), FixKind>,
    /// The [`code_key`]s of their findings, by file.
    codes: FxHashMap<usize, Vec<u64>>,
}

/// A key of the code of `d` that costs next to nothing: its length and
/// first bytes. Two codes with one key are told apart by their [`Finding`].
fn code_key(d: &Diagnostic) -> u64 {
    match &d.code {
        Some(lsp_types::NumberOrString::String(s)) => {
            let mut key = [0u8; 8];
            let n = s.len().min(7);
            key[..n].copy_from_slice(&s.as_bytes()[..n]);
            key[7] = s.len() as u8;
            u64::from_le_bytes(key)
        }
        Some(lsp_types::NumberOrString::Number(n)) => u64::from(*n as u32),
        None => u64::MAX,
    }
}

/// What [`fix_all`] needs to take its last round again.
struct Undo {
    /// The texts the round's fixes replaced, by file index.
    texts: Vec<(usize, String)>,
    /// The fixes the round before it took.
    before: Taken,
    /// How many fixes the round applied, and how many waited.
    applied: usize,
    waiting: usize,
}

/// What [`EditTransaction::add`] did with a fix.
enum Added {
    /// Its edits go in this round.
    Taken,
    /// An edit of it meets an edit of another fix: the next round offers
    /// it again, for the text this round leaves.
    Waits,
    /// Another fix of the round makes the edits it needs: they go in once,
    /// and it counts as taken for the next round, not as applied.
    Shared,
    /// It changes nothing: it writes the text that is there.
    Nothing,
}

/// The edits of one round of [`fix_all`]: per file, the edits taken, by
/// start. A fix goes in whole or not at all. Two edits of different fixes
/// never overlap or touch, with one exception: whole lines inserted at one
/// offset, which stay in the order they came in. In a file whose syntax its
/// content gives, a fix that edits the start that decides it is the only
/// fix of its round there.
struct EditTransaction<'a> {
    files: &'a [BatchFile],
    taken: Vec<FileEdits>,
}

/// The edits taken in one file: start to the edits there (end, new text),
/// in the order taken. More than one at a start only for inserts and the
/// edits of one fix.
type FileEdits = std::collections::BTreeMap<usize, Vec<(usize, String)>>;

impl<'a> EditTransaction<'a> {
    fn new(files: &'a [BatchFile]) -> EditTransaction<'a> {
        EditTransaction {
            files,
            taken: files.iter().map(|_| Default::default()).collect(),
        }
    }

    /// Take the edits of one fix, as [`edits_of`] gives them.
    fn add(&mut self, edits: Vec<(usize, usize, usize, String)>) -> Added {
        // One line and its break: it reads the same whatever else is
        // inserted at its offset. Any other insert was made for the
        // neighbours it has now (a blank line after the first `PREFIX`, the
        // comma of a JSON member).
        let whole_line = |t: &str| {
            t.strip_suffix('\n')
                .is_some_and(|line| !line.trim_end_matches('\r').contains(['\n', '\r']))
        };
        // A `.owl` or `.rdf` file is read as its start says. Each fix was
        // checked alone to keep that (`refactor::keeps_kind`), two together
        // were not: there, a fix that edits the start the sniff reads is
        // the only fix of its round (an edit there moves the text after it).
        let alone = |i: usize, s: usize| {
            Syntax::by_content(&self.files[i].uri)
                && !self.taken[i].is_empty()
                && (s < SNIFF_BYTES || self.taken[i].range(..SNIFF_BYTES).next().is_some())
        };
        let (mut new, mut shared) = (Vec::new(), false);
        for (i, s, e, text) in edits {
            if self.files[i].text.get(s..e) == Some(text.as_str()) {
                continue;
            }
            // The taken edits of a file do not overlap, so the one that
            // starts last at or before this one's end is the only one that
            // can meet it.
            let near = self.taken[i].range(..=e).next_back();
            #[cfg(test)]
            FIX_WORK.with(|w| w.set(w.get() + near.map_or(0, |(_, there)| there.len())));
            let met = near.filter(|(_, there)| there.iter().any(|(te, _)| *te >= s));
            let at_start = met.is_some_and(|(ts, _)| *ts == s);
            let there = met.map_or(&[][..], |(_, there)| there);
            if at_start && there.iter().any(|(te, t)| *te == e && *t == text) {
                // Another fix makes this edit already.
                shared = true;
                continue;
            }
            let stacks = at_start
                && s == e
                && whole_line(&text)
                && there.iter().all(|(te, t)| *te == e && whole_line(t));
            if (met.is_some() && !stacks) || alone(i, s) {
                return Added::Waits;
            }
            new.push((i, s, e, text));
        }
        if new.is_empty() {
            return if shared {
                Added::Shared
            } else {
                Added::Nothing
            };
        }
        for (i, s, e, text) in new {
            self.taken[i].entry(s).or_default().push((e, text));
        }
        Added::Taken
    }

    /// Per file, per edit taken, by start: (start, end) before the round
    /// and after it.
    fn moves(&self) -> Vec<Vec<(usize, usize, usize, usize)>> {
        let file = |edits: &FileEdits| {
            let mut shift = 0isize;
            let mut out = Vec::new();
            for (&start, there) in edits {
                for (end, text) in there {
                    let from = start.saturating_add_signed(shift);
                    shift += text.len() as isize - (end - start) as isize;
                    out.push((start, *end, from, end.saturating_add_signed(shift)));
                }
            }
            out
        };
        self.taken.iter().map(file).collect()
    }

    /// The new text of each file an edit changes, built once.
    fn commit(self) -> Vec<Option<String>> {
        let build = |(f, edits): (&BatchFile, FileEdits)| {
            if edits.is_empty() {
                return None;
            }
            let mut out = String::with_capacity(f.text.len());
            let mut at = 0;
            for (start, there) in edits {
                for (end, text) in there {
                    out.push_str(&f.text[at..start.max(at)]);
                    out.push_str(&text);
                    at = end.max(at);
                }
            }
            out.push_str(&f.text[at..]);
            #[cfg(test)]
            FIX_WORK.with(|w| w.set(w.get() + out.len()));
            Some(out)
        };
        self.files.iter().zip(self.taken).map(build).collect()
    }
}

/// The imports the input does not declare itself: in the order
/// [`imports::unresolved_without_loading`] gives them, and each with its status.
struct Unresolved {
    iris: Vec<String>,
    status: HashMap<String, imports::Status>,
    /// See [`imports::Resolved::files`].
    files: FxHashSet<std::path::PathBuf>,
}

/// The input as an editor workspace.
struct Input<'a> {
    ws: Workspace,
    /// (name, URI) per file, in input order.
    names: Vec<(String, String)>,
    settings: &'a Settings,
    enc: Encoding,
    /// [`Input::unresolved`], computed once: the texts never change under
    /// an `Input` (each round of "fix all" makes a new one).
    unresolved: Option<Unresolved>,
    /// On disk: the imports, loaded into the knowledge index.
    imports: Option<Arc<imports::Resolved>>,
    /// [`DiagnosticInputs::max_syntax_errors`]; the editor's by default.
    /// Syntax errors have no fixes, so "fix all" keeps the default.
    max_syntax_errors: Option<usize>,
    /// The reasoning findings by URI ([`Input::reason`]); none unless set.
    reasoning: reasoning::ByUri,
}

impl<'a> Input<'a> {
    /// On disk, `loaded` are the imports resolved for an earlier input of the
    /// same workspace; None resolves them afresh. Without `resolve` they are
    /// not loaded at all (the formatter needs none).
    fn new(
        files: &[BatchFile],
        settings: &'a Settings,
        enc: Encoding,
        disk: Option<&Disk>,
        loaded: Option<Arc<imports::Resolved>>,
        resolve: bool,
    ) -> Input<'a> {
        let roots = disk.map(|d| d.roots.clone()).unwrap_or_default();
        let mut ws = Workspace::new(roots, settings.prefixes.clone());
        ws.set_network(disk.is_some_and(|d| d.network));
        // Each file is analyzed once: tokens are made only if a feature asks.
        ws.set_keep_tokens(false);
        for f in files {
            ws.open_doc(f.uri.clone(), f.text.clone(), 1);
        }
        if !resolve {
            // Analyses every file, in parallel when there are several.
            ws.knowledge();
        }
        let imports = disk.filter(|_| resolve).map(|d| {
            let r = loaded.unwrap_or_else(|| {
                let prefixes = &settings.prefixes;
                Arc::new(imports::resolve_now(
                    ws.knowledge(),
                    &d.roots,
                    d.network,
                    prefixes,
                ))
            });
            let k = ws.knowledge_mut();
            for (key, a) in &r.loaded {
                k.add_external(key, a.clone());
            }
            r
        });
        Input {
            imports,
            ws,
            names: files
                .iter()
                .map(|f| (f.name.clone(), f.uri.clone()))
                .collect(),
            settings,
            enc,
            unresolved: None,
            max_syntax_errors: Some(diagnostics::MAX_SYNTAX_ERRORS),
            reasoning: Default::default(),
        }
    }

    /// The input index of the file at `uri`.
    fn index_of(&self, uri: &str) -> Option<usize> {
        self.names.iter().position(|(_, u)| u == uri)
    }

    /// The imports that are not loaded: on disk, those [`imports::resolve_now`]
    /// could not load; else every one the input does not declare itself.
    fn unresolved(&mut self) -> &Unresolved {
        let ws = &mut self.ws;
        let loaded = &self.imports;
        self.unresolved.get_or_insert_with(|| {
            if let Some(r) = loaded {
                return Unresolved {
                    iris: r.unresolved(),
                    status: r
                        .status
                        .iter()
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect(),
                    files: r.files.clone(),
                };
            }
            let iris = imports::unresolved_without_loading(ws.knowledge());
            let status = iris
                .iter()
                .map(|iri| {
                    let note = imports::unloaded_note(iri);
                    (iri.clone(), imports::Status::Unresolved(note))
                })
                .collect();
            Unresolved {
                iris,
                status,
                files: Default::default(),
            }
        })
    }

    /// Diagnostics of `uri` as the server computes them once indexed, with
    /// its SHACL results `shacl` last (see [`Input::shacl`]). None for a
    /// file that has no analysis.
    fn diagnostics(&mut self, uri: &str, shacl: &[Diagnostic]) -> Vec<Diagnostic> {
        self.try_diagnostics(uri, shacl).unwrap_or_default()
    }

    fn try_diagnostics(&mut self, uri: &str, shacl: &[Diagnostic]) -> Option<Vec<Diagnostic>> {
        enum Opened {
            Rdf(Arc<Analysis>),
            Sparql(Arc<SparqlAnalysis>),
        }
        let opened = if self.ws.is_sparql(uri) {
            Opened::Sparql(self.ws.sparql(uri)?)
        } else {
            Opened::Rdf(self.ws.analysis(uri)?)
        };
        self.ws.knowledge();
        self.unresolved();
        let unresolved = self.unresolved.as_ref().expect("computed above");
        let status = |iri: &str| unresolved.status.get(iri);
        let imported = |uri: &str| imports::imports_file(&unresolved.files, uri);
        let inputs = DiagnosticInputs {
            import_status: &status,
            imported: &imported,
            shacl,
            reasoning: self.reasoning.get(uri).map_or(&[], Vec::as_slice),
            max_syntax_errors: self.max_syntax_errors,
            ..DiagnosticInputs::new(self.settings)
        };
        let k = self.ws.knowledge_mut();
        Some(match &opened {
            Opened::Rdf(a) => diagnose::document(Doc::Rdf(a), k, self.enc, &inputs),
            Opened::Sparql(q) => diagnose::document(Doc::Sparql(q), k, self.enc, &inputs),
        })
    }

    /// Whether some file declares shapes, and if so (and `run`, and SHACL is
    /// enabled) the SHACL results by URI.
    fn shacl(&mut self, run: bool) -> (bool, shacl_validate::ByUri) {
        let docs: Vec<_> = self
            .ws
            .knowledge()
            .docs()
            .map(|(_, s, a)| (s, a.clone()))
            .collect();
        let shapes = docs
            .iter()
            .any(|(s, a)| *s != Source::External && shacl_validate::has_shapes(a));
        if !shapes || !run || !self.settings.shacl_enabled {
            return (shapes, Default::default());
        }
        let job = shacl_validate::Job {
            generation: 0,
            docs,
            max_triples: self.settings.shacl_max_triples,
            enc: self.enc,
            // Results a missing import could change soften.
            unresolved: self.unresolved().iris.clone(),
            soften: self.settings.imports_unresolved == crate::settings::UnresolvedImports::Soften,
        };
        (
            true,
            shacl_validate::run(&job, &|| false).unwrap_or_default(),
        )
    }

    /// The reasoning findings by URI, when `run` and the settings turn
    /// reasoning and its diagnostics on; a run cut by its size or time
    /// limit is a `reasoning-skipped` note.
    fn reason(&mut self, run: bool) -> reasoning::ByUri {
        let settings = self.settings;
        if !run || settings.reasoning == Reasoning::Off || !settings.reasoning_diagnostics {
            return Default::default();
        }
        let docs: Vec<_> = self
            .ws
            .knowledge()
            .docs()
            .map(|(_, s, a)| (s, a.clone()))
            .collect();
        let project = reasoning::project_prefixes(&docs, |uri| self.ws.project_prefixes_for(uri));
        let job = reasoning::Job {
            generation: 0,
            docs,
            rules: settings.reasoning,
            max_triples: settings.reasoning_max_triples,
            enc: self.enc,
            related: false,
            findings: true,
            project,
            cancel: Default::default(),
        };
        // Inline: the browser has no threads.
        let mut found =
            reasoning::run_inline(&reasoning::Shared::new(Spawn::Inline), &job).findings();
        // The note is on every file; the first by URI keeps it, whichever
        // files are named and in which order.
        let note = |d: &Diagnostic| matches!(&d.code, Some(lsp_types::NumberOrString::String(c)) if c == reasoning::SKIPPED_CODE);
        let first = found
            .iter()
            .filter(|(_, ds)| ds.iter().any(note))
            .map(|(uri, _)| uri.clone())
            .min();
        for (uri, ds) in &mut found {
            if Some(uri) != first.as_ref() {
                ds.retain(|d| !note(d));
            }
        }
        found
    }

    /// The quick fixes of each of `diags` in `uri`, preferred first, one
    /// list per diagnostic. Empty for a file that has no analysis.
    fn fixes(&mut self, uri: &str, diags: &[Diagnostic]) -> Vec<Vec<Fix>> {
        if diags.is_empty() {
            return Vec::new();
        }
        let enc = self.enc;
        let Ok(doc_uri) = uri.parse::<Uri>() else {
            return Vec::new();
        };
        let fixes: Vec<Vec<CodeAction>> = if self.ws.is_sparql(uri) {
            let Some(q) = self.ws.sparql(uri) else {
                return Vec::new();
            };
            let fixer = sparql_features::Fixer::new(&q, self.ws.knowledge(), enc, &doc_uri);
            diags.iter().map(|d| fixer.for_diagnostic(d)).collect()
        } else {
            let Some(a) = self.ws.analysis(uri) else {
                return Vec::new();
            };
            let fixer = Fixer::new(&a, self.ws.knowledge(), enc, &doc_uri);
            diags.iter().map(|d| fixer.for_diagnostic(d)).collect()
        };
        #[cfg(test)]
        let fixes = tests::with_test_fixes(&doc_uri, diags, fixes);
        let as_fixes = |(d, actions)| self.as_fixes(d, actions);
        diags.iter().zip(fixes).map(as_fixes).collect()
    }

    /// `actions`, the code actions for `d`, as fixes: the quick fixes that
    /// edit files of the input, preferred first.
    fn as_fixes(&self, d: &Diagnostic, actions: impl IntoIterator<Item = CodeAction>) -> Vec<Fix> {
        let changes_data = matches!(
            &d.code,
            Some(lsp_types::NumberOrString::String(c))
                if RENAME_CODES.iter().chain(&VALUE_CODES).chain(&REBIND_CODES).any(|x| x == c)
        );
        let mut out: Vec<Fix> = Vec::new();
        for c in actions {
            let Some(changes) = c.edit.and_then(|e| e.changes) else {
                continue;
            };
            if c.kind != Some(CodeActionKind::QUICKFIX) {
                continue;
            }
            let mut edits: Vec<(usize, Vec<TextEdit>)> = changes
                .into_iter()
                .filter_map(|(u, list)| Some((self.index_of(u.as_str())?, list)))
                .collect();
            edits.sort_by_key(|(i, _)| *i);
            let preferred = c.is_preferred == Some(true);
            out.push(Fix {
                title: c.title,
                preferred,
                safe: preferred && !changes_data,
                edits: edits
                    .into_iter()
                    .map(|(i, list)| (i, self.names[i].0.clone(), list))
                    .collect(),
            });
        }
        out.sort_by_key(|f| !f.preferred);
        out
    }

    /// The formatter's verdict on `uri`, or None when it has no analysis.
    fn format(&mut self, uri: &str) -> Option<Formatted> {
        let opts = layout::Options {
            line_width: self.settings.format_line_width as usize,
            ..layout::Options::default()
        };
        if self.ws.is_sparql(uri) {
            let q = self.ws.sparql(uri)?;
            let text = q.text();
            let guarantee = "same SPARQL algebra";
            // The formatter refuses a query with errors; say how many.
            if q.doc.has_errors() {
                let errors = self
                    .diagnostics(uri, &[])
                    .iter()
                    .filter(|d| d.severity == Some(DiagnosticSeverity::ERROR))
                    .count()
                    .max(1);
                let s = if errors == 1 { "" } else { "s" };
                let reason = format!("the query has {errors} error{s}; fix {} first", it(errors));
                return Some(Formatted {
                    guarantee,
                    outcome: FormatOutcome::Refused(reason),
                });
            }
            let outcome = match crate::sparql::format(text, &q.external, Some(q.base()), &opts) {
                Ok(t) if t == text => FormatOutcome::Unchanged,
                Ok(t) => FormatOutcome::Changed(t),
                Err(reason) => FormatOutcome::Refused(reason),
            };
            return Some(Formatted { guarantee, outcome });
        }
        let a = self.ws.analysis(uri)?;
        if !features::writes(a.parsed.syntax) {
            // No formatter writes RDF/XML, OWL Functional syntax or OWL/XML,
            // whatever it holds.
            return Some(Formatted {
                guarantee: "same graph",
                outcome: FormatOutcome::Refused(not_formatted(a.parsed.syntax).to_string()),
            });
        }
        let jsonld = a.parsed.syntax == Syntax::JsonLd;
        let opts = if jsonld {
            // JSON convention; the editor passes its own indent.
            layout::Options {
                tab_size: 2,
                ..opts
            }
        } else {
            opts
        };
        let guarantee = "same graph";
        let errors = a
            .parsed
            .errors
            .iter()
            .filter(|e| {
                if jsonld {
                    e.code == "json-syntax"
                } else {
                    e.severity == Severity::Error
                }
            })
            .count();
        let outcome = if errors > 0 {
            let s = if errors == 1 { "" } else { "s" };
            FormatOutcome::Refused(format!(
                "the file has {errors} syntax error{s}; fix {} first",
                it(errors)
            ))
        } else {
            match format::format_analysis(&a, &opts) {
                Some(t) if t == *a.text => FormatOutcome::Unchanged,
                Some(t) => FormatOutcome::Changed(t),
                None => FormatOutcome::Refused(
                    "the formatted text would not have the same graph, so it is not formatted"
                        .to_string(),
                ),
            }
        };
        Some(Formatted { guarantee, outcome })
    }

    /// The analysis of `uri`, whose line index is the file's.
    fn held(&mut self, uri: &str) -> Option<Held> {
        if self.ws.is_sparql(uri) {
            self.ws.sparql(uri).map(Held::Sparql)
        } else {
            self.ws.analysis(uri).map(Held::Rdf)
        }
    }

    /// Whether the file at `uri` is in a syntax no formatter or fix writes
    /// ([`features::writes`]): RDF/XML (an `.owl` or `.rdf` file whose text
    /// is not Turtle, JSON-LD, OWL Functional syntax or OWL/XML), OWL
    /// Functional syntax or OWL/XML.
    fn is_read_only(&self, uri: &str) -> bool {
        matches!(self.ws.doc_kind(uri), Some(DocKind::Rdf(s)) if !features::writes(s))
    }

    fn kind(&self, uri: &str) -> &'static str {
        match self.ws.doc_kind(uri) {
            Some(DocKind::Sparql) => "sparql",
            Some(DocKind::Rdf(Syntax::TriG)) => "trig",
            Some(DocKind::Rdf(Syntax::NTriples)) => "ntriples",
            Some(DocKind::Rdf(Syntax::NQuads)) => "nquads",
            Some(DocKind::Rdf(Syntax::JsonLd)) => "jsonld",
            Some(DocKind::Rdf(Syntax::RdfXml)) => "rdfxml",
            Some(DocKind::Rdf(Syntax::OwlFunctional)) => "ofn",
            Some(DocKind::Rdf(Syntax::OwlXml)) => "owx",
            Some(DocKind::Rdf(Syntax::Turtle)) | None => "turtle",
        }
    }
}

fn it(n: usize) -> &'static str {
    if n == 1 { "it" } else { "them" }
}

/// An analysis, which holds the line index of its text.
enum Held {
    Rdf(Arc<Analysis>),
    Sparql(Arc<SparqlAnalysis>),
}

impl Held {
    fn text(&self) -> &str {
        match self {
            Held::Rdf(a) => &a.text,
            Held::Sparql(q) => q.text(),
        }
    }

    fn lines(&self) -> &LineIndex {
        match self {
            Held::Rdf(a) => &a.lines,
            Held::Sparql(q) => &q.lines,
        }
    }
}

/// The line index of each input file: its analysis's, else made when first
/// asked for. The texts do not change while one is in use.
struct LineIndexes<'a> {
    files: &'a [BatchFile],
    held: Vec<Option<Held>>,
    lines: Vec<OnceCell<LineIndex>>,
}

impl<'a> LineIndexes<'a> {
    fn new(files: &'a [BatchFile]) -> LineIndexes<'a> {
        LineIndexes::with_held(files, files.iter().map(|_| None).collect())
    }

    /// With `held[i]` the analysis of file `i`, used only if its text is the
    /// file's.
    fn with_held(files: &'a [BatchFile], mut held: Vec<Option<Held>>) -> LineIndexes<'a> {
        for (h, f) in held.iter_mut().zip(files) {
            if h.as_ref().is_some_and(|h| h.text() != f.text) {
                *h = None;
            }
        }
        LineIndexes {
            files,
            held,
            lines: files.iter().map(|_| OnceCell::new()).collect(),
        }
    }

    fn of(&self, file: usize) -> &LineIndex {
        if let Some(h) = &self.held[file] {
            return h.lines();
        }
        self.lines[file].get_or_init(|| LineIndex::new(&self.files[file].text))
    }

    /// The byte offset of `pos` in file `file`, as [`offset_in`] clamps it.
    fn offset(&self, file: usize, enc: Encoding, pos: Position) -> usize {
        let text = &self.files[file].text;
        offset_in(self.of(file), text, enc, pos).map_or(text.len(), |o| o as usize)
    }

    /// `pos`, whose column counts UTF-8 bytes, with the column in code points.
    fn code_point_position(&self, file: usize, pos: Position) -> Position {
        let off = self.offset(file, Encoding::Utf8, pos);
        self.of(file)
            .code_point_position(&self.files[file].text, off as u32)
    }
}

/// A fix's edits as (file index, start byte, end byte, new text), with
/// positions in `enc`.
fn edits_of(
    fix: &Fix,
    lines: &LineIndexes,
    enc: Encoding,
) -> Option<Vec<(usize, usize, usize, String)>> {
    let mut out = Vec::new();
    for (i, _, list) in &fix.edits {
        let i = *i;
        for e in list {
            let s = lines.offset(i, enc, e.range.start);
            let end = lines.offset(i, enc, e.range.end);
            out.push((i, s, end.max(s), e.new_text.clone()));
        }
    }
    Some(out)
}

/// Convert the UTF-8 columns of the report of file `own` to code points. Edits convert against
/// the file they edit. Each file's line starts are found once: a large file
/// can have thousands of problems.
fn to_code_points(report: &mut FileReport, own: usize, lines: &LineIndexes) {
    let convert = |file: Option<usize>, r: Range| -> Option<Range> {
        let i = file?;
        Some(Range::new(
            lines.code_point_position(i, r.start),
            lines.code_point_position(i, r.end),
        ))
    };
    let own = Some(own);
    for p in &mut report.problems {
        let Some(r) = convert(own, p.diagnostic.range) else {
            return;
        };
        p.diagnostic.range = r;
        for fix in &mut p.fixes {
            for (file, _, list) in &mut fix.edits {
                let file = Some(*file);
                for e in list {
                    if let Some(r) = convert(file, e.range) {
                        e.range = r;
                    }
                }
            }
        }
    }
}

/// The URI a named file is opened at: its name as a path below
/// `file:///work/`, each '/'-separated segment escaped as JavaScript's
/// `encodeURIComponent` escapes it, so the browser editor (web/app/editor.js)
/// opens a file at the same URI.
pub(crate) fn work_uri(name: &str) -> String {
    let mut out = String::from("file:///work/");
    for (i, segment) in name.split('/').enumerate() {
        if i > 0 {
            out.push('/');
        }
        for b in segment.bytes() {
            if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
                out.push(b as char);
            } else {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const RDFS: &str = "@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n";

    fn file(name: &str, text: &str) -> BatchFile {
        BatchFile::named(name, text.to_string(), false)
    }

    fn report(files: &[BatchFile], opts: &Options) -> Report {
        analyse(files, &Settings::default(), opts)
    }

    fn code(p: &Problem) -> Option<&str> {
        match &p.diagnostic.code {
            Some(lsp_types::NumberOrString::String(s)) => Some(s),
            _ => None,
        }
    }

    #[test]
    fn the_command_line_reports_every_syntax_error_and_the_browser_the_editors() {
        let text: String = (0..1500)
            .map(|i| format!("<http://e/s{i}> <http://e/p> .\n"))
            .collect();
        let files = [file("a.ttl", &text)];
        let opts = Options {
            shacl: false,
            fixes: false,
            ..Options::default()
        };
        let syntax = |r: &Report| {
            r.files[0]
                .problems
                .iter()
                .filter(|p| code(p) == Some("syntax"))
                .count()
        };
        let editor = analyse(&files, &Settings::default(), &opts);
        assert_eq!(syntax(&editor), diagnostics::MAX_SYNTAX_ERRORS + 1);
        // What analyse_on_disk passes.
        let cli = analyse_in(&files, &Settings::default(), &opts, None, None);
        assert_eq!(syntax(&cli), 1500);
    }

    /// A skipped reasoning run is told once, on the same file whichever
    /// files are named and in which order (ticket 23's settings oracle):
    /// `check b.ttl` and `check .` put it on a.ttl.
    #[test]
    fn a_skipped_reasoning_run_is_told_on_the_same_file_in_any_order() {
        let settings = Settings::from_layers([(
            crate::settings::Layer::Client,
            &serde_json::json!({"reasoning": {"diagnostics": true, "maxTriples": 1}}),
        )]);
        let opts = Options {
            fixes: false,
            ..Options::default()
        };
        let a = "<http://e/a> <http://e/p> 1 .\n";
        let b = "<http://e/b> <http://e/p> 2 .\n";
        for files in [
            [file("a.ttl", a), file("b.ttl", b)],
            [file("b.ttl", b), file("a.ttl", a)],
            [
                file("b.ttl", b),
                BatchFile::named("a.ttl", a.to_string(), true),
            ],
        ] {
            let r = analyse(&files, &settings, &opts);
            let told: Vec<&str> = r
                .files
                .iter()
                .zip(&files)
                .filter(|(f, _)| {
                    f.problems
                        .iter()
                        .any(|p| code(p) == Some("reasoning-skipped"))
                })
                .map(|(_, input)| input.name.as_str())
                .collect();
            assert_eq!(told, ["a.ttl"]);
        }
    }

    #[test]
    fn undeclared_prefix_has_a_safe_fix() {
        let files = [file("a.ttl", "<http://x/a> rdfs:label \"a\" .\n")];
        let r = report(&files, &Options::default());
        let f = &r.files[0];
        assert_eq!((f.name.as_str(), f.kind), ("a.ttl", "turtle"));
        let fix = f
            .problems
            .iter()
            .flat_map(|p| &p.fixes)
            .find(|x| x.preferred)
            .expect("a preferred fix");
        assert!(fix.safe, "{fix:?}");
        assert_eq!(fix.edits[0].1, "a.ttl");
        assert!(fix.edits[0].2[0].new_text.contains("rdfs:"));
    }

    #[test]
    fn a_term_rename_is_unsafe() {
        let text = format!("{RDFS}<http://x/a> rdfs:labl \"a\" .\n");
        let r = report(&[file("a.ttl", &text)], &Options::default());
        let p = r.files[0]
            .problems
            .iter()
            .find(|p| code(p) == Some("unknown-term"))
            .expect("unknown-term");
        let fix = &p.fixes[0];
        assert!(fix.preferred && !fix.safe, "{fix:?}");
        // The edit changes only what differs: `rdfs:lab|l` gains its `e`.
        assert_eq!(fix.edits[0].2[0].new_text, "e");
    }

    #[test]
    fn fix_all_applies_unsafe_fixes_only_when_asked() {
        let text = "<http://x/a> rdfs:labl \"a\" .\n";
        let files = [file("a.ttl", text)];
        let settings = Settings::default();
        let safe = fix_all(&files, &settings, false);
        assert!(safe.applied >= 1);
        assert!(safe.files[0].text.contains("rdfs:labl"));
        assert!(safe.files[0].text.starts_with("@prefix rdfs:"));
        let all = fix_all(&files, &settings, true);
        assert!(all.applied > safe.applied);
        assert!(all.files[0].text.contains("rdfs:label \"a\""));
        // B1/S10/S10b-8: a prefix added to a JSON-LD context gives the
        // compact IRIs of a valid document other IRIs.
        let doc = "{\"@context\": {\"ex\": \"http://ex.org/\"}, \"rdfs:label\": \"x\"}\n";
        let files = [file("a.jsonld", doc)];
        let safe = fix_all(&files, &settings, false);
        assert_eq!((safe.applied, safe.files[0].text.as_str()), (0, doc));
        let all = fix_all(&files, &settings, true);
        assert_eq!(all.applied, 1);
        assert!(
            all.files[0]
                .text
                .contains("\"rdfs\": \"http://www.w3.org/2000/01/rdf-schema#\"")
        );
    }

    thread_local! {
        /// Set by a test: `invalid-literal` gets a fix that inserts a
        /// comment, which leaves the literal and its diagnostic.
        static NOTE_FIX: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// The fix source of [`a_fix_whose_diagnostic_stays_is_not_applied`]:
    /// no real fix leaves its diagnostic.
    pub(super) fn with_test_fixes(
        uri: &Uri,
        diags: &[Diagnostic],
        mut fixes: Vec<Vec<CodeAction>>,
    ) -> Vec<Vec<CodeAction>> {
        if NOTE_FIX.get() {
            for (d, actions) in diags.iter().zip(&mut fixes) {
                if d.code == Some(lsp_types::NumberOrString::String("invalid-literal".into())) {
                    let at = Range::new(Position::new(0, 0), Position::new(0, 0));
                    let edit = TextEdit::new(at, "# note\n".into());
                    actions.push(CodeAction {
                        title: "Add a note".into(),
                        kind: Some(CodeActionKind::QUICKFIX),
                        edit: Some(lsp_types::WorkspaceEdit::new(
                            [(uri.clone(), vec![edit])].into_iter().collect(),
                        )),
                        is_preferred: Some(true),
                        ..Default::default()
                    });
                }
            }
        }
        fixes
    }

    /// B1/S10/S10b-1: a fix that leaves its diagnostic is not applied, and
    /// is counted as left. Chaos, seed 50269738476 (JSON-LD): applied once
    /// and kept, it was applied again by each new run.
    #[test]
    fn a_fix_whose_diagnostic_stays_is_not_applied() {
        let text =
            "<http://x/a> <http://x/p> \"x\"^^<http://www.w3.org/2001/XMLSchema#integer> .\n";
        let files = [file("a.ttl", text)];
        NOTE_FIX.set(true);
        let out = fix_all_in(&files, &Settings::default(), false, None, &|_| true);
        NOTE_FIX.set(false);
        assert_eq!((out.applied, out.left), (0, 1));
        assert_eq!(out.files[0].text, text);
        // Two such findings make the same edit: neither is taken alone in
        // the next round.
        let two = format!("{text}{}", text.replace("/a>", "/b>"));
        NOTE_FIX.set(true);
        let out = fix_all_in(
            &[file("a.ttl", &two)],
            &Settings::default(),
            false,
            None,
            &|_| true,
        );
        NOTE_FIX.set(false);
        assert_eq!(
            (out.applied, out.left, out.files[0].text.as_str()),
            (0, 2, two.as_str())
        );
    }

    /// The `undescribed-term` fixes of a JSON-LD document write no key its
    /// object has already (a value would be lost), and a spelling that
    /// reads back as the suggestion where the context takes the word.
    #[test]
    fn jsonld_undescribed_fixes_keep_every_key_and_read_back() {
        let mut vocab = String::from("@prefix ex: <http://example.org/> .\n");
        for t in ["name", "label", "city", "alpha", "beta", "gamma"] {
            vocab.push_str(&format!("ex:{t} ex:name \"x\" .\n"));
        }
        let fixed = |doc: &str| {
            let files = [file("vocab.ttl", &vocab), file("a.jsonld", doc)];
            let out = fix_all(&files, &Settings::default(), true);
            out.files[1].text.clone()
        };
        let both = r#"{"@context":{"@vocab":"http://example.org/"},"@id":"http://example.org/a","nam":"first","name":"second"}"#;
        assert_eq!(fixed(both), both);
        let taken = r#"{"@context":{"@vocab":"http://example.org/","label":"http://other.org/wrong"},"@id":"http://example.org/b","labl":"hello"}"#;
        assert_eq!(
            fixed(taken),
            taken.replace(r#""labl""#, r#""http://example.org/label""#)
        );
    }

    /// Chaos, seed 1592590355 (JSON-LD iterations 6028, 9498, 20116 and
    /// 27204): in broken JSON the reader takes a later `"@context": null`
    /// (or another context) where the token scan sees none. The prefix fix
    /// put its member first in the `@context` the scan found, under a key
    /// that object has already: the last member with a key counts, so it
    /// changed nothing, and every run added one more.
    #[test]
    fn a_jsonld_prefix_fix_adds_no_key_its_context_has() {
        let text = "{\"@context\": {\"prefix\": \"http://www.example.org/vocab#\",\"prefix:foo\":\"prefix:foo\"},\n  \"@id\":\"http://example.com/vocab#id\",\"@type\": \"prefix:C\"@context\": nullfix:foo\":\"bar\"\n}\n";
        let once = fix_all(&[file("a.jsonld", text)], &Settings::default(), true);
        let twice = fix_all(&once.files, &Settings::default(), true);
        assert_eq!(
            (once.applied, twice.applied, once.files[0].text.as_str()),
            (0, 0, text)
        );
    }

    /// Chaos, seeds 50269738476 (JSON-LD iterations 103120 and 90477) and
    /// 50026699900 (27583): the prefix fix goes where the token scan finds
    /// the `@context`, and the reader of the broken JSON takes another one
    /// (a `"@context"` key with no value after it, or none where the scan
    /// sees one). The fix changes nothing; kept, it was written again by
    /// every run. A fix that works beside it is still applied.
    #[test]
    fn a_prefix_fix_the_reader_does_not_see_is_not_written() {
        let shadowed = "{\n  \"@context\"@value\"\": {\n    \"foaf\": \"http://xmlns.com/foaf/0.1/\"\n  },\n  \"@id\": \"http://example.org/me\",\n  \"foaf:knows\": {\n    \"foaf:name\": \"Dave\"\n  }\n}\n";
        let at_end = "{\n  \"@id\": \"ex:a\", \"owl:sameAs\": {\n    \"@id\": \"ex:b\",\n    \"rdfs:label\": \"b\",\n    \"@context\": { \"ex\": \"http://example.org/\" }\n  },\n  \"@context\":";
        for text in [shadowed, at_end] {
            let once = fix_all(&[file("a.jsonld", text)], &Settings::default(), true);
            let twice = fix_all(&once.files, &Settings::default(), true);
            assert_eq!(twice.applied, 0, "{}", once.files[0].text);
            assert_eq!(once.files[0].text, twice.files[0].text);
        }
        let once = fix_all(&[file("a.jsonld", shadowed)], &Settings::default(), true);
        assert_eq!((once.applied, once.files[0].text.as_str()), (0, shadowed));
        // `rdfs:label` is in an object whose own context the reader takes:
        // that fix works and is applied; the one for `owl:` is not.
        let once = fix_all(&[file("a.jsonld", at_end)], &Settings::default(), true);
        assert_eq!(once.applied, 1);
        assert!(
            once.files[0].text.contains("\"rdfs\""),
            "{}",
            once.files[0].text
        );
        assert!(
            !once.files[0].text.contains("\"owl\""),
            "{}",
            once.files[0].text
        );
        // Two findings with one message: the fix that works is kept, the
        // one that does not is left out.
        let same = at_end.replace("owl:sameAs", "rdfs:label");
        let once = fix_all(&[file("a.jsonld", &same)], &Settings::default(), true);
        let twice = fix_all(&once.files, &Settings::default(), true);
        assert_eq!((once.applied, once.left, twice.applied), (1, 1, 0));
        assert!(
            once.files[0].text.contains("\"rdfs\""),
            "{}",
            once.files[0].text
        );
    }

    /// One bad term definition is left out on its own (PR 11, ticket 03):
    /// the context is still applied, so a prefix it does not define is
    /// reported and fixed, once. A word whose own definition is in error is
    /// not: that error is the report, and a member for it would be a second
    /// key the context already has.
    #[test]
    fn a_bad_term_definition_leaves_the_undefined_prefix_and_its_fix() {
        let prefix = |text: &str| -> Vec<String> {
            report(&[file("a.jsonld", text)], &Options::default()).files[0]
                .problems
                .iter()
                .filter(|p| code(p) == Some(crate::jsonld::lint::UNDEFINED_PREFIX))
                .map(|p| p.diagnostic.message.clone())
                .collect()
        };
        let text = r#"{"@context": {"age": 5}, "@id": "http://example.org/a", "foaf:name": "x"}"#;
        assert_eq!(prefix(text).len(), 1, "{:?}", prefix(text));
        let once = fix_all(&[file("a.jsonld", text)], &Settings::default(), true);
        let twice = fix_all(&once.files, &Settings::default(), true);
        assert_eq!((once.applied, twice.applied), (1, 0));
        assert!(
            once.files[0].text.contains("http://xmlns.com/foaf/0.1/"),
            "{}",
            once.files[0].text
        );
        assert_eq!(prefix(&once.files[0].text), [""; 0]);
        let own = r#"{"@context": {"foaf": 5}, "@id": "http://example.org/a", "foaf:name": "x"}"#;
        assert_eq!(prefix(own), [""; 0]);
        let once = fix_all(&[file("a.jsonld", own)], &Settings::default(), true);
        assert_eq!((once.applied, once.files[0].text.as_str()), (0, own));
    }

    /// Fix twice equals fix once where the parser's recovery makes a
    /// finding equal to one fixed appear: the declaration inside the broken
    /// IRI counts as a duplicate once the line after it is gone (chaos,
    /// seed 11, iteration 57; seed 22, iteration 946).
    #[test]
    fn a_finding_that_appears_after_an_equal_one_is_fixed_is_fixed_too() {
        let d = "@prefix d: <http://d/> . d:s d:p d:o .\n";
        let text = format!("<http://x/s> <http://x/p> <http://www.w3{d}{d}{d}");
        let once = fix_all(&[file("a.ttl", &text)], &Settings::default(), false);
        let twice = fix_all(&once.files, &Settings::default(), false);
        assert_eq!(
            (twice.applied, &twice.files[0].text),
            (0, &once.files[0].text)
        );
    }

    /// A fix that waits a round is not taken for one that stays: the
    /// second of two equal fixes (the same message, the same text replaced)
    /// is applied in the next round. Duplicate declarations on adjacent
    /// lines touch; in a `.owl` file one fix a round edits its start.
    #[test]
    fn equal_fixes_that_wait_are_applied_in_later_rounds() {
        let dup = "@prefix ex: <http://x/> .\n";
        let text = format!("{dup}{dup}{dup}ex:a ex:b ex:c .\n");
        let out = fix_all(&[file("a.ttl", &text)], &Settings::default(), false);
        assert_eq!((out.applied, out.left), (2, 0));
        assert_eq!(out.files[0].text, format!("{dup}ex:a ex:b ex:c .\n"));
        let typos =
            format!("{RDFS}<http://x/a> rdfs:labl \"a\" .\n<http://x/b> rdfs:labl \"b\" .\n");
        let out = fix_all(&[file("a.owl", &typos)], &Settings::default(), true);
        assert_eq!((out.applied, out.left), (2, 0));
        assert_eq!(out.files[0].text, typos.replace("labl", "label"));
    }

    #[test]
    fn a_label_trim_is_unsafe() {
        let text = format!("{RDFS}<http://x/a> rdfs:label \" Pump \"@en .\n");
        let files = [file("a.ttl", &text)];
        let r = report(&files, &Options::default());
        let p = r.files[0]
            .problems
            .iter()
            .find(|p| code(p) == Some(curation::LABEL_WHITESPACE))
            .expect("label-whitespace");
        let fix = &p.fixes[0];
        assert!(fix.preferred && !fix.safe, "{fix:?}");
        let settings = Settings::default();
        let safe = fix_all(&files, &settings, false);
        assert_eq!(
            (safe.applied, safe.files[0].text.as_str()),
            (0, text.as_str())
        );
        let all = fix_all(&files, &settings, true);
        assert_eq!(all.applied, 1);
        assert!(all.files[0].text.contains("rdfs:label \"Pump\"@en ."));
    }

    #[test]
    fn context_files_are_neither_fixed_nor_returned() {
        let broken = "<http://x/a> rdfs:label \"a\" .\n";
        let files = [
            file("a.ttl", broken),
            BatchFile::named("ctx.ttl", broken.to_string(), true),
        ];
        let out = fix_all(&files, &Settings::default(), true);
        assert_eq!(out.files.len(), 1);
        assert_eq!(out.files[0].name, "a.ttl");
        assert!(out.files[0].text.starts_with("@prefix rdfs:"));
    }

    #[test]
    fn columns_count_as_asked() {
        // "é" is 2 UTF-8 bytes and 1 UTF-16 unit; "😀" 4 bytes, 2 units.
        let text = format!("{RDFS}<http://x/é😀> rdfs:labl \"a\" .\n");
        let col = |columns| {
            let r = report(
                &[file("a.ttl", &text)],
                &Options {
                    columns,
                    ..Options::default()
                },
            );
            let p = r.files[0]
                .problems
                .iter()
                .find(|p| code(p) == Some("unknown-term"))
                .expect("unknown-term")
                .clone();
            (
                p.diagnostic.range.start,
                p.fixes[0].edits[0].2[0].range.start,
            )
        };
        let (d8, e8) = col(Columns::Utf8);
        let (d16, e16) = col(Columns::Utf16);
        let (dcp, ecp) = col(Columns::CodePoints);
        assert_eq!((d8.line, d8.character), (1, 18));
        assert_eq!((d16.line, d16.character), (1, 15));
        assert_eq!((dcp.line, dcp.character), (1, 14));
        // The edit starts past `rdfs:lab`, 8 units in every count.
        let past = |p: Position| Position::new(p.line, p.character + 8);
        assert_eq!((e8, e16, ecp), (past(d8), past(d16), past(dcp)));
    }

    #[test]
    fn shacl_runs_unless_turned_off() {
        let text = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
            @prefix ex: <http://example.org/> .\n\
            ex:S a sh:NodeShape ; sh:targetClass ex:C ;\n\
            \x20 sh:property [ sh:path ex:p ; sh:minCount 1 ] .\n\
            ex:n a ex:C .\n";
        let files = [file("s.ttl", text)];
        let shacl = |run| {
            let r = report(
                &files,
                &Options {
                    shacl: run,
                    ..Options::default()
                },
            );
            assert!(r.has_shapes);
            r.files[0]
                .problems
                .iter()
                .filter(|p| code(p).is_some_and(|c| c.starts_with("shacl-")))
                .count()
        };
        assert_eq!(shacl(false), 0);
        assert!(shacl(true) > 0);
    }

    /// A literal whose datatype has an undeclared prefix is not data the
    /// shapes see: the prefix is reported, and no shape is broken by it.
    #[test]
    fn a_literal_with_an_undeclared_datatype_prefix_is_not_validated() {
        let text = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
            <urn:shape> a sh:NodeShape ; sh:targetNode <urn:s> ;\n\
            \x20 sh:property [ sh:path <urn:p> ; sh:maxCount 0 ] .\n\
            <urn:s> <urn:p> \"42\"^^missing:Integer .\n";
        let files = [file("s.ttl", text)];
        let r = report(&files, &Options::default());
        let codes: Vec<&str> = r.files[0].problems.iter().filter_map(code).collect();
        assert_eq!(codes, ["undeclared-prefix"]);
        // The same triple with its prefix declared breaks the shape.
        let declared = format!("@prefix missing: <urn:m:> .\n{text}");
        let files = [file("s.ttl", &declared)];
        let r = report(&files, &Options::default());
        let codes: Vec<&str> = r.files[0].problems.iter().filter_map(code).collect();
        assert!(codes.contains(&"shacl-violation"), "{codes:?}");
    }

    #[test]
    fn batch_analyses_keep_no_tokens() {
        let text = format!("{RDFS}<http://x/a> rdfs:label \"a\" . # c\n");
        let files = [file("a.ttl", &text)];
        let settings = Settings::default();
        let mut input = Input::new(&files, &settings, Encoding::Utf16, None, None, true);
        let a = input.ws.analysis(&files[0].uri).unwrap();
        assert!(!a.has_tokens());
        // Made when a feature asks, the same as kept ones.
        let kept = Analysis::new(files[0].uri.clone(), &text, Default::default(), true);
        let key = |a: &Analysis| -> Vec<_> {
            a.tokens()
                .iter()
                .map(|t| (t.kind, t.start, t.end))
                .collect()
        };
        assert_eq!(key(&a), key(&kept));
        assert!(a.has_tokens());
    }

    #[test]
    fn the_formatter_gives_its_verdict() {
        let text = format!("{RDFS}<http://x/a>   rdfs:label \"a\" .\n");
        let r = report(&[file("a.ttl", &text)], &Options::default());
        let f = r.files[0].format.as_ref().unwrap();
        assert_eq!(f.guarantee, "same graph");
        assert!(matches!(f.outcome, FormatOutcome::Changed(_)));
    }

    #[test]
    fn without_the_verdict_the_problems_are_the_same() {
        let files = [
            file(
                "a.ttl",
                &format!("{RDFS}<http://x/é>  rdfs:labl \"a\" ;\r\n ex:p 1 .\n"),
            ),
            file("b.ttl", "<http://x/b> <http://x/p> \"\"\" ."),
            file("q.rq", "SELECT * WHERE { ?s ex:p ?o }"),
        ];
        let with = report(&files, &Options::default());
        let without = report(
            &files,
            &Options {
                verdict: false,
                ..Options::default()
            },
        );
        for (w, wo) in with.files.iter().zip(&without.files) {
            assert!(w.format.is_some());
            assert!(wo.format.is_none());
            assert!(!w.problems.is_empty());
            assert_eq!(format!("{:?}", w.problems), format!("{:?}", wo.problems));
        }
    }

    #[test]
    fn without_diagnostics_the_verdicts_are_the_same() {
        let files = [
            file(
                "a.ttl",
                &format!("{RDFS}<http://x/a>   rdfs:labl \"a\" .\n"),
            ),
            file("b.ttl", "<http://x/b> <http://x/p> \"\"\" ."),
            file("q.rq", "SELECT * WHERE { ?s ex:p ?o }"),
            file("r.rq", "SELECT  *  WHERE { ?s ?p ?o }"),
            file("bad.rq", "SELECT * WHERE { ?s ?p }} ORDER"),
        ];
        let with = report(&files, &Options::default());
        let without = report(
            &files,
            &Options {
                diagnostics: false,
                ..Options::default()
            },
        );
        for (w, wo) in with.files.iter().zip(&without.files) {
            assert!(!w.problems.is_empty() || w.name == "r.rq");
            assert!(wo.problems.is_empty());
            assert_eq!(format!("{:?}", w.format), format!("{:?}", wo.format));
        }
        let refused = |r: &Report| match &r.files[4].format.as_ref().unwrap().outcome {
            FormatOutcome::Refused(why) => why.clone(),
            other => panic!("{other:?}"),
        };
        assert!(refused(&without).starts_with("the query has"));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn without_diagnostics_imports_are_not_loaded() {
        // No `owl:imports`, so resolving reads no import cache; it still runs.
        let files = [file("a.ttl", "<http://x/a> <http://x/p> 1 .")];
        let settings = Settings::default();
        let disk = Disk::default();
        let input = |resolve| {
            Input::new(
                &files,
                &settings,
                Encoding::Utf8,
                Some(&disk),
                None,
                resolve,
            )
            .imports
        };
        assert!(input(true).is_some());
        assert!(input(false).is_none());
    }

    #[test]
    fn code_points_from_the_analysis_equal_a_fresh_line_index() {
        let files = [
            file(
                "a.ttl",
                &format!("{RDFS}<http://x/é😀> rdfs:labl \"é\" ;\r\n ex:p 1 .\r\n"),
            ),
            file("q.rq", "# é😀\r\nSELECT * WHERE { ?s ex:p \"é\" }"),
        ];
        let opts = |columns| Options {
            columns,
            ..Options::default()
        };
        let held = report(&files, &opts(Columns::CodePoints));
        let mut fresh = report(&files, &opts(Columns::Utf8));
        let lines = LineIndexes::new(&files);
        for (i, r) in fresh.files.iter_mut().enumerate() {
            to_code_points(r, i, &lines);
        }
        let fixed = |r: &FileReport| r.problems.iter().any(|p| !p.fixes.is_empty());
        assert!(fixed(&held.files[0]));
        assert!(!held.files[1].problems.is_empty());
        for (h, f) in held.files.iter().zip(&fresh.files) {
            assert_eq!(format!("{:?}", h.problems), format!("{:?}", f.problems));
        }
    }

    #[test]
    fn a_query_runs_over_the_rdf_files_with_the_project_prefixes() {
        let settings = Settings::from_layers([(
            crate::settings::Layer::Client,
            &serde_json::json!({"prefixes": {"ex": "http://example.org/"}}),
        )]);
        // A headerless data file, a SPARQL file (not data) and the query.
        let files = [
            file("a.ttl", "ex:a ex:p 1 .\n"),
            file(
                "b.ttl",
                "@prefix ex: <http://example.org/> .\nex:b ex:p 2 .\n",
            ),
            file("other.rq", "SELECT * WHERE { ?s ?p ?o }\n"),
        ];
        let q = file(
            "q.rq",
            "PREFIX my: <http://my/>\nSELECT ?s WHERE { ?s ex:p ?o } ORDER BY ?s\n",
        );
        let out = query(&files, &q, &settings, &Limits::default());
        let Ok(Answer::Solutions(s)) = out.answer else {
            panic!("{:?}", out.answer)
        };
        let shown: Vec<String> = s
            .rows
            .iter()
            .map(|r| query::render::term(r[0].as_ref().unwrap(), &out.prefixes))
            .collect();
        assert_eq!(shown, ["ex:a", "ex:b"]);
        assert_eq!(
            out.prefixes.get("my").map(String::as_str),
            Some("http://my/")
        );
    }

    #[test]
    fn a_query_error_comes_back() {
        let q = file("q.rq", "SELECT * WHERE { ?s ?p }\n");
        let out = query(&[], &q, &Settings::default(), &Limits::default());
        assert!(matches!(
            out.answer,
            Err(QueryError::Syntax { line: 1, .. })
        ));
        let q = file("u.rq", "INSERT DATA { <a:a> <a:b> <a:c> }\n");
        let out = query(&[], &q, &Settings::default(), &Limits::default());
        assert!(matches!(out.answer, Err(QueryError::Unsupported(_))));
    }

    #[test]
    fn fixes_are_found_only_when_asked() {
        let files = [file("a.ttl", "<http://x/a> rdfs:labl \"a\" .\n")];
        let count = |fixes| {
            let opts = Options {
                fixes,
                ..Options::default()
            };
            let r = report(&files, &opts);
            assert!(!r.files[0].problems.is_empty());
            r.files[0]
                .problems
                .iter()
                .map(|p| p.fixes.len())
                .sum::<usize>()
        };
        assert_eq!(count(false), 0);
        assert!(count(true) > 0);
        // "Fix all" finds its own whatever the options.
        let out = fix_all(&files, &Settings::default(), true);
        assert!(out.applied > 0);
    }

    #[test]
    fn fix_all_on_crlf_text() {
        let text = "@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\r\n\
            @prefix unused: <http://u/> .\r\n\
            <http://x/a> rdfs:labl \"a\" ;\r\n  foaf:name \"b\" .\r\n";
        let out = fix_all(&[file("a.ttl", text)], &Settings::default(), true);
        let fixed = &out.files[0].text;
        assert_eq!(
            fixed.matches('\n').count(),
            fixed.matches("\r\n").count(),
            "{fixed:?}"
        );
        assert!(fixed.contains("rdfs:label \"a\""), "{fixed:?}");
        assert!(fixed.contains("@prefix foaf: <http://xmlns.com/foaf/0.1/> .\r\n"));
        assert!(!fixed.contains("unused:"), "{fixed:?}");
    }

    /// Two files can share a name (shown paths of different folders, or paths
    /// that are not UTF-8); each keeps its own text.
    #[test]
    fn files_with_the_same_name_are_fixed_each_in_its_own_text() {
        let a = "@prefix ex: <http://e/> .\n@prefix u: <http://u/> .\nex:s ex:p ex:o .\n";
        let b = "@prefix ex: <http://e/> .\n@prefix v: <http://v/> .\nex:t ex:p ex:o .\n";
        let mut second = file("a.ttl", b);
        second.uri = work_uri("other/a.ttl");
        let out = fix_all(&[file("a.ttl", a), second], &Settings::default(), false);
        assert_eq!(out.applied, 2);
        assert_eq!(
            out.files[0].text,
            "@prefix ex: <http://e/> .\nex:s ex:p ex:o .\n"
        );
        assert_eq!(
            out.files[1].text,
            "@prefix ex: <http://e/> .\nex:t ex:p ex:o .\n"
        );
    }

    #[test]
    fn an_edit_is_placed_by_the_documents_own_line_conversion() {
        let fix = |edits: Vec<TextEdit>| Fix {
            title: String::new(),
            preferred: true,
            safe: true,
            edits: vec![(0, "a.ttl".to_string(), edits)],
        };
        let insert = |line, character, new_text: &str| TextEdit {
            range: Range::new(
                Position::new(line, character),
                Position::new(line, character),
            ),
            new_text: new_text.to_string(),
        };
        let files = [file("a.ttl", "ab\r\ncd\r\n")];
        let lines = LineIndexes::new(&files);
        let at = |edit| edits_of(&fix(vec![edit]), &lines, Encoding::Utf16).unwrap()[0].1;
        // A column past the end of a CRLF line stops before the line break.
        assert_eq!(at(insert(0, 99, "x")), 2);
        assert_eq!(at(insert(1, 1, "x")), 5);
        // A line past the last one is the end of the text, not a dropped fix.
        assert_eq!(at(insert(7, 0, "x")), 8);
    }

    #[test]
    fn code_point_columns_follow_the_line_index() {
        // CRLF, a column past the end of its line, and a line past the end.
        let text = "é😀 rdfs:labl\r\nx\r\n";
        let files = [file("a.ttl", text)];
        let lines = LineIndexes::new(&files);
        let pos = |l, c| lines.code_point_position(0, Position::new(l, c));
        assert_eq!(pos(0, 0), Position::new(0, 0));
        // 2 + 4 UTF-8 bytes are 2 code points.
        assert_eq!(pos(0, 6), Position::new(0, 2));
        assert_eq!(pos(0, 99), Position::new(0, 2 + 1 + 9));
        assert_eq!(pos(1, 1), Position::new(1, 1));
        assert_eq!(pos(9, 0), Position::new(2, 0));
    }

    /// 20,000 undeclared uses of one prefix: with no fixes asked for, `check`
    /// reads them in a blink; with fixes the cost stays linear too.
    #[cfg(not(debug_assertions))]
    #[test]
    fn timing_many_undeclared_uses_are_not_quadratic() {
        let text: String = (0..20_000)
            .map(|i| format!("<http://x/s{i}> foaf:name \"n{i}\" .\n"))
            .collect();
        let files = [file("a.ttl", &text)];
        for (fixes, limit) in [(false, 1.0), (true, 2.0)] {
            let opts = Options {
                fixes,
                columns: Columns::CodePoints,
                ..Options::default()
            };
            let start = std::time::Instant::now();
            let r = report(&files, &opts);
            let took = start.elapsed().as_secs_f64();
            assert_eq!(r.files[0].problems.len(), 20_000);
            assert_eq!(r.files[0].problems[0].fixes.is_empty(), !fixes);
            assert!(took < limit, "fixes={fixes}: {took:.2}s");
        }
    }

    /// The well-known prefixes of [`thirty_undeclared_prefixes_are_declared_by_one_fix_all`].
    const THIRTY: [(&str, &str); 30] = [
        ("acl", "http://www.w3.org/ns/auth/acl#"),
        ("as", "https://www.w3.org/ns/activitystreams#"),
        ("bibo", "http://purl.org/ontology/bibo/"),
        ("cc", "http://creativecommons.org/ns#"),
        ("cnt", "http://www.w3.org/2011/content#"),
        ("csvw", "http://www.w3.org/ns/csvw#"),
        ("dash", "http://datashapes.org/dash#"),
        ("dcat", "http://www.w3.org/ns/dcat#"),
        ("dcterms", "http://purl.org/dc/terms/"),
        ("doap", "http://usefulinc.com/ns/doap#"),
        ("dqv", "http://www.w3.org/ns/dqv#"),
        ("earl", "http://www.w3.org/ns/earl#"),
        ("foaf", "http://xmlns.com/foaf/0.1/"),
        ("gr", "http://purl.org/goodrelations/v1#"),
        ("hydra", "http://www.w3.org/ns/hydra/core#"),
        ("ldp", "http://www.w3.org/ns/ldp#"),
        ("oa", "http://www.w3.org/ns/oa#"),
        ("org", "http://www.w3.org/ns/org#"),
        ("owl", "http://www.w3.org/2002/07/owl#"),
        ("prov", "http://www.w3.org/ns/prov#"),
        ("qb", "http://purl.org/linked-data/cube#"),
        ("rdfs", "http://www.w3.org/2000/01/rdf-schema#"),
        ("schema", "http://schema.org/"),
        ("sh", "http://www.w3.org/ns/shacl#"),
        ("sioc", "http://rdfs.org/sioc/ns#"),
        ("skos", "http://www.w3.org/2004/02/skos/core#"),
        ("sosa", "http://www.w3.org/ns/sosa/"),
        ("time", "http://www.w3.org/2006/time#"),
        ("vann", "http://purl.org/vocab/vann/"),
        ("void", "http://rdfs.org/ns/void#"),
    ];

    /// A1/S10/S10-2: the declarations of 30 undeclared prefixes all go to
    /// one offset. One call declares them all, in the order of their uses.
    #[test]
    fn thirty_undeclared_prefixes_are_declared_by_one_fix_all() {
        let text: String = THIRTY
            .iter()
            .map(|(p, _)| format!("<http://x/s> <http://x/p> {p}:x .\n"))
            .collect();
        let out = fix_all(&[file("a.ttl", &text)], &Settings::default(), false);
        let declared: String = THIRTY
            .iter()
            .map(|(p, ns)| format!("@prefix {p}: <{ns}> .\n"))
            .collect();
        assert_eq!(out.files[0].text, format!("{declared}{text}"));
        // 30 fixes in one round: more than the round cap, which it did not hit.
        assert_eq!((out.applied, out.left, out.capped), (30, 0, false));
        let r = report(&out.files, &Options::default());
        let undeclared = |p: &&Problem| code(p) == Some("undeclared-prefix");
        assert_eq!(r.files[0].problems.iter().filter(undeclared).count(), 0);
    }

    /// Each use of an undeclared prefix offers the same declaration: it is
    /// written once, and counted once.
    #[test]
    fn many_uses_of_one_undeclared_prefix_get_one_declaration() {
        let text: String = (0..50)
            .map(|i| format!("<http://x/s{i}> foaf:name \"n\" ; dcterms:title \"t\" .\n"))
            .collect();
        let out = fix_all(&[file("a.ttl", &text)], &Settings::default(), false);
        let fixed = &out.files[0].text;
        assert_eq!(fixed.matches("@prefix foaf: ").count(), 1, "{fixed}");
        assert_eq!(fixed.matches("@prefix dcterms: ").count(), 1, "{fixed}");
        assert_eq!(out.applied, 2);
    }

    /// Two inserts at one offset go in together only when each is a whole
    /// line. A query without a prologue gets its first `PREFIX` line with a
    /// blank line after it, and a JSON-LD context its members one by one:
    /// those wait a round, and the texts are the ones a fix at a time gives.
    #[test]
    fn inserts_that_are_not_whole_lines_wait_for_the_next_round() {
        let settings = Settings::default();
        let query = "SELECT * { ?s foaf:name ?n ; dcterms:title ?t ; skos:prefLabel ?l }\n";
        let out = fix_all(&[file("q.rq", query)], &settings, false);
        assert_eq!(
            out.files[0].text,
            format!(
                "PREFIX foaf: <http://xmlns.com/foaf/0.1/>\n\
                 PREFIX dcterms: <http://purl.org/dc/terms/>\n\
                 PREFIX skos: <http://www.w3.org/2004/02/skos/core#>\n\n{query}"
            )
        );
        assert_eq!((out.applied, out.left), (3, 0));
        let doc = r#"{"@context": {}, "foaf:name": "n", "dcterms:title": "t"}"#;
        let out = fix_all(&[file("a.jsonld", doc)], &settings, true);
        assert_eq!(
            out.files[0].text,
            r#"{"@context": {"dcterms": "http://purl.org/dc/terms/", "foaf": "http://xmlns.com/foaf/0.1/"}, "foaf:name": "n", "dcterms:title": "t"}"#
        );
        assert_eq!((out.applied, out.left), (2, 0));
    }

    /// An edit that writes the text that is there changes nothing: its fix
    /// is not counted. No producer attaches such a fix today (the last one
    /// was B2/T3/b2-T3-3, below), so this reads the round's edits directly.
    #[test]
    fn a_fix_that_writes_the_same_text_is_not_counted() {
        let files = [file("a.ttl", "<urn:s> <urn:p> <urn:o> .\n")];
        let mut round = EditTransaction::new(&files);
        let same = round.add(vec![(0, 1, 6, "urn:s".to_string())]);
        assert!(matches!(same, Added::Nothing));
        let other = round.add(vec![(0, 1, 6, "urn:t".to_string())]);
        assert!(matches!(other, Added::Taken));
        let texts = round.commit();
        assert_eq!(texts[0].as_deref(), Some("<urn:t> <urn:p> <urn:o> .\n"));
    }

    /// B2/T3/b2-T3-3 through `fix_all`: the prefix's namespace holds the
    /// `x` of the unknown `schema:xname`. "Did you mean 'name'" was written
    /// `ex:name`, the text that was there, and each of the 20 rounds
    /// counted it. Now the fix writes the IRI in full, once, which leaves
    /// the prefix unused.
    #[test]
    fn a_term_fix_under_a_prefix_that_holds_its_start_is_applied_once() {
        let text = "@prefix ex: <http://schema.org/x> .\n<http://x/a> ex:name \"a\" .\n";
        let out = fix_all(&[file("a.ttl", text)], &Settings::default(), true);
        assert_eq!(
            (out.applied, out.files[0].text.as_str()),
            (2, "<http://x/a> <http://schema.org/name> \"a\" .\n")
        );
    }

    /// B2/T3/b2-T3-6: Turtle in a `.rdf` or `.owl` file is Turtle by its
    /// start. Each removal of an unused prefix keeps that start alone; the
    /// two together leave `<s> <p> <o> .`, which reads as XML. One goes,
    /// the other stays as a hint, and the file still reads as Turtle.
    #[test]
    fn fixes_never_change_what_a_sniffed_file_is_read_as() {
        let text = "@prefix a: <http://a/> .\n\n@prefix b: <http://b/> .\n<s> <p> <o> .\n";
        let settings = Settings::default();
        for name in ["a.rdf", "a.owl"] {
            let out = fix_all(&[file(name, text)], &settings, false);
            assert_eq!(
                (out.applied, out.files[0].text.as_str(), out.left),
                (1, "\n@prefix b: <http://b/> .\n<s> <p> <o> .\n", 0),
                "{name}"
            );
            let r = report(&out.files, &Options::default());
            let codes: Vec<_> = r.files[0].problems.iter().map(code).collect();
            assert_eq!(
                (r.files[0].kind, codes),
                ("turtle", vec![Some("unused-prefix")])
            );
        }
        // A name that fixes the syntax: both go.
        let out = fix_all(&[file("a.ttl", text)], &settings, false);
        assert_eq!(
            (out.applied, out.files[0].text.as_str()),
            (2, "\n<s> <p> <o> .\n")
        );
        // The second removal starts past the bytes the sniff reads, but
        // the first moves it into them: an edit there is the only fix of
        // its round.
        let a = "@prefix a: <http://a/> .\n";
        let pad = format!("{}\n", " ".repeat(SNIFF_BYTES - a.len() - 1));
        let far = format!("{a}{pad}@prefix b: <http://b/> .\n<s> <p> <o> .\n");
        assert_eq!(far.find("@prefix b"), Some(SNIFF_BYTES));
        let out = fix_all(&[file("a.owl", &far)], &settings, false);
        let r = report(&out.files, &Options::default());
        assert_eq!((out.applied, r.files[0].kind), (1, "turtle"));
    }

    /// The rounds are capped. A JSON-LD context takes one new member per
    /// round (they are no whole lines), so 25 undefined prefixes leave 5
    /// after one call, and the outcome says so.
    #[test]
    fn a_run_stopped_by_the_round_cap_counts_what_is_left() {
        // `prov:x` would get a rename of its own ("did you mean 'n'").
        let members: String = THIRTY
            .iter()
            .filter(|(p, _)| *p != "prov")
            .take(25)
            .map(|(p, _)| format!(", \"{p}:x\": 1"))
            .collect();
        let doc = format!(r#"{{"@context": {{"ex": "http://example.org/"}}{members}}}"#);
        let out = fix_all(&[file("a.jsonld", &doc)], &Settings::default(), true);
        assert_eq!((out.applied, out.left, out.capped), (20, 5, true));
        let again = fix_all(&out.files, &Settings::default(), true);
        assert_eq!((again.applied, again.left, again.capped), (5, 0, false));
    }

    /// B2/T3/b2-T3-12: N independent fixes in one file are applied with
    /// work in proportion to N: each edit is compared with the one taken
    /// edit that can meet it, found by its offset, and the text is built
    /// once. Counted ([`FIX_WORK`]), not timed: a count is the same on a
    /// loaded machine. Double the labels, at most 2.05 times the work. The
    /// pairwise scan and the splice per edit this guards (before 08/01)
    /// counted 4.0 times the work per doubling (77M, 311M, 1,247M); now
    /// 75,835, 153,835 and 309,835.
    #[test]
    fn independent_label_fixes_do_work_in_proportion() {
        let settings = Settings::default();
        let work = |n: usize| {
            let text: String = (0..n)
                .map(|i| format!("<http://x/s{i}> rdfs:label \" n{i} \" .\n"))
                .collect();
            let files = [file("a.ttl", &format!("{RDFS}{text}"))];
            FIX_WORK.with(|w| w.set(0));
            let out = fix_all(&files, &settings, true);
            assert_eq!(out.applied, n);
            FIX_WORK.with(|w| w.get())
        };
        let counts: Vec<usize> = [2_000, 4_000, 8_000].map(work).to_vec();
        for pair in counts.windows(2) {
            assert!(
                pair[1] as f64 <= 2.05 * pair[0] as f64,
                "work for 2,000, 4,000 and 8,000 labels: {counts:?}"
            );
        }
    }

    /// B2/T5/b2-T5-9: a clean check of N files does work in proportion to
    /// N, with fixes asked for too (the JSON and SARIF outputs ask). The
    /// knowledge index looks at each file once to analyze it, and at none
    /// after that: it looked over every file once per file. Counted, not
    /// timed: a count is the same on every machine.
    #[test]
    fn a_clean_check_looks_at_each_file_once() {
        let opts = Options {
            fixes: true,
            ..Options::default()
        };
        for n in [500, 1_000, 2_000] {
            let files: Vec<BatchFile> = (0..n)
                .map(|i| file(&format!("f{i}.ttl"), "# empty\n"))
                .collect();
            let looks = || crate::workspace::KNOWLEDGE_LOOKS.with(|c| c.get());
            let before = looks();
            let r = report(&files, &opts);
            assert!(r.files.len() == n && r.files.iter().all(|f| f.problems.is_empty()));
            assert_eq!(looks() - before, n, "{n} files");
        }
    }

    /// The same by the clock, as a wide net for any other work that grows
    /// with the square of the files: 40,000 one-comment files in under two
    /// seconds, in one of three runs. The scan that the count above
    /// guards took 0.65 s for 16,000 files, so about 4 s here; a run takes
    /// about 0.1 s, and a slow runner (0.16 s for 16,000 files was seen)
    /// about 0.5 s. A ratio of two sizes was the first form of this test:
    /// a runner's clock gave 3.66 for work that is linear by count.
    #[cfg(not(debug_assertions))]
    #[test]
    fn timing_a_clean_check_of_40000_files_is_quick() {
        let opts = Options {
            fixes: true,
            ..Options::default()
        };
        let n = 40_000;
        let files: Vec<BatchFile> = (0..n)
            .map(|i| file(&format!("f{i}.ttl"), "# empty\n"))
            .collect();
        let run = || {
            let start = std::time::Instant::now();
            let r = report(&files, &opts);
            assert!(r.files.len() == n && r.files.iter().all(|f| f.problems.is_empty()));
            start.elapsed().as_secs_f64()
        };
        let runs: Vec<f64> = (0..3).map(|_| run()).take_while(|t| *t >= 2.0).collect();
        assert!(runs.len() < 3, "{n} files: {runs:.3?} s");
    }

    #[cfg(unix)]
    #[test]
    fn at_path_opens_the_file_uri() {
        let f = BatchFile::at_path(Path::new("/tmp/a b.ttl"), "a b.ttl", String::new(), false);
        assert_eq!(f.unwrap().uri, "file:///tmp/a%20b.ttl");
        assert!(
            BatchFile::at_path(Path::new("rel.ttl"), "rel.ttl", String::new(), false).is_none()
        );
    }

    /// Two removals that touch: the second waits for the next round, judged
    /// against the text the first left, so `ex:o.` and `ex:t` stay apart.
    #[test]
    fn fixes_whose_edits_touch_are_applied_in_separate_rounds() {
        let text = "@prefix ex: <http://e/> .\n\
            ex:s ex:p ex:o.@prefix u: <http://u/> .@prefix v: <http://v/> .ex:t ex:p ex:o .\n";
        let out = fix_all(&[file("a.ttl", text)], &Settings::default(), false);
        assert_eq!(out.applied, 2);
        let fixed = &out.files[0].text;
        assert_eq!(
            fixed,
            "@prefix ex: <http://e/> .\nex:s ex:p ex:o. ex:t ex:p ex:o .\n"
        );
        let p = crate::syntax::parse(fixed, &Default::default(), Default::default());
        assert!(p.errors.is_empty() && p.triples.len() == 2, "{fixed}");
    }
}
