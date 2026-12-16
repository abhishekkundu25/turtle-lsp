//! Where remote `@context` documents come from. Context processing asks a
//! [`ContextLoader`] for each context URL; the loader decides whether a
//! document is available (a file next to the document, the imports cache,
//! the bundled common contexts) and whether the network may be used.
//!
//! The loaders:
//! - [`NoNetwork`] serves only the documents given to it: tests and the W3C
//!   remote-doc runner inject documents through it;
//! - [`Bundled`] serves the common contexts compiled in
//!   (`data/jsonld-contexts`): the browser engine's loader;
//! - [`DesktopLoader`] (not in the browser build) resolves a web URL, in
//!   order, from the imports cache, the bundled contexts, then the network
//!   when allowed, caching what it fetched. The network is used inline (the
//!   command line) or in the background (the language server, whose main
//!   loop must not wait for it: see [`DesktopLoader::in_background`]).
//!
//! [`for_platform`] picks the desktop or the browser loader. `file:` URLs
//! are the workspace's business (open documents first, then files inside
//! the workspace roots): see `crate::workspace`.

use rustc_hash::FxHashMap;
use std::sync::Arc;

/// A loaded context document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteDocument {
    /// The URL the document was finally read from (after redirects): the
    /// base for relative IRIs inside it.
    pub url: String,
    /// The document's JSON text.
    pub text: Arc<str>,
}

/// Why a context document could not be loaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// Fetching it would need the network, which is not allowed
    /// (`imports.network` / `--network` is off).
    NetworkNotAllowed,
    /// No such document (a missing file, an HTTP 404).
    NotFound,
    /// Any other failure (I/O, HTTP, not JSON), described for the user.
    Failed(String),
    /// Being fetched in the background: the document is parsed again when
    /// it arrives.
    Pending,
}

/// Loads context documents by absolute URL. Synchronous: parsing a document
/// waits for its contexts. Shared across the threads that parse documents.
pub trait ContextLoader: Send + Sync {
    /// The document at `url` (absolute, already resolved against the
    /// referencing document's base).
    fn load(&self, url: &str) -> Result<RemoteDocument, LoadError>;
}

/// A loader that never touches the network or the disk: it serves the
/// documents given with [`NoNetwork::with`], and refuses the rest
/// (`http(s):` URLs with [`LoadError::NetworkNotAllowed`], others with
/// [`LoadError::NotFound`]).
#[derive(Clone, Debug, Default)]
pub struct NoNetwork {
    docs: FxHashMap<String, Arc<str>>,
}

impl NoNetwork {
    /// Serve `text` as the document at `url`.
    pub fn with(mut self, url: impl Into<String>, text: impl Into<Arc<str>>) -> NoNetwork {
        self.docs.insert(url.into(), text.into());
        self
    }
}

impl ContextLoader for NoNetwork {
    fn load(&self, url: &str) -> Result<RemoteDocument, LoadError> {
        match self.docs.get(url) {
            Some(text) => Ok(RemoteDocument {
                url: url.to_string(),
                text: text.clone(),
            }),
            None if is_web(url) => Err(LoadError::NetworkNotAllowed),
            None => Err(LoadError::NotFound),
        }
    }
}

/// The loader for this build: [`DesktopLoader`] over the user's imports
/// cache, fetching only when `network` is on; [`Bundled`] in the browser.
pub(crate) fn for_platform(network: bool) -> Arc<dyn ContextLoader> {
    #[cfg(not(target_arch = "wasm32"))]
    return Arc::new(DesktopLoader::new(
        crate::imports::import_cache_dir(),
        network,
    ));
    #[cfg(target_arch = "wasm32")]
    {
        let _ = network;
        Arc::new(Bundled)
    }
}

// ---- bundled contexts ----

/// A context compiled in: the URLs it is served for (without the scheme;
/// `http:` and `https:` both match), the URL it was fetched from, its text.
struct BundledContext {
    urls: &'static [&'static str],
    source: &'static str,
    text: &'static str,
}

/// See `data/jsonld-contexts/README.md` for where each came from.
static BUNDLED: &[BundledContext] = &[
    BundledContext {
        urls: &[
            "schema.org",
            "schema.org/",
            "schema.org/docs/jsonldcontext.json",
            "schema.org/docs/jsonldcontext.jsonld",
        ],
        source: "https://schema.org/docs/jsonldcontext.jsonld",
        text: include_str!("../../data/jsonld-contexts/schema-org.jsonld"),
    },
    BundledContext {
        urls: &[
            "www.w3.org/ns/activitystreams",
            "www.w3.org/ns/activitystreams.jsonld",
        ],
        source: "https://www.w3.org/ns/activitystreams",
        text: include_str!("../../data/jsonld-contexts/activitystreams.jsonld"),
    },
    BundledContext {
        urls: &["www.w3.org/2018/credentials/v1"],
        source: "https://www.w3.org/2018/credentials/v1",
        text: include_str!("../../data/jsonld-contexts/credentials-v1.jsonld"),
    },
    BundledContext {
        urls: &["www.w3.org/ns/credentials/v2"],
        source: "https://www.w3.org/ns/credentials/v2",
        text: include_str!("../../data/jsonld-contexts/credentials-v2.jsonld"),
    },
    BundledContext {
        urls: &["www.w3.org/ns/did/v1"],
        source: "https://www.w3.org/ns/did/v1",
        text: include_str!("../../data/jsonld-contexts/did-v1.jsonld"),
    },
];

/// The bundled context served for `url`, if any. Its `url` is where the
/// bundled copy was fetched from.
pub(crate) fn bundled(url: &str) -> Option<RemoteDocument> {
    let rest = after_web_scheme(url)?;
    BUNDLED
        .iter()
        .find(|c| c.urls.contains(&rest))
        .map(|c| RemoteDocument {
            url: c.source.to_string(),
            text: Arc::from(c.text),
        })
}

/// A loader serving only the bundled contexts: the browser engine's, which
/// has neither files nor network. Other URLs fail as with [`NoNetwork`].
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Bundled;

impl ContextLoader for Bundled {
    fn load(&self, url: &str) -> Result<RemoteDocument, LoadError> {
        bundled(url).ok_or_else(|| refused(url))
    }
}

/// The error for a document nobody supplied: a web URL needs the network.
fn refused(url: &str) -> LoadError {
    if is_web(url) {
        LoadError::NetworkNotAllowed
    } else {
        LoadError::NotFound
    }
}

/// Whether `url` is a web address: `http:` or `https:`, the scheme in any
/// letter case (RFC 3986, 3.1). The one test of it.
pub(crate) fn is_web(url: &str) -> bool {
    after_web_scheme(url).is_some()
}

/// What follows `http://` or `https://` in `url`, the scheme in any case.
fn after_web_scheme(url: &str) -> Option<&str> {
    let (scheme, rest) = url.split_once("://")?;
    (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")).then_some(rest)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use desktop::{DesktopLoader, read_context_file};

#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use super::{ContextLoader, LoadError, RemoteDocument, bundled, is_web, refused};
    use crate::fetch::{self, Budget, MAX_FETCH_BYTES, Policy};
    use crossbeam_channel::{Receiver, Sender, unbounded};
    use rustc_hash::{FxHashMap, FxHashSet};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, Weak};
    use std::time::{Duration, Instant, SystemTime};

    const ACCEPT: &str = "application/ld+json, application/json;q=0.9";
    /// The extension of a cached context: an import of the same URL, which
    /// may negotiate another representation, is cached as `<hash>.jsonld`.
    pub(super) const CONTEXT_EXTENSION: &str = "context.jsonld";
    /// A failed fetch is not tried again for this long.
    const RETRY_FETCH_AFTER: Duration = Duration::from_secs(300);
    /// Documents and failures kept in memory; the least recently used go first.
    pub(super) const MEMO_ENTRIES: usize = 256;

    #[cfg(test)]
    thread_local! {
        /// Cache files looked at to tell whether a remembered document is
        /// current, and how many of those looks held the memo lock.
        pub(super) static STATS: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
    }

    /// Loads web contexts on the desktop, in order: the imports cache
    /// (`<sha256>.jsonld` beside the cached imports, with the `.url` file that
    /// names the URL it came from); the bundled contexts; then, only when the
    /// network is on, the web, saving what it fetched to the cache. Recently
    /// used documents are kept in memory (and read again if their cache file
    /// changed), and a failed fetch is not retried for five minutes. Other
    /// URLs are not found.
    ///
    /// Clones share their state (memory, the queue of fetches).
    #[derive(Clone)]
    pub(crate) struct DesktopLoader {
        inner: Arc<Inner>,
    }

    struct Inner {
        cache: Option<PathBuf>,
        network: Network,
        policy: Policy,
        memo: Mutex<Memos>,
        /// Held while fetching inline, so documents parsed in parallel fetch
        /// a context once.
        fetching: Mutex<()>,
    }

    enum Network {
        Off,
        /// Fetch while the document waits.
        Inline,
        /// Fetch on another thread; the URL goes to `done` once the result
        /// is known (loaded or failed).
        Background(Background),
    }

    struct Background {
        /// URLs waiting for, or in, the fetcher: each is fetched once.
        queued: Mutex<FxHashSet<String>>,
        /// The queue of the one fetcher thread, started with the first URL.
        /// The thread ends when this is dropped with the loader.
        fetcher: Mutex<Option<Sender<String>>>,
        done: Sender<String>,
        /// Fetcher threads started so far.
        started: AtomicUsize,
    }

    /// Where a document came from, to notice when it changes.
    #[derive(Clone, PartialEq)]
    struct Stamp {
        path: PathBuf,
        modified: Option<SystemTime>,
        len: u64,
    }

    impl Stamp {
        fn of(path: &Path) -> Option<Stamp> {
            let m = std::fs::metadata(path).ok()?;
            Some(Stamp {
                path: path.to_path_buf(),
                modified: m.modified().ok(),
                len: m.len(),
            })
        }

        /// Whether the file is as it was.
        fn current(&self) -> bool {
            Stamp::of(&self.path)
                .is_some_and(|now| now.modified == self.modified && now.len == self.len)
        }
    }

    #[derive(Clone)]
    enum Memo {
        /// A document, with the cache file it was read from or saved to.
        Loaded(RemoteDocument, Option<Stamp>),
        Failed(Instant, LoadError),
    }

    /// The memo: entries with the tick of their last use.
    #[derive(Default)]
    struct Memos {
        entries: FxHashMap<String, (u64, Memo)>,
        tick: u64,
    }

    impl DesktopLoader {
        /// `cache` is the imports cache directory (None: no cache). With
        /// `network`, a context that is neither cached nor bundled is
        /// fetched while the document waits.
        pub(crate) fn new(cache: Option<PathBuf>, network: bool) -> DesktopLoader {
            let network = if network {
                Network::Inline
            } else {
                Network::Off
            };
            DesktopLoader::with(cache, network, Policy::from_env())
        }

        /// A loader that fetches in the background: a context that is
        /// neither cached nor bundled is [`LoadError::Pending`] at first,
        /// and its URL arrives on the receiver once it has been fetched (or
        /// failed); documents that use it are then parsed again. One thread
        /// fetches, one context after another.
        pub(crate) fn in_background(cache: Option<PathBuf>) -> (DesktopLoader, Receiver<String>) {
            DesktopLoader::in_background_with(cache, Policy::from_env())
        }

        pub(super) fn in_background_with(
            cache: Option<PathBuf>,
            policy: Policy,
        ) -> (DesktopLoader, Receiver<String>) {
            let (done, rx) = unbounded();
            let network = Network::Background(Background {
                queued: Mutex::default(),
                fetcher: Mutex::default(),
                done,
                started: AtomicUsize::new(0),
            });
            (DesktopLoader::with(cache, network, policy), rx)
        }

        fn with(cache: Option<PathBuf>, network: Network, policy: Policy) -> DesktopLoader {
            DesktopLoader {
                inner: Arc::new(Inner {
                    cache,
                    network,
                    policy,
                    memo: Mutex::default(),
                    fetching: Mutex::default(),
                }),
            }
        }

        /// [`DesktopLoader::new`] fetching under `policy`.
        pub(crate) fn new_with(
            cache: Option<PathBuf>,
            network: bool,
            policy: Policy,
        ) -> DesktopLoader {
            let network = if network {
                Network::Inline
            } else {
                Network::Off
            };
            DesktopLoader::with(cache, network, policy)
        }

        /// Fetcher threads started so far.
        #[cfg(test)]
        pub(super) fn threads_started(&self) -> usize {
            match &self.inner.network {
                Network::Background(bg) => bg.started.load(Ordering::SeqCst),
                _ => 0,
            }
        }

        /// Whether `url` is in memory, without counting as a use of it.
        #[cfg(test)]
        pub(super) fn is_remembered(&self, url: &str) -> bool {
            self.inner
                .memo
                .lock()
                .is_ok_and(|m| m.entries.contains_key(url))
        }

        /// Documents and failures in memory.
        #[cfg(test)]
        pub(super) fn memo_len(&self) -> usize {
            self.inner.memo.lock().map_or(0, |m| m.entries.len())
        }
    }

    impl Inner {
        /// What the memo holds for `url`, if it still holds. A document read
        /// from a cache file is checked against the file, with the memo lock
        /// let go: a look at the disk must not hold up every other load.
        fn remembered(&self, url: &str) -> Option<Result<RemoteDocument, LoadError>> {
            let (doc, stamp) = {
                let mut memos = self.memo.lock().ok()?;
                memos.tick += 1;
                let tick = memos.tick;
                let (used, memo) = memos.entries.get_mut(url)?;
                *used = tick;
                match memo {
                    Memo::Loaded(doc, Some(stamp)) => (doc.clone(), stamp.clone()),
                    Memo::Loaded(doc, None) => return Some(Ok(doc.clone())),
                    Memo::Failed(at, e) if at.elapsed() < RETRY_FETCH_AFTER => {
                        return Some(Err(e.clone()));
                    }
                    Memo::Failed(..) => {
                        memos.entries.remove(url);
                        return None;
                    }
                }
            };
            if self.unchanged(&stamp) {
                return Some(Ok(doc));
            }
            // A cache file that changed or went away is read again. The
            // entry goes unless another load replaced it meanwhile.
            if let Ok(mut memos) = self.memo.lock()
                && matches!(memos.entries.get(url), Some((_, Memo::Loaded(_, Some(s)))) if *s == stamp)
            {
                memos.entries.remove(url);
            }
            None
        }

        /// Whether the file of `stamp` is as it was (a look at the disk).
        fn unchanged(&self, stamp: &Stamp) -> bool {
            #[cfg(test)]
            STATS.with(|s| {
                let (n, locked) = s.get();
                s.set((n + 1, locked + usize::from(self.memo.try_lock().is_err())));
            });
            stamp.current()
        }

        fn remember(
            &self,
            url: &str,
            result: &Result<RemoteDocument, LoadError>,
            stamp: Option<Stamp>,
        ) {
            let memo = match result {
                Ok(doc) => Memo::Loaded(doc.clone(), stamp),
                Err(e) => Memo::Failed(Instant::now(), e.clone()),
            };
            let Ok(mut memos) = self.memo.lock() else {
                return;
            };
            memos.tick += 1;
            let tick = memos.tick;
            memos.entries.insert(url.to_string(), (tick, memo));
            while memos.entries.len() > MEMO_ENTRIES {
                let Some(oldest) = memos
                    .entries
                    .iter()
                    .min_by_key(|(_, (used, _))| *used)
                    .map(|(k, _)| k.clone())
                else {
                    break;
                };
                memos.entries.remove(&oldest);
            }
        }

        /// The background fetch of `url` ended, with `crashed` the reason
        /// when it did not complete: the fetch is no longer queued, and
        /// whoever waits for the context is told.
        fn fetched(&self, url: &str, crashed: Option<String>) {
            if let Some(why) = crashed {
                self.remember(url, &Err(LoadError::Failed(why)), None);
            }
            if let Network::Background(bg) = &self.network {
                if let Ok(mut q) = bg.queued.lock() {
                    q.remove(url);
                }
                let _ = bg.done.send(url.to_string());
            }
        }

        /// The cached copy of `url`, with its final URL (which a `.url`
        /// file beside it names, and, on its first line, the URL it was
        /// fetched from: a copy that names another URL is not this one's).
        /// A context has a name of its own; one the released version wrote
        /// under the import's name is still read, an import's copy is not.
        fn cached(&self, url: &str) -> Option<(RemoteDocument, Stamp)> {
            let dir = self.cache.as_ref()?;
            let (path, side) = [CONTEXT_EXTENSION, "jsonld"].iter().find_map(|ext| {
                let path = fetch::cache_file_as(dir, url, ext);
                let side = fetch::Sidecar::read(&path).filter(|s| s.url == url && !s.import)?;
                Some((path, side))
            })?;
            let text = read_limited(&path).ok()?;
            let stamp = Stamp::of(&path)?;
            Some((
                RemoteDocument {
                    url: side.final_url,
                    text: text.into(),
                },
                stamp,
            ))
        }

        /// Save a fetched document; a failed write only costs a fetch later.
        fn save(&self, url: &str, doc: &RemoteDocument) -> Option<Stamp> {
            let dir = self.cache.as_ref()?;
            if !fetch::cacheable(url) {
                return None;
            }
            let path = fetch::cache_file_as(dir, url, CONTEXT_EXTENSION);
            // The document first: a new `.url` file beside an old document would vouch for it.
            fetch::write_atomic(&path, doc.text.as_bytes()).ok()?;
            let sidecar = fetch::Sidecar {
                url: url.to_string(),
                final_url: doc.url.clone(),
                import: false,
            };
            sidecar.write(&path).ok()?;
            Stamp::of(&path)
        }

        fn fetch(&self, url: &str) -> Result<RemoteDocument, LoadError> {
            let _one_at_a_time = self.fetching.lock();
            #[cfg(test)]
            if url.contains("turtle-lsp-test-panic") {
                panic!("injected fetch panic");
            }
            if let Some(r) = self.remembered(url) {
                return r;
            }
            let result = fetch(url, self.policy);
            let stamp = result.as_ref().ok().and_then(|doc| self.save(url, doc));
            self.remember(url, &result, stamp);
            result
        }
    }

    /// Fetch queued URLs one after another until the loader is gone. A panic
    /// fetching one is that context's failure; the thread goes on.
    fn fetch_queue(inner: Weak<Inner>, queue: Receiver<String>) {
        while let Ok(url) = queue.recv() {
            let Some(inner) = inner.upgrade() else { break };
            let ended = crate::worker::catch("fetching a JSON-LD context", || {
                let _ = inner.fetch(&url);
            });
            inner.fetched(&url, ended.err());
        }
    }

    impl Inner {
        /// Queue `url` for the fetcher thread, starting it if need be.
        fn enqueue(self: &Arc<Inner>, bg: &Background, url: &str) {
            if !bg
                .queued
                .lock()
                .map(|mut q| q.insert(url.to_string()))
                .unwrap_or(false)
            {
                return;
            }
            let Ok(mut fetcher) = bg.fetcher.lock() else {
                return self.fetched(url, Some("the context queue is unusable".into()));
            };
            // A thread that ended (it should not) is replaced once.
            for _ in 0..2 {
                if fetcher.is_none() {
                    let (tx, rx) = unbounded();
                    let weak = Arc::downgrade(self);
                    bg.started.fetch_add(1, Ordering::SeqCst);
                    let started = crate::worker::spawn_guarded(
                        "jsonld-context",
                        4 << 20,
                        move || fetch_queue(weak, rx),
                        |_| {},
                    );
                    if let Err(e) = started {
                        return self.fetched(url, Some(e.to_string()));
                    }
                    *fetcher = Some(tx);
                }
                if fetcher
                    .as_ref()
                    .is_some_and(|tx| tx.send(url.to_string()).is_ok())
                {
                    return;
                }
                *fetcher = None;
            }
            self.fetched(url, Some("the context fetcher stopped".into()));
        }
    }

    impl ContextLoader for DesktopLoader {
        fn load(&self, url: &str) -> Result<RemoteDocument, LoadError> {
            let inner = &self.inner;
            if !is_web(url) {
                return Err(LoadError::NotFound);
            }
            if let Some(r) = inner.remembered(url) {
                return r;
            }
            if let Some((doc, stamp)) = inner.cached(url) {
                inner.remember(url, &Ok(doc.clone()), Some(stamp));
                return Ok(doc);
            }
            if let Some(doc) = bundled(url) {
                inner.remember(url, &Ok(doc.clone()), None);
                return Ok(doc);
            }
            match &inner.network {
                Network::Off => Err(refused(url)),
                Network::Inline => inner.fetch(url),
                Network::Background(bg) => {
                    inner.enqueue(bg, url);
                    Err(LoadError::Pending)
                }
            }
        }
    }

    /// The text of a context file on disk: at most [`MAX_FETCH_BYTES`],
    /// UTF-8, without a BOM.
    pub(crate) fn read_context_file(path: &Path) -> Result<String, LoadError> {
        read_limited(path)
    }

    /// A context file's text: at most [`MAX_FETCH_BYTES`], UTF-8, no BOM.
    fn read_limited(path: &Path) -> Result<String, LoadError> {
        let meta = std::fs::metadata(path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => LoadError::NotFound,
            _ => LoadError::Failed(e.to_string()),
        })?;
        if meta.len() > MAX_FETCH_BYTES {
            return Err(too_large());
        }
        let bytes = std::fs::read(path).map_err(|e| LoadError::Failed(e.to_string()))?;
        text_of(bytes)
    }

    fn too_large() -> LoadError {
        LoadError::Failed(format!(
            "larger than {} MB",
            MAX_FETCH_BYTES / (1024 * 1024)
        ))
    }

    fn text_of(bytes: Vec<u8>) -> Result<String, LoadError> {
        let text = String::from_utf8(bytes)
            .map_err(|_| LoadError::Failed("the document is not UTF-8".into()))?;
        Ok(match text.strip_prefix('\u{feff}') {
            Some(t) => t.to_string(),
            None => text,
        })
    }

    /// GET a context. A response that is not JSON but links to a JSON-LD
    /// alternate (`Link: <...>; rel="alternate"; type="application/ld+json"`,
    /// as schema.org answers) is followed once, through the same rules: the
    /// link is a request like any other, counted in the one budget of this
    /// document.
    pub(super) fn fetch(url: &str, policy: Policy) -> Result<RemoteDocument, LoadError> {
        let mut budget = Budget::document();
        let mut r = get(url, policy, &mut budget)?;
        if !is_json(r.content_type.as_deref())
            && let Some(alt) = r.link.as_deref().and_then(alternate_jsonld)
            && let Some(alt) = url::Url::parse(&r.final_url)
                .ok()
                .and_then(|base| base.join(&alt).ok())
        {
            r = get(alt.as_str(), policy, &mut budget)?;
        }
        let text = text_of(r.body)?;
        serde_json::from_str::<serde::de::IgnoredAny>(&text)
            .map_err(|e| LoadError::Failed(format!("{url} is not JSON: {e}")))?;
        Ok(RemoteDocument {
            url: r.final_url,
            text: text.into(),
        })
    }

    fn get(url: &str, policy: Policy, budget: &mut Budget) -> Result<fetch::Response, LoadError> {
        fetch::get(url, ACCEPT, policy, budget).map_err(|e| match e.status {
            Some(404 | 410) => LoadError::NotFound,
            _ => LoadError::Failed(format!("{url} could not be fetched: {}", e.message)),
        })
    }

    fn is_json(content_type: Option<&str>) -> bool {
        content_type.is_some_and(|ct| {
            let ct = ct
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            ct == "application/json" || ct.ends_with("+json")
        })
    }

    /// The target of the first `rel="alternate"` link of type
    /// `application/ld+json` in a `Link` header.
    pub(super) fn alternate_jsonld(header: &str) -> Option<String> {
        outside(header, ',').find_map(|link| {
            let (target, params) = link.trim().strip_prefix('<')?.split_once('>')?;
            let mut alternate = false;
            let mut jsonld = false;
            for p in outside(params, ';') {
                let Some((k, v)) = p.split_once('=') else {
                    continue;
                };
                let v = v.trim().trim_matches('"');
                match k.trim().to_ascii_lowercase().as_str() {
                    "rel" => alternate = v.split_whitespace().any(|r| r == "alternate"),
                    "type" => jsonld = v.eq_ignore_ascii_case("application/ld+json"),
                    _ => {}
                }
            }
            (alternate && jsonld).then(|| target.to_string())
        })
    }

    /// `text` split at each `sep` that is not inside `<…>` or `"…"`.
    fn outside(text: &str, sep: char) -> impl Iterator<Item = &str> {
        let (mut angle, mut quote) = (false, false);
        text.split(move |c: char| {
            match c {
                '<' if !quote => angle = true,
                '>' if !quote => angle = false,
                '"' if !angle => quote = !quote,
                _ => return c == sep && !angle && !quote,
            }
            false
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_network_serves_only_what_it_was_given() {
        let l = NoNetwork::default().with("https://example.org/ctx", "{}");
        let doc = l.load("https://example.org/ctx").unwrap();
        assert_eq!(
            (doc.url.as_str(), &*doc.text),
            ("https://example.org/ctx", "{}")
        );
        assert_eq!(
            l.load("https://schema.org/"),
            Err(LoadError::NetworkNotAllowed)
        );
        assert_eq!(l.load("file:///x/ctx.jsonld"), Err(LoadError::NotFound));
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod desktop_tests {
    use super::desktop::{CONTEXT_EXTENSION, MEMO_ENTRIES};
    use super::*;
    use crate::fetch::{Policy, cache_file_as};
    use std::path::PathBuf;

    /// A fresh directory, removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> TempDir {
            let d =
                std::env::temp_dir().join(format!("turtle-lsp-ctx-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            TempDir(d)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A cache entry as the loader writes it: the document and the `.url` file
    /// that names the URL it was fetched from and where it came to rest.
    fn write_cached(dir: &std::path::Path, url: &str, text: &str, final_url: &str) {
        let path = cache_file_as(dir, url, CONTEXT_EXTENSION);
        std::fs::write(&path, text).unwrap();
        let sidecar = crate::fetch::Sidecar {
            url: url.into(),
            final_url: final_url.into(),
            import: false,
        };
        sidecar.write(&path).unwrap();
    }

    fn loopback() -> Policy {
        Policy {
            allow_private: true,
        }
    }

    fn file_url(path: &std::path::Path) -> String {
        url::Url::from_file_path(path).unwrap().to_string()
    }

    #[test]
    fn offline_the_common_contexts_come_from_the_bundle() {
        let cache = TempDir::new("bundled");
        let l = DesktopLoader::new(Some(cache.0.clone()), false);
        for url in [
            "https://schema.org/",
            "http://schema.org",
            "https://schema.org/docs/jsonldcontext.json",
        ] {
            let doc = l.load(url).unwrap();
            assert_eq!(doc.url, "https://schema.org/docs/jsonldcontext.jsonld");
            assert!(doc.text.contains("\"@vocab\": \"http://schema.org/\""));
        }
        for url in [
            "https://www.w3.org/ns/activitystreams",
            "https://www.w3.org/2018/credentials/v1",
            "https://www.w3.org/ns/credentials/v2",
            "https://www.w3.org/ns/did/v1",
        ] {
            assert_eq!(l.load(url).unwrap().url, url);
            assert_eq!(Bundled.load(url).unwrap().url, url);
        }
        // Nothing was written to the cache.
        assert_eq!(std::fs::read_dir(&cache.0).unwrap().count(), 0);
    }

    #[test]
    fn every_bundled_context_is_json() {
        for c in BUNDLED {
            let v: serde_json::Value = serde_json::from_str(c.text).unwrap();
            assert!(v.get("@context").is_some(), "{}", c.source);
        }
    }

    #[test]
    fn with_the_network_off_an_unknown_remote_context_is_refused() {
        let cache = TempDir::new("refused");
        let l = DesktopLoader::new(Some(cache.0.clone()), false);
        assert_eq!(
            l.load("https://example.org/context.jsonld"),
            Err(LoadError::NetworkNotAllowed)
        );
        assert_eq!(
            Bundled.load("https://example.org/context.jsonld"),
            Err(LoadError::NetworkNotAllowed)
        );
        assert_eq!(l.load("urn:x:context"), Err(LoadError::NotFound));
    }

    #[test]
    fn a_cached_context_is_served_without_the_network() {
        let cache = TempDir::new("cached");
        let url = "https://example.org/context.jsonld";
        let moved = "https://example.org/v2/context.jsonld";
        write_cached(&cache.0, url, r#"{"@context": {}}"#, url);
        let other = "https://example.org/other";
        write_cached(&cache.0, other, "{}", moved);

        let l = DesktopLoader::new(Some(cache.0.clone()), false);
        let doc = l.load(url).unwrap();
        assert_eq!((doc.url.as_str(), &*doc.text), (url, r#"{"@context": {}}"#));
        // The cache comes before the bundle, and keeps a redirect's target.
        assert_eq!(l.load(other).unwrap().url, moved);
    }

    #[test]
    fn a_context_file_is_read_without_its_bom_and_the_loader_leaves_file_urls_alone() {
        let dir = TempDir::new("file");
        let path = dir.0.join("ctx.jsonld");
        std::fs::write(
            &path,
            "\u{feff}{\"@context\": {\"a\": \"http://ex.org/a\"}}",
        )
        .unwrap();
        assert!(read_context_file(&path).unwrap().starts_with('{'));
        assert_eq!(
            read_context_file(&dir.0.join("missing.jsonld")),
            Err(LoadError::NotFound)
        );
        // The workspace serves `file:` URLs (open documents, then files
        // inside its roots); the loader never reads one.
        let l = DesktopLoader::new(None, false);
        assert_eq!(l.load(&file_url(&path)), Err(LoadError::NotFound));
    }

    /// A local HTTP server answering every request with a context; the
    /// requested paths are logged.
    fn serve() -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
        serve_with(|_| {
            let body = r#"{"@context": {"a": "http://ex.org/a"}}"#;
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/ld+json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
        })
    }

    /// A local HTTP server; `route` turns a request path into the whole
    /// response. The requested paths are logged.
    fn serve_with(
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

    #[test]
    fn a_panic_in_a_background_fetch_is_a_failed_context_and_the_waiting_document_is_told() {
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let (l, done) = DesktopLoader::in_background(None);
        let url = "https://example.org/turtle-lsp-test-panic.jsonld";
        assert_eq!(l.load(url), Err(LoadError::Pending));
        let told = done.recv_timeout(std::time::Duration::from_secs(10));
        std::panic::set_hook(hook);
        assert_eq!(told.as_deref(), Ok(url), "the document would wait for ever");
        // The failure is remembered, not retried per document, and says why.
        match l.load(url) {
            Err(LoadError::Failed(why)) => assert!(why.contains("internal error"), "{why}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn in_the_background_a_context_is_pending_then_loaded_and_fetched_once() {
        let cache = TempDir::new("background");
        let (base, log) = serve();
        let url = format!("{base}/ctx.jsonld");
        let (l, done) = DesktopLoader::in_background_with(Some(cache.0.clone()), loopback());
        assert_eq!(l.load(&url), Err(LoadError::Pending));
        // Asked again while the fetch runs: still pending, not fetched twice.
        let again = l.load(&url);
        assert!(
            again == Err(LoadError::Pending) || again.is_ok(),
            "{again:?}"
        );
        let arrived = done
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap();
        assert_eq!(arrived, url);
        let doc = l.load(&url).unwrap();
        assert!(doc.text.contains("ex.org"));
        assert!(cache_file_as(&cache.0, &url, CONTEXT_EXTENSION).is_file());
        assert_eq!(*log.lock().unwrap(), ["/ctx.jsonld"]);
        // Nothing else is announced.
        assert!(done.try_recv().is_err());
    }

    #[test]
    fn link_headers_name_the_jsonld_alternate() {
        use super::desktop::alternate_jsonld;
        assert_eq!(
            alternate_jsonld(
                r#"</docs/jsonldcontext.jsonld>; rel="alternate"; type="application/ld+json""#
            )
            .as_deref(),
            Some("/docs/jsonldcontext.jsonld")
        );
        assert_eq!(
            alternate_jsonld(r#"<a.html>; rel="alternate"; type="text/html", <b.jsonld>; rel=alternate; type="application/ld+json""#)
                .as_deref(),
            Some("b.jsonld")
        );
        assert_eq!(
            alternate_jsonld(r#"<c.jsonld>; rel="http://www.w3.org/ns/json-ld#context""#),
            None
        );
    }

    #[test]
    fn a_comma_inside_the_link_target_is_part_of_it() {
        use super::desktop::alternate_jsonld;
        let jsonld = r#"rel="alternate"; type="application/ld+json""#;
        for (header, want) in [
            (format!("</ctx,a>; {jsonld}"), Some("/ctx,a")),
            // Several fields joined, the second one names it.
            (
                format!("<a.html>; rel=\"alternate\"; type=\"text/html\", <b>; {jsonld}"),
                Some("b"),
            ),
            // A comma or a semicolon in a quoted value splits nothing.
            (
                format!(r#"<t>; title="a, <x>; b"; {jsonld}, <u>; {jsonld}"#),
                Some("t"),
            ),
            (
                r#"<p>; rel="alternate preload"; type="application/ld+json""#.into(),
                Some("p"),
            ),
            (
                r#"<q>; REL="alternate"; TYPE="application/ld+json""#.into(),
                Some("q"),
            ),
            (
                r#"<r>; rel="preload"; type="application/ld+json""#.into(),
                None,
            ),
            (r#"<s>; rel="alternate"; type="text/html""#.into(), None),
        ] {
            assert_eq!(alternate_jsonld(&header).as_deref(), want, "{header}");
        }
    }

    #[test]
    fn a_jsonld_alternate_in_a_second_link_field_is_followed() {
        let json = r#"{"@context": {}}"#;
        let (base, log) = serve_with(move |path| {
            match path {
            "/separate" => "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nLink: </style.css>; rel=\"preload\"\r\nLink: </ctx>; rel=\"alternate\"; type=\"application/ld+json\"\r\nContent-Length: 2\r\nConnection: close\r\n\r\n<>".into(),
            _ => format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/ld+json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json}",
                json.len()
            ),
        }
        });
        let doc = super::desktop::fetch(&format!("{base}/separate"), loopback()).unwrap();
        assert_eq!(doc.url, format!("{base}/ctx"));
        assert_eq!(*log.lock().unwrap(), ["/separate", "/ctx"]);
    }

    #[test]
    fn a_context_with_an_upper_case_scheme_is_fetched() {
        let (base, log) = serve();
        let url = format!("{}/ctx.jsonld", base.replacen("http://", "HTTP://", 1));
        let l = DesktopLoader::new_with(None, true, loopback());
        assert!(l.load(&url).unwrap().text.contains("ex.org"));
        assert_eq!(*log.lock().unwrap(), ["/ctx.jsonld"]);
        // Offline, it is a web address the network would fetch.
        let off = DesktopLoader::new_with(None, false, loopback());
        assert_eq!(off.load(&url), Err(LoadError::NetworkNotAllowed));
        assert_eq!(
            NoNetwork::default().load("HTTPS://example.org/c"),
            Err(LoadError::NetworkNotAllowed)
        );
        for scheme in ["http", "HTTP", "Http", "https", "HTTPS", "hTtPs"] {
            assert!(is_web(&format!("{scheme}://example.org/")), "{scheme}");
        }
        for url in [
            "file:///x",
            "FILE:///x",
            "urn:x:y",
            "ftp://example.org/",
            "httpx://e/",
        ] {
            assert!(!is_web(url), "{url}");
        }
        // A bundled context is found whatever the case of its scheme.
        assert!(bundled("HTTPS://schema.org/").is_some());
    }

    /// Fetches a context from the web: only with TURTLE_LSP_NETWORK_TESTS=1.
    #[test]
    fn with_the_network_on_a_context_is_fetched_once_then_cached() {
        if std::env::var_os("TURTLE_LSP_NETWORK_TESTS").is_none() {
            return;
        }
        let cache = TempDir::new("network");
        let url = "https://www.w3.org/ns/odrl.jsonld";
        let l = DesktopLoader::new(Some(cache.0.clone()), true);
        let doc = l.load(url).unwrap();
        assert!(doc.text.contains("@context"));
        assert!(cache_file_as(&cache.0, url, CONTEXT_EXTENSION).is_file());
        let offline = DesktopLoader::new(Some(cache.0.clone()), false);
        assert_eq!(offline.load(url).unwrap(), doc);
        // schema.org's home page is HTML linking to its context.
        let doc = super::desktop::fetch("https://schema.org/", Policy::from_env()).unwrap();
        assert!(
            doc.url.ends_with("/docs/jsonldcontext.jsonld"),
            "{}",
            doc.url
        );
    }

    #[test]
    fn a_cache_entry_that_does_not_name_this_url_is_not_served() {
        let cache = TempDir::new("foreign");
        let url = "https://example.org/context.jsonld";
        let l = DesktopLoader::new(Some(cache.0.clone()), false);
        // A document without the file that names its URL (an entry of an
        // older version, or one put there by hand).
        let path = cache_file_as(&cache.0, url, CONTEXT_EXTENSION);
        std::fs::write(&path, r#"{"@context": {}}"#).unwrap();
        assert_eq!(l.load(url), Err(LoadError::NetworkNotAllowed));
        // One written for another URL that hashed to the same name.
        let other = crate::fetch::Sidecar {
            url: "https://example.org/other".into(),
            final_url: "https://example.org/other".into(),
            import: false,
        };
        other.write(&path).unwrap();
        assert_eq!(l.load(url), Err(LoadError::NetworkNotAllowed));
        // Its own entry is served.
        write_cached(&cache.0, url, r#"{"@context": {}}"#, url);
        assert!(l.load(url).is_ok());
    }

    #[test]
    fn a_hundred_contexts_are_fetched_by_one_thread_one_after_another() {
        let (base, log) = serve();
        let (l, done) = DesktopLoader::in_background_with(None, loopback());
        let urls: Vec<String> = (0..100).map(|i| format!("{base}/c{i}.jsonld")).collect();
        for url in &urls {
            let r = l.load(url);
            assert!(r == Err(LoadError::Pending) || r.is_ok(), "{r:?}");
        }
        let mut arrived = std::collections::BTreeSet::new();
        while arrived.len() < urls.len() {
            let url = done
                .recv_timeout(std::time::Duration::from_secs(30))
                .expect("every queued context is announced");
            assert!(arrived.insert(url), "announced twice");
        }
        assert!(
            l.threads_started() <= 2,
            "{} threads for 100 contexts",
            l.threads_started()
        );
        assert_eq!(log.lock().unwrap().len(), 100, "each fetched once");
        assert!(urls.iter().all(|u| l.load(u).is_ok()));
    }

    #[test]
    fn the_memo_is_bounded_and_forgets_the_least_recently_used_first() {
        let cache = TempDir::new("lru");
        let url = |i: usize| format!("https://example.org/c{i}.jsonld");
        for i in 0..MEMO_ENTRIES + 40 {
            write_cached(&cache.0, &url(i), "{}", &url(i));
        }
        let l = DesktopLoader::new(Some(cache.0.clone()), false);
        for i in 0..MEMO_ENTRIES {
            l.load(&url(i)).unwrap();
        }
        assert_eq!(l.memo_len(), MEMO_ENTRIES);
        // Use the oldest again, then add more than there is room for.
        l.load(&url(0)).unwrap();
        for i in MEMO_ENTRIES..MEMO_ENTRIES + 40 {
            l.load(&url(i)).unwrap();
        }
        assert_eq!(l.memo_len(), MEMO_ENTRIES);
        assert!(l.is_remembered(&url(0)), "recently used stays");
        assert!(!l.is_remembered(&url(1)), "the least recently used goes");
        // A forgotten one is read from the cache again.
        assert!(l.load(&url(1)).is_ok());
        // Failures are bounded the same way.
        let off = DesktopLoader::new(None, false);
        for i in 0..MEMO_ENTRIES + 10 {
            let _ = off.load(&format!("https://example.org/missing{i}"));
        }
        assert!(off.memo_len() <= MEMO_ENTRIES);
    }

    /// A cache written by the released version (12-A): a context under the
    /// old name, with its sidecar, is still found; an import's copy there
    /// (its sidecar says `import`) is no context.
    #[test]
    fn a_context_cached_by_the_released_version_is_found_and_an_import_copy_is_not_one() {
        let cache = TempDir::new("old-name");
        let (ctx, imp) = ("https://example.org/ctx", "https://example.org/onto");
        for (url, sidecar) in [
            (ctx, format!("{}\n", crate::fetch::header_line(ctx))),
            (
                imp,
                format!("{}\n\nimport\n", crate::fetch::header_line(imp)),
            ),
        ] {
            let path = cache_file_as(&cache.0, url, "jsonld");
            std::fs::write(&path, r#"{"@context": {"a": "http://ex.org/a"}}"#).unwrap();
            std::fs::write(path.with_extension("url"), sidecar).unwrap();
        }
        let l = DesktopLoader::new(Some(cache.0.clone()), false);
        assert!(l.load(ctx).unwrap().text.contains("ex.org/a"));
        assert_eq!(l.load(imp), Err(LoadError::NetworkNotAllowed));
    }

    #[test]
    fn a_remembered_document_is_read_again_when_its_cache_file_changes() {
        let cache = TempDir::new("mtime");
        let url = "https://example.org/context.jsonld";
        write_cached(
            &cache.0,
            url,
            r#"{"@context": {"a": "http://ex.org/a"}}"#,
            url,
        );
        let l = DesktopLoader::new(Some(cache.0.clone()), false);
        assert!(l.load(url).unwrap().text.contains("ex.org/a"));
        // Unchanged: served from memory.
        assert!(l.is_remembered(url));
        // Changed on disk (another length, so the check sees it at once).
        write_cached(
            &cache.0,
            url,
            r#"{"@context": {"b": "http://ex.org/bee"}}"#,
            url,
        );
        assert!(l.load(url).unwrap().text.contains("ex.org/bee"));
        // Removed: no longer served.
        std::fs::remove_file(cache_file_as(&cache.0, url, CONTEXT_EXTENSION)).unwrap();
        assert_eq!(l.load(url), Err(LoadError::NetworkNotAllowed));
    }

    /// Looking at a remembered document's cache file is a call to the disk:
    /// other documents' loads must not wait on it for the memo.
    #[test]
    fn the_cache_file_of_a_remembered_document_is_looked_at_outside_the_memo_lock() {
        let cache = TempDir::new("stat-unlocked");
        let url = "https://example.org/stat.jsonld";
        write_cached(
            &cache.0,
            url,
            r#"{"@context": {"a": "http://ex.org/a"}}"#,
            url,
        );
        let l = DesktopLoader::new(Some(cache.0.clone()), false);
        assert!(l.load(url).is_ok());
        super::desktop::STATS.with(|s| s.set((0, 0)));
        assert!(l.load(url).unwrap().text.contains("ex.org/a"));
        assert_eq!(super::desktop::STATS.with(|s| s.get()), (1, 0));
        // Changed: read again, and remembered as the new one.
        write_cached(
            &cache.0,
            url,
            r#"{"@context": {"b": "http://ex.org/bee"}}"#,
            url,
        );
        assert!(l.load(url).unwrap().text.contains("ex.org/bee"));
        assert!(l.is_remembered(url));
        assert!(l.load(url).unwrap().text.contains("ex.org/bee"));
        assert_eq!(super::desktop::STATS.with(|s| s.get().1), 0);
    }

    #[test]
    fn a_context_at_an_internal_address_is_refused_unless_allowed() {
        let (base, log) = serve();
        let url = format!("{base}/ctx.jsonld");
        let strict = DesktopLoader::new_with(None, true, Policy::default());
        match strict.load(&url) {
            Err(LoadError::Failed(why)) => assert!(why.contains("loopback"), "{why}"),
            other => panic!("{other:?}"),
        }
        assert!(log.lock().unwrap().is_empty(), "no request was made");
        let allowed = DesktopLoader::new_with(None, true, loopback());
        assert!(allowed.load(&url).is_ok());
        assert_eq!(log.lock().unwrap().len(), 1);
    }

    #[test]
    fn the_link_alternate_is_fetched_through_the_same_rules() {
        let link = |target: &str| {
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nLink: <{target}>; rel=\"alternate\"; type=\"application/ld+json\"\r\nContent-Length: 2\r\nConnection: close\r\n\r\n<>"
            )
        };
        let json = r#"{"@context": {}}"#;
        let (base, log) = serve_with(move |path| match path {
            "/home" => link("/ctx.jsonld"),
            "/to-ftp" => link("ftp://example.org/ctx.jsonld"),
            "/to-metadata" => link("http://169.254.169.254/ctx.jsonld"),
            _ => format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/ld+json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json}",
                json.len()
            ),
        });
        let doc = super::desktop::fetch(&format!("{base}/home"), loopback()).unwrap();
        assert_eq!(doc.url, format!("{base}/ctx.jsonld"));
        assert_eq!(*log.lock().unwrap(), ["/home", "/ctx.jsonld"]);
        match super::desktop::fetch(&format!("{base}/to-ftp"), loopback()) {
            Err(LoadError::Failed(why)) => assert!(why.contains("only http and https"), "{why}"),
            other => panic!("{other:?}"),
        }
        // The link target is held to the address rule like any request: the
        // first page is allowed here only because loopback is.
        match super::desktop::fetch(&format!("{base}/to-metadata"), Policy::default()) {
            Err(LoadError::Failed(why)) => assert!(why.contains("not fetched from"), "{why}"),
            other => panic!("{other:?}"),
        }
    }
}
