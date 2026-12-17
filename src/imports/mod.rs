//! `owl:imports` resolution.
//!
//! Every `owl:imports <iri>` in the workspace is resolved, in this order:
//! 1. an ontology the workspace describes (`<iri> a owl:Ontology`, or some
//!    ontology's `owl:versionIRI <iri>`): nothing to load;
//! 2. a `catalog-v001.xml` (Protégé convention) anywhere under the workspace
//!    roots, mapping the IRI to a file (relative to the catalog) or a URL;
//! 3. the per-user import cache;
//! 4. the network, when `turtle.imports.network` is on or the user asked to
//!    fetch this import ([`Imports::fetch`]); then cached. Web fetches obey
//!    the rules of [`crate::fetch`]: public addresses only, redirects checked
//!    hop by hop, and a budget of requests and bytes for each pass; what a
//!    pass cannot fetch is reported as unresolved, with the reason.
//!
//! Files and mappings are read only through [`fs_policy`]: inside the
//! workspace roots, on this machine.
//!
//! Loaded ontologies are resolved transitively (up to [`MAX_DEPTH`] levels
//! below a workspace import, cycles stop) and join the knowledge index as
//! read-only external sources: hover, completion and lints know their terms,
//! but they are never diagnosed. Each is read in its own syntax (Turtle, TriG,
//! N-Triples, N-Quads, JSON-LD, RDF/XML, OWL Functional syntax, OWL/XML)
//! with our parser, chosen by the file's extension, else by what it starts
//! with, never by the import IRI, so every source is an [`Analysis`] like
//! any other. A local RDF/XML, Functional or OWL/XML file is analysed over
//! its own text, so locations point into it; a fetched one is converted to
//! N-Triples text first, which is what the cache keeps. A document in
//! Manchester syntax is not read, and the import says so; one with errors
//! (RDF/XML, Functional syntax, OWL/XML) is loaded but for what they
//! break, with a warning on the import that says where the first is.
//!
//! All file and network work happens on one background thread, started on the
//! first import and blocked on its job channel when there is nothing to do.
//! Each job carries a generation; a newer job supersedes an unfinished one and
//! results of older jobs are dropped. The main loop selects on
//! [`Imports::results`].

use crate::analysis::{Analysis, Encoding};
use crate::features::diagnostics::SOURCE;
use crate::features::quickfix::FixData;
use crate::jsonld::loader::is_web;
use crate::knowledge::{DocFacts, Knowledge, Source};
use crate::syntax::{self, Iri, Node, PrefixMap};
#[cfg(not(target_arch = "wasm32"))]
use crate::worker::Fed;
use crate::worker::{Feed, Spawn};
use crate::workspace::{MAX_FILE_BYTES, MAX_FILES, SKIP_DIRS, canonical, path_to_uri, uri_to_path};
#[cfg(not(target_arch = "wasm32"))]
use crossbeam_channel::RecvError;
use crossbeam_channel::{Receiver, Sender, unbounded};
use lsp_types::{
    CodeAction, CodeActionKind, CodeActionOrCommand, CodeActionParams, Command, Diagnostic,
    DiagnosticSeverity, NumberOrString,
};
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, Weak};
use std::time::{Duration, Instant, SystemTime};

pub(crate) const OWL_IMPORTS: &str = "http://www.w3.org/2002/07/owl#imports";
const OWL_ONTOLOGY: &str = "http://www.w3.org/2002/07/owl#Ontology";
const OWL_VERSION_IRI: &str = "http://www.w3.org/2002/07/owl#versionIRI";

pub(crate) const CATALOG_FILE: &str = "catalog-v001.xml";
/// Levels of imports followed below a workspace import.
pub(crate) const MAX_DEPTH: u32 = 5;
/// Prefix for external source keys in the knowledge index.
const KEY_PREFIX: &str = "import:";
/// Command that fetches one import (arguments: `[iri]`), offered as a quick fix
/// on its unresolved-import diagnostic.
pub(crate) const FETCH_COMMAND: &str = "turtle.fetchImport";
/// The code of the diagnostic on an import that is not loaded.
pub(crate) const UNRESOLVED: &str = "unresolved-import";
/// The code of the diagnostic on an import with an error in it.
const TRUNCATED: &str = "import-truncated";

/// How an import was resolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// Described in the workspace.
    Local,
    /// Loaded from this file or URL.
    Loaded(String),
    /// Loaded from this file or URL but for what its errors break; the
    /// message says where the first is.
    Truncated(String, String),
    /// Not loaded; the message says why and how to fix it.
    Unresolved(String),
}

/// Everything a job needs; two equal requests give the same answer.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Request {
    /// Imports stated in workspace documents (sorted, unique).
    imports: Vec<String>,
    /// Ontology IRIs the workspace describes (sorted, unique).
    local: Vec<String>,
    roots: Vec<PathBuf>,
    cache: Option<PathBuf>,
    network: bool,
    /// Imports the user asked to fetch, network or not (sorted, unique).
    fetch: Vec<String>,
    /// Fetch from loopback, private and other internal addresses too (see
    /// `fetch::ALLOW_PRIVATE_ENV`).
    allow_private: bool,
    /// The settings prefixes: under a workspace file's prefixes.ttl, the
    /// prefixes a Turtle or TriG file it imports reads.
    prefixes: Arc<PrefixMap>,
}

struct Job {
    generation: u64,
    req: Request,
    /// Imports to fetch again now, even if fetching them failed lately.
    refetch: Vec<String>,
}

/// One loaded ontology.
pub(crate) struct Loaded {
    key: String,
    analysis: Arc<Analysis>,
    /// Computed on the worker when the ontology was parsed for this job.
    facts: Option<DocFacts>,
}

/// The answer to one job.
pub(crate) struct Done {
    generation: u64,
    status: Vec<(String, Status)>,
    loaded: Vec<Loaded>,
    /// The workspace files the imports were read from, or failed to be
    /// read from (canonical): see [`imports_file`].
    files: FxHashSet<PathBuf>,
    /// The unresolved imports the Fetch command can load (12-D), by `norm`:
    /// the URL a catalog maps them to, or their IRI, is a web address.
    fetchable: FxHashSet<String>,
}

/// What one workspace document says about ontologies.
#[derive(Default)]
struct DocOnto {
    imports: Vec<Iri>,
    ontologies: Vec<Iri>,
}

struct Preds {
    imports: Iri,
    rdf_type: Iri,
    ontology: Iri,
    version_iri: Iri,
}

fn preds() -> &'static Preds {
    static P: OnceLock<Preds> = OnceLock::new();
    P.get_or_init(|| Preds {
        imports: Iri::intern(OWL_IMPORTS),
        rdf_type: Iri::intern(syntax::RDF_TYPE),
        ontology: Iri::intern(OWL_ONTOLOGY),
        version_iri: Iri::intern(OWL_VERSION_IRI),
    })
}

fn doc_onto(a: &Analysis) -> DocOnto {
    let p = preds();
    let mut d = DocOnto::default();
    for t in &a.parsed.triples {
        match (&t.s, &t.o) {
            (_, Node::Iri(o)) if t.p == p.imports => d.imports.push(*o),
            (Node::Iri(s), Node::Iri(o)) if t.p == p.rdf_type && *o == p.ontology => {
                d.ontologies.push(*s)
            }
            (_, Node::Iri(o)) if t.p == p.version_iri => d.ontologies.push(*o),
            _ => {}
        }
    }
    d
}

/// Why an import is not loaded where nothing can be (the browser build).
pub(crate) fn unloaded_note(iri: &str) -> String {
    format!(
        "Import <{iri}> is not loaded: imports are not followed in the browser. Add the imported ontology's file to the workspace to use it."
    )
}

/// Of `imports` (none loaded), those Fetch can load when no catalog is read:
/// the web addresses. The browser fetches them itself.
fn web_imports<'i>(imports: impl Iterator<Item = &'i String>) -> FxHashSet<String> {
    imports
        .filter(|i| is_web(without_fragment(i)))
        .map(|i| norm(i).to_string())
        .collect()
}

/// The workspace's imports that stay unresolved when nothing can be loaded
/// (the browser build): every `owl:imports` no workspace document declares
/// as its ontology or version IRI, sorted. What [`Imports::unresolved`]
/// reports when every load fails.
pub(crate) fn unresolved_without_loading(k: &Knowledge) -> Vec<String> {
    let (mut imports, mut local) = (BTreeSet::new(), FxHashSet::default());
    for (_, _, a) in k.docs().filter(|(_, src, _)| *src != Source::External) {
        let d = doc_onto(a);
        imports.extend(d.imports.iter().map(|i| i.to_string()));
        local.extend(d.ontologies.iter().map(|i| norm(i).to_string()));
    }
    imports
        .into_iter()
        .filter(|i| !local.contains(norm(i)))
        .collect()
}

/// The workspace's imports resolved once, on the calling thread (the command
/// line): their status, and the ontologies loaded, keyed as the server keys
/// them in the knowledge index.
#[derive(Clone, Default)]
pub(crate) struct Resolved {
    pub(crate) status: FxHashMap<String, Status>,
    pub(crate) loaded: Vec<(String, Arc<Analysis>)>,
    /// See [`Done::files`].
    pub(crate) files: FxHashSet<PathBuf>,
}

impl Resolved {
    /// The imports that are not loaded, sorted.
    pub(crate) fn unresolved(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .status
            .iter()
            .filter(|(_, s)| matches!(s, Status::Unresolved(_)))
            .map(|(i, _)| i.clone())
            .collect();
        v.sort();
        v
    }
}

/// Resolve the imports of the workspace documents in `k` as the server's
/// background thread does (workspace, catalogs under `roots`, the import
/// cache, then the network if `network`), but now and on this thread.
pub(crate) fn resolve_now(
    k: &Knowledge,
    roots: &[PathBuf],
    network: bool,
    prefixes: &PrefixMap,
) -> Resolved {
    let (mut imports, mut local) = (BTreeSet::new(), BTreeSet::new());
    for (_, _, a) in k.docs().filter(|(_, src, _)| *src != Source::External) {
        let d = doc_onto(a);
        imports.extend(d.imports.iter().map(|i| i.to_string()));
        local.extend(d.ontologies.iter().map(|i| norm(i).to_string()));
    }
    if imports.is_empty() {
        return Resolved::default();
    }
    let job = Job {
        generation: 0,
        req: Request {
            imports: imports.into_iter().collect(),
            local: local.into_iter().collect(),
            roots: roots.to_vec(),
            cache: import_cache_dir(),
            network,
            fetch: Vec::new(),
            allow_private: allow_private_hosts(),
            prefixes: Arc::new(prefixes.clone()),
        },
        refetch: Vec::new(),
    };
    let Some(done) = resolve(&job, &mut Memo::default(), &|| false) else {
        return Resolved::default();
    };
    Resolved {
        status: done.status.into_iter().collect(),
        loaded: done
            .loaded
            .into_iter()
            .map(|l| (l.key, l.analysis))
            .collect(),
        files: done.files,
    }
}

/// Whether the workspace file at `uri` is what an import is read from:
/// `files` is [`Done::files`] (through [`Imports::files`] or
/// [`Resolved::files`]). A catalog entry or a `file:` IRI names it; an
/// import, direct or through another import, asks for it.
pub(crate) fn imports_file(files: &FxHashSet<PathBuf>, uri: &str) -> bool {
    !files.is_empty() && uri_to_path(uri).is_some_and(|p| files.contains(&canonical(&p)))
}

#[cfg(test)]
thread_local! {
    /// How many times this thread asked for the imports to be resolved again
    /// ([`Imports::retry`]).
    pub(crate) static RETRIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// `owl:imports` state of the server: what was asked, what came back.
pub(crate) struct Imports {
    /// On a thread, or resolved without loading (see [`Imports::with_spawn`]).
    spawn: Spawn,
    jobs: Option<Sender<Job>>,
    /// The answers of the worker thread. The worker holds the only sender,
    /// so the channel disconnects when it ends.
    results: Feed<Done>,
    generation: u64,
    /// The generation of the last answer taken (see [`Imports::busy`]).
    answered: u64,
    last: Option<Request>,
    /// Knowledge generation, network setting and settings prefixes the last
    /// request was built from.
    seen: Option<(u64, bool, Arc<PrefixMap>)>,
    status: FxHashMap<String, Status>,
    /// See [`Done::files`].
    files: FxHashSet<PathBuf>,
    /// See [`Done::fetchable`].
    fetchable: FxHashSet<String>,
    /// External source keys registered with the knowledge index.
    registered: FxHashSet<String>,
    /// Workspace URI -> its analysis when [`DocOnto`] was computed.
    per_doc: FxHashMap<String, (Weak<Analysis>, DocOnto)>,
    cache: Option<PathBuf>,
    /// See [`Request::allow_private`].
    allow_private: bool,
    /// Imports the user asked to fetch this session.
    fetch: BTreeSet<String>,
    /// For the next job: see [`Job::refetch`].
    refetch: Vec<String>,
    /// The newest generation, shared with the worker: it stops a pass that
    /// is no longer wanted between two imports.
    latest: Arc<AtomicU64>,
}

impl Default for Imports {
    fn default() -> Self {
        Imports::new()
    }
}

impl Imports {
    /// Imports resolved on a thread of their own.
    pub(crate) fn new() -> Imports {
        Imports::with_spawn(Spawn::Thread)
    }

    /// Imports resolved on a thread of their own ([`Spawn::Thread`]), or
    /// ([`Spawn::Inline`], the browser build) at once and without loading
    /// anything: one the workspace declares is present, any other
    /// unresolved, with [`unloaded_note`].
    pub(crate) fn with_spawn(spawn: Spawn) -> Imports {
        Imports {
            spawn,
            jobs: None,
            results: Feed::default(),
            generation: 0,
            answered: 0,
            last: None,
            seen: None,
            status: FxHashMap::default(),
            files: FxHashSet::default(),
            fetchable: FxHashSet::default(),
            registered: FxHashSet::default(),
            per_doc: FxHashMap::default(),
            cache: match spawn {
                Spawn::Thread => import_cache_dir(),
                Spawn::Inline => None,
            },
            allow_private: allow_private_hosts(),
            fetch: BTreeSet::new(),
            refetch: Vec::new(),
            latest: Arc::default(),
        }
    }

    /// Answers from the background thread, for the main loop to select on
    /// (a channel that never fires while there is no thread).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn results(&self) -> Receiver<Done> {
        self.results.rx()
    }

    /// What a receive on [`Imports::results`] returned: the answer to
    /// [`Imports::apply`], or, when the thread is gone, the answer that ends
    /// the pass it died in (if one was running): every import that pass was
    /// to resolve is unresolved, with the reason. The next change to the
    /// imports starts a new thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn received(&mut self, got: Result<Done, RecvError>) -> Option<Done> {
        match self.results.take(got) {
            Fed::Got(done) => Some(done),
            Fed::Gone => {
                self.jobs = None;
                let req = self.last.as_ref().filter(|_| self.busy())?;
                Some(failed(self.generation, &req.imports, CRASHED))
            }
        }
    }

    /// A resolution pass is running: its answer has not been taken yet.
    pub(crate) fn busy(&self) -> bool {
        self.answered != self.generation
    }

    #[cfg(test)]
    pub(crate) fn status(&self, iri: &str) -> Option<&Status> {
        self.status.get(iri)
    }

    /// The workspace's imports that are not loaded, sorted.
    pub(crate) fn unresolved(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .status
            .iter()
            .filter(|(_, s)| matches!(s, Status::Unresolved(_)))
            .map(|(i, _)| i.clone())
            .collect();
        v.sort();
        v
    }

    /// Look at the workspace's imports and start resolving them if they (or
    /// the setting) changed. Cheap when nothing did. With no imports at all
    /// the answer is immediate and returned.
    pub(crate) fn sync(
        &mut self,
        k: &Knowledge,
        roots: &[PathBuf],
        network: bool,
        prefixes: Arc<PrefixMap>,
    ) -> Option<Done> {
        let seen = Some((k.generation(), network, prefixes.clone()));
        if self.seen == seen {
            return None;
        }
        self.seen = seen;
        // The documents that write the vocabulary, and every document whose
        // syntax writes its header and imports as keywords (OWL Functional,
        // OWL/XML): no reference names `owl:Ontology` or `owl:imports` there.
        let keyword_header = k
            .docs()
            .filter(|(_, _, a)| a.parsed.syntax.has_keyword_header())
            .map(|(id, src, _)| (id, src));
        let mut ids: Vec<_> = [OWL_IMPORTS, OWL_ONTOLOGY, OWL_VERSION_IRI]
            .iter()
            .flat_map(|p| k.docs_referencing(*p))
            .map(|(id, src, _)| (id, src))
            .chain(keyword_header)
            .filter(|(_, src)| *src != Source::External)
            .map(|(id, _)| id)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        let mut per_doc = FxHashMap::default();
        let (mut imports, mut local) = (FxHashSet::default(), FxHashSet::default());
        for id in ids {
            let uri = &k.doc(id).uri;
            let Some(a) = k.get(uri) else { continue };
            let entry = match self.per_doc.remove(uri) {
                Some((w, d)) if std::ptr::eq(w.as_ptr(), Arc::as_ptr(a)) => (w, d),
                _ => (Arc::downgrade(a), doc_onto(a)),
            };
            imports.extend(entry.1.imports.iter().map(|i| i.to_string()));
            local.extend(entry.1.ontologies.iter().map(|i| norm(i).to_string()));
            per_doc.insert(uri.clone(), entry);
        }
        self.per_doc = per_doc;
        let sorted = |s: FxHashSet<String>| {
            let mut v: Vec<String> = s.into_iter().collect();
            v.sort();
            v
        };
        let req = Request {
            imports: sorted(imports),
            local: sorted(local),
            roots: roots.to_vec(),
            cache: self.cache.clone(),
            network,
            fetch: self.fetch.iter().cloned().collect(),
            allow_private: self.allow_private,
            prefixes,
        };
        if self.last.as_ref() == Some(&req) {
            return None;
        }
        self.generation += 1;
        self.latest.store(self.generation, Ordering::Relaxed);
        let empty = req.imports.is_empty();
        self.last = Some(req.clone());
        if empty {
            return Some(Done {
                generation: self.generation,
                status: vec![],
                loaded: vec![],
                files: FxHashSet::default(),
                fetchable: FxHashSet::default(),
            });
        }
        if self.spawn == Spawn::Inline {
            let local: FxHashSet<&str> = req.local.iter().map(String::as_str).collect();
            let status = req
                .imports
                .iter()
                .map(|i| {
                    let st = if local.contains(norm(i)) {
                        Status::Local
                    } else {
                        Status::Unresolved(unloaded_note(i))
                    };
                    (i.clone(), st)
                })
                .collect();
            let unloaded = req.imports.iter().filter(|i| !local.contains(norm(i)));
            return Some(Done {
                generation: self.generation,
                status,
                loaded: vec![],
                files: FxHashSet::default(),
                fetchable: web_imports(unloaded),
            });
        }
        let job = Job {
            generation: self.generation,
            req,
            refetch: std::mem::take(&mut self.refetch),
        };
        if self.jobs.is_none() {
            let (tx, rx) = unbounded();
            let (out, results) = unbounded();
            let latest = self.latest.clone();
            let started = self.spawn.run(
                "turtle-lsp-imports",
                16 << 20,
                move || worker(rx, out, latest),
                |_| {},
            );
            if started.is_err() {
                // No thread: the pass ends at once, unresolved.
                return Some(failed(self.generation, &job.req.imports, NO_THREAD));
            }
            self.jobs = Some(tx);
            self.results = Feed::open(results);
        }
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
        None
    }

    /// Something on disk may have changed (a file was saved): resolve the
    /// imports again on the next [`Imports::sync`].
    pub(crate) fn retry(&mut self) {
        #[cfg(test)]
        RETRIES.with(|c| c.set(c.get() + 1));
        // Loaded files may have changed too; unchanged ones come from the memo.
        self.last = None;
        self.seen = None;
    }

    /// The user asked to fetch `iri` (with [`FETCH_COMMAND`]): allow fetching
    /// it for the rest of the session, and try it on the next
    /// [`Imports::sync`] even if it failed a moment ago.
    pub(crate) fn fetch(&mut self, iri: &str) {
        self.fetch.insert(iri.to_string());
        self.refetch.push(iri.to_string());
        self.last = None;
        self.seen = None;
    }

    /// Take a job's answer: register loaded ontologies with the knowledge
    /// index. Returns whether anything visible changed.
    pub(crate) fn apply(&mut self, done: Done, k: &mut Knowledge) -> bool {
        if done.generation != self.generation {
            return false;
        }
        self.answered = done.generation;
        let mut changed = false;
        let keep: FxHashSet<String> = done.loaded.iter().map(|l| l.key.clone()).collect();
        for key in self.registered.difference(&keep) {
            k.remove_external(key);
            changed = true;
        }
        for l in done.loaded {
            if k.has_external(&l.key, &l.analysis) {
                continue;
            }
            match l.facts {
                Some(f) => k.add_external_prepared(&l.key, l.analysis, f),
                None => k.add_external(&l.key, l.analysis),
            }
            changed = true;
        }
        self.registered = keep;
        let status: FxHashMap<String, Status> = done.status.into_iter().collect();
        if status != self.status {
            self.status = status;
            changed = true;
        }
        if done.files != self.files {
            self.files = done.files;
            changed = true;
        }
        if done.fetchable != self.fetchable {
            self.fetchable = done.fetchable;
            changed = true;
        }
        changed
    }

    /// See [`Done::fetchable`].
    pub(crate) fn fetchable(&self) -> &FxHashSet<String> {
        &self.fetchable
    }

    /// The workspace files the imports are read from ([`imports_file`]).
    pub(crate) fn files(&self) -> &FxHashSet<PathBuf> {
        &self.files
    }

    /// The status of every import asked for so far, by IRI.
    pub(crate) fn statuses(&self) -> &FxHashMap<String, Status> {
        &self.status
    }
}

/// Whether `iri` is in a [`Done::fetchable`] set.
pub(crate) fn fetchable_in(set: &FxHashSet<String>, iri: &str) -> bool {
    set.contains(norm(iri))
}

/// Diagnostics on the imports of `a`: information on one not loaded
/// (`unresolved-import`), a warning on one with an error in it
/// (`import-truncated`). The status of each import is looked up by `status`;
/// an unresolved one is marked with whether `fetchable` says Fetch can load
/// it ([`FixData::Fetch`](crate::features::quickfix::FixData)), when it is
/// or its IRI is a web address.
pub fn diagnostics_with<'s>(
    a: &Analysis,
    enc: Encoding,
    status: impl Fn(&str) -> Option<&'s Status>,
    fetchable: impl Fn(&str) -> bool,
) -> Vec<Diagnostic> {
    // A document with no `owl:imports` written has no import triple, but
    // in a syntax that writes the keyword `Import`.
    if !a.parsed.syntax.has_keyword_header() && !a.refs_by_iri.contains_key(OWL_IMPORTS) {
        return vec![];
    }
    let p = preds();
    a.parsed
        .triples
        .iter()
        .filter(|t| t.p == p.imports)
        .filter_map(|t| {
            let Node::Iri(o) = &t.o else { return None };
            let (severity, code, message) = match status(o)? {
                Status::Unresolved(m) => (DiagnosticSeverity::INFORMATION, UNRESOLVED, m),
                Status::Truncated(_, m) => (DiagnosticSeverity::WARNING, TRUNCATED, m),
                Status::Local | Status::Loaded(_) => return None,
            };
            let mut d = Diagnostic {
                range: a.range(enc, t.o_span),
                severity: Some(severity),
                code: Some(NumberOrString::String(code.into())),
                source: Some(SOURCE.to_string()),
                message: message.clone(),
                ..Default::default()
            };
            if code == UNRESOLVED
                && let fetch = fetchable(o)
                && (fetch || is_web(without_fragment(o)))
            {
                FixData::Fetch { fetch }.attach(&mut d);
            }
            Some(d)
        })
        .collect()
}

#[cfg(test)]
thread_local! {
    /// The triples [`fetch_actions`] looked at on this thread: a clock
    /// cannot tell the work from a slow machine.
    static FETCH_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// "Fetch <iri> and cache it" quick fixes for the unresolved imports among the
/// diagnostics of `params` that are web IRIs or marked fetchable (an import a
/// catalog maps to a web URL); each runs [`FETCH_COMMAND`].
pub(crate) fn fetch_actions(
    a: &Analysis,
    enc: Encoding,
    params: &CodeActionParams,
) -> Vec<CodeActionOrCommand> {
    let only = params.context.only.as_deref();
    if !crate::features::refactor::wanted(only, &CodeActionKind::QUICKFIX) {
        return vec![];
    }
    let p = preds();
    // The `owl:imports` objects by range, made on the first diagnostic
    // that needs it; the first triple at a range wins.
    let mut imports: Option<FxHashMap<lsp_types::Range, _>> = None;
    let mut out = Vec::new();
    for d in &params.context.diagnostics {
        if d.source.as_deref() != Some(SOURCE)
            || d.code != Some(NumberOrString::String(UNRESOLVED.into()))
        {
            continue;
        }
        let imports = imports.get_or_insert_with(|| {
            let mut by_range = FxHashMap::default();
            #[cfg(test)]
            FETCH_WORK.with(|w| w.set(w.get() + a.parsed.triples.len()));
            for t in &a.parsed.triples {
                if let Node::Iri(o) = &t.o
                    && t.p == p.imports
                {
                    by_range.entry(a.range(enc, t.o_span)).or_insert(*o);
                }
            }
            by_range
        });
        let Some(&iri) = imports.get(&d.range) else {
            continue;
        };
        // A client may send the diagnostic back without its mark.
        let fetch = match FixData::of(d) {
            Some(FixData::Fetch { fetch }) => fetch,
            _ => is_web(without_fragment(&iri)),
        };
        if !fetch {
            continue;
        }
        out.push(CodeActionOrCommand::CodeAction(CodeAction {
            title: format!("Fetch {iri} and cache it"),
            kind: Some(CodeActionKind::QUICKFIX),
            diagnostics: Some(vec![d.clone()]),
            command: Some(Command {
                title: format!("Fetch {iri} and cache it"),
                command: FETCH_COMMAND.to_string(),
                arguments: Some(vec![serde_json::Value::String(iri.to_string())]),
            }),
            ..Default::default()
        }));
    }
    out
}

// ---- cache ----

/// The per-user cache directory of turtle-lsp: `$TURTLE_LSP_CACHE_DIR`, else
/// `~/Library/Caches/turtle-lsp` (macOS), `%LOCALAPPDATA%\turtle-lsp`
/// (Windows), `$XDG_CACHE_HOME/turtle-lsp` or `~/.cache/turtle-lsp`.
pub(crate) fn cache_dir() -> Option<PathBuf> {
    let var = |k: &str| {
        std::env::var_os(k)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    if let Some(d) = var("TURTLE_LSP_CACHE_DIR") {
        return Some(d);
    }
    let home = || var(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    let base = if cfg!(target_os = "macos") {
        home()?.join("Library").join("Caches")
    } else if cfg!(windows) {
        var("LOCALAPPDATA")?
    } else {
        var("XDG_CACHE_HOME").or_else(|| home().map(|h| h.join(".cache")))?
    };
    Some(base.join("turtle-lsp"))
}

/// The import cache: [`cache_dir`]`/imports`.
pub(crate) fn import_cache_dir() -> Option<PathBuf> {
    cache_dir().map(|d| d.join("imports"))
}

fn without_fragment(iri: &str) -> &str {
    iri.split_once('#').map_or(iri, |(b, _)| b)
}

/// The IRI used to match imports, ontology IRIs and catalog entries: an
/// ontology is often named `.../onto#` and imported as `.../onto`.
fn norm(iri: &str) -> &str {
    iri.trim_end_matches(['#', '/'])
}

mod catalog;
mod load;
mod ntriples;
mod worker;

#[cfg(not(target_arch = "wasm32"))]
use worker::CRASHED;
use worker::{Memo, NO_THREAD, failed, resolve, worker};

pub use catalog::parse_catalog;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use load::fs_policy;
pub use load::sniff;
pub(crate) use load::{fs_policy_path, is_network_path, jsonld_copy_base};
pub use ntriples::{functional_to_ntriples, owl_xml_to_ntriples, rdf_xml_to_ntriples};

/// Whether web fetches may reach internal addresses: set by the environment
/// (`fetch::ALLOW_PRIVATE_ENV`), never by a file of the workspace.
#[cfg(not(target_arch = "wasm32"))]
fn allow_private_hosts() -> bool {
    crate::fetch::Policy::from_env().allow_private
}

#[cfg(target_arch = "wasm32")]
fn allow_private_hosts() -> bool {
    false
}

#[cfg(test)]
mod testing {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Arc;

    pub(crate) fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("turtle-imports-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// A local HTTP server: `/ok*` answers Turtle, anything else 404. Returns
    /// its base URL and the log of requested paths.
    pub(crate) fn serve() -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
        serve_with(|path| {
            if path.starts_with("/ok") {
                document(
                    "text/turtle",
                    "<#T> a <http://www.w3.org/2002/07/owl#Class> .\n",
                )
            } else {
                NOT_FOUND.into()
            }
        })
    }

    pub(crate) const NOT_FOUND: &str =
        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

    /// A 200 response with `body` of `content_type`.
    pub(crate) fn document(content_type: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    /// A local HTTP server; `route` turns a request path into the whole
    /// response. Returns its base URL and the log of requested paths.
    pub(crate) fn serve_with(
        route: impl Fn(&str) -> String + Send + 'static,
    ) -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let log = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = log.clone();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]);
                let path = head.split(' ').nth(1).unwrap_or("").to_string();
                seen.lock().unwrap().push(path.clone());
                let _ = stream.write_all(route(&path).as_bytes());
            }
        });
        (base, log)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unresolved_imports_get_an_information_diagnostic() {
        let text = "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n<http://ex.com/me> owl:imports <http://ex.com/x>, <http://ex.com/y> .\n";
        let a = Analysis::new(
            "file:///d.ttl".into(),
            text,
            Arc::new(PrefixMap::default()),
            false,
        );
        let missing = Status::Unresolved("nope".into());
        let ok = Status::Local;
        let d = diagnostics_of(&a, |i| Some(if i.ends_with('x') { &missing } else { &ok }));
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].severity, Some(DiagnosticSeverity::INFORMATION));
        assert_eq!(d[0].range.start.character, 31);
        assert_eq!(d[0].message, "nope");
    }

    /// An OWL Functional document writes `Import( … )`, no `owl:imports`:
    /// its imports get their diagnostics all the same, at the IRI.
    #[test]
    fn the_imports_of_a_functional_document_are_diagnosed_at_their_iri() {
        let text = "Ontology(<http://ex.com/me>\nImport(<http://ex.com/x>)\nImport(<http://ex.com/y>)\n)\n";
        let a = Analysis::new("file:///d.ofn".into(), text, Arc::default(), false);
        assert!(a.parsed.errors.is_empty(), "{:?}", a.parsed.errors);
        let missing = Status::Unresolved("nope".into());
        let ok = Status::Loaded("/w/y.owl".into());
        let d = diagnostics_of(&a, |i| Some(if i.ends_with('x') { &missing } else { &ok }));
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].code, Some(NumberOrString::String(UNRESOLVED.into())));
        assert_eq!(
            (d[0].range.start, d[0].range.end),
            (
                lsp_types::Position::new(1, 7),
                lsp_types::Position::new(1, 24)
            )
        );
    }

    /// An OWL/XML document writes `<Import>`, no `owl:imports`: its imports
    /// get their diagnostics all the same, at the content of the element.
    #[test]
    fn the_imports_of_an_owl_xml_document_are_diagnosed_at_their_content() {
        let text = "<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\" ontologyIRI=\"http://ex.com/me\">\n<Import>http://ex.com/x</Import>\n<Import> http://ex.com/y </Import>\n<Import>http://ex.com/z</Import>\n</Ontology>\n";
        let a = Analysis::new("file:///d.owx".into(), text, Arc::default(), false);
        assert_eq!(a.parsed.syntax, syntax::Syntax::OwlXml);
        assert!(a.parsed.errors.is_empty(), "{:?}", a.parsed.errors);
        assert!(!a.refs_by_iri.contains_key(OWL_IMPORTS));
        let missing = Status::Unresolved("nope".into());
        let part = Status::Truncated("/w/y.owl".into(), "cut".into());
        let ok = Status::Loaded("/w/z.owl".into());
        let d = diagnostics_of(&a, |i| {
            Some(match i.as_bytes().last() {
                Some(b'x') => &missing,
                Some(b'y') => &part,
                _ => &ok,
            })
        });
        let got: Vec<_> = d
            .iter()
            .map(|d| {
                let NumberOrString::String(code) = d.code.clone().unwrap() else {
                    unreachable!()
                };
                (code, d.severity, d.range.start, d.range.end)
            })
            .collect();
        let at = |l, c| lsp_types::Position::new(l, c);
        assert_eq!(
            got,
            [
                (
                    UNRESOLVED.to_string(),
                    Some(DiagnosticSeverity::INFORMATION),
                    at(1, 8),
                    at(1, 23)
                ),
                (
                    TRUNCATED.to_string(),
                    Some(DiagnosticSeverity::WARNING),
                    at(2, 9),
                    at(2, 24)
                ),
            ]
        );
    }

    #[test]
    fn an_import_loaded_in_part_gets_a_warning_and_no_fetch() {
        let text =
            format!("<http://ex.com/me> <{OWL_IMPORTS}> <http://ex.com/x>, <http://ex.com/y> .\n");
        let a = Analysis::new("file:///d.ttl".into(), &text, Arc::default(), false);
        let part = Status::Truncated("/w/x.owl".into(), "cut".into());
        let whole = Status::Loaded("/w/y.owl".into());
        let d = diagnostics_of(&a, |i| Some(if i.ends_with('x') { &part } else { &whole }));
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].severity, Some(DiagnosticSeverity::WARNING));
        assert_eq!(d[0].code, Some(NumberOrString::String(TRUNCATED.into())));
        assert_eq!(d[0].message, "cut");
        assert_eq!(d[0].range.start.character, 59);
        let params = CodeActionParams {
            text_document: lsp_types::TextDocumentIdentifier {
                uri: "file:///d.ttl".parse().unwrap(),
            },
            range: d[0].range,
            context: lsp_types::CodeActionContext {
                diagnostics: d,
                ..Default::default()
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        assert!(fetch_actions(&a, Encoding::Utf16, &params).is_empty());
    }

    /// [`diagnostics_with`] in UTF-16, with nothing marked fetchable.
    fn diagnostics_of<'s>(
        a: &Analysis,
        status: impl Fn(&str) -> Option<&'s Status>,
    ) -> Vec<Diagnostic> {
        diagnostics_with(a, Encoding::Utf16, status, |i| is_web(without_fragment(i)))
    }

    #[test]
    fn fetch_actions_are_offered_on_unresolved_web_imports() {
        let text = format!(
            "<http://ex.com/me> <{OWL_IMPORTS}> <http://ex.com/x>, <urn:x:y>, <https://ex.com/z> .\n"
        );
        let a = Analysis::new(
            "file:///d.ttl".into(),
            &text,
            Arc::new(PrefixMap::default()),
            false,
        );
        let missing = Status::Unresolved("nope".into());
        let ok = Status::Local;
        let diags = diagnostics_of(&a, |i| Some(if i.ends_with('z') { &ok } else { &missing }));
        assert_eq!(diags.len(), 2);
        let mut params = CodeActionParams {
            text_document: lsp_types::TextDocumentIdentifier {
                uri: "file:///d.ttl".parse().unwrap(),
            },
            range: lsp_types::Range::default(),
            context: lsp_types::CodeActionContext {
                diagnostics: diags.clone(),
                ..Default::default()
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        let got = fetch_actions(&a, Encoding::Utf16, &params);
        assert_eq!(got.len(), 1, "{got:?}");
        let CodeActionOrCommand::CodeAction(action) = &got[0] else {
            panic!("{got:?}")
        };
        assert_eq!(action.title, "Fetch http://ex.com/x and cache it");
        assert_eq!(action.kind, Some(CodeActionKind::QUICKFIX));
        assert_eq!(action.diagnostics.as_deref(), Some(&diags[..1]));
        assert!(action.edit.is_none());
        let cmd = action.command.as_ref().unwrap();
        assert_eq!(cmd.command, FETCH_COMMAND);
        assert_eq!(
            cmd.arguments,
            Some(vec![serde_json::json!("http://ex.com/x")])
        );
        // A diagnostic on no import gets nothing.
        let mut moved = diags[0].clone();
        moved.range.start.character += 1;
        params.context.diagnostics = vec![moved];
        assert!(fetch_actions(&a, Encoding::Utf16, &params).is_empty());
        params.context.diagnostics = diags;
        params.context.only = Some(vec![CodeActionKind::REFACTOR]);
        assert!(fetch_actions(&a, Encoding::Utf16, &params).is_empty());
        params.context.only = Some(vec![CodeActionKind::QUICKFIX]);
        assert_eq!(fetch_actions(&a, Encoding::Utf16, &params).len(), 1);
        // A request with no unresolved import among its diagnostics gets nothing.
        let mut other = params.context.diagnostics[0].clone();
        other.code = Some(NumberOrString::String("unused-prefix".into()));
        params.context.diagnostics = vec![other];
        assert!(fetch_actions(&a, Encoding::Utf16, &params).is_empty());
    }

    /// Neon review of PR 12, finding 8: a web IRI that a catalog maps to a
    /// missing local file is no Fetch: the catalog's file is what loads.
    #[test]
    fn no_fetch_for_a_web_import_that_a_catalog_maps_to_a_file() {
        let text = format!("<http://ex.com/me> <{OWL_IMPORTS}> <http://ex.com/x> .\n");
        let a = Analysis::new("file:///d.ttl".into(), &text, Arc::default(), false);
        let missing = Status::Unresolved("the catalog's file is missing".into());
        let diags = diagnostics_with(&a, Encoding::Utf16, |_| Some(&missing), |_| false);
        assert_eq!(diags.len(), 1);
        let params = CodeActionParams {
            text_document: lsp_types::TextDocumentIdentifier {
                uri: "file:///d.ttl".parse().unwrap(),
            },
            range: lsp_types::Range::default(),
            context: lsp_types::CodeActionContext {
                diagnostics: diags,
                ..Default::default()
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        let got = fetch_actions(&a, Encoding::Utf16, &params);
        assert!(got.is_empty(), "{got:?}");
    }

    /// B2/T7/b2-T7-14: one code-action request with the diagnostics of N
    /// unresolved web imports does work in proportion to N: each diagnostic
    /// is looked up among the imports, not searched for from the first
    /// triple. Counted ([`FETCH_WORK`]), not timed: double the imports, at
    /// most 2.05 times the work. One import per line. The search before
    /// 08/08 counted 500,500, 2,001,000 and 8,002,000 at 1,000, 2,000 and
    /// 4,000 imports; now 1,000, 2,000 and 4,000.
    #[test]
    fn fetch_actions_do_work_in_proportion() {
        let missing = Status::Unresolved("nope".into());
        let work = |n: usize| {
            let text: String = (0..n)
                .map(|i| format!("<http://ex.com/me> <{OWL_IMPORTS}> <http://ex.com/o{i}> .\n"))
                .collect();
            let a = Analysis::new(
                "file:///d.ttl".into(),
                &text,
                Arc::new(PrefixMap::default()),
                false,
            );
            let diagnostics = diagnostics_of(&a, |_| Some(&missing));
            assert_eq!(diagnostics.len(), n);
            let params = CodeActionParams {
                text_document: lsp_types::TextDocumentIdentifier {
                    uri: "file:///d.ttl".parse().unwrap(),
                },
                range: lsp_types::Range::default(),
                context: lsp_types::CodeActionContext {
                    diagnostics,
                    ..Default::default()
                },
                work_done_progress_params: Default::default(),
                partial_result_params: Default::default(),
            };
            FETCH_WORK.with(|w| w.set(0));
            let got = fetch_actions(&a, Encoding::Utf16, &params);
            assert_eq!(got.len(), n);
            FETCH_WORK.with(|w| w.get())
        };
        let counts: Vec<usize> = [1_000, 2_000, 4_000].map(work).to_vec();
        for pair in counts.windows(2) {
            assert!(
                pair[1] as f64 <= 2.05 * pair[0] as f64,
                "work for 1,000, 2,000 and 4,000 imports: {counts:?}"
            );
        }
    }

    #[test]
    fn fetch_sends_a_job_that_allows_and_refetches_the_import() {
        let mut k = Knowledge::default();
        let text = format!("<http://ex.com/me> <{OWL_IMPORTS}> <http://ex.com/other> .\n");
        k.set(
            "file:///a.ttl",
            Source::Disk,
            Arc::new(Analysis::new(
                "file:///a.ttl".into(),
                &text,
                Arc::new(PrefixMap::default()),
                false,
            )),
        );
        let mut imports = Imports::new();
        imports.cache = None;
        imports.sync(&k, &[], false, Arc::default());
        let g = imports.generation;
        imports.fetch("http://ex.com/other");
        imports.fetch("http://ex.com/other");
        imports.sync(&k, &[], false, Arc::default());
        assert_eq!(imports.generation, g + 1);
        assert_eq!(
            imports.last.as_ref().unwrap().fetch,
            ["http://ex.com/other"]
        );
        assert!(imports.refetch.is_empty());
        // Asking again sends another job, though the request is the same.
        imports.fetch("http://ex.com/other");
        imports.sync(&k, &[], false, Arc::default());
        assert_eq!(imports.generation, g + 2);
        // So do other settings prefixes.
        let prefixes: PrefixMap = [("ex".into(), "http://ex.com/".into())]
            .into_iter()
            .collect();
        imports.sync(&k, &[], false, Arc::new(prefixes.clone()));
        assert_eq!(imports.generation, g + 3);
        assert!(imports.sync(&k, &[], false, Arc::new(prefixes)).is_none());
        assert_eq!(imports.generation, g + 3);
    }

    /// Knowledge with one document importing each of `iris`.
    fn importing(iris: &[&str]) -> Knowledge {
        let mut k = Knowledge::default();
        let text: String = iris
            .iter()
            .map(|i| format!("<http://ex.com/me> <{OWL_IMPORTS}> <{i}> .\n"))
            .collect();
        k.set(
            "file:///a.ttl",
            Source::Disk,
            Arc::new(Analysis::new(
                "file:///a.ttl".into(),
                &text,
                Arc::default(),
                false,
            )),
        );
        k
    }

    fn unresolved_with(imports: &Imports, iri: &str, what: &str) -> bool {
        matches!(imports.status(iri), Some(Status::Unresolved(why)) if why.contains(what))
    }

    #[test]
    fn a_panic_resolving_imports_ends_that_pass_unresolved_and_the_worker_goes_on() {
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let mut k = importing(&["http://ex.com/turtle-lsp-test-panic"]);
        let mut imports = Imports::new();
        imports.cache = None;
        assert!(imports.sync(&k, &[], false, Arc::default()).is_none());
        assert!(imports.busy());
        let done = imports
            .results()
            .recv_timeout(Duration::from_secs(10))
            .unwrap();
        std::panic::set_hook(hook);
        assert!(imports.apply(done, &mut k));
        // Not busy: the progress shown for it can end.
        assert!(!imports.busy());
        assert!(unresolved_with(
            &imports,
            "http://ex.com/turtle-lsp-test-panic",
            "internal error"
        ));
        // The same worker answers the next pass.
        let k = importing(&["http://ex.com/other"]);
        imports.retry();
        assert!(imports.sync(&k, &[], false, Arc::default()).is_none());
        let done = imports
            .results()
            .recv_timeout(Duration::from_secs(10))
            .unwrap();
        assert_eq!(done.generation, imports.generation);
        assert!(
            done.status.iter().all(
                |(_, s)| !matches!(s, Status::Unresolved(why) if why.contains("internal error"))
            )
        );
    }

    #[test]
    fn a_dead_worker_ends_the_pass_it_died_in_and_the_next_change_starts_another() {
        let mut k = importing(&["http://ex.com/lost"]);
        let mut imports = Imports::new();
        imports.cache = None;
        // Nothing runs yet: a disconnected channel answers nothing.
        assert!(imports.received(Err(RecvError)).is_none());
        assert!(imports.sync(&k, &[], false, Arc::default()).is_none());
        assert!(imports.busy());
        // The worker is gone before it answered (here: we stop listening).
        let done = imports.received(Err(RecvError)).expect("the pass ends");
        assert!(imports.apply(done, &mut k));
        assert!(!imports.busy(), "progress would never end");
        assert!(unresolved_with(&imports, "http://ex.com/lost", "stopped"));
        // Its channel is closed: the main loop is not woken again.
        assert!(imports.results().try_recv().is_err());
        assert!(matches!(
            imports.results().recv_timeout(Duration::from_millis(20)),
            Err(crossbeam_channel::RecvTimeoutError::Timeout)
        ));
        // A worker that ends while idle changes nothing.
        assert!(imports.received(Err(RecvError)).is_none());
        // A change of the imports starts a new worker, which answers.
        let k = importing(&["http://ex.com/lost", "http://ex.com/new"]);
        imports.retry();
        assert!(imports.sync(&k, &[], false, Arc::default()).is_none());
        let done = imports
            .results()
            .recv_timeout(Duration::from_secs(10))
            .unwrap();
        assert_eq!(done.generation, imports.generation);
    }

    #[test]
    fn workspace_ontologies_and_imports_are_found() {
        let mut k = Knowledge::default();
        let none = Arc::new(PrefixMap::default());
        let text = format!(
            "<http://ex.com/me> a <{OWL_ONTOLOGY}> ; <{OWL_VERSION_IRI}> <http://ex.com/me/1.0> ; <{OWL_IMPORTS}> <http://ex.com/me#>, <http://ex.com/other> .\n"
        );
        k.set(
            "file:///a.ttl",
            Source::Disk,
            Arc::new(Analysis::new("file:///a.ttl".into(), &text, none, false)),
        );
        let mut imports = Imports::new();
        imports.cache = None;
        assert!(imports.sync(&k, &[], false, Arc::default()).is_none());
        let req = imports.last.clone().unwrap();
        assert_eq!(req.imports, ["http://ex.com/me#", "http://ex.com/other"]);
        assert_eq!(req.local, ["http://ex.com/me", "http://ex.com/me/1.0"]);
        // Nothing changed: no new job.
        let g = imports.generation;
        imports.seen = None;
        assert!(imports.sync(&k, &[], false, Arc::default()).is_none());
        assert_eq!(imports.generation, g);
        let done = imports
            .results()
            .recv_timeout(Duration::from_secs(10))
            .unwrap();
        assert!(imports.apply(done, &mut k));
        assert_eq!(imports.status("http://ex.com/me#"), Some(&Status::Local));
        assert!(matches!(
            imports.status("http://ex.com/other"),
            Some(Status::Unresolved(_))
        ));
        // Without imports the answer is immediate.
        k.remove("file:///a.ttl");
        let done = imports.sync(&k, &[], false, Arc::default()).unwrap();
        assert!(imports.apply(done, &mut k));
        assert!(imports.status("http://ex.com/other").is_none());
    }

    /// A Functional document writes its header and imports with keywords,
    /// not the IRIs `owl:Ontology`, `owl:imports` and `owl:versionIRI`, so
    /// no reference names them: its ontology and imports are found all the
    /// same, and a Turtle import of its ontology is local.
    #[test]
    fn functional_ontologies_and_imports_are_found() {
        let mut k = Knowledge::default();
        let none = Arc::new(PrefixMap::default());
        let lib = "Ontology(<http://ex.com/lib> <http://ex.com/lib/1.0>\nImport(<http://ex.com/absent>)\nDeclaration(Class(<http://ex.com/A>))\n)\n";
        let app = format!("<http://ex.com/app> <{OWL_IMPORTS}> <http://ex.com/lib> .\n");
        for (uri, text) in [("file:///lib.ofn", lib), ("file:///app.ttl", &app)] {
            let a = Analysis::new(uri.into(), text, none.clone(), false);
            assert!(a.parsed.errors.is_empty(), "{:?}", a.parsed.errors);
            k.set(uri, Source::Disk, Arc::new(a));
        }
        let mut imports = Imports::new();
        imports.cache = None;
        assert!(imports.sync(&k, &[], false, Arc::default()).is_none());
        let req = imports.last.clone().unwrap();
        assert_eq!(req.imports, ["http://ex.com/absent", "http://ex.com/lib"]);
        assert_eq!(req.local, ["http://ex.com/lib", "http://ex.com/lib/1.0"]);
    }

    /// An OWL/XML document writes its header and imports as an element and
    /// attributes, so no reference names `owl:Ontology`, `owl:imports` or
    /// `owl:versionIRI`: a document with only `<Import>` elements is
    /// collected all the same, and a Turtle import of its ontology is local.
    #[test]
    fn owl_xml_ontologies_and_imports_are_found() {
        let mut k = Knowledge::default();
        let none = Arc::new(PrefixMap::default());
        let lib = "<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\" ontologyIRI=\"http://ex.com/lib\" versionIRI=\"http://ex.com/lib/1.0\">\n<Import>http://ex.com/absent</Import>\n<Import>http://ex.com/other</Import>\n</Ontology>\n";
        let app = format!("<http://ex.com/app> <{OWL_IMPORTS}> <http://ex.com/lib> .\n");
        for (uri, text) in [("file:///lib.owx", lib), ("file:///app.ttl", &app)] {
            let a = Analysis::new(uri.into(), text, none.clone(), false);
            assert!(a.parsed.errors.is_empty(), "{:?}", a.parsed.errors);
            k.set(uri, Source::Disk, Arc::new(a));
        }
        let owx = k.get("file:///lib.owx").unwrap();
        assert_eq!(owx.parsed.syntax, syntax::Syntax::OwlXml);
        for iri in [OWL_IMPORTS, OWL_ONTOLOGY, OWL_VERSION_IRI] {
            assert!(!owx.refs_by_iri.contains_key(iri), "{iri}");
        }
        let mut imports = Imports::new();
        imports.cache = None;
        assert!(imports.sync(&k, &[], false, Arc::default()).is_none());
        let req = imports.last.clone().unwrap();
        assert_eq!(
            req.imports,
            [
                "http://ex.com/absent",
                "http://ex.com/lib",
                "http://ex.com/other"
            ]
        );
        assert_eq!(req.local, ["http://ex.com/lib", "http://ex.com/lib/1.0"]);
    }

    /// The browser loads nothing, and fetches a web import itself: Fetch
    /// stays offered there (Neon review of PR 12, finding 8).
    #[test]
    fn in_the_browser_fetch_can_load_the_web_imports() {
        let mut k = Knowledge::default();
        let text =
            format!("<http://ex.com/app> <{OWL_IMPORTS}> <https://ex.com/o#>, <urn:x:y> .\n");
        let a = Analysis::new("file:///app.ttl".into(), &text, Arc::default(), false);
        k.set("file:///app.ttl", Source::Disk, Arc::new(a));
        let mut imports = Imports::with_spawn(Spawn::Inline);
        let done = imports.sync(&k, &[], false, Arc::default()).unwrap();
        assert_eq!(done.status.len(), 2, "{:?}", done.status);
        assert!(fetchable_in(&done.fetchable, "https://ex.com/o#"));
        assert!(!fetchable_in(&done.fetchable, "urn:x:y"));
    }
}
