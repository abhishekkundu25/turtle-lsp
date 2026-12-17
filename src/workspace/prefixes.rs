//! The prefixes each document gets from outside its text: the settings'
//! prefixes and the nearest prefixes.ttl, kept current as those change.
//!
//! A prefixes.ttl has two states. The saved one is the file's, and every
//! closed file reads it: all of them alike, whatever a buffer holds. The
//! live one is the open document's, while there is one, and the open
//! documents read it: an edit reaches them before it is saved.

use super::{PREFIX_FILE, Workspace, file_uri_name, path_to_uri, read_text, uri_to_path};
use crate::analysis::Analysis;
use crate::syntax::{PrefixMap, Syntax};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Whether a file of this name is a prefix file: `prefixes.ttl` exactly, in
/// this letter case, on every volume. The one rule for the name.
fn is_prefix_name(name: &std::ffi::OsStr) -> bool {
    name == PREFIX_FILE
}

/// Whether `path` names a prefixes.ttl.
pub(super) fn is_prefix_path(path: &Path) -> bool {
    path.file_name().is_some_and(is_prefix_name)
}

/// Whether `uri` names a prefixes.ttl (the file, not a view of one).
pub(super) fn is_prefix_uri(uri: &str) -> bool {
    uri.rsplit_once('/')
        .is_some_and(|(_, name)| is_prefix_name(name.as_ref()))
        && !super::is_view(uri)
}

/// Whether a prefix file is at `file` (a path named `prefixes.ttl`): the
/// directory has an entry of exactly that name, and it is a file or a link
/// to one. The one test of it, for the search and for an event: a volume
/// that ignores letter case opens `Prefixes.ttl` for the
/// path too, which is no prefix file. The entry's name first, then its
/// target: for a file it is the resolved path's name; for a link (whose
/// resolved path is the target's) the directory says it.
fn prefix_file_at(file: &Path) -> bool {
    let Ok(entry) = std::fs::symlink_metadata(file) else {
        return false;
    };
    let exact = if entry.file_type().is_symlink() {
        let listed = file.parent().and_then(|dir| std::fs::read_dir(dir).ok());
        listed.is_some_and(|mut entries| {
            entries.any(|e| e.is_ok_and(|e| is_prefix_name(&e.file_name())))
        })
    } else {
        file.canonicalize().is_ok_and(|real| is_prefix_path(&real))
    };
    exact && file.is_file()
}

/// A prefixes.ttl's saved state: the file's prefixes, as read.
///
/// Whether the file changed since is told by what it says now, not by its
/// modification time and length: a save and another write of the same
/// length within one tick of the file system's clock have one stamp.
pub(super) struct PrefixEntry {
    /// A change that left the file saying `map` was handled
    /// ([`Workspace::prefixes_changed`]): every file it serves is current
    /// with it. A lookup that only read the file says nothing of them.
    announced: bool,
    map: Arc<PrefixMap>,
}

impl Workspace {
    // ---- prefixes ----

    /// The prefixes a document at `uri` gets, by its name alone: a name whose
    /// syntax its content gives counts as Turtle here, and a parse whose
    /// text turns out otherwise drops them (`parse_files` in `disk`).
    pub(crate) fn external_prefixes_for(&mut self, uri: &str) -> Arc<PrefixMap> {
        let syntax = if Syntax::by_content(uri) {
            Syntax::Turtle
        } else {
            Syntax::of(None, uri, "")
        };
        self.external_prefixes_as(uri, syntax)
    }

    /// The project's prefixes where `uri` is, whatever its syntax: those a
    /// Turtle document there may use undeclared. Reasoning names IRIs with
    /// them in N-Triples, N-Quads and JSON-LD documents too, which parse
    /// with none.
    pub(crate) fn project_prefixes_for(&mut self, uri: &str) -> Arc<PrefixMap> {
        self.external_prefixes_as(uri, Syntax::Turtle)
    }

    pub(super) fn external_prefixes_as(&mut self, uri: &str, syntax: Syntax) -> Arc<PrefixMap> {
        if !syntax.has_prefixes() {
            return Arc::new(PrefixMap::default());
        }
        let Some(path) = uri_to_path(uri) else {
            return self.open_prefixes_by_uri(uri);
        };
        if is_prefix_path(&path) {
            return self.settings_only();
        }
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let file = match self.prefix_dirs.get(&dir) {
            Some(file) => file.clone(),
            None => {
                let file = self.search_prefix_file(&dir);
                self.prefix_dirs.insert(dir.clone(), file.clone());
                file
            }
        };
        // An open document reads the live state.
        if !self.live_prefixes.is_empty()
            && self.open.contains_key(uri)
            && let Some(live) = self.nearest_live(&dir, file.as_deref())
        {
            return self.live_prefixes[live].clone();
        }
        match file {
            Some(file) => self.prefix_file_map(&file),
            None => self.settings_only(),
        }
    }

    /// [`find_prefix_file`], for the directory cache. A prefixes.ttl that
    /// the search walks past is not there. When it has a saved state, no
    /// event has said so yet, and files are read without it from now on:
    /// the state is no longer one that every file it serves is current
    /// with. Its event is then a change, also when the file is back by
    /// then and says what it said.
    fn search_prefix_file(&mut self, dir: &Path) -> Option<PathBuf> {
        let passed = std::cell::RefCell::new(Vec::new());
        let found = nearest_dir(&self.roots, dir, |d, in_root| {
            let candidate = d.join(PREFIX_FILE);
            let there = serves(&candidate, in_root, &self.roots);
            if !there {
                passed.borrow_mut().push(candidate);
            }
            there
        });
        for file in passed.into_inner() {
            if let Some(e) = self.prefix_files.get_mut(&file) {
                e.announced = false;
            }
        }
        found.map(|d| d.join(PREFIX_FILE))
    }

    /// The directory of the open prefixes.ttl that serves the open
    /// documents in `dir`, where `saved` is the file on disk that serves
    /// `dir`: the nearest of the two wins, and the open one where both are
    /// one file.
    fn nearest_live<'a>(&self, dir: &'a Path, saved: Option<&Path>) -> Option<&'a Path> {
        let live = nearest_dir(&self.roots, dir, |d, _| self.live_prefixes.contains_key(d))?;
        let nearer = saved
            .and_then(Path::parent)
            .is_some_and(|s| s != live && s.starts_with(live));
        (!nearer).then_some(live)
    }

    /// The prefixes the prefixes.ttl text `text` at `uri` declares, over the
    /// settings prefixes. A relative namespace resolves against `uri`, as it
    /// does in the file's own analysis.
    pub(crate) fn over_settings(&self, text: &str, uri: &str) -> PrefixMap {
        over_settings(&self.settings_prefixes, text, uri)
    }

    /// The settings prefixes alone.
    pub(crate) fn settings_only(&mut self) -> Arc<PrefixMap> {
        let settings = &self.settings_prefixes;
        self.settings_map
            .get_or_insert_with(|| Arc::new(settings.clone()))
            .clone()
    }

    /// The prefixes the file `file` (a prefixes.ttl) declares over the
    /// settings prefixes, read once.
    fn prefix_file_map(&mut self, file: &Path) -> Arc<PrefixMap> {
        if let Some(e) = self.prefix_files.get(file) {
            return e.map.clone();
        }
        let map = Arc::new(self.prefixes_in(file));
        let entry = PrefixEntry {
            announced: false,
            map: map.clone(),
        };
        self.prefix_files.insert(file.to_path_buf(), entry);
        map
    }

    /// What the file `file` (a prefixes.ttl) says now: the prefixes it
    /// declares over the settings prefixes.
    fn prefixes_in(&self, file: &Path) -> PrefixMap {
        let text = read_text(file).unwrap_or_default();
        self.over_settings(&text, &path_to_uri(file).unwrap_or_default())
    }

    /// Prefixes for a document without a file path (the browser build): the
    /// nearest open prefixes.ttl in the URI's directory or an ancestor, over
    /// the settings prefixes. The native build always has the file path.
    fn open_prefixes_by_uri(&mut self, uri: &str) -> Arc<PrefixMap> {
        let url = url::Url::parse(uri)
            .ok()
            .filter(|u| cfg!(target_arch = "wasm32") && u.scheme() == "file");
        let Some(dir) = url.as_ref().and_then(|u| u.join("./").ok()) else {
            return Arc::new(self.settings_prefixes.clone());
        };
        if file_uri_name(uri).is_some_and(|n| is_prefix_name(n.as_ref())) {
            return Arc::new(self.settings_prefixes.clone());
        }
        let key = dir.to_string();
        if let Some(m) = self.uri_prefix_cache.get(&key) {
            return m.clone();
        }
        let mut map = self.settings_prefixes.clone();
        let mut cur = dir;
        loop {
            let file = cur.join(PREFIX_FILE).map(|u| u.to_string());
            if let Some((d, file)) = file.ok().and_then(|f| Some((self.open.get(&f)?, f))) {
                map = self.over_settings(&d.text, &file);
                break;
            }
            match cur.join("../") {
                Ok(up) if up != cur => cur = up,
                _ => break,
            }
        }
        let map = Arc::new(map);
        self.uri_prefix_cache.insert(key, map.clone());
        map
    }

    /// The prefixes.ttl that supplies prefixes to the open documents in
    /// `dir`, if any: the nearest one, open or on disk.
    pub(crate) fn find_prefix_file(&self, dir: &Path) -> Option<PathBuf> {
        let saved = find_prefix_file(&self.roots, dir);
        match self.nearest_live(dir, saved.as_deref()) {
            Some(live) => Some(live.join(PREFIX_FILE)),
            None => saved,
        }
    }

    /// The open prefixes.ttl `uri`, at `file`, was opened or edited: its
    /// live state follows the buffer, and the open documents below it whose
    /// prefixes that changes are analyzed again. An edit that leaves the
    /// prefixes as they were (a comment) outdates nothing. The closed files
    /// read the saved state: see [`Workspace::prefixes_changed`].
    pub(super) fn open_prefixes_edited(&mut self, uri: &str, file: &Path) {
        let (Some(dir), Some(doc)) = (file.parent(), self.open.get(uri)) else {
            return;
        };
        let map = self.over_settings(&doc.text, uri);
        if self.live_prefixes.get(dir).is_some_and(|was| **was == map) {
            return;
        }
        self.live_prefixes.insert(dir.to_path_buf(), Arc::new(map));
        self.reset_open_below(Some(dir));
    }

    /// Analyze again the open documents below `dir` (all of them for `None`,
    /// and those that have no file path) whose prefixes differ now from
    /// those of their analysis.
    fn reset_open_below(&mut self, dir: Option<&Path>) {
        let analyzed: Vec<(String, Syntax, Arc<PrefixMap>)> = self
            .open
            .iter()
            .filter(|(uri, _)| match (dir, uri_to_path(uri)) {
                (Some(dir), Some(p)) => p.starts_with(dir),
                _ => true,
            })
            .filter_map(|(uri, d)| {
                let (syntax, was) = match (d.analyzed.current(), &d.query) {
                    (Some(a), _) => (a.parsed.syntax, &a.external),
                    (None, Some(q)) => (Syntax::Turtle, &q.external),
                    (None, None) => return None,
                };
                Some((uri.clone(), syntax, was.clone()))
            })
            .collect();
        for (uri, syntax, was) in analyzed {
            let now = self.external_prefixes_as(&uri, syntax);
            if !Arc::ptr_eq(&now, &was) && *now != *was {
                self.outdate(&uri);
                if let Some(d) = self.open.get_mut(&uri) {
                    d.query = None;
                }
            }
        }
    }

    /// The prefixes.ttl files with a saved state whose path `wanted` accepts.
    pub(super) fn prefix_files_where(&self, wanted: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
        let files = self.prefix_files.keys();
        files.filter(|f| wanted(f)).cloned().collect()
    }

    /// Whether a change of the prefixes.ttl at `file` that left it saying
    /// what it says now was handled already: the event that says so again
    /// (the watcher's echo of a save) is no change. The file is read for it.
    pub(super) fn prefix_file_announced(&self, file: &Path) -> bool {
        self.prefix_files.get(file).is_some_and(|e| {
            e.announced && prefix_file_at(file) && *e.map == self.prefixes_in(file)
        })
    }

    /// A prefixes.ttl at `file` was created, changed or deleted on disk,
    /// saved or closed, or (`None`) the settings prefixes changed: its saved
    /// state is read again, and its live state ends when its document is no
    /// longer open. The open documents it serves whose prefixes differ now
    /// are analyzed again, and the paths of the indexed files whose
    /// prefixes differ now are returned, for the caller to parse again
    /// ([`Workspace::prefix_jobs`], off the main loop if it can). A file
    /// the change leaves with the same prefixes is not among them.
    pub(super) fn prefixes_changed(&mut self, file: Option<&Path>) -> Vec<PathBuf> {
        let scope = file.and_then(Path::parent).map(Path::to_path_buf);
        match file {
            Some(file) => {
                let closed = !self.is_open_path(file)
                    && scope
                        .as_ref()
                        .is_some_and(|d| self.live_prefixes.remove(d).is_some());
                if self.prefix_file_announced(file) {
                    // Only the buffer went, if anything did.
                    if closed {
                        self.reset_open_below(scope.as_deref());
                    }
                    return Vec::new();
                }
                self.prefix_files.remove(file);
                if prefix_file_at(file) {
                    let entry = PrefixEntry {
                        announced: true,
                        map: Arc::new(self.prefixes_in(file)),
                    };
                    self.prefix_files.insert(file.to_path_buf(), entry);
                }
            }
            None => {
                self.prefix_files.clear();
                self.settings_map = None;
                // The live states are over the settings prefixes too.
                for dir in self.live_prefixes.keys().cloned().collect::<Vec<_>>() {
                    let uri = path_to_uri(&dir.join(PREFIX_FILE)).unwrap_or_default();
                    match self.open.get(&uri) {
                        Some(d) => {
                            let map = Arc::new(self.over_settings(&d.text, &uri));
                            self.live_prefixes.insert(dir, map);
                        }
                        None => {
                            self.live_prefixes.remove(&dir);
                        }
                    }
                }
            }
        }
        // Which file serves a directory may have changed with it, and the
        // closed queries are parsed with the saved prefixes.
        self.sparql_files = None;
        self.prefix_dirs.clear();
        self.uri_prefix_cache.clear();
        self.reset_open_below(scope.as_deref());
        let indexed: Vec<(String, Arc<Analysis>)> = self
            .disk
            .iter()
            .filter(|(uri, _)| {
                scope
                    .as_ref()
                    .is_none_or(|dir| uri_to_path(uri).is_some_and(|p| p.starts_with(dir)))
            })
            .map(|(uri, a)| (uri.clone(), a.clone()))
            .collect();
        let mut stale = Vec::new();
        for (uri, a) in indexed {
            let now = self.external_prefixes_as(&uri, a.parsed.syntax);
            if !Arc::ptr_eq(&now, &a.external)
                && *now != *a.external
                && let Some(path) = uri_to_path(&uri)
            {
                stale.push(path);
            }
        }
        stale
    }

    /// The prefixes.ttl `uri` was saved or closed with unsaved edits: the
    /// indexed files it serves whose prefixes differ now (all of them when it
    /// has no file path).
    pub(super) fn prefix_file_changed(&mut self, uri: &str) -> Vec<PathBuf> {
        match uri_to_path(uri) {
            Some(file) => self.prefixes_changed(Some(&file)),
            None => self.prefixes_changed(None),
        }
    }

    fn is_open_path(&self, path: &Path) -> bool {
        path_to_uri(path).is_some_and(|u| self.open.contains_key(&u))
    }
}

/// The prefixes.ttl on disk that supplies prefixes to files in `dir`
/// (searching up to the innermost workspace root), if any.
/// The prefixes the prefixes.ttl text `text` at `uri` declares, over
/// `settings`: the workspace's prefix files and the imports' read them so.
pub(crate) fn over_settings(settings: &PrefixMap, text: &str, uri: &str) -> PrefixMap {
    let mut map = settings.clone();
    let none = PrefixMap::default();
    let parsed = crate::syntax::parse_with_base(text, &none, Syntax::Turtle, Some(uri));
    for p in parsed.prefixes {
        map.insert(p.name, p.iri.to_string());
    }
    map
}

pub(crate) fn find_prefix_file(roots: &[PathBuf], dir: &Path) -> Option<PathBuf> {
    nearest_dir(roots, dir, |d, in_root| {
        serves(&d.join(PREFIX_FILE), in_root, roots)
    })
    .map(|d| d.join(PREFIX_FILE))
}

/// Whether the prefixes.ttl at `candidate` supplies prefixes: it is there,
/// and inside the workspace (`in_root`) it is really there: a link to a
/// file outside is not read.
fn serves(candidate: &Path, in_root: bool, roots: &[PathBuf]) -> bool {
    prefix_file_at(candidate)
        && (!in_root || crate::imports::fs_policy_path(candidate, roots).is_ok())
}

/// The nearest directory that `holds` accepts, from `dir` up to the
/// innermost workspace root that contains it (`dir` alone outside the
/// roots). `holds` is told whether `dir` is below a root.
fn nearest_dir<'a>(
    roots: &[PathBuf],
    dir: &'a Path,
    holds: impl Fn(&Path, bool) -> bool,
) -> Option<&'a Path> {
    let root = roots
        .iter()
        .filter(|r| dir.starts_with(r))
        .max_by_key(|r| r.as_os_str().len());
    // A document on a network share is looked up there only if the workspace is.
    if crate::imports::is_network_path(dir)
        && !roots.iter().any(|r| crate::imports::is_network_path(r))
    {
        return None;
    }
    let mut cur = Some(dir);
    while let Some(d) = cur {
        if holds(d, root.is_some()) {
            return Some(d);
        }
        if root.is_none_or(|r| d == r.as_path()) {
            break;
        }
        cur = d.parent();
    }
    None
}
