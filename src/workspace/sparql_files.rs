//! The SPARQL files under the roots: read on the first ask, kept current
//! from the watcher's events, and the open SPARQL documents beside them.

use super::{
    DocKind, MAX_FILE_BYTES, MAX_FILES, Stamp, Workspace, is_sparql_name, is_sparql_path, is_view,
    path_to_uri, read_text, scan_roots_matching, stamp_of, uri_to_path,
};
use crate::analysis::SparqlAnalysis;
use crate::clock::Instant;
use crate::syntax::{PrefixMap, Syntax};
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// How long [`SparqlFreshness::Cached`] trusts the file list without a
/// watcher before it lists the folders again.
const CACHED_INTERVAL: Duration = Duration::from_secs(2);

#[cfg(test)]
thread_local! {
    /// How many times this thread has checked the SPARQL files against the
    /// disk ([`Workspace::sparql_documents_as`]), to tell a batch from one by one.
    pub(crate) static SPARQL_REFRESHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How current [`Workspace::sparql_documents_as`] makes the SPARQL files.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SparqlFreshness {
    /// Check the disk on this call (references and rename).
    Disk,
    /// The list as the last check left it: with a watcher, no check after the
    /// first read; without one, a check at most once per interval. For a
    /// caller that asks many times in a row (code lens resolves).
    Cached,
}

/// A SPARQL file on disk, as read.
pub(super) struct SparqlFile {
    uri: String,
    /// The file's stamp when it was read.
    stamp: Option<Stamp>,
    analysis: Arc<SparqlAnalysis>,
}

impl Workspace {
    /// Make the next cached ask check the disk, as if the interval had run out.
    #[cfg(test)]
    pub(crate) fn expire_sparql_check(&mut self) {
        self.sparql_checked = None;
    }

    /// Whether `uri` is an open SPARQL document.
    pub(crate) fn is_sparql(&self, uri: &str) -> bool {
        self.open
            .get(uri)
            .is_some_and(|d| d.kind == DocKind::Sparql)
    }

    /// The parse of the open SPARQL document `uri` (one parse per version),
    /// or `None` when `uri` is no open SPARQL document.
    pub(crate) fn sparql(&mut self, uri: &str) -> Option<Arc<SparqlAnalysis>> {
        match self.open.get(uri) {
            Some(d) if d.kind != DocKind::Sparql => return None,
            Some(d) if d.query.is_some() => return d.query.clone(),
            Some(_) => {}
            None => return None,
        }
        let external = self.external_prefixes_as(uri, Syntax::Turtle);
        let doc = self.open.get_mut(uri)?;
        let q = Arc::new(SparqlAnalysis::new(uri.to_string(), &doc.text, external));
        doc.query = Some(q.clone());
        Some(q)
    }

    /// The parse of the closed SPARQL file `uri`, as the scan shows it:
    /// `None` unless the scan of the roots reaches the file
    /// ([`Workspace::scan_reaches`]: below a root, in no skipped folder,
    /// behind no link, within the size limit), and for an open document or
    /// a view of the file. The kept parse when it is current, else the file
    /// is read, and only that file. The workspace-diagnostics pass, the
    /// close of the document and a document pull all show this one.
    pub(crate) fn closed_query(&mut self, uri: &str) -> Option<Arc<SparqlAnalysis>> {
        if self.open.contains_key(uri) || !is_sparql_name(uri) || is_view(uri) {
            return None;
        }
        let path = uri_to_path(uri).filter(|p| self.scan_reaches(p))?;
        let kept = self
            .sparql_files
            .as_ref()
            .and_then(|files| files.get(&path));
        if let Some(f) = kept.filter(|f| f.stamp == stamp_of(&path)) {
            return Some(f.analysis.clone());
        }
        let (_, file) = self.read_sparql_files(vec![path]).pop()?;
        Some(file.analysis)
    }

    /// Every SPARQL document of the workspace, read on demand (never at
    /// startup, never per keystroke): the open SPARQL documents from memory,
    /// then the `.rq`, `.sparql` and `.ru` files under the roots that are not
    /// open (the indexing limits apply: the skipped directories,
    /// [`MAX_FILES`] files, [`MAX_FILE_BYTES`] per file), parsed with their
    /// folder's prefixes. A file open as another kind is left out, and so is
    /// an open view of a file (a revision): the file itself is read.
    ///
    /// The files are found and parsed on the first call and kept. They are
    /// kept current by [`Workspace::sparql_files_changed`] and
    /// [`Workspace::remove_under_any`] (the watcher's events), and a file
    /// written since (its stamp differs) is read again here, so an answer
    /// reflects the files' content as it is now. With file watching, a later
    /// call reads no directory, and a file created without the watcher
    /// saying so is not found until the prefixes change; without it
    /// ([`Workspace::rescan_sparql`]), each call lists the folders again to
    /// find new files, and parses only those and the ones written since.
    pub(crate) fn sparql_documents(&mut self) -> Vec<Arc<SparqlAnalysis>> {
        self.sparql_documents_as(SparqlFreshness::Disk)
    }

    /// [`Workspace::sparql_documents`] with the choice of how current the
    /// files must be.
    pub(crate) fn sparql_documents_as(
        &mut self,
        freshness: SparqlFreshness,
    ) -> Vec<Arc<SparqlAnalysis>> {
        // A view of a query file is not the file's text: the file is read.
        let open: Vec<String> = self
            .open
            .iter()
            .filter(|(_, d)| d.kind == DocKind::Sparql && d.standing.registered())
            .map(|(u, _)| u.clone())
            .collect();
        let mut out: Vec<Arc<SparqlAnalysis>> =
            open.iter().filter_map(|u| self.sparql(u)).collect();
        let trusted = freshness == SparqlFreshness::Cached
            && self.sparql_files.is_some()
            && (!self.rescan_sparql
                || self.sparql_checked.is_some_and(|t| {
                    Instant::now().saturating_duration_since(t) < CACHED_INTERVAL
                }));
        if !trusted {
            self.refresh_sparql_files();
        }
        if let Some(files) = &self.sparql_files {
            out.extend(
                files
                    .values()
                    .filter(|f| !self.open.contains_key(&f.uri))
                    .map(|f| f.analysis.clone()),
            );
        }
        out
    }

    /// The client watches the files from now on: list the folders once more,
    /// for a query file made since the last listing, then no more.
    pub(crate) fn stop_rescanning_sparql(&mut self) {
        if self.rescan_sparql && self.sparql_files.is_some() {
            self.refresh_sparql_files();
        }
        self.rescan_sparql = false;
    }

    /// Read the SPARQL files if that was not done yet; else read again those
    /// written since (and, with [`Workspace::rescan_sparql`], those created
    /// since).
    fn refresh_sparql_files(&mut self) {
        #[cfg(test)]
        SPARQL_REFRESHES.with(|c| c.set(c.get() + 1));
        self.sparql_checked = Some(Instant::now());
        match &self.sparql_files {
            None => {
                let paths = scan_roots_matching(&self.roots, is_sparql_path).paths;
                let files = self.read_sparql_files(paths).into_iter().collect();
                self.sparql_files = Some(files);
            }
            Some(files) => {
                let mut changed: Vec<PathBuf> = files
                    .iter()
                    .filter(|(path, f)| stamp_of(path) != f.stamp)
                    .map(|(path, _)| path.clone())
                    .collect();
                if self.rescan_sparql {
                    // Deleted files have no stamp: they are among the changed.
                    let listed = scan_roots_matching(&self.roots, is_sparql_path).paths;
                    changed.extend(listed.into_iter().filter(|p| !files.contains_key(p)));
                }
                self.sparql_files_changed(&changed);
            }
        }
    }

    /// Parse SPARQL files in parallel, with their folders' prefixes. A file
    /// that cannot be read or is over [`MAX_FILE_BYTES`] is left out.
    fn read_sparql_files(&mut self, paths: Vec<PathBuf>) -> Vec<(PathBuf, SparqlFile)> {
        let jobs: Vec<(String, PathBuf, Arc<PrefixMap>)> = paths
            .into_iter()
            .filter_map(|p| {
                let uri = path_to_uri(&p)?;
                let ext = self.external_prefixes_as(&uri, Syntax::Turtle);
                Some((uri, p, ext))
            })
            .collect();
        jobs.into_par_iter()
            .filter_map(|(uri, path, ext)| {
                let stamp = stamp_of(&path);
                if stamp.is_some_and(|s| s.len > MAX_FILE_BYTES) {
                    return None;
                }
                let text = read_text(&path)?;
                let analysis = Arc::new(SparqlAnalysis::new(uri.clone(), &text, ext));
                Some((
                    path,
                    SparqlFile {
                        uri,
                        stamp,
                        analysis,
                    },
                ))
            })
            .collect()
    }

    /// The SPARQL files at `paths` were created, changed or deleted: read the
    /// ones that are SPARQL files the scan would take, drop the others. All
    /// in one parallel pass. Nothing is read before the first
    /// [`Workspace::sparql_documents`].
    pub(crate) fn sparql_files_changed(&mut self, paths: &[PathBuf]) {
        let Some(mut files) = self.sparql_files.take() else {
            return;
        };
        let mut seen = rustc_hash::FxHashSet::default();
        let mut room = MAX_FILES.saturating_sub(files.len());
        let mut read = Vec::new();
        for path in paths {
            if !seen.insert(path) {
                continue;
            }
            let takes = is_sparql_path(path) && self.scan_reaches(path);
            if takes && (files.contains_key(path) || room > 0) {
                if !files.contains_key(path) {
                    room -= 1;
                }
                read.push(path.clone());
            } else {
                files.remove(path);
            }
        }
        let read_paths: Vec<PathBuf> = read.clone();
        let mut fresh: FxHashMap<PathBuf, SparqlFile> =
            self.read_sparql_files(read).into_iter().collect();
        for path in read_paths {
            match fresh.remove(&path) {
                Some(f) => {
                    files.insert(path, f);
                }
                // Unreadable now.
                None => {
                    files.remove(&path);
                }
            }
        }
        self.sparql_files = Some(files);
    }
}
