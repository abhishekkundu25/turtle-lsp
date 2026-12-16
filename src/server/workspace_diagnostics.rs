//! Workspace diagnostics (`diagnostics.workspace`): diagnostics for the
//! workspace files that are not open, computed in the background and pushed
//! with `publishDiagnostics`.
//!
//! A pass diagnoses the closed files on one thread of its own (never the
//! rayon pool the main loop parses with), one file at a time, with the
//! composer `turtle-lsp check` uses ([`diagnose::document`]), with the
//! server's latest SHACL results.
//! The thread keeps a copy of the knowledge index, brought up to date from
//! the server's at the start of each pass (unchanged sources cost nothing).
//!
//! Scheduling, all on the main loop:
//! - anything that can change other files' diagnostics calls
//!   [`State::invalidate_all`] (the server's `knowledge_changed`: the initial
//!   index, files changed on disk, prefixes, settings, SHACL and import
//!   results, described-set changes): every closed file is due again;
//! - an edit, open or close calls [`State::yield_to_edit`]: the running pass
//!   stops and its unfinished files go first in the next one; a full pass
//!   that stops resumes as a full pass, without the files it diagnosed;
//! - a pass starts [`DEBOUNCE`] after the last of these, so typing never
//!   competes with a pass.
//!
//! There is no per-file dependency tracking: a change that can affect other
//! files makes every closed file due, and a pass is cheap next to parsing.
//!
//! SHACL: closed files show the results of the server's own validation runs
//! (`shacl.enabled`, `shacl.maxTriples`, on save and with `shacl.onType`
//! after typing pauses, and when files change on disk). A pass never
//! validates; a run that changes the results starts a pass. Reasoning
//! findings (`turtle.reasoning.rules`) come the same way, from the server's
//! reasoning runs.
//!
//! Results come back in chunks on the main loop, which drops those for files
//! opened meanwhile and publishes only what changed. Opening a file hands it
//! to the live diagnostics; closing it publishes its diagnostics as a closed
//! file right away (from the file on disk), not an empty list.

use super::Server;
use super::worker::Spawn;
use crate::analysis::SparqlAnalysis;
use crate::clock::Instant;
use crate::diagnose::{self, DiagnosticInputs, Doc};
use crate::workspace::{is_rdf_file, is_sparql_path, is_view, path_to_uri, uri_to_path};
use lsp_types::Diagnostic;
use rustc_hash::{FxHashMap, FxHashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;
// The passes run on a thread: the browser build has none, and there
// workspace diagnostics are always off.
#[cfg(not(target_arch = "wasm32"))]
use {
    crate::analysis::Encoding,
    crate::features::shacl_validate,
    crate::imports::Status,
    crate::knowledge::{Knowledge, Source},
    crate::settings::Settings,
    crate::workspace::{Workspace, scan_roots_matching},
    crossbeam_channel::{Receiver, Sender, never, unbounded},
    std::sync::Arc,
    std::sync::atomic::{AtomicU64, Ordering},
};

/// Pause after the last edit or change before a pass starts.
pub(crate) const DEBOUNCE: Duration = Duration::from_millis(300);

/// Files per chunk of results sent back to the main loop.
#[cfg(not(target_arch = "wasm32"))]
const CHUNK: usize = 16;

/// The server's side: what is shown, what is due, the pass running.
#[derive(Default)]
pub(crate) struct State {
    enabled: bool,
    #[cfg(not(target_arch = "wasm32"))]
    worker: Option<Worker>,
    #[cfg(not(target_arch = "wasm32"))]
    results: Option<Receiver<Chunk>>,
    generation: u64,
    running: Option<Running>,
    todo: Option<Todo>,
    due: Option<Instant>,
    /// The non-empty diagnostics last published per closed file.
    shown: FxHashMap<String, Vec<Diagnostic>>,
}

/// Files due for a pass.
#[derive(Default)]
struct Todo {
    /// Every closed file.
    all: bool,
    /// With `all`: the files a stopped full pass diagnosed. The rest of
    /// the pass skips them, and counts them as found when it clears what
    /// is gone. Empty without `all`.
    accounted: FxHashSet<String>,
    /// These first, in order (a cancelled pass's unfinished files, files
    /// changed on disk).
    first: Vec<String>,
    /// The SPARQL files too.
    sparql: bool,
}

struct Running {
    #[cfg(not(target_arch = "wasm32"))]
    generation: u64,
    /// The RDF files asked for, in order, and those whose result came back
    /// (in a full pass, with those its stopped part diagnosed).
    targets: Vec<String>,
    received: FxHashSet<String>,
    sparql: bool,
    all: bool,
}

/// One pass, as sent to the thread.
#[cfg(not(target_arch = "wasm32"))]
struct Job {
    generation: u64,
    /// Every source of the server's knowledge index: (key, source, analysis).
    sources: Vec<(String, Source, Arc<crate::analysis::Analysis>)>,
    /// The closed RDF files to diagnose, in order.
    targets: Vec<String>,
    /// Also diagnose the SPARQL files under these roots that are not open.
    sparql: Option<SparqlScan>,
    settings: Settings,
    enc: Encoding,
    imports: FxHashMap<String, Status>,
    /// See [`crate::imports::Imports::files`].
    import_files: FxHashSet<PathBuf>,
    shacl: shacl_validate::ByUri,
    reasoning: crate::reasoning::ByUri,
}

#[cfg(not(target_arch = "wasm32"))]
struct SparqlScan {
    roots: Vec<PathBuf>,
    /// The open files, and those a stopped full pass diagnosed.
    skip: FxHashSet<String>,
}

/// Results of a pass, a few files at a time; the last chunk is `finished`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct Chunk {
    generation: u64,
    results: Vec<(String, Vec<Diagnostic>)>,
    finished: bool,
}

#[cfg(not(target_arch = "wasm32"))]
struct Worker {
    jobs: Sender<Job>,
    latest: Arc<AtomicU64>,
}

impl State {
    pub(crate) fn new(enabled: bool) -> State {
        State {
            enabled,
            ..Default::default()
        }
    }

    /// When the next pass is due, for the main loop's timer.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn due(&self) -> Option<Instant> {
        self.due
    }

    /// Results from the thread, for the main loop.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn results(&self) -> Receiver<Chunk> {
        self.results.clone().unwrap_or_else(never)
    }

    /// Every closed file is due again (after [`DEBOUNCE`]); the running
    /// pass, which reads the old state, stops.
    pub(crate) fn invalidate_all(&mut self) {
        if !self.enabled {
            return;
        }
        self.stop_running();
        let todo = self.todo.get_or_insert_with(Todo::default);
        todo.all = true;
        // What the stopped pass diagnosed is out of date.
        todo.accounted.clear();
        todo.sparql = true;
        self.due = Some(Instant::now() + DEBOUNCE);
    }

    /// An edit (or an open or close) arrived: stop the running pass and push
    /// the next one back. A pass that stops resumes with its unfinished files.
    pub(crate) fn yield_to_edit(&mut self) {
        if !self.enabled || (self.running.is_none() && self.todo.is_none()) {
            return;
        }
        self.stop_running();
        self.due = Some(Instant::now() + DEBOUNCE);
    }

    /// `uri` goes first in the next pass.
    fn prioritize(&mut self, uri: String) {
        let todo = self.todo.get_or_insert_with(Todo::default);
        todo.first.retain(|u| *u != uri);
        todo.first.insert(0, uri);
        self.due = Some(Instant::now() + DEBOUNCE);
    }

    /// Cancel the running pass, keeping its unfinished files for the next,
    /// and, for a full pass, the rest of the sweep.
    fn stop_running(&mut self) {
        let Some(r) = self.running.take() else { return };
        self.generation += 1;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(w) = &self.worker {
            w.latest.store(self.generation, Ordering::Relaxed);
        }
        let todo = self.todo.get_or_insert_with(Todo::default);
        let queued: FxHashSet<&String> = todo.first.iter().collect();
        let left: Vec<String> = r
            .targets
            .into_iter()
            .filter(|u| !r.received.contains(u) && !queued.contains(u))
            .collect();
        // Only the unfinished files: the others are up to date unless
        // something marks every file due again.
        todo.first.extend(left);
        todo.sparql |= r.sparql;
        if r.all {
            todo.all = true;
            todo.accounted.extend(r.received);
        }
    }
}

#[cfg(test)]
impl State {
    /// Whether diagnostics are shown for the closed file `uri`.
    pub(super) fn shows(&self, uri: &str) -> bool {
        self.shown.contains_key(uri)
    }

    /// Whether `chunk` comes from the running pass.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn is_current(&self, chunk: &Chunk) -> bool {
        self.running
            .as_ref()
            .is_some_and(|r| r.generation == chunk.generation)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
impl Chunk {
    /// The files diagnosed.
    pub(super) fn uris(&self) -> impl Iterator<Item = &str> {
        self.results.iter().map(|(u, _)| u.as_str())
    }

    pub(super) fn is_finished(&self) -> bool {
        self.finished
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Worker {
    /// Start the thread; Err when it cannot be started.
    fn start() -> std::io::Result<(Worker, Receiver<Chunk>)> {
        let (jobs, job_rx) = unbounded::<Job>();
        let (out, out_rx) = unbounded();
        let latest = Arc::new(AtomicU64::new(0));
        let seen = latest.clone();
        // Always a thread: the loop waits for passes. Embedded, workspace
        // diagnostics are off and never start one.
        Spawn::Thread.run(
            "workspace-diagnostics",
            16 << 20,
            move || {
                let mut k = Mirror::default();
                while let Ok(mut job) = job_rx.recv() {
                    // Only the newest queued job matters.
                    while let Ok(newer) = job_rx.try_recv() {
                        job = newer;
                    }
                    let cancelled = || seen.load(Ordering::Relaxed) != job.generation;
                    if cancelled() {
                        continue;
                    }
                    k.sync(std::mem::take(&mut job.sources));
                    if run(&job, &k.knowledge, &cancelled, &out).is_err() {
                        break;
                    }
                }
            },
            // A file's panic is caught where it is diagnosed; the loop's own
            // reaches the main loop as the channel's end.
            |_| {},
        )?;
        Ok((Worker { jobs, latest }, out_rx))
    }
}

/// The thread's copy of the knowledge index.
#[derive(Default)]
#[cfg(not(target_arch = "wasm32"))]
struct Mirror {
    knowledge: Knowledge,
    /// (external, key) of every source registered.
    keys: FxHashSet<(bool, String)>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Mirror {
    /// Make the copy hold exactly `sources`. A source registered with the
    /// same analysis is left alone.
    fn sync(&mut self, sources: Vec<(String, Source, Arc<crate::analysis::Analysis>)>) {
        let mut keys = FxHashSet::default();
        for (key, source, a) in sources {
            if source == Source::External {
                self.knowledge.add_external(&key, a);
            } else {
                self.knowledge.set(&key, source, a);
            }
            keys.insert((source == Source::External, key));
        }
        for (external, key) in self.keys.difference(&keys) {
            if *external {
                self.knowledge.remove_external(key);
            } else {
                self.knowledge.remove(key);
            }
        }
        self.keys = keys;
    }
}

/// Diagnose the files of `job`, sending results a chunk at a time. Stops
/// early (sending nothing more) once `cancelled`; Err when the server is gone.
#[cfg(not(target_arch = "wasm32"))]
fn run(
    job: &Job,
    k: &Knowledge,
    cancelled: &dyn Fn() -> bool,
    out: &Sender<Chunk>,
) -> Result<(), ()> {
    let mut chunk = Vec::with_capacity(CHUNK);
    let send = |results: Vec<(String, Vec<Diagnostic>)>, finished: bool| {
        out.send(Chunk {
            generation: job.generation,
            results,
            finished,
        })
        .map_err(|_| ())
    };
    for uri in &job.targets {
        if cancelled() {
            return Ok(());
        }
        let d = guarded(|| {
            let a = k.get(uri)?;
            let status = |iri: &str| job.imports.get(iri);
            let imported = |uri: &str| crate::imports::imports_file(&job.import_files, uri);
            let inputs = DiagnosticInputs {
                import_status: &status,
                imported: &imported,
                shacl: job.shacl.get(uri).map_or(&[], Vec::as_slice),
                reasoning: job.reasoning.get(uri).map_or(&[], Vec::as_slice),
                ..DiagnosticInputs::new(&job.settings)
            };
            Some(diagnose::document(Doc::Rdf(a), k, job.enc, &inputs))
        });
        if let Some(d) = d {
            chunk.push((uri.clone(), d));
        }
        if chunk.len() >= CHUNK {
            send(std::mem::take(&mut chunk), false)?;
        }
        std::thread::yield_now();
    }
    if let Some(scan) = &job.sparql {
        // Their folders' prefixes, as the server reads them for a query.
        let mut prefixes = Workspace::new(scan.roots.clone(), job.settings.prefixes.clone());
        for path in scan_roots_matching(&scan.roots, is_sparql_path) {
            if cancelled() {
                return Ok(());
            }
            let Some(uri) = path_to_uri(&path).filter(|u| !scan.skip.contains(u)) else {
                continue;
            };
            if let Some(d) = guarded(|| sparql_file(&mut prefixes, &uri, &path, k, job)) {
                chunk.push((uri, d));
            }
            if chunk.len() >= CHUNK {
                send(std::mem::take(&mut chunk), false)?;
            }
            std::thread::yield_now();
        }
    }
    if cancelled() {
        return Ok(());
    }
    send(chunk, true)
}

/// The diagnostics of the SPARQL file at `path`, read from disk.
#[cfg(not(target_arch = "wasm32"))]
fn sparql_file(
    prefixes: &mut Workspace,
    uri: &str,
    path: &Path,
    k: &Knowledge,
    job: &Job,
) -> Option<Vec<Diagnostic>> {
    let text = crate::workspace::read_text(path)?;
    let external = prefixes.external_prefixes_for(uri);
    let q = SparqlAnalysis::new(uri.to_string(), &text, external);
    let inputs = DiagnosticInputs::new(&job.settings);
    Some(diagnose::document(Doc::Sparql(&q), k, job.enc, &inputs))
}

/// `f`, with a panic turned into an internal-error diagnostic.
#[cfg(not(target_arch = "wasm32"))]
fn guarded(f: impl FnOnce() -> Option<Vec<Diagnostic>>) -> Option<Vec<Diagnostic>> {
    super::guard("workspace diagnostics", f)
        .unwrap_or_else(|msg| Some(vec![super::internal_error_diagnostic(&msg)]))
}

/// Whether `uri` names a file under one of `roots`.
fn under(roots: &[PathBuf], uri: &str) -> bool {
    uri_to_path(uri).is_some_and(|p| roots.iter().any(|r| p.starts_with(r)))
}

impl Server {
    /// `diagnostics.workspace` may have changed: start or stop. Embedded,
    /// every file is open: they are off.
    pub(super) fn wsdiag_setting(&mut self) {
        let on = self.layers.settings().diagnostics_workspace && self.spawn == Spawn::Thread;
        if on == self.wsdiag.enabled {
            return;
        }
        if on {
            self.wsdiag = State::new(true);
            self.wsdiag.invalidate_all();
            return;
        }
        self.wsdiag_off();
    }

    /// Turn workspace diagnostics off: clear every closed file shown; the
    /// thread ends with its channel.
    fn wsdiag_off(&mut self) {
        let old = std::mem::take(&mut self.wsdiag);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(w) = &old.worker {
            w.latest.store(old.generation + 1, Ordering::Relaxed);
        }
        for uri in old.shown.into_keys() {
            if !self.ws.is_open(&uri) {
                self.send_diagnostics(&uri, Vec::new(), None);
            }
        }
    }

    /// A document was opened: it shows live diagnostics from now on.
    pub(super) fn wsdiag_opened(&mut self, uri: &str) {
        if !self.wsdiag.enabled {
            return;
        }
        self.wsdiag.yield_to_edit();
        // Pushed live diagnostics replace these; pulled ones do not.
        if self.wsdiag.shown.remove(uri).is_some() && self.refresh.pull() {
            self.send_diagnostics(uri, Vec::new(), None);
        }
    }

    /// A document was closed: show its diagnostics as a closed file, as a
    /// pass would. False when it is not a workspace file (a view of a file
    /// is none, or the setting is off), and the caller clears them as usual.
    pub(super) fn wsdiag_closed(&mut self, uri: &str) -> bool {
        if !self.wsdiag.enabled
            || !self.index.merged()
            || is_view(uri)
            || !under(self.ws.roots(), uri)
        {
            return false;
        }
        self.wsdiag.yield_to_edit();
        let Some(path) = uri_to_path(uri) else {
            return false;
        };
        let d = if is_rdf_file(&path) {
            match self.diagnostics_for(uri) {
                Ok(d) => d,
                Err(msg) => Some(vec![super::internal_error_diagnostic(&msg)]),
            }
        } else if is_sparql_path(&path) {
            let text = crate::workspace::read_text(&path);
            text.map(|text| {
                let external = self.ws.external_prefixes_for(uri);
                let q = SparqlAnalysis::new(uri.to_string(), &text, external);
                let inputs = DiagnosticInputs::new(self.layers.settings());
                diagnose::document(Doc::Sparql(&q), self.ws.knowledge(), self.enc, &inputs)
            })
        } else {
            None
        };
        let Some(d) = d else { return false };
        self.wsdiag.shown.remove(uri);
        if !d.is_empty() {
            self.wsdiag.shown.insert(uri.to_string(), d.clone());
        }
        self.send_diagnostics(uri, d, None);
        true
    }

    /// The files and folders at `paths` changed on disk
    /// ([`Effects::on_disk`](crate::workspace::Effects)): each RDF file
    /// goes first in the next pass (the last one first); what is gone is
    /// cleared, with everything shown below it, and the running pass stops.
    pub(super) fn wsdiag_disk_changed(&mut self, paths: &[PathBuf]) {
        if !self.wsdiag.enabled {
            return;
        }
        let mut gone: FxHashSet<&Path> = FxHashSet::default();
        for path in paths {
            if !path.is_file() {
                gone.insert(path.as_path());
            } else if let Some(uri) = path_to_uri(path).filter(|_| is_rdf_file(path)) {
                self.wsdiag.prioritize(uri);
            }
        }
        if gone.is_empty() {
            return;
        }
        // The running pass may have read them before they went: it stops,
        // and resumes where it was.
        self.wsdiag.yield_to_edit();
        let cleared: Vec<String> = self
            .wsdiag
            .shown
            .keys()
            .filter(|u| uri_to_path(u).is_some_and(|p| p.ancestors().any(|a| gone.contains(a))))
            .cloned()
            .collect();
        for uri in cleared {
            self.wsdiag.shown.remove(&uri);
            self.send_diagnostics(&uri, Vec::new(), None);
        }
    }

    /// The debounce passed: start the pass that is due.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn wsdiag_start(&mut self) {
        self.wsdiag.due = None;
        if !self.wsdiag.enabled || !self.index.merged() {
            // The initial index calls `knowledge_changed` when it lands.
            return;
        }
        let Some(todo) = self.wsdiag.todo.take() else {
            return;
        };
        let roots = self.ws.roots().to_vec();
        let k = self.ws.knowledge();
        let sources = k
            .sources()
            .map(|(key, s, a)| (key.to_string(), s, a.clone()))
            .collect();
        let ws = &self.ws;
        let closed = |u: &str| !ws.is_open(u) && ws.is_indexed(u) && under(&roots, u);
        let mut seen = FxHashSet::default();
        let mut targets: Vec<String> = todo
            .first
            .into_iter()
            .filter(|u| closed(u) && seen.insert(u.clone()))
            .collect();
        // A file due first is diagnosed again, whatever a stopped pass said.
        let mut accounted = todo.accounted;
        for u in &targets {
            accounted.remove(u);
        }
        if todo.all {
            let mut rest: Vec<String> = ws
                .indexed_uris()
                .filter(|u| closed(u) && !seen.contains(*u) && !accounted.contains(*u))
                .map(str::to_owned)
                .collect();
            rest.sort();
            targets.extend(rest);
        }
        let sparql = todo.sparql.then(|| SparqlScan {
            roots: roots.clone(),
            skip: ws
                .open_uris()
                .map(str::to_owned)
                .chain(accounted.iter().cloned())
                .collect(),
        });
        if targets.is_empty() && sparql.is_none() {
            return;
        }
        let closed_only = |by: &FxHashMap<String, Vec<Diagnostic>>| {
            by.iter()
                .filter(|(u, _)| !ws.is_open(u))
                .map(|(u, d)| (u.clone(), d.clone()))
                .collect()
        };
        let shacl = closed_only(self.shacl.diagnostics());
        let reasoning = closed_only(self.reasoning_runs.diagnostics());
        if self.wsdiag.worker.is_none() {
            match Worker::start() {
                Ok((w, rx)) => {
                    self.wsdiag.worker = Some(w);
                    self.wsdiag.results = Some(rx);
                }
                Err(e) => {
                    // Off until the settings change again.
                    self.client.warn(format!(
                        "turtle-lsp could not start its workspace diagnostics thread: {e}. Workspace diagnostics are off."
                    ));
                    self.wsdiag_off();
                    return;
                }
            }
        }
        self.wsdiag.generation += 1;
        let generation = self.wsdiag.generation;
        self.wsdiag.running = Some(Running {
            generation,
            targets: targets.clone(),
            received: accounted,
            sparql: sparql.is_some(),
            all: todo.all,
        });
        let job = Job {
            generation,
            sources,
            targets,
            sparql,
            settings: self.layers.settings().clone(),
            enc: self.enc,
            imports: self.imports.statuses().clone(),
            import_files: self.imports.files().clone(),
            shacl,
            reasoning,
        };
        if let Some(w) = &self.wsdiag.worker {
            w.latest.store(generation, Ordering::Relaxed);
            let _ = w.jobs.send(job);
        }
    }

    /// Results of a pass arrived: publish those that changed.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn wsdiag_chunk(&mut self, chunk: Option<Chunk>) {
        let Some(chunk) = chunk else {
            // The thread is gone (a bug): stop listening to it.
            self.wsdiag.worker = None;
            self.wsdiag.results = None;
            self.wsdiag.running = None;
            return;
        };
        let current = self
            .wsdiag
            .running
            .as_ref()
            .is_some_and(|r| r.generation == chunk.generation);
        if !current || !self.wsdiag.enabled {
            return;
        }
        let mut seen = Vec::with_capacity(chunk.results.len());
        for (uri, d) in chunk.results {
            seen.push(uri.clone());
            if self.ws.is_open(&uri) {
                continue;
            }
            let before = self.wsdiag.shown.get(&uri);
            if before.map_or(d.is_empty(), |b| *b == d) {
                continue;
            }
            if d.is_empty() {
                self.wsdiag.shown.remove(&uri);
            } else {
                self.wsdiag.shown.insert(uri.clone(), d.clone());
            }
            self.send_diagnostics(&uri, d, None);
        }
        let Some(r) = self.wsdiag.running.as_mut() else {
            return;
        };
        r.received.extend(seen);
        if !chunk.finished {
            return;
        }
        let r = self.wsdiag.running.take().expect("checked above");
        // A full pass that did not see a file shown before: it is gone.
        if r.all && r.sparql {
            let gone: Vec<String> = self
                .wsdiag
                .shown
                .keys()
                .filter(|u| !r.received.contains(*u) && !self.ws.is_open(u))
                .cloned()
                .collect();
            for uri in gone {
                self.wsdiag.shown.remove(&uri);
                self.send_diagnostics(&uri, Vec::new(), None);
            }
        }
    }
}
