//! JSON-LD contexts: the loader the workspace analyzes JSON-LD with, the
//! contexts each document asked for, and the documents analyzed or parsed
//! again when a context changes.

use super::{Doc, DocKind, Effects, Workspace, file_key, is_view, uri_to_path};
use crate::jsonld::loader::{self, Bundled};
use crate::jsonld::{ContextLoader, LoadError, RemoteDocument};
use crate::syntax::Syntax;
use rustc_hash::FxHashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub(super) type ContextUses = Mutex<FxHashMap<String, Vec<String>>>;

/// The contexts an analysis asked for, as a lookup compares them, which is
/// as strings: a `file:` URL as the key of the file it names ([`file_key`]:
/// the spelling the file's document is keyed by, without the fragment), and
/// as the file the loader reads when that is spelled otherwise ([`read_key`]).
fn context_keys(mut asked: Vec<String>) -> Vec<String> {
    let mut read = Vec::new();
    for u in asked.iter_mut().filter(|u| u.starts_with("file:")) {
        *u = file_key(u);
        read.extend(read_key(u));
    }
    asked.extend(read);
    asked
}

/// The key of the file that the loader reads for the context file `key`,
/// when it is another spelling: the path with its links resolved, in the
/// letter case the file system has (`INNER.jsonld` opens `inner.jsonld`
/// where case is ignored). This asks the file system (one `canonicalize`),
/// for each `file:` context that an analysis asked for (so at a keystroke
/// in a document that names one) and for a file that changed. The browser
/// build has no files: there it is the key as its clients spell the
/// document ([`super::uri::spelled`]), which the JSON-LD resolution does not
/// (`a@b.json`, `a[1].json` for VS Code's `a%40b.json`, `a%5B1%5D.json`).
fn read_key(key: &str) -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    let read = super::path_to_uri(&super::canonical(&uri_to_path(key)?))?;
    #[cfg(target_arch = "wasm32")]
    let read = super::uri::spelled(key);
    (read != key).then_some(read)
}

/// Record the contexts `uri`'s analysis asked for ([`context_keys`]). A
/// document that asked for none, where none did, costs nothing.
fn record_contexts(uses: &mut FxHashMap<String, Vec<String>>, uri: &str, asked: Vec<String>) {
    if !asked.is_empty() {
        uses.insert(uri.to_string(), asked);
    } else if !uses.is_empty() {
        uses.remove(uri);
    }
}

/// What a workspace hands to another one parsing files for it (the initial
/// index, built on another thread): its context loader.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone)]
pub(crate) struct SharedContexts {
    loader: Option<Arc<dyn ContextLoader>>,
}

/// The contexts of one JSON-LD analysis: a `file:` URL is the open
/// document's text, else the file's, inside the workspace roots only; other
/// URLs go to `web`. Every URL asked for is recorded.
pub(super) struct DocContexts<'a> {
    open: &'a FxHashMap<String, Doc>,
    roots: &'a [PathBuf],
    web: &'a dyn ContextLoader,
    asked: Mutex<Vec<String>>,
}

impl<'a> DocContexts<'a> {
    pub(super) fn new(
        open: &'a FxHashMap<String, Doc>,
        roots: &'a [PathBuf],
        web: &'a dyn ContextLoader,
    ) -> DocContexts<'a> {
        DocContexts {
            open,
            roots,
            web,
            asked: Mutex::default(),
        }
    }

    /// Record in `uses` what `uri`'s analysis asked for: nothing unless it
    /// is JSON-LD (a document whose content turned from JSON-LD to another
    /// syntax uses no context any more).
    pub(super) fn record(self, uses: &ContextUses, uri: &str, syntax: Syntax) {
        // Before the lock: the keys ask the file system.
        let asked = context_keys(self.asked(syntax));
        if let Ok(mut uses) = uses.lock() {
            record_contexts(&mut uses, uri, asked);
        }
    }

    /// What `uri`'s analysis asked for, for the caller to record if it keeps
    /// the analysis.
    pub(super) fn asked(self, syntax: Syntax) -> Vec<String> {
        match syntax {
            Syntax::JsonLd => self.asked.into_inner().unwrap_or_default(),
            Syntax::Turtle
            | Syntax::TriG
            | Syntax::NTriples
            | Syntax::NQuads
            | Syntax::RdfXml
            | Syntax::OwlFunctional
            | Syntax::OwlXml => Vec::new(),
        }
    }

    fn file(&self, url: &str) -> Result<RemoteDocument, LoadError> {
        let key = file_key(url);
        if let Some(d) = self.open.get(&key) {
            return Ok(RemoteDocument {
                url: url.to_string(),
                text: Arc::from(d.text.as_str()),
            });
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            // Nothing asks the file system about the file (a host, a share,
            // a path outside the roots) before the roots have said yes.
            let path = crate::imports::fs_policy(url, self.roots).map_err(LoadError::Failed)?;
            loader::read_context_file(&path).map(|text| RemoteDocument {
                url: url.to_string(),
                text: text.into(),
            })
        }
        // The open document under the spelling its client gave it.
        #[cfg(target_arch = "wasm32")]
        {
            let _ = self.roots;
            let d = read_key(&key)
                .and_then(|k| self.open.get(&k))
                .ok_or(LoadError::NotFound)?;
            Ok(RemoteDocument {
                url: url.to_string(),
                text: Arc::from(d.text.as_str()),
            })
        }
    }
}

impl ContextLoader for DocContexts<'_> {
    fn load(&self, url: &str) -> Result<RemoteDocument, LoadError> {
        if let Ok(mut asked) = self.asked.lock()
            && !asked.iter().any(|u| u == url)
        {
            asked.push(url.to_string());
        }
        if url.starts_with("file:") {
            self.file(url)
        } else {
            self.web.load(url)
        }
    }
}

/// [`DocContexts`] with other texts for some documents
/// ([`Workspace::contexts_after`]).
struct Edited<'a> {
    edited: &'a FxHashMap<String, Arc<str>>,
    rest: DocContexts<'a>,
}

impl ContextLoader for Edited<'_> {
    fn load(&self, url: &str) -> Result<RemoteDocument, LoadError> {
        match self.edited.get(&file_key(url)) {
            Some(text) if url.starts_with("file:") => Ok(RemoteDocument {
                url: url.to_string(),
                text: text.clone(),
            }),
            _ => self.rest.load(url),
        }
    }
}

impl Workspace {
    /// Load JSON-LD contexts with [`loader::for_platform`]: the network is
    /// used only when `network` (`imports.network`, `--network`) is on.
    pub(crate) fn set_network(&mut self, network: bool) {
        self.set_context_loader(loader::for_platform(network));
    }

    /// Load JSON-LD contexts with `loader` from now on: open JSON-LD
    /// documents are analyzed again, and indexed ones that use a web
    /// context are parsed again.
    pub(crate) fn set_context_loader(&mut self, loader: Arc<dyn ContextLoader>) {
        self.contexts = Some(loader);
        self.context_changes += 1;
        let jsonld = |d: &Doc| d.kind == DocKind::Rdf(Syntax::JsonLd);
        let open: Vec<String> = self
            .open
            .iter()
            .filter(|(_, d)| jsonld(d))
            .map(|(u, _)| u.clone())
            .collect();
        for uri in open {
            self.outdate(&uri);
        }
        let on_web: Vec<PathBuf> = self
            .context_users(|url| !url.starts_with("file:"))
            .into_iter()
            .filter(|u| !self.open.contains_key(u) && self.disk.contains_key(u))
            .filter_map(|u| uri_to_path(&u))
            .collect();
        if !on_web.is_empty() {
            self.index_paths(on_web);
        }
    }

    pub(crate) fn contexts(&self) -> Arc<dyn ContextLoader> {
        self.contexts.clone().unwrap_or_else(|| Arc::new(Bundled))
    }

    /// The loader an analysis reads its contexts with ([`DocContexts`],
    /// over `web`, which is [`Workspace::contexts`]), as it will read them
    /// once the documents of `edited` (by [`file_key`]) have these texts:
    /// what a rename checks its edit of a context file with.
    pub(crate) fn contexts_after<'a>(
        &'a self,
        web: &'a dyn ContextLoader,
        edited: &'a FxHashMap<String, Arc<str>>,
    ) -> impl ContextLoader + 'a {
        Edited {
            edited,
            rest: DocContexts::new(&self.open, &self.roots, web),
        }
    }

    /// The documents whose last analysis asked for the context file `uri`.
    pub(crate) fn context_users_of(&self, uri: &str) -> Vec<String> {
        let key = file_key(uri);
        let read = read_key(&key);
        self.context_users(|u| u == key || read.as_deref() == Some(u))
    }

    /// The context loader, for a workspace that parses files for this one
    /// ([`Workspace::use_shared_contexts`]).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn shared_contexts(&self) -> SharedContexts {
        SharedContexts {
            loader: self.contexts.clone(),
        }
    }

    /// Load contexts as the workspace that shared them does.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn use_shared_contexts(&mut self, shared: SharedContexts) {
        self.contexts = shared.loader;
    }

    /// Record what the analysis of `uri` the workspace keeps asked for.
    pub(super) fn record_uses(&mut self, uri: &str, asked: Vec<String>) {
        let uses = self
            .context_uses
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        record_contexts(uses, uri, context_keys(asked));
    }

    /// The documents whose last analysis asked for a context URL `wanted`
    /// accepts.
    fn context_users(&self, wanted: impl Fn(&str) -> bool) -> Vec<String> {
        let Ok(uses) = self.context_uses.lock() else {
            return Vec::new();
        };
        uses.iter()
            .filter(|(_, urls)| urls.iter().any(|u| wanted(u)))
            .map(|(doc, _)| doc.clone())
            .collect()
    }

    /// The JSON-LD context at `url` was fetched in the background (or the
    /// fetch failed): the documents that use it are analyzed or parsed
    /// again.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn context_fetched(&mut self, url: &str) -> Effects {
        if self.context_changed(url, true) {
            Effects {
                data: true,
                ..Effects::knowledge()
            }
        } else {
            Effects::default()
        }
    }

    /// The context at `url` changed (an open context file was edited,
    /// saved or closed, a file changed on disk, a fetch arrived): the open
    /// documents that use it are analyzed again, and, with `disk`, the
    /// indexed ones are parsed again. Whether any document uses it.
    pub(crate) fn context_changed(&mut self, url: &str, disk: bool) -> bool {
        // A view of a context file is not the file: no document reads it.
        if is_view(url) {
            return false;
        }
        if disk {
            self.context_changes += 1;
        }
        // No document uses any context: nothing to look for, at a keystroke.
        if self
            .context_uses
            .get_mut()
            .is_ok_and(|uses| uses.is_empty())
        {
            return false;
        }
        let key = file_key(url);
        // A use is recorded under the file the loader reads too. The changed
        // file's is asked for when the disk changed, not on a keystroke.
        let read = if disk { read_key(&key) } else { None };
        let used = self.contexts_changed(|u| u == key || read.as_deref() == Some(u), disk);
        if disk {
            self.unsettled_contexts.remove(&key);
        } else if used {
            // An unsaved edit: the closed users are parsed when asked for.
            self.unsettled_contexts.insert(key);
        }
        used
    }

    /// Parse again the indexed documents that use an open context file
    /// edited since they were parsed, with the buffer's text: before an
    /// answer that reads them (a term's identity holds the span of its key
    /// in the context). An edit does not do it: a keystroke in a context
    /// file parses no closed file.
    pub(crate) fn settle_contexts(&mut self) -> Effects {
        if self.unsettled_contexts.is_empty() {
            return Effects::default();
        }
        let keys = std::mem::take(&mut self.unsettled_contexts);
        let closed: Vec<PathBuf> = self
            .context_users(|u| keys.contains(u))
            .into_iter()
            .filter(|u| !self.open.contains_key(u) && self.disk.contains_key(u))
            .filter_map(|u| uri_to_path(&u))
            .collect();
        if closed.is_empty() {
            return Effects::default();
        }
        self.index_paths(closed);
        Effects {
            data: true,
            ..Effects::knowledge()
        }
    }

    /// [`Workspace::context_changed`] for every context URL that `wanted`
    /// accepts: their users are parsed again in one pass.
    pub(super) fn contexts_changed(&mut self, wanted: impl Fn(&str) -> bool, disk: bool) -> bool {
        let users = self.context_users(wanted);
        let mut paths = Vec::new();
        for u in &users {
            if self.open.contains_key(u) {
                self.outdate(u);
            } else if disk && self.disk.contains_key(u) {
                paths.extend(uri_to_path(u));
            }
        }
        if !paths.is_empty() {
            self.index_paths(paths);
        }
        !users.is_empty()
    }
}
