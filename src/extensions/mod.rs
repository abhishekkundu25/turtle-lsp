//! The requests beyond the LSP standard, each in a file of its own:
//! `turtle/graph` ([`graph`]) and `turtle/query` ([`query`]). The server
//! hands every method [`handles`] to [`request`], and lists them under
//! `experimental` ([`capabilities`]). "▶ Run query" ([`run_query`]) is two
//! commands and a state the server drives; so are the [`Runs`] of the
//! extension requests that threads answer.

pub(crate) mod graph;
pub(crate) mod query;
pub(crate) mod run_query;

use crate::ide::Session;
use crate::server::WORKER_STACK;
use crate::server::wire::Out;
use crate::worker::Spawn;
use crossbeam_channel::Sender;
use lsp_server::{ErrorCode, Request, RequestId, Response};
use rustc_hash::FxHashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// A result as JSON text, or the error to answer instead.
type Json = Result<String, (ErrorCode, String)>;
/// [`Json`], or None when a thread answers the request ([`on_thread`]).
type Answer = Result<Option<String>, (ErrorCode, String)>;

pub(crate) fn handles(method: &str) -> bool {
    method == graph::METHOD || method == query::METHOD
}

/// The `experimental` capability: every extension request, by method.
pub(crate) fn capabilities() -> serde_json::Value {
    serde_json::json!({ graph::METHOD: true, query::METHOD: true })
}

/// Answer the extension request `req`. `out` is for a thread that answers
/// it; `runs` (the requests threads answer) and `root_uris` (the workspace
/// folders as `initialize` named them) are the server's.
pub(crate) fn request(
    req: Request,
    runs: &Runs,
    root_uris: &[String],
    spawn: Spawn,
    out: Sender<Out>,
    s: &mut Session,
) -> Answer {
    match req.method.as_str() {
        query::METHOD => query::request(req, runs, root_uris, spawn, out, s),
        _ => graph::request(req, runs, spawn, out, s),
    }
}

/// A run's entry: the thread's name and its stop flag.
type Entry = (&'static str, Arc<AtomicBool>);

/// The extension requests that threads answer, by request id. The server
/// owns the one `Runs`; the threads hold only its map and remove their own
/// entry when they end, so dropping the `Runs` (the server ends) stops
/// every run.
#[derive(Default)]
pub(crate) struct Runs {
    running: Arc<Mutex<FxHashMap<RequestId, Entry>>>,
}

fn lock(
    running: &Mutex<FxHashMap<RequestId, Entry>>,
) -> std::sync::MutexGuard<'_, FxHashMap<RequestId, Entry>> {
    running.lock().unwrap_or_else(|e| e.into_inner())
}

impl Runs {
    /// The runs of threads named `name` going on.
    fn count(&self, name: &str) -> usize {
        lock(&self.running)
            .values()
            .filter(|(n, _)| *n == name)
            .count()
    }

    /// Stop the run of request `id`, if one goes on. Its thread answers
    /// `RequestCanceled` when its work stops.
    pub(crate) fn cancel(&self, id: &RequestId) {
        if let Some((_, flag)) = lock(&self.running).remove(id) {
            flag.store(true, Ordering::Relaxed);
        }
    }

    /// Stop every run (the server is going away).
    pub(crate) fn cancel_all(&self) {
        for (_, flag) in lock(&self.running).values() {
            flag.store(true, Ordering::Relaxed);
        }
    }
}

impl Drop for Runs {
    fn drop(&mut self) {
        self.cancel_all();
    }
}

/// Answer request `id` with what `work` returns, from a thread named `name`:
/// the main loop goes on meanwhile. `work` gets the run's stop flag, which
/// `$/cancelRequest`, `shutdown` and the end of the server set; a `work`
/// that sees it stops and answers `RequestCanceled`.
fn on_thread(
    runs: &Runs,
    out: Sender<Out>,
    id: RequestId,
    name: &'static str,
    work: impl FnOnce(Arc<AtomicBool>) -> Json + Send + 'static,
) -> Answer {
    let stop = Arc::new(AtomicBool::new(false));
    lock(&runs.running).insert(id.clone(), (name, stop.clone()));
    let running = runs.running.clone();
    let done_id = id.clone();
    let deliver = move |answer: Result<Json, String>| {
        lock(&running).remove(&done_id);
        let id = done_id;
        let msg = match answer.unwrap_or_else(|e| Err((ErrorCode::InternalError, e))) {
            Ok(json) => Out::Result { id, json },
            Err((code, message)) => {
                Out::Message(Response::new_err(id, code as i32, message).into())
            }
        };
        let _ = out.send(msg);
    };
    match Spawn::Thread.run(name, WORKER_STACK, move || work(stop), deliver) {
        Ok(()) => Ok(None),
        Err(e) => {
            lock(&runs.running).remove(&id);
            Err((
                ErrorCode::InternalError,
                format!("turtle-lsp could not start a thread for the {name}: {e}"),
            ))
        }
    }
}
