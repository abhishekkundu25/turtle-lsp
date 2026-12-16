//! LSP main loop.
//!
//! Single-threaded state, with two kinds of background work:
//! - the initial workspace index is built on a separate thread (in parallel via
//!   rayon) and merged when it arrives, so `initialize` answers immediately;
//!   indexed files parsed again after a `prefixes.ttl` change come the same way;
//! - diagnostics are published only after the incoming queue is drained, so a
//!   burst of keystrokes costs one analysis, not one per keystroke.
//!
//! The loop runs on a thread with a large stack (`main`), so a deeply nested
//! document cannot overflow it. Each thing it wakes for (a message, a worker's
//! answer, a timer) and each phase after a batch runs on its own under
//! [`guard`]: a bug in one is reported on stderr and the session goes on. The
//! documents themselves are analyzed under a guard too (`Workspace`): a
//! document whose analysis panics shows an internal-error diagnostic. Threads
//! start through `worker::Spawn` (inline when embedded, where there are no
//! threads) and their answers come back through `worker::Feed`; the timers
//! are keyed in `timers::Timers`.
//!
//! The queue is drained as one batch before anything is answered, so a request
//! whose `$/cancelRequest` is already queued is never computed.
//!
//! Diagnostics are pushed (`publishDiagnostics`), or pulled
//! (`textDocument/diagnostic`) when the client supports that. Pulled reports
//! carry a result id made of the document version and the knowledge
//! generation: anything outside the document that can change its diagnostics
//! (prefixes.ttl, the disk index, settings) bumps the generation.
//!
//! Requests are answered by `ide::Session`, which routes each by document
//! kind: RDF documents to `features`, SPARQL documents to
//! `sparql::features`; neither runs on the other.
//! The requests beyond the standard (`turtle/graph`, `turtle/query`) are
//! in `extensions`, listed under `experimental`; each runs on a thread of
//! its own and answers from there.
//!
//! The server's state is in groups, each a struct of its own that the server
//! drives: `progress` (work-done progress), `shacl` (validation scheduling
//! and results), `reasoning` (reasoning runs and their findings), `hovers` (hovers held until their proofs are found), `refresh` (pulled-diagnostics result ids and refresh
//! requests), `layers` (the settings and their layers) and `index` (the
//! workspace index as it arrives). They send to the client through
//! `client::Client`, the connection's sender and request ids.
//!
//! The connection is `wire`'s: a request's result goes out as JSON text,
//! never as a `serde_json::Value`, through one ordered channel to a writer
//! thread, with the bytes lsp-server would write. Embedded, the host gets
//! `lsp_server::Message`s as before.

use crate::analysis::Encoding;
use crate::clock::Instant;
use crate::diagnose::DiagnosticInputs;
use crate::extensions::{self, run_query};
use crate::features::{diagnostics, navigation, shacl_validate};
use crate::ide;
use crate::settings::{SETTINGS_FILE, Settings};
use crate::workspace::{
    Change, Dirty, DocKind, Effects, Workspace, is_import_source, is_sparql_path, normalize_uri,
    uri_to_path,
};
#[cfg(not(target_arch = "wasm32"))]
use crossbeam_channel::unbounded;
use crossbeam_channel::{Receiver, Sender, never};
use lsp_server::{ErrorCode, Message, Notification, Request, RequestId, Response};
use lsp_types::notification::Notification as _;
use lsp_types::request::Request as _;
use lsp_types::*;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

mod caps;
pub(crate) mod client;
#[cfg(not(target_arch = "wasm32"))]
mod client_process;
mod embedded;
mod hovers;
mod index;
mod layers;
pub(crate) mod progress;
mod reasoning;
mod refresh;
mod registrations;
mod results;
mod shacl;
mod timers;
pub(crate) mod wire;
use crate::worker;
mod workspace_diagnostics;

use caps::ClientCaps;
use client::Client;
pub use embedded::Embedded;
use index::Index;
use layers::Layers;
use progress::{Progress, Work};
use refresh::Refresh;
use shacl::Shacl;
use timers::{Timer, Timers};
use wire::Out;
use worker::{Fed, Feed, Spawn};

/// Pause after a described-set change before other documents are refreshed.
const DESCRIBED_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(300);

/// How long a client that has sent `shutdown` is waited for to send `exit`.
const EXIT_WAIT: Duration = Duration::from_secs(30);

/// The stack of the thread that runs the main loop (see `main`): deep
/// documents nest deeply, and the OS default (1 MiB on Windows) is too
/// little for the deepest the parsers accept.
pub const MAIN_STACK: usize = 64 << 20;

/// Stack of the threads that parse and analyze.
pub(crate) const WORKER_STACK: usize = 16 << 20;

/// How the session ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ended {
    /// `shutdown`, then `exit`.
    Exit,
    /// `exit` without `shutdown`.
    ExitWithoutShutdown,
    /// The client closed the connection.
    ClientGone,
    /// The client's process is gone and its pipe is open
    /// ([`client_process`]): the reader is blocked on it, so leave it.
    #[cfg(not(target_arch = "wasm32"))]
    ClientProcessGone,
    /// `shutdown` came and `exit` did not, within [`EXIT_WAIT`]. The reader
    /// of the connection is blocked on the client's pipe: leave it.
    ShutdownTimedOut,
}

impl Ended {
    /// The process should exit with code 0 (the LSP spec asks 1 otherwise).
    #[cfg(not(target_arch = "wasm32"))]
    fn clean(self) -> bool {
        self == Ended::Exit
    }
}

/// Pause after the last edit before the workspace is validated (`shacl.onType`).
const SHACL_TYPING_DEBOUNCE: Duration = Duration::from_secs(1);

/// The environment variable that, set to `1`, makes the server parse each
/// edited document both ways (the statement splice and in full) and log how
/// each analysis was parsed and the first difference (see
/// [`Workspace::set_check_incremental`]). For tests and debugging.
const CHECK_INCREMENTAL: &str = "TURTLE_LSP_CHECK_INCREMENTAL";

/// A SHACL run shows progress only once it has lasted this long.
const SHACL_PROGRESS_DELAY: Duration = Duration::from_millis(200);

/// Pause after the last edit before reasoning runs again.
const REASONING_TYPING_DEBOUNCE: Duration = Duration::from_secs(1);

/// A reasoning run shows progress only once it has lasted this long.
const REASONING_PROGRESS_DELAY: Duration = Duration::from_millis(200);

/// The environment variable that, set to `1`, makes a reasoning run show
/// its progress at once, not after [`REASONING_PROGRESS_DELAY`]: a test of
/// the progress then does not depend on how long a run takes. For tests.
const REASONING_PROGRESS_NOW: &str = "TURTLE_LSP_REASONING_PROGRESS_NOW";

/// The title of a reasoning run's progress.
const REASONING_TITLE: &str = "TurbOWL: reasoning…";

pub(crate) struct Server {
    client: Client,
    /// Every message read so far, queued as the reader reads them, so that
    /// a batch holds every message that has arrived.
    inbox: Receiver<Message>,
    /// Gets a message when the client's process is gone
    /// ([`client_process::watch`]).
    #[cfg(not(target_arch = "wasm32"))]
    client_gone: Receiver<()>,
    ws: Workspace,
    enc: Encoding,
    dirty: FxHashSet<String>,
    /// How the client spelled an open document's URI, when that differs
    /// from the key (`%7E` for `~`, `c%3A` for `C:`): diagnostics go back
    /// under the client's spelling.
    spelling: FxHashMap<String, String>,
    index: Index,
    /// The features registered dynamically, for the documents the server
    /// writes: none unless the client opted in (`registrations`).
    dynamic: registrations::Dynamic,
    /// What the client accepts in the answers.
    caps: ClientCaps,
    layers: Layers,
    refresh: Refresh,
    /// What waits for a time to come: acting on a described-set change (see
    /// `check_described`), validating and reasoning after typing stops
    /// (`shacl.onType`; each edit pushes it back), showing a long SHACL or
    /// reasoning run's progress.
    timers: Timers,
    imports: crate::imports::Imports,
    /// JSON-LD contexts fetched in the background (with `imports.network`),
    /// by URL, once each has arrived or failed.
    contexts: Feed<String>,
    shacl: Shacl,
    /// The reasoning state, which the reasoning thread writes and hovers
    /// read; `None` with reasoning off (`turtle.reasoning.rules`). Created
    /// and dropped as the setting turns reasoning on and off.
    reasoning: Option<Arc<crate::reasoning::Shared>>,
    /// The reasoning runs and their findings; idle with reasoning off.
    reasoning_runs: reasoning::Runs,
    /// A run shows its progress at once ([`REASONING_PROGRESS_NOW`]).
    reasoning_progress_now: bool,
    progress: Progress,
    /// How the jobs run: on threads, or inline when embedded in a host
    /// without threads (see [`Embedded`]), where the host drives the timers.
    spawn: Spawn,
    /// Diagnostics of the files that are not open (`diagnostics.workspace`).
    wsdiag: workspace_diagnostics::State,
    /// The "Run query" runs going on.
    queries: run_query::State,
    /// The extension requests that threads answer (`turtle/query`,
    /// `turtle/graph`).
    extension_runs: extensions::Runs,
    /// The hovers held until their proofs are found (`hovers`).
    hovers: hovers::Hovers,
    /// The workspace folders as `initialize` named them. The browser build
    /// has no file paths, so `ws.roots()` is empty there; a request that
    /// needs a folder of the workspace uses these.
    root_uris: Vec<String>,
    /// Tests: panic once after the next batch.
    #[cfg(test)]
    fault: bool,
}

impl Server {
    /// A server for the client's `initialize` params (`raw`), sending on
    /// `sender`, not started, with the initialize result to answer (JSON
    /// text) and the workspace roots. It reads no messages and indexes
    /// nothing: the caller wires both.
    #[allow(clippy::type_complexity)]
    fn configure(
        sender: Sender<Out>,
        raw: Value,
        spawn: Spawn,
    ) -> Result<(Server, String, Vec<PathBuf>), Box<dyn std::error::Error + Send + Sync>> {
        let params: InitializeParams = serde_json::from_value(raw.clone())?;
        let caps = ClientCaps::of(&params, &raw);
        let utf8 = params
            .capabilities
            .general
            .as_ref()
            .and_then(|g| g.position_encodings.as_ref())
            .is_some_and(|e| e.contains(&PositionEncodingKind::UTF8));
        let enc = if utf8 {
            Encoding::Utf8
        } else {
            Encoding::Utf16
        };
        let dynamic = registrations::Dynamic::of(&raw);
        // The spec names this `workspace.diagnostics`; lsp-types reads `diagnostic`.
        let refresh_support = ["diagnostics", "diagnostic"].iter().any(|k| {
            raw.pointer(&format!("/capabilities/workspace/{k}/refreshSupport"))
                .and_then(Value::as_bool)
                .unwrap_or(false)
        });
        // Pull only when the client can also be told to pull again: a change in one
        // file (prefixes.ttl, SHACL shapes) must reach every open document, and
        // without refresh a pull client keeps stale diagnostics. Push covers that.
        let pull = refresh_support
            && params
                .capabilities
                .text_document
                .as_ref()
                .is_some_and(|t| t.diagnostic.is_some());
        let display_refresh: Vec<_> = [
            (
                "inlayHint",
                lsp_types::request::InlayHintRefreshRequest::METHOD,
            ),
            (
                "semanticTokens",
                lsp_types::request::SemanticTokensRefresh::METHOD,
            ),
            // Reference counts, and the codeLens.references setting.
            ("codeLens", lsp_types::request::CodeLensRefresh::METHOD),
        ]
        .into_iter()
        .filter(|(k, _)| {
            raw.pointer(&format!("/capabilities/workspace/{k}/refreshSupport"))
                .and_then(Value::as_bool)
                .unwrap_or(false)
        })
        .map(|(_, m)| m)
        .collect();
        let work_done_progress = raw
            .pointer("/capabilities/window/workDoneProgress")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let flag = |pointer: &str| raw.pointer(pointer).and_then(Value::as_bool) == Some(true);
        // JSON Pointer writes the `/` of `turtle/queryResults` as `~1`.
        let results_pointer = format!(
            "/capabilities/experimental/{}",
            run_query::RESULTS_CAPABILITY.replace('/', "~1")
        );
        let delivery = if flag(&results_pointer) {
            run_query::Delivery::Object
        } else if flag("/capabilities/window/showDocument/support") {
            run_query::Delivery::Document
        } else {
            run_query::Delivery::Message
        };
        // The spec's `publishDiagnostics`, and for pull its `diagnostic` (3.18).
        let related_information = ["publishDiagnostics", "diagnostic"].iter().any(|k| {
            raw.pointer(&format!(
                "/capabilities/textDocument/{k}/relatedInformation"
            ))
            .and_then(Value::as_bool)
            .unwrap_or(false)
        });
        let config_pull = params
            .capabilities
            .workspace
            .as_ref()
            .and_then(|w| w.configuration)
            .unwrap_or(false);

        #[allow(deprecated)]
        let root_uris: Vec<String> = match params.workspace_folders.as_deref() {
            Some(folders) if !folders.is_empty() => {
                folders.iter().map(|f| f.uri.to_string()).collect()
            }
            _ => params.root_uri.iter().map(|u| u.to_string()).collect(),
        };
        let mut roots: Vec<PathBuf> = params
            .workspace_folders
            .iter()
            .flatten()
            .filter_map(|f| uri_to_path(f.uri.as_str()))
            .collect();
        #[allow(deprecated)]
        if roots.is_empty()
            && let Some(r) = params
                .root_uri
                .as_ref()
                .and_then(|u| uri_to_path(u.as_str()))
        {
            roots.push(r);
        }
        let file_settings = match spawn {
            Spawn::Thread => layers::read_file(roots.first()),
            Spawn::Inline => (Value::Null, None),
        };
        let init_options = params.initialization_options.clone().unwrap_or_default();
        let layers = Layers::new(file_settings, init_options, config_pull);
        let settings = layers.settings();
        // Embedded, every file is open.
        let wsdiag = workspace_diagnostics::State::new(
            settings.diagnostics_workspace && spawn == Spawn::Thread,
        );
        let mut ws = Workspace::new(roots.clone(), settings.prefixes.clone());
        // Until the client confirms its watchers (see `register_watchers`),
        // nothing reports new files.
        ws.set_rescan_sparql(true);
        ws.set_incremental(incremental(settings, spawn));
        ws.set_check_incremental(std::env::var(CHECK_INCREMENTAL).is_ok_and(|v| v == "1"));
        let contexts = use_network(&mut ws, settings.imports_network, spawn);

        let code_actions = caps.code_action_literals;
        let result = wire::encode(&Initialized::new(capabilities(
            enc,
            pull,
            dynamic,
            code_actions,
        )))?;

        let server = Server {
            client: Client::new(sender),
            inbox: never(),
            #[cfg(not(target_arch = "wasm32"))]
            client_gone: never(),
            ws,
            enc,
            dirty: FxHashSet::default(),
            spelling: FxHashMap::default(),
            index: Index::new(),
            dynamic,
            caps,
            // Before `layers` moves: `settings` borrows it.
            reasoning: crate::reasoning::Shared::when_on(settings, spawn),
            layers,
            queries: run_query::State::new(delivery, &display_refresh, spawn),
            refresh: Refresh::new(pull, refresh_support, display_refresh),
            timers: Timers::default(),
            imports: crate::imports::Imports::with_spawn(spawn),
            contexts,
            shacl: Shacl::default(),
            reasoning_runs: reasoning::Runs::new(related_information),
            reasoning_progress_now: std::env::var(REASONING_PROGRESS_NOW).is_ok_and(|v| v == "1"),
            progress: Progress::new(work_done_progress),
            wsdiag,
            root_uris,
            extension_runs: extensions::Runs::default(),
            hovers: hovers::Hovers::default(),
            spawn,
            #[cfg(test)]
            fault: false,
        };
        Ok((server, result, roots))
    }
}

/// Whether edits are parsed with the statement splice: as the settings say,
/// but not embedded (the browser engine parses in full, as `check` does).
fn incremental(settings: &Settings, spawn: Spawn) -> bool {
    settings.parse_incremental && spawn == Spawn::Thread
}

/// Load JSON-LD contexts with the network when `network` is on: in the
/// background, so the main loop never waits for a fetch (inline when
/// embedded, where there are no threads). The receiver names each context
/// fetched.
fn use_network(ws: &mut Workspace, network: bool, spawn: Spawn) -> Feed<String> {
    #[cfg(not(target_arch = "wasm32"))]
    if network && spawn == Spawn::Thread {
        let (loader, fetched) =
            crate::jsonld::loader::DesktopLoader::in_background(crate::imports::import_cache_dir());
        ws.set_context_loader(Arc::new(loader));
        return Feed::open(fetched);
    }
    let _ = spawn;
    ws.set_network(network);
    Feed::default()
}

/// Returns whether the session ended cleanly (`shutdown` then `exit`); the
/// process should exit with code 1 otherwise, as the LSP spec asks.
#[cfg(not(target_arch = "wasm32"))]
pub fn run() -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
    // Workspace files are parsed on rayon threads; give them room beyond the
    // 2 MB default (parser nesting is bounded, this is defence in depth).
    let _ = rayon::ThreadPoolBuilder::new()
        .stack_size(8 << 20)
        .build_global();
    let (out, inbox, io) = wire::stdio()?;
    let (id, raw) = wire::initialize_start(&out, &inbox)?;
    let client_process = raw.get("processId").and_then(Value::as_u64);

    let (mut server, result, roots) = Server::configure(out.clone(), raw, Spawn::Thread)?;
    wire::initialize_finish(&out, &inbox, id, result)?;
    // The server holds a sender from here (and an extension's thread while
    // it runs), and the connection's reader holds one: the writer ends with
    // them.
    drop(out);

    // Index the workspace in the background. What changes on disk meanwhile
    // is remembered, so that the index does not undo it when it lands.
    server.ws.expect_initial_index();
    let (tx, index_rx) = unbounded();
    let prefixes = server.ws.settings_prefixes().clone();
    // The same context loader: a context is fetched once, in the background.
    let contexts = server.ws.shared_contexts();
    let failed = tx.clone();
    let started = server.spawn.run(
        "index",
        WORKER_STACK,
        move || {
            let mut tmp = Workspace::new(roots.clone(), prefixes);
            tmp.use_shared_contexts(contexts);
            let files = Workspace::scan_roots(&roots);
            tmp.parse_paths(files)
        },
        move |files| {
            let _ = tx.send(files);
        },
    );
    if let Err(e) = started {
        let _ = failed.send(Err(format!(
            "turtle-lsp could not start its indexing thread: {e}"
        )));
    }
    server.index.expect(index_rx);

    server.inbox = inbox;
    server.client_gone = client_process::watch(client_process);

    let ended = server.main_loop()?;
    // The writer thread ends only when every sender is gone; joining while the
    // server still holds one would keep the process alive forever after the
    // editor disappears (stdin closed without shutdown/exit).
    drop(server);
    end_session(ended, || io.join())
}

/// Wait for the connection's threads, unless the client sent `shutdown` and
/// never `exit`, or its process is gone: the reader waits on a pipe that
/// stays open, and the process ends without it. Whether the session ended
/// cleanly.
#[cfg(not(target_arch = "wasm32"))]
fn end_session<E>(
    ended: Ended,
    join: impl FnOnce() -> Result<(), E>,
) -> Result<bool, Box<dyn std::error::Error + Send + Sync>>
where
    Box<dyn std::error::Error + Send + Sync>: From<E>,
{
    match ended {
        Ended::Exit | Ended::ExitWithoutShutdown | Ended::ClientGone => join()?,
        Ended::ShutdownTimedOut | Ended::ClientProcessGone => {}
    }
    Ok(ended.clean())
}

/// The capabilities announced in the `initialize` result: those the server
/// registers dynamically (`dynamic`, only for a client that opts in) are
/// left out, and registered later for the documents the server writes.
/// A client without code-action literals (`code_actions` false) is offered
/// none.
fn capabilities(
    enc: Encoding,
    pull: bool,
    dynamic: registrations::Dynamic,
    code_actions: bool,
) -> ServerCapabilities {
    ServerCapabilities {
        position_encoding: Some(match enc {
            Encoding::Utf8 => PositionEncodingKind::UTF8,
            Encoding::Utf16 => PositionEncodingKind::UTF16,
        }),
        text_document_sync: Some(TextDocumentSyncCapability::Options(
            TextDocumentSyncOptions {
                open_close: Some(true),
                change: Some(TextDocumentSyncKind::INCREMENTAL),
                save: Some(TextDocumentSyncSaveOptions::SaveOptions(SaveOptions {
                    include_text: Some(false),
                })),
                ..Default::default()
            },
        )),
        diagnostic_provider: pull.then(|| {
            DiagnosticServerCapabilities::Options(DiagnosticOptions {
                identifier: Some("turtle".into()),
                inter_file_dependencies: true,
                workspace_diagnostics: false,
                work_done_progress_options: Default::default(),
            })
        }),
        completion_provider: (!dynamic.completion).then(registrations::completion),
        hover_provider: Some(HoverProviderCapability::Simple(true)),
        definition_provider: Some(OneOf::Left(true)),
        references_provider: Some(OneOf::Left(true)),
        type_definition_provider: Some(TypeDefinitionProviderCapability::Simple(true)),
        implementation_provider: Some(ImplementationProviderCapability::Simple(true)),
        document_highlight_provider: Some(OneOf::Left(true)),
        rename_provider: (!dynamic.rename).then(|| OneOf::Right(registrations::rename())),
        document_symbol_provider: Some(OneOf::Left(true)),
        workspace_symbol_provider: Some(OneOf::Left(true)),
        folding_range_provider: Some(FoldingRangeProviderCapability::Simple(true)),
        document_formatting_provider: (!dynamic.formatting).then_some(OneOf::Left(true)),
        semantic_tokens_provider: Some(SemanticTokensServerCapabilities::SemanticTokensOptions(
            SemanticTokensOptions {
                legend: ide::Session::semantic_tokens_legend(),
                range: Some(true),
                full: Some(SemanticTokensFullOptions::Bool(true)),
                work_done_progress_options: Default::default(),
            },
        )),
        inlay_hint_provider: Some(OneOf::Left(true)),
        code_lens_provider: Some(CodeLensOptions {
            resolve_provider: Some(true),
        }),
        code_action_provider: (code_actions && !dynamic.code_action)
            .then(|| CodeActionProviderCapability::Options(registrations::code_action())),
        execute_command_provider: Some(ExecuteCommandOptions {
            commands: crate::commands::COMMANDS
                .iter()
                .chain(&run_query::COMMANDS)
                .map(|c| c.to_string())
                .collect(),
            work_done_progress_options: Default::default(),
        }),
        experimental: Some(extensions::capabilities()),
        ..Default::default()
    }
}

use worker::catch as guard;

fn internal_error_diagnostic(msg: &str) -> Diagnostic {
    Diagnostic {
        range: Range::default(),
        severity: Some(DiagnosticSeverity::ERROR),
        source: Some(diagnostics::SOURCE.to_string()),
        message: format!(
            "{msg}. The rest of the server keeps working; please report this file at https://github.com/abhishekkundu25/turtle-lsp/issues"
        ),
        ..Default::default()
    }
}

/// The answer to a request the client cancelled.
pub(crate) fn cancelled(id: RequestId) -> Response {
    Response::new_err(
        id,
        ErrorCode::RequestCanceled as i32,
        "request cancelled".into(),
    )
}

pub(crate) fn json(result: &impl serde::Serialize) -> Result<String, (ErrorCode, String)> {
    wire::encode(result).map_err(|e| (ErrorCode::InternalError, e.to_string()))
}

/// The `initialize` result: lsp-types 0.97 has no field for
/// `typeHierarchyProvider`, so the capabilities carry it beside theirs.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Initialized {
    capabilities: InitializedCapabilities,
    server_info: ServerInfo,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct InitializedCapabilities {
    #[serde(flatten)]
    lsp: ServerCapabilities,
    type_hierarchy_provider: bool,
}

impl Initialized {
    fn new(capabilities: ServerCapabilities) -> Initialized {
        Initialized {
            capabilities: InitializedCapabilities {
                lsp: capabilities,
                type_hierarchy_provider: true,
            },
            server_info: ServerInfo {
                name: "turtle-lsp".into(),
                version: Some(crate::VERSION.into()),
            },
        }
    }
}

fn parse<T: DeserializeOwned>(v: Value) -> Option<T> {
    serde_json::from_value(v).ok()
}

/// The id a `$/cancelRequest` notification cancels.
fn cancel_id(msg: &Message) -> Option<RequestId> {
    match msg {
        Message::Notification(n) if n.method == lsp_types::notification::Cancel::METHOD => {
            serde_json::from_value(n.params.get("id")?.clone()).ok()
        }
        _ => None,
    }
}

impl Server {
    /// How the session ended.
    #[cfg(not(target_arch = "wasm32"))]
    fn main_loop(&mut self) -> Result<Ended, Box<dyn std::error::Error + Send + Sync>> {
        self.start();
        loop {
            let timer = self.timers.next().map_or_else(never, crossbeam_channel::at);
            // What the select wakes for is handled by `guarded`: a bug in one
            // of them is reported and the server goes on with the next.
            let first = crossbeam_channel::select! {
                recv(self.inbox) -> m => match m { Ok(m) => Some(m), Err(_) => return Ok(Ended::ClientGone) },
                recv(self.client_gone) -> gone => match gone {
                    Ok(()) => return Ok(Ended::ClientProcessGone),
                    // The watcher ended without a word: nothing is watched.
                    Err(_) => { self.client_gone = never(); None }
                },
                recv(self.index.rx()) -> got => {
                    let got = self.index.take(got);
                    self.guarded("the initial index", |s| s.index_arrived(got));
                    None
                }
                recv(self.index.reparsed()) -> done => {
                    if let Ok(done) = done {
                        self.index.reparse_landed();
                        self.guarded("reindexing", |s| s.reindexed(done));
                    }
                    None
                }
                recv(timer) -> _ => {
                    self.fire_due();
                    None
                }
                recv(self.contexts.rx()) -> got => {
                    // Gone: the loader was replaced, or its threads ended.
                    if let Fed::Got(url) = self.contexts.take(got) {
                        self.guarded("a fetched context", |s| s.context_fetched(&url));
                    }
                    None
                }
                recv(self.imports.results()) -> got => {
                    if let Some(done) = self.imports.received(got) {
                        self.guarded("the imports", |s| s.imports_done(done));
                    }
                    None
                }
                recv(self.wsdiag.due().map_or_else(never, crossbeam_channel::at)) -> _ => {
                    self.guarded("workspace diagnostics", |s| s.wsdiag_start());
                    None
                }
                recv(self.wsdiag.results()) -> chunk => {
                    self.guarded("workspace diagnostics", |s| s.wsdiag_chunk(chunk.ok()));
                    None
                }
                recv(self.queries.results()) -> done => {
                    if let Ok(done) = done {
                        self.guarded("a query run", |s| s.queries.on_done(done, &mut s.client, &mut s.progress));
                    }
                    None
                }
                recv(self.queries.due().map_or_else(never, crossbeam_channel::at)) -> _ => {
                    self.guarded("a query run", |s| s.queries.on_tick(&s.client, &s.progress));
                    None
                }
                recv(self.shacl.rx()) -> got => {
                    match self.shacl.take(got) {
                        Fed::Got(o) => self.guarded("SHACL validation", |s| s.shacl_outcome(o)),
                        // The thread is gone.
                        Fed::Gone => self.guarded("SHACL validation", |s| s.shacl_gone()),
                    }
                    None
                }
                recv(self.hovers.woken()) -> id => {
                    if let Ok(id) = id {
                        self.guarded("a held hover", |s| s.held_hover_woken(id));
                    }
                    None
                }
                recv(self.reasoning_runs.rx()) -> got => {
                    match self.reasoning_runs.take(got) {
                        Fed::Got(o) => self.guarded("reasoning", |s| s.reasoning_outcome(o)),
                        // The thread is gone.
                        Fed::Gone => self.guarded("reasoning", |s| s.reasoning_gone()),
                    }
                    None
                }
            };
            if let Some(ended) = self.step(first)? {
                return Ok(ended);
            }
        }
    }

    /// Run `f`; when it panics, the server goes on. The default panic hook
    /// has printed the details to stderr (stdout carries the protocol).
    fn guarded(&mut self, what: &str, f: impl FnOnce(&mut Server)) {
        let _ = guard(what, || f(self));
    }

    /// A held hover's proof search ended, or its deadline came: answer it
    /// again, now with the proofs, or hold it for its own search when it
    /// waited on another term's; past its deadline, answer it as it is.
    fn held_hover_woken(&mut self, id: RequestId) {
        // Cancelled meanwhile: answered already.
        let Some(held) = self.hovers.take(&id) else {
            return;
        };
        // As for a request: it sees the current text.
        self.publish_dirty();
        self.ensure_indexed();
        let patience = self.hover_patience();
        let (hover, wait) = self.session().hover_or_wait(&held.uri, held.pos, patience);
        if let Some(ended) = wait
            && self.hovers.hold(id.clone(), held, ended)
        {
            return;
        }
        let _ = match json(&hover) {
            Ok(json) => self.client.respond(id, json),
            Err((code, message)) => self
                .client
                .send(Response::new_err(id, code as i32, message)),
        };
    }

    /// How long a hover waits here for its proofs: on threads not at all,
    /// it is held at once ([`hovers`]) and the main loop goes on.
    fn hover_patience(&self) -> std::time::Duration {
        match self.spawn {
            Spawn::Thread => std::time::Duration::ZERO,
            Spawn::Inline => crate::reasoning::HOVER_WAIT,
        }
    }

    /// The initial index arrived, or its thread ended without one.
    fn index_arrived(&mut self, got: Fed<index::Initial>) {
        self.merge_index(match got {
            Fed::Got(files) => files,
            Fed::Gone => Err("turtle-lsp internal error: the indexing thread ended".into()),
        });
    }

    /// The validation thread is gone, or could not start.
    fn shacl_gone(&mut self) {
        self.shacl.gone();
        self.timers.clear(Timer::ShaclProgress);
        self.progress
            .end(&self.client, Work::Shacl, "Validation stopped".into());
    }

    /// The reasoning thread is gone, or could not start.
    fn reasoning_gone(&mut self) {
        self.reasoning_runs.gone();
        self.timers.clear(Timer::ReasoningProgress);
        self.progress
            .end(&self.client, Work::Reasoning, "Reasoning stopped".into());
    }

    /// Before the first message: register file watchers, show indexing.
    fn start(&mut self) {
        self.register_watchers();
        // Embedded, `initialized` comes after this, and the registrations
        // wait for it (see `notification`).
        if self.spawn == Spawn::Thread {
            self.register_features();
        }
        if let Some(e) = self.layers.take_file_error() {
            self.client.warn(e);
        }
        if !self.index.merged() {
            self.progress
                .begin(&mut self.client, Work::Index, "Indexing workspace");
        }
    }

    /// Handle `first` and every message queued behind it, then publish
    /// diagnostics, resolve imports and ask for refreshes. Some when the
    /// session ended (see [`run`]).
    fn step(
        &mut self,
        first: Option<Message>,
    ) -> Result<Option<Ended>, Box<dyn std::error::Error + Send + Sync>> {
        // Take everything queued, so cancellations are known before any
        // answer is computed and a burst of edits costs one analysis.
        let mut rest: std::collections::VecDeque<Message> = first.into_iter().collect();
        rest.extend(self.inbox.try_iter());
        while let Some(msg) = rest.pop_front() {
            // A cancel can arrive while earlier messages of the batch are
            // handled: look again just before computing an answer.
            if matches!(msg, Message::Request(_)) {
                rest.extend(self.inbox.try_iter());
            }
            match msg {
                Message::Request(req) if req.method == lsp_types::request::Shutdown::METHOD => {
                    if self.spawn == Spawn::Inline {
                        // The host ends the session; nothing waits for `exit`.
                        self.client.send(Response::new_ok(req.id, ()))?;
                        return Ok(Some(Ended::Exit));
                    }
                    return self.shutdown(req, rest.into_iter(), EXIT_WAIT).map(Some);
                }
                Message::Notification(n) if n.method == lsp_types::notification::Exit::METHOD => {
                    return Ok(Some(Ended::ExitWithoutShutdown));
                }
                // Only a cancel after it, in the order the client sent them:
                // one before it was for an earlier use of the id.
                Message::Request(req)
                    if rest.iter().any(|m| cancel_id(m).as_ref() == Some(&req.id)) =>
                {
                    self.client.send(cancelled(req.id))?;
                }
                msg => self.handle(msg)?,
            }
        }
        // Past the messages, each phase runs on its own: the documents it
        // touches are analyzed here, outside any request, and a bug in one
        // must not end the session or skip the phases after it.
        #[cfg(test)]
        self.guarded("a test", |s| {
            if std::mem::take(&mut s.fault) {
                panic!("injected fault after a batch");
            }
        });
        self.guarded("the described set", |s| s.check_described());
        self.guarded("diagnostics", |s| s.publish_dirty());
        self.guarded("the incremental check", |s| s.log_parses());
        self.guarded("the imports", |s| s.sync_imports());
        self.guarded("the imports", |s| s.track_imports_progress());
        self.guarded("refreshes", |s| s.refresh_if_needed());
        Ok(None)
    }

    /// The earliest timer pending, if any.
    fn next_due(&self) -> Option<Instant> {
        self.timers.next()
    }

    /// Run the timers due by now, as the main loop does when they fire.
    fn fire_due(&mut self) {
        for timer in self.timers.take_due(Instant::now()) {
            self.guarded("a timer", |s| match timer {
                Timer::Described => s.described_settled(),
                Timer::ShaclTyping => s.validate_shacl(),
                Timer::ShaclProgress => {
                    s.progress
                        .begin(&mut s.client, Work::Shacl, "Validating SHACL shapes");
                }
                Timer::ReasoningTyping => s.reason(),
                Timer::ReasoningProgress => {
                    s.progress
                        .begin(&mut s.client, Work::Reasoning, REASONING_TITLE);
                }
            });
        }
    }

    /// An edit that changes which terms are described (or which prefixes are
    /// bound) changes other open documents' lint results; most keystrokes don't.
    ///
    /// Typing a new subject changes the described set on every keystroke, so
    /// other documents (and the client's semantic tokens and inlay hints) are
    /// refreshed once typing pauses, not per keystroke; the edited document
    /// itself is re-diagnosed right away as usual.
    fn check_described(&mut self) {
        // Analyzes the documents edited in this batch (diagnostics would anyway).
        let k = self.ws.knowledge();
        if (self.refresh).moved([k.described_generation(), k.display_generation()]) {
            self.timers
                .set(Timer::Described, Instant::now() + DESCRIBED_DEBOUNCE);
        }
    }

    /// The pause after a change of the described set, or of what other
    /// documents display, has passed.
    fn described_settled(&mut self) {
        let k = self.ws.knowledge();
        if (self.refresh).settled([k.described_generation(), k.display_generation()]) {
            self.knowledge_changed();
        }
    }

    /// Answer `shutdown`, then wait up to `exit_wait` for `exit`; other
    /// requests are refused.
    fn shutdown(
        &mut self,
        req: Request,
        rest: impl Iterator<Item = Message>,
        exit_wait: Duration,
    ) -> Result<Ended, Box<dyn std::error::Error + Send + Sync>> {
        self.queries
            .cancel_all(&mut self.client, &mut self.progress);
        self.extension_runs.cancel_all();
        if let Some(id) = self.hovers.held_id() {
            self.client.send(cancelled(id.clone()))?;
        }
        self.client.send(Response::new_ok(req.id, ()))?;
        let mut rest = rest;
        loop {
            let msg = match rest.next() {
                Some(m) => m,
                None => match self.inbox.recv_timeout(exit_wait) {
                    Ok(m) => m,
                    Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                        return Ok(Ended::ShutdownTimedOut);
                    }
                    Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
                        return Ok(Ended::ClientGone);
                    }
                },
            };
            match msg {
                Message::Notification(n) if n.method == lsp_types::notification::Exit::METHOD => {
                    return Ok(Ended::Exit);
                }
                Message::Request(r) => {
                    let resp = Response::new_err(
                        r.id,
                        ErrorCode::InvalidRequest as i32,
                        "the server is shutting down".into(),
                    );
                    self.client.send(resp)?;
                }
                _ => {}
            }
        }
    }

    fn handle(&mut self, msg: Message) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        match msg {
            Message::Request(req) => {
                // Requests see the current text, so pending diagnostics go out first.
                self.publish_dirty();
                self.ensure_indexed();
                let id = req.id.clone();
                let method = req.method.clone();
                // A bug in one feature must not take the server down for the session.
                let result = guard(&method, || self.request(req))
                    .unwrap_or_else(|msg| Err((ErrorCode::InternalError, msg)));
                match result {
                    // Answered later (a query run, a held hover).
                    Ok(None) => {}
                    Ok(Some(json)) => self.client.respond(id, json)?,
                    Err((code, message)) => {
                        self.client
                            .send(Response::new_err(id, code as i32, message))?;
                    }
                }
            }
            Message::Notification(n) => {
                let method = n.method.clone();
                let _ = guard(&method, || self.notification(n));
            }
            Message::Response(r) => {
                let ok = r.response_result.is_ok();
                self.progress.accepted(&self.client, &r.id, ok);
                if self.caps.watchers_confirmed(&r.id, ok) {
                    // The client reports file changes now.
                    self.ws.stop_rescanning_sparql();
                }
                // One item per requested section: [turtle].
                let item = (r.response_result.ok()).and_then(|mut v| v.get_mut(0).map(Value::take));
                if self.layers.answered(&r.id, item) {
                    let _ = guard("workspace/configuration", || self.relayer_settings());
                }
            }
        }
        Ok(())
    }

    fn notification(&mut self, n: Notification) {
        use lsp_types::notification::*;
        match n.method.as_str() {
            DidOpenTextDocument::METHOD => {
                if let Some(p) = parse::<DidOpenTextDocumentParams>(n.params) {
                    let uri = normalize_uri(p.text_document.uri.as_str());
                    let doc = p.text_document;
                    if doc.uri.as_str() == uri {
                        self.spelling.remove(&uri);
                    } else {
                        self.spelling.insert(uri.clone(), doc.uri.to_string());
                    }
                    let mut fx = self.ws.open_doc_in(
                        uri.clone(),
                        doc.text,
                        doc.version,
                        Some(&doc.language_id),
                    );
                    self.wsdiag_opened(&uri);
                    let rdf = feeds_reasoning(self.ws.doc_kind(&uri));
                    self.query_changed(!rdf);
                    let data = self.opened_or_closed(&mut fx, rdf);
                    self.after_edit(fx);
                    if !data {
                        self.reason_on_open_or_close(rdf);
                    }
                }
            }
            DidChangeTextDocument::METHOD => {
                if let Some(p) = parse::<DidChangeTextDocumentParams>(n.params) {
                    let uri = normalize_uri(p.text_document.uri.as_str());
                    let rdf = feeds_reasoning(self.ws.doc_kind(&uri));
                    self.query_changed(!rdf);
                    let fx = self.ws.change_doc(
                        &uri,
                        p.text_document.version,
                        p.content_changes,
                        self.enc,
                    );
                    self.after_edit(fx);
                    // SHACL results stay until typing pauses (or the next save);
                    // a SPARQL document adds no triples to validate.
                    if rdf && self.layers.settings().shacl_on_type {
                        self.timers
                            .set(Timer::ShaclTyping, Instant::now() + SHACL_TYPING_DEBOUNCE);
                    }
                    // So do the reasoning findings.
                    if rdf {
                        self.reason_after_typing();
                    }
                }
            }
            DidSaveTextDocument::METHOD => {
                if let Some(p) = parse::<DidSaveTextDocumentParams>(n.params) {
                    self.on_save(&normalize_uri(p.text_document.uri.as_str()));
                }
            }
            DidCloseTextDocument::METHOD => {
                if let Some(p) = parse::<DidCloseTextDocumentParams>(n.params) {
                    let uri = normalize_uri(p.text_document.uri.as_str());
                    let rdf = feeds_reasoning(self.ws.doc_kind(&uri));
                    self.query_changed(!rdf);
                    let mut fx = self.ws.close_doc(&uri);
                    let data = self.opened_or_closed(&mut fx, rdf);
                    self.dirty.remove(&uri);
                    self.apply(fx);
                    // Clear diagnostics for the closed buffer, unless it goes
                    // back to the workspace diagnostics.
                    if !self.wsdiag_closed(&uri) && !self.refresh.pull() {
                        self.send_diagnostics(&uri, vec![], None);
                    }
                    self.spelling.remove(&uri);
                    if !data {
                        self.reason_on_open_or_close(rdf);
                    }
                }
            }
            DidChangeConfiguration::METHOD => {
                let settings = n.params.get("settings").unwrap_or(&Value::Null);
                match settings.get("turtle") {
                    Some(section) => self.set_config(section.clone()),
                    // Clients that only signal "something changed" are asked.
                    None => self.layers.request_config(&mut self.client),
                }
            }
            DidChangeWatchedFiles::METHOD => {
                if let Some(p) = parse::<DidChangeWatchedFilesParams>(n.params) {
                    self.watched_files_changed(p.changes);
                }
            }
            Cancel::METHOD => {
                if let Some(p) = parse::<CancelParams>(n.params) {
                    let id = match p.id {
                        NumberOrString::Number(n) => RequestId::from(n),
                        NumberOrString::String(s) => RequestId::from(s),
                    };
                    self.queries
                        .on_cancel_request(&id, &mut self.client, &mut self.progress);
                    self.extension_runs.cancel(&id);
                    if self.hovers.take(&id).is_some() {
                        let _ = self.client.send(cancelled(id));
                    }
                }
            }
            // Only an embedded server reads it here (`wire::initialize_finish`
            // takes it otherwise): the host's client is running now.
            lsp_types::notification::Initialized::METHOD if self.spawn == Spawn::Inline => {
                self.register_features()
            }
            WorkDoneProgressCancel::METHOD => {
                if let Some(p) = parse::<WorkDoneProgressCancelParams>(n.params)
                    && let NumberOrString::String(token) = p.token
                {
                    self.queries
                        .on_progress_cancel(&token, &mut self.client, &mut self.progress);
                }
            }
            _ => {}
        }
    }

    /// Opening or closing a document changes the data when the buffer is
    /// not the file's text (`fx.data`): [`Server::apply`] validates it and
    /// reasons over it at once, as after a save, and supersedes what typing
    /// scheduled. Embedded, the open documents are the whole workspace (there
    /// is no disk to index): opening or closing one changes the data SHACL
    /// validates and, for an RDF document (`rdf`), reasoning reads, so they
    /// run once the host pauses, as after typing, and not from `fx`. Whether
    /// `apply` runs them.
    fn opened_or_closed(&mut self, fx: &mut Effects, rdf: bool) -> bool {
        if self.spawn == Spawn::Inline {
            fx.data = false;
            self.timers
                .set(Timer::ShaclTyping, Instant::now() + SHACL_TYPING_DEBOUNCE);
            if rdf {
                self.reason_after_typing();
            }
        } else if fx.data {
            self.timers.clear(Timer::ShaclTyping);
            self.timers.clear(Timer::ReasoningTyping);
        }
        fx.data
    }

    /// Opening or closing an RDF document (`rdf`) that changes no data
    /// changes the documents reasoning's notes go on: reason again now.
    /// Embedded, once the host pauses ([`Server::opened_or_closed`]).
    fn reason_on_open_or_close(&mut self, rdf: bool) {
        if rdf && self.spawn == Spawn::Thread {
            self.reason();
        }
    }

    /// A query (`sparql`) was opened, edited or closed, or changed on disk:
    /// the reference lenses of the other documents count its uses, and no
    /// index says so ([`Refresh::query_changed`]).
    fn query_changed(&mut self, sparql: bool) {
        if sparql {
            self.refresh.query_changed();
        }
    }

    /// Reason again once typing pauses, with reasoning on. The run going on
    /// reads the text before the change: its outcome is dropped.
    fn reason_after_typing(&mut self) {
        if self.reasoning.is_some() {
            self.reasoning_runs.invalidate();
            self.timers.set(
                Timer::ReasoningTyping,
                Instant::now() + REASONING_TYPING_DEBOUNCE,
            );
        }
    }

    /// Files changed on disk, as the client's watchers report. The settings
    /// file and the imports sources (catalogs, imported RDF/XML files, which
    /// count wherever they are) are the server's; the workspace says what
    /// the rest means ([`Workspace::files_changed`]).
    fn watched_files_changed(&mut self, changes: Vec<FileEvent>) {
        let settings_file = self.ws.roots().first().map(|r| r.join(SETTINGS_FILE));
        let mut files: Vec<(PathBuf, Change)> = Vec::new();
        for ch in changes {
            let Some(path) = uri_to_path(ch.uri.as_str()) else {
                continue;
            };
            if settings_file.as_ref() == Some(&path) {
                self.reload_settings_file();
                continue;
            }
            if is_import_source(&path) || ch.typ == FileChangeType::DELETED {
                // A catalog, or an `.owl` or `.rdf` file a catalog may map
                // an import to (an indexed file too: the workspace reads it
                // below). A deleted path may be a folder that held one.
                self.imports.retry();
            }
            self.query_changed(is_sparql_path(&path));
            let change = match ch.typ {
                FileChangeType::CREATED => Change::Created,
                FileChangeType::DELETED => Change::Deleted,
                _ => Change::Changed,
            };
            files.push((path, change));
        }
        let fx = self.ws.files_changed(&files);
        self.apply(fx);
    }

    /// Parse indexed files again (their prefixes changed), on a thread of
    /// their own so that the main loop goes on; embedded, where there are
    /// no threads, at once. The result is merged by [`Server::reindexed`].
    fn reindex_in_background(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let jobs = self.ws.prefix_jobs(paths);
        let reader = self.ws.reader();
        #[cfg(not(target_arch = "wasm32"))]
        if self.spawn == Spawn::Thread {
            let tx = self.index.reparse_started();
            let failed = tx.clone();
            let started = self.spawn.run(
                "reindex",
                WORKER_STACK,
                move || reader.parse(jobs),
                move |files| {
                    let _ = tx.send(files);
                },
            );
            if let Err(e) = started {
                let _ = failed.send(Err(format!("turtle-lsp could not start a thread: {e}")));
            }
            return;
        }
        let files = reader.parse(jobs);
        self.reindexed(Ok(files));
    }

    /// Files parsed again after a prefixes.ttl changed.
    fn reindexed(&mut self, done: Result<Vec<crate::workspace::Reparsed>, String>) {
        match done {
            Ok(files) => {
                let fx = self.ws.add_reparsed(files);
                self.apply(fx);
            }
            Err(msg) => self.client.warn(msg),
        }
    }

    /// A document was saved: a catalog or ontology file may have changed too.
    fn on_save(&mut self, uri: &str) {
        let fx = self.ws.save_doc(uri);
        self.imports.retry();
        self.timers.clear(Timer::ShaclTyping);
        self.timers.clear(Timer::ReasoningTyping);
        self.apply(fx);
    }

    /// Start resolving `owl:imports` if they changed (never before the
    /// initial index, which may describe the imported ontologies).
    fn sync_imports(&mut self) {
        if !self.index.merged() {
            return;
        }
        let roots = self.ws.roots().to_vec();
        let network = self.layers.settings().imports_network;
        let prefixes = self.ws.settings_only();
        let k = self.ws.knowledge();
        if let Some(done) = self.imports.sync(k, &roots, network, prefixes) {
            self.imports_done(done);
        }
    }

    /// A JSON-LD context fetched in the background arrived (or failed):
    /// the documents waiting for it are analyzed again.
    #[cfg(not(target_arch = "wasm32"))]
    fn context_fetched(&mut self, url: &str) {
        self.ensure_indexed();
        let fx = self.ws.context_fetched(url);
        self.apply(fx);
    }

    fn imports_done(&mut self, done: crate::imports::Done) {
        if self.imports.apply(done, self.ws.knowledge_mut()) {
            self.knowledge_changed();
            // Loaded ontologies are data for SHACL and reasoning, and
            // unresolved imports soften SHACL's results.
            self.validate_shacl();
            self.reason();
        }
        self.track_imports_progress();
    }

    /// Show progress while a resolution pass is running.
    fn track_imports_progress(&mut self) {
        match (self.imports.busy(), self.progress.is_shown(Work::Imports)) {
            (true, false) => {
                self.progress
                    .begin(&mut self.client, Work::Imports, "Resolving owl:imports");
            }
            (false, true) => {
                let n = self.imports.unresolved().len();
                let msg = match n {
                    0 => "All imports resolved".to_string(),
                    1 => "1 import unresolved".to_string(),
                    n => format!("{n} imports unresolved"),
                };
                self.progress.end(&self.client, Work::Imports, msg);
            }
            _ => {}
        }
    }

    /// The client's `turtle` configuration section changed (see [`Layers`]).
    fn set_config(&mut self, section: Value) {
        if self.layers.set_config(section) {
            self.relayer_settings();
        }
    }

    /// `turtle-lsp.json` changed on disk: read it again. An invalid file
    /// warns and counts as absent.
    fn reload_settings_file(&mut self) {
        let warning = self.layers.reload_file(self.ws.roots().first());
        self.settings_file_read(warning);
    }

    /// The settings file was read again, with `warning` about it: show it,
    /// and act on the new settings.
    fn settings_file_read(&mut self, warning: Option<String>) {
        if let Some(e) = warning {
            self.client.warn(e);
        }
        self.relayer_settings();
    }

    /// Recompute the settings from their layers and act on any change.
    fn relayer_settings(&mut self) {
        let Some(change) = self.layers.relayer() else {
            return;
        };
        if change.queries_only() {
            // Queries read these when they run; no document depends on them.
            self.layers.commit(change);
            return;
        }
        // Any other setting can change every document's diagnostics, SHACL's and
        // reasoning's.
        let mut fx = Effects {
            data: true,
            ..Effects::knowledge()
        };
        if change.prefixes() {
            // The background index was built with the old prefixes.
            self.ensure_indexed();
            fx.add(
                self.ws
                    .set_settings_prefixes(change.settings().prefixes.clone()),
            );
        }
        if change.network() {
            // Indexed JSON-LD files are parsed again with the new loader.
            self.ensure_indexed();
            let network = change.settings().imports_network;
            self.contexts = use_network(&mut self.ws, network, self.spawn);
        }
        self.layers.commit(change);
        self.reasoning_setting();
        self.wsdiag_setting();
        self.ws
            .set_incremental(incremental(self.layers.settings(), self.spawn));
        self.apply(fx);
    }

    /// Something outside any one document changed that can change its
    /// diagnostics (see [`Server::apply`]).
    fn knowledge_changed(&mut self) {
        self.apply(Effects::knowledge());
    }

    /// Act on what a change to the workspace means beyond itself.
    fn apply(&mut self, fx: Effects) {
        let Effects {
            dirty,
            knowledge,
            data,
            reparse,
            on_disk,
            closed_files,
        } = fx;
        // Diagnostics read the knowledge index (add-prefix candidates, lints),
        // so with knowledge every open document is due again.
        if knowledge || dirty == Dirty::AllOpen {
            self.dirty.extend(self.ws.open_uris().map(str::to_owned));
        }
        if let Dirty::One(uri) = dirty {
            self.dirty.insert(uri);
        }
        self.wsdiag_disk_changed(&on_disk);
        self.reindex_in_background(reparse);
        if knowledge {
            self.refresh.knowledge_changed();
        }
        // And the diagnostics of every closed file.
        if knowledge || closed_files {
            self.wsdiag.invalidate_all();
        }
        if data {
            self.validate_shacl();
            self.reason();
        }
    }

    fn refresh_if_needed(&mut self) {
        self.refresh.send(&mut self.client);
    }

    /// The initial index arrived (or failed, with the reason). Either way
    /// the server goes on: documents that are open are analyzed as ever.
    fn merge_index(&mut self, files: index::Initial) {
        let files = match files {
            Ok(files) => {
                self.progress.end(
                    &self.client,
                    Work::Index,
                    match files.len() {
                        1 => "1 file".to_string(),
                        n => format!("{n} files"),
                    },
                );
                files
            }
            Err(msg) => {
                self.progress
                    .end(&self.client, Work::Index, "Indexing failed".into());
                self.client.warn(format!(
                    "{msg}. The workspace's files are not indexed; the documents you open still work."
                ));
                Vec::new()
            }
        };
        let fx = self.ws.merge_initial_index(files);
        self.index.set_merged();
        self.apply(fx);
    }

    /// Answers that look across the workspace (definition, references, rename,
    /// ...) must not come from a half-built index: a rename sent right after
    /// start-up would silently miss files. Wait for the initial index once.
    fn ensure_indexed(&mut self) {
        if !self.index.merged() {
            let got = self.index.wait();
            self.index_arrived(got);
        }
    }

    /// A request that reads other files (rename, references, definition,
    /// ...) must not answer from closed files as they were before a change
    /// that reaches them: wait for the reparses in flight (their prefixes
    /// changed) and merge them, and parse again the closed users of open
    /// context files edited since. Requests that stay in one document do
    /// not call this and do not wait.
    fn settle_cross_file(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        while let Some(done) = self.index.wait_reparsed() {
            self.reindexed(done);
        }
        let fx = self.ws.settle_contexts();
        self.apply(fx);
    }

    /// A document was opened or edited: act on what that means, and let
    /// workspace diagnostics make way for the edit.
    fn after_edit(&mut self, fx: Effects) {
        self.apply(fx);
        self.wsdiag.yield_to_edit();
    }

    /// Diagnostics for `uri`, or the panic message if computing them failed.
    fn diagnostics_for(&mut self, uri: &str) -> Result<Option<Vec<Diagnostic>>, String> {
        let cached_import = !self.ws.is_diagnosed(uri);
        guard("diagnostics", || {
            // The results of the last runs, moved to the text as it is now.
            let (shacl, reasoning) = (&mut self.shacl.results, &mut self.reasoning_runs.results);
            if (shacl.places(uri) || reasoning.places(uri))
                && let Some(now) = self.ws.analysis(uri)
            {
                shacl.follow(uri, &now, self.enc);
                reasoning.follow(uri, &now, self.enc);
            }
            let status = |iri: &str| self.imports.statuses().get(iri);
            let imported = |uri: &str| crate::imports::imports_file(self.imports.files(), uri);
            let fetchable = |iri: &str| crate::imports::fetchable_in(self.imports.fetchable(), iri);
            let inputs = DiagnosticInputs {
                import_status: &status,
                import_fetchable: &fetchable,
                imported: &imported,
                shacl: self.shacl.diagnostics().get(uri).map_or(&[], Vec::as_slice),
                reasoning: self
                    .reasoning_runs
                    .diagnostics()
                    .get(uri)
                    .map_or(&[], Vec::as_slice),
                indexed: self.index.merged(),
                cached_import,
                ..DiagnosticInputs::new(self.layers.settings())
            };
            // Not `self.session()`: `inputs` borrows other fields of `self`.
            let settings = self.layers.settings();
            let mut s =
                ide::Session::new(&mut self.ws, self.enc, settings, self.caps.resolve_edits);
            s.diagnostics(uri, &inputs)
        })
        // A cached copy of an import is read-only: nothing to fix there.
        .map(|d| d.or_else(|| cached_import.then(Vec::new)))
    }

    /// With [`CHECK_INCREMENTAL`]: log how each analysis since the last
    /// call was parsed, and, as an error, a splice that differed from a full
    /// parse.
    fn log_parses(&mut self) {
        for r in self.ws.take_parse_log() {
            let (typ, message) = match r.difference {
                Some(d) => (
                    MessageType::ERROR,
                    format!("incremental: {} differs from a full parse: {d}", r.uri),
                ),
                None => (
                    MessageType::LOG,
                    format!("incremental: {} {:?}", r.uri, r.path),
                ),
            };
            let params = LogMessageParams { typ, message };
            self.client
                .notify(lsp_types::notification::LogMessage::METHOD, params);
        }
    }

    fn publish_dirty(&mut self) {
        let dirty: Vec<String> = self.dirty.drain().collect();
        if self.refresh.pull() {
            return;
        }
        for uri in dirty {
            let version = self.ws.version(&uri);
            match self.diagnostics_for(&uri) {
                Ok(Some(d)) => self.send_diagnostics(&uri, d, version),
                Ok(None) => {}
                // Tell the user instead of silently showing nothing.
                Err(msg) => {
                    self.send_diagnostics(&uri, vec![internal_error_diagnostic(&msg)], version)
                }
            }
        }
    }

    /// `textDocument/diagnostic`: a full report, or `unchanged` when neither
    /// the document nor the knowledge generation moved since `previousResultId`.
    /// An open document is named by its open and its version: the client
    /// may give a document opened again the version of the last open.
    fn pull_diagnostics(&mut self, p: DocumentDiagnosticParams) -> DocumentDiagnosticReportResult {
        let uri = normalize_uri(p.text_document.uri.as_str());
        let version = match (self.ws.opened(&uri), self.ws.revision(&uri)) {
            (Some(open), Some(v)) => format!("{open}.{v}"),
            // The index's change counter names the text on disk: it moves
            // when the file is indexed again, as at the close of a saved one.
            _ => format!("disk.{}", self.ws.knowledge().generation()),
        };
        let described = self.ws.knowledge().described_generation();
        let mut result_id = Some(self.refresh.report_id(&version, described));
        // No counter names the text of a closed query: it has no result ID.
        if !self.ws.is_open(&uri) && crate::workspace::is_sparql_name(&uri) {
            result_id = None;
        }
        if p.previous_result_id.is_some() && p.previous_result_id == result_id {
            return DocumentDiagnosticReport::Unchanged(RelatedUnchangedDocumentDiagnosticReport {
                related_documents: None,
                unchanged_document_diagnostic_report: UnchangedDocumentDiagnosticReport {
                    result_id: result_id.unwrap_or_default(),
                },
            })
            .into();
        }
        let items = match self.diagnostics_for(&uri) {
            Ok(d) => d.unwrap_or_default(),
            Err(msg) => {
                // Not cached: the next pull tries again.
                result_id = None;
                vec![internal_error_diagnostic(&msg)]
            }
        };
        DocumentDiagnosticReport::Full(RelatedFullDocumentDiagnosticReport {
            related_documents: None,
            full_document_diagnostic_report: FullDocumentDiagnosticReport { result_id, items },
        })
        .into()
    }

    fn send_diagnostics(&self, uri: &str, diagnostics: Vec<Diagnostic>, version: Option<i32>) {
        let Some(uri) = navigation::uri(self.spelling.get(uri).map_or(uri, String::as_str)) else {
            return;
        };
        let params = PublishDiagnosticsParams {
            uri,
            diagnostics,
            version,
        };
        self.client
            .notify(lsp_types::notification::PublishDiagnostics::METHOD, params);
    }

    fn register_watchers(&mut self) {
        if !self.caps.watch_dynamic {
            return;
        }
        let opts = DidChangeWatchedFilesRegistrationOptions {
            watchers: vec![
                FileSystemWatcher {
                    glob_pattern: GlobPattern::String(crate::workspace::kinds::watched_glob()),
                    kind: None,
                },
                // A deleted or renamed folder takes the files below it along,
                // and no file glob reports that: ask for every deletion.
                FileSystemWatcher {
                    glob_pattern: GlobPattern::String("**/*".into()),
                    kind: Some(WatchKind::Delete),
                },
            ],
        };
        let params = RegistrationParams {
            registrations: vec![Registration {
                id: "turtle-watch".into(),
                method: lsp_types::notification::DidChangeWatchedFiles::METHOD.into(),
                register_options: serde_json::to_value(opts).ok(),
            }],
        };
        let id = self
            .client
            .request(lsp_types::request::RegisterCapability::METHOD, params);
        self.caps.watchers_asked(id);
    }

    /// Register the features registered dynamically (`registrations`; none
    /// unless the client opted in), on their own request: the watchers have
    /// theirs.
    fn register_features(&mut self) {
        let registrations = self.dynamic.registrations();
        if registrations.is_empty() {
            return;
        }
        self.client.request(
            lsp_types::request::RegisterCapability::METHOD,
            RegistrationParams { registrations },
        );
    }

    /// The editor session over this server's workspace, for one request.
    fn session(&mut self) -> ide::Session<'_> {
        ide::Session::new(
            &mut self.ws,
            self.enc,
            self.layers.settings(),
            self.caps.resolve_edits,
        )
        .with_reasoning(self.reasoning.as_ref())
        .with_snippets(self.caps.snippets)
        .with_change_annotations(self.caps.change_annotations)
        .with_plain_text(self.caps.plain_hover, self.caps.plain_documentation)
    }

    /// The answer to `req`, its result as JSON text: None when it is
    /// answered later (a query run, a hover held until its proofs are
    /// found).
    fn request(&mut self, req: Request) -> Result<Option<String>, (ErrorCode, String)> {
        use lsp_types::request::*;
        let bad = |e: serde_json::Error| (ErrorCode::InvalidParams, e.to_string());
        macro_rules! params {
            ($t:ty) => {
                serde_json::from_value::<$t>(req.params.clone()).map_err(bad)?
            };
        }

        let answer = match req.method.as_str() {
            Completion::METHOD => {
                let p = params!(CompletionParams);
                json(&self.session().completion(&p))
            }
            ResolveCompletionItem::METHOD => {
                let item = params!(CompletionItem);
                json(&self.session().resolve_completion(item))
            }
            HoverRequest::METHOD => {
                let p = params!(HoverParams);
                let at = p.text_document_position_params;
                let uri = at.text_document.uri.as_str();
                // The user hovers elsewhere now (`hovers`).
                if let Some(old) = self.hovers.supersede() {
                    let _ = self.client.send(cancelled(old));
                }
                // From when it was asked, before the wait for its proofs.
                let deadline = self
                    .reasoning
                    .as_ref()
                    .filter(|_| self.spawn == Spawn::Thread)
                    .map(|r| hovers::Hovers::deadline(r.hover_limit()));
                let patience = self.hover_patience();
                let (hover, wait) = self.session().hover_or_wait(uri, at.position, patience);
                if let (Some(ended), Some(deadline)) = (wait, deadline) {
                    let held = hovers::Held {
                        uri: uri.to_string(),
                        pos: at.position,
                        deadline,
                    };
                    if self.hovers.hold(req.id.clone(), held, ended) {
                        return Ok(None);
                    }
                }
                json(&hover)
            }
            GotoDefinition::METHOD => {
                self.settle_cross_file();
                let p = params!(GotoDefinitionParams);
                let at = p.text_document_position_params;
                let locs = self
                    .session()
                    .definition(at.text_document.uri.as_str(), at.position);
                json(&locs.map(GotoDefinitionResponse::Array))
            }
            GotoTypeDefinition::METHOD => {
                self.settle_cross_file();
                let p = params!(GotoDefinitionParams);
                let at = p.text_document_position_params;
                let locs = self
                    .session()
                    .type_definition(at.text_document.uri.as_str(), at.position);
                json(&locs.map(GotoDefinitionResponse::Array))
            }
            GotoImplementation::METHOD => {
                self.settle_cross_file();
                let p = params!(GotoDefinitionParams);
                let at = p.text_document_position_params;
                let locs = self
                    .session()
                    .implementations(at.text_document.uri.as_str(), at.position);
                json(&locs.map(GotoDefinitionResponse::Array))
            }
            References::METHOD => {
                self.settle_cross_file();
                let p = params!(ReferenceParams);
                let at = p.text_document_position;
                json(&self.session().references(
                    at.text_document.uri.as_str(),
                    at.position,
                    p.context.include_declaration,
                ))
            }
            DocumentHighlightRequest::METHOD => {
                let p = params!(DocumentHighlightParams);
                let at = p.text_document_position_params;
                json(
                    &self
                        .session()
                        .highlights(at.text_document.uri.as_str(), at.position),
                )
            }
            PrepareRenameRequest::METHOD => {
                self.settle_cross_file();
                let p = params!(TextDocumentPositionParams);
                match self
                    .session()
                    .prepare_rename(p.text_document.uri.as_str(), p.position)
                {
                    Ok(r) => json(&r),
                    Err(msg) => Err((ErrorCode::InvalidParams, msg)),
                }
            }
            Rename::METHOD => {
                self.settle_cross_file();
                let p = params!(RenameParams);
                let at = p.text_document_position;
                match self
                    .session()
                    .rename(at.text_document.uri.as_str(), at.position, &p.new_name)
                {
                    Ok(edit) => json(&edit),
                    Err(msg) => Err((ErrorCode::InvalidParams, msg)),
                }
            }
            DocumentSymbolRequest::METHOD => {
                let p = params!(DocumentSymbolParams);
                let uri = p.text_document.uri;
                if self.caps.hierarchical_symbols {
                    let syms = self.session().document_symbols(uri.as_str());
                    json(&syms.map(DocumentSymbolResponse::Nested))
                } else {
                    let syms = self.session().flat_document_symbols(&uri);
                    json(&syms.map(DocumentSymbolResponse::Flat))
                }
            }
            WorkspaceSymbolRequest::METHOD => {
                self.settle_cross_file();
                let p = params!(WorkspaceSymbolParams);
                json(&WorkspaceSymbolResponse::Flat(
                    self.session().workspace_symbols(&p.query),
                ))
            }
            FoldingRangeRequest::METHOD => {
                let p = params!(FoldingRangeParams);
                json(&self.session().folding_ranges(p.text_document.uri.as_str()))
            }
            DocumentDiagnosticRequest::METHOD => {
                let p = params!(DocumentDiagnosticParams);
                json(&self.pull_diagnostics(p))
            }
            CodeActionRequest::METHOD => {
                let p = params!(CodeActionParams);
                if !self.caps.code_action_literals {
                    return json(&Value::Array(Vec::new())).map(Some);
                }
                json(&self.session().code_actions(&p))
            }
            ExecuteCommand::METHOD => {
                let p = params!(ExecuteCommandParams);
                if run_query::COMMANDS.contains(&p.command.as_str()) {
                    let (ws, settings) = (&mut self.ws, self.layers.settings());
                    let (client, progress) = (&mut self.client, &mut self.progress);
                    return self
                        .queries
                        .command(req.id, p, ws, settings, client, progress);
                }
                match crate::commands::parse(p)? {
                    // The job starts when this batch ends; its answer
                    // republishes diagnostics like any other resolution pass.
                    crate::commands::Command::FetchImport { iri } => {
                        self.imports.fetch(&iri);
                        json(&Value::Null)
                    }
                }
            }
            CodeActionResolveRequest::METHOD => {
                let action = params!(CodeAction);
                json(&self.session().resolve_code_action(action))
            }
            Formatting::METHOD => {
                let p = params!(DocumentFormattingParams);
                json(
                    &self
                        .session()
                        .formatting(p.text_document.uri.as_str(), &p.options),
                )
            }
            TypeHierarchyPrepare::METHOD => {
                self.settle_cross_file();
                let p = params!(TypeHierarchyPrepareParams);
                let at = p.text_document_position_params;
                json(
                    &self
                        .session()
                        .prepare_type_hierarchy(at.text_document.uri.as_str(), at.position),
                )
            }
            TypeHierarchySupertypes::METHOD | TypeHierarchySubtypes::METHOD => {
                self.settle_cross_file();
                let item = params!(TypeHierarchySupertypesParams).item;
                let mut s = self.session();
                json(&if req.method == TypeHierarchySupertypes::METHOD {
                    s.supertypes(&item)
                } else {
                    s.subtypes(&item)
                })
            }
            SemanticTokensFullRequest::METHOD => {
                let p = params!(SemanticTokensParams);
                json(
                    &self
                        .session()
                        .semantic_tokens_full(p.text_document.uri.as_str()),
                )
            }
            SemanticTokensRangeRequest::METHOD => {
                let p = params!(SemanticTokensRangeParams);
                json(
                    &self
                        .session()
                        .semantic_tokens_range(p.text_document.uri.as_str(), p.range),
                )
            }
            InlayHintRequest::METHOD => {
                let p = params!(InlayHintParams);
                json(
                    &self
                        .session()
                        .inlay_hints(p.text_document.uri.as_str(), p.range),
                )
            }
            CodeLensRequest::METHOD => {
                let p = params!(CodeLensParams);
                let uri = p.text_document.uri.as_str();
                let mut lenses = self.session().code_lenses(uri);
                if let Some(l) = &mut lenses {
                    self.queries.lenses(uri, l);
                }
                json(&lenses)
            }
            CodeLensResolve::METHOD => {
                let lens = params!(CodeLens);
                json(&self.session().resolve_code_lens(lens))
            }
            m if extensions::handles(m) => {
                let out = self.client.sender();
                let (runs, roots) = (&self.extension_runs, &self.root_uris);
                let mut session = ide::Session::new(
                    &mut self.ws,
                    self.enc,
                    self.layers.settings(),
                    self.caps.resolve_edits,
                );
                return extensions::request(req, runs, roots, self.spawn, out, &mut session);
            }
            _ => Err((
                ErrorCode::MethodNotFound,
                format!("unhandled method {}", req.method),
            )),
        };
        answer.map(Some)
    }

    /// Start validating the workspace in the background (once indexed, when
    /// enabled and some workspace document has shapes); otherwise clear the
    /// results shown.
    fn validate_shacl(&mut self) {
        if !self.index.merged() {
            return;
        }
        let docs: Vec<_> = self
            .ws
            .knowledge()
            .docs()
            .map(|(_, s, a)| (s, a.clone()))
            .collect();
        let imports = &self.imports;
        let job = self.shacl.job(docs, self.layers.settings(), self.enc, || {
            imports.unresolved()
        });
        let Some(job) = job else {
            self.timers.clear(Timer::ShaclProgress);
            self.progress
                .end(&self.client, Work::Shacl, "Validation off".into());
            if self.shacl.results.clear() {
                self.knowledge_changed();
            }
            return;
        };
        if self.spawn == Spawn::Inline {
            let outcome = shacl::run_inline(job);
            self.shacl_outcome(outcome);
            return;
        }
        // A superseded run counts as the same validation going on.
        if self.progress.supported()
            && !self.progress.is_shown(Work::Shacl)
            && !self.timers.is_set(Timer::ShaclProgress)
        {
            self.timers
                .set(Timer::ShaclProgress, Instant::now() + SHACL_PROGRESS_DELAY);
        }
        if let Err(e) = self.shacl.submit(job) {
            self.client.warn(format!(
                "turtle-lsp could not start its SHACL validation thread: {e}"
            ));
            self.shacl_gone();
        }
    }

    fn shacl_outcome(&mut self, o: shacl_validate::Outcome) {
        if !self.shacl.is_current(&o) {
            return;
        }
        self.timers.clear(Timer::ShaclProgress);
        if self.progress.is_shown(Work::Shacl) {
            let summary = shacl::violation_summary(&o.diagnostics, shacl_validate::SKIPPED_CODE);
            self.progress.end(&self.client, Work::Shacl, summary);
        }
        if self.shacl.results.set(o.diagnostics, &o.docs, self.enc) {
            self.knowledge_changed();
        }
    }

    /// `turtle.reasoning.rules` changed: turning reasoning on creates its
    /// state, turning it off drops the state, the thread and the findings.
    /// A change of rules or size limit reruns it, as any setting does.
    fn reasoning_setting(&mut self) {
        let settings = self.layers.settings();
        if self.reasoning.is_none() {
            self.reasoning = crate::reasoning::Shared::when_on(settings, self.spawn);
            return;
        }
        if settings.reasoning != crate::settings::Reasoning::Off {
            return;
        }
        self.reasoning = None;
        self.timers.clear(Timer::ReasoningTyping);
        self.timers.clear(Timer::ReasoningProgress);
        self.progress
            .end(&self.client, Work::Reasoning, "Reasoning off".into());
        if self.reasoning_runs.stop() {
            self.knowledge_changed();
        }
    }

    /// Start reasoning over the workspace in the background (once indexed,
    /// with reasoning on); embedded, here and now.
    fn reason(&mut self) {
        let Some(shared) = self.reasoning.clone() else {
            return;
        };
        if !self.index.merged() {
            return;
        }
        let docs: Vec<_> = self
            .ws
            .knowledge()
            .docs()
            .map(|(_, s, a)| (s, a.clone()))
            .collect();
        let mut job = self
            .reasoning_runs
            .job(docs, self.layers.settings(), self.enc);
        if job.findings {
            // What the findings in a document without prefixes of its own
            // are named with.
            job.project = job
                .docs
                .iter()
                .filter(|(s, a)| {
                    *s != crate::knowledge::Source::External && !a.parsed.syntax.has_prefixes()
                })
                .map(|(_, a)| (a.uri.clone(), self.ws.project_prefixes_for(&a.uri)))
                .collect();
        }
        if self.spawn == Spawn::Inline {
            let outcome = crate::reasoning::run_inline(&shared, &job);
            self.reasoning_outcome(outcome);
            return;
        }
        // A superseded run counts as the same run going on.
        if self.progress.supported()
            && !self.progress.is_shown(Work::Reasoning)
            && !self.timers.is_set(Timer::ReasoningProgress)
        {
            if self.reasoning_progress_now {
                self.progress
                    .begin(&mut self.client, Work::Reasoning, REASONING_TITLE);
            } else {
                self.timers.set(
                    Timer::ReasoningProgress,
                    Instant::now() + REASONING_PROGRESS_DELAY,
                );
            }
        }
        if let Err(e) = self.reasoning_runs.submit(job, &shared) {
            self.client.warn(format!(
                "turtle-lsp could not start its reasoning thread: {e}"
            ));
            self.reasoning_gone();
        }
    }

    fn reasoning_outcome(&mut self, o: crate::reasoning::Outcome) {
        use crate::reasoning::Stopped;
        let current = self.reasoning_runs.is_current(&o);
        if !current || o.stopped == Some(Stopped::Superseded) {
            // Dropped, with its result. Without a newer run going on,
            // nothing runs until typing pauses: the progress ends.
            if let Some(shared) = &self.reasoning {
                shared.discard(o.generation);
            }
            if !self.reasoning_runs.newer_submitted(&o) {
                self.timers.clear(Timer::ReasoningProgress);
                self.progress.end(
                    &self.client,
                    Work::Reasoning,
                    "Stopped: the text changed".into(),
                );
            }
            return;
        }
        self.timers.clear(Timer::ReasoningProgress);
        if let Some(Stopped::TimeLimit { limit, kept }) = o.stopped {
            self.reasoning_stopped(limit, kept);
            return;
        }
        // Hover reads this run's result now.
        if let Some(shared) = &self.reasoning {
            shared.show(o.generation);
        }
        if self.progress.is_shown(Work::Reasoning) {
            let summary = reasoning::summary(&o.diagnostics);
            self.progress.end(&self.client, Work::Reasoning, summary);
        }
        if (self.reasoning_runs).set_results(o.diagnostics, &o.docs, self.enc) {
            self.knowledge_changed();
        }
    }

    /// The current run stopped at its time limit, `limit`: the findings
    /// shown stay, and so does the result hover reads, that of the run
    /// `kept` (`None` when none is shown). The user is told: in the progress
    /// and the log each time, and in a message only on the first stop since
    /// a run last finished, so that a workspace too large for the limit
    /// raises no message on every pause in typing.
    fn reasoning_stopped(&mut self, limit: Duration, kept: Option<u64>) {
        let limit = if limit.subsec_nanos() == 0 {
            format!("{} s", limit.as_secs())
        } else {
            format!("{} ms", limit.as_millis())
        };
        let shown = if self.layers.settings().reasoning_diagnostics {
            "hover and the findings show"
        } else {
            "hover shows"
        };
        let (end, last) = match kept {
            Some(_) => (
                format!("; {shown} the last result"),
                format!(" Until a run finishes, {shown} the last result that did."),
            ),
            None => (String::new(), String::new()),
        };
        self.progress.end(
            &self.client,
            Work::Reasoning,
            format!("Stopped at the {limit} time limit{end}"),
        );
        let message = format!(
            "TurbOWL stopped reasoning at its time limit of {limit}: this workspace takes \
             longer than that.{last} To turn reasoning off, set turtle.reasoning.rules to off."
        );
        let typ = if self.reasoning_runs.first_stop() {
            self.client.warn(message.clone());
            MessageType::WARNING
        } else {
            MessageType::INFO
        };
        let params = LogMessageParams { typ, message };
        self.client
            .notify(lsp_types::notification::LogMessage::METHOD, params);
    }
}

/// Whether a document of `kind` feeds reasoning: RDF does, a SPARQL query
/// or update adds no triples. Unknown (`None`) counts as RDF.
fn feeds_reasoning(kind: Option<DocKind>) -> bool {
    kind != Some(DocKind::Sparql)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod review_tests;
