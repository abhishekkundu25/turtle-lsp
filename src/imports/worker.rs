//! The background thread: it takes jobs, resolves their imports (workspace,
//! catalogs, cache, network) and sends the answers back.

use super::catalog::Catalog;
use super::load::{Budget, Inputs, fetchable, load};
use super::*;
use std::cell::LazyCell;

// ---- background thread ----

#[derive(Default)]
pub(super) struct Memo {
    /// The files read, by path and base IRI. A pass drops those it did not
    /// read.
    pub(super) files: FxHashMap<(PathBuf, String), Kept>,
    /// Import IRI (see `norm`) -> when fetching it failed, from which URL,
    /// and why. Under the import, not the URL, so that fetching the import
    /// again finds it whatever a catalog maps it to.
    pub(super) failed: FxHashMap<String, (Instant, String, String)>,
}

/// A file as a pass read it: valid while the file and what it was read
/// with are as they were.
pub(super) struct Kept {
    pub(super) modified: SystemTime,
    pub(super) len: u64,
    pub(super) prefixes: Arc<PrefixMap>,
    pub(super) network: bool,
    pub(super) onto: Ontology,
    /// The context files read beside it, with their [`stamp`](super::load).
    pub(super) contexts: Vec<(PathBuf, Option<(SystemTime, u64)>)>,
}

/// A failed fetch is not tried again for this long.
pub(super) const RETRY_FETCH_AFTER: Duration = Duration::from_secs(300);
/// A job waits this long for a newer one first, so editing an import IRI
/// neither rescans the workspace nor fetches every intermediate spelling.
const DEBOUNCE: Duration = Duration::from_millis(300);

#[derive(Clone)]
pub(super) struct Ontology {
    pub(super) analysis: Arc<Analysis>,
    pub(super) imports: Vec<String>,
    /// Where and why the document has its first error, if it has one
    /// ("line L, column C: why"): what its errors break is not loaded.
    pub(super) truncated: Option<String>,
}

/// An import IRI containing this makes the resolver panic, in tests.
#[cfg(test)]
const PANIC_IMPORT: &str = "turtle-lsp-test-panic";

/// Why imports are unresolved when their thread ended in the middle of a pass.
#[cfg(not(target_arch = "wasm32"))]
pub(super) const CRASHED: &str = "the import resolver stopped after an internal error (see the server's log); change the imports or restart to try again";
/// Why imports are unresolved when no thread could be started for them.
pub(super) const NO_THREAD: &str = "the import resolver could not be started";

/// The answer of pass `generation` that resolved none of `imports`: Fetch
/// may load those that name web addresses.
pub(super) fn failed(generation: u64, imports: &[String], why: &str) -> Done {
    Done {
        generation,
        status: imports
            .iter()
            .map(|i| (i.clone(), Status::Unresolved(why.to_string())))
            .collect(),
        loaded: vec![],
        files: FxHashSet::default(),
        fetchable: web_imports(imports.iter()),
    }
}

/// Resolves each job's imports; `latest` is the newest generation, which a
/// pass that is no longer wanted stops at.
pub(super) fn worker(jobs: Receiver<Job>, out: Sender<Done>, latest: Arc<AtomicU64>) {
    let mut memo = Memo::default();
    while let Ok(mut job) = jobs.recv() {
        // Only the latest job matters.
        // A superseded job's refetches still count.
        let take = |job: &mut Job, mut j: Job| {
            j.refetch.append(&mut job.refetch);
            *job = j;
        };
        loop {
            while let Ok(j) = jobs.try_recv() {
                take(&mut job, j);
            }
            // Every keystroke on an import line is a new job: wait for typing
            // to pause before walking the workspace for catalogs (or fetching).
            match jobs.recv_timeout(DEBOUNCE) {
                Ok(j) => take(&mut job, j),
                Err(_) => break,
            }
        }
        let superseded = || !jobs.is_empty() || latest.load(Ordering::Relaxed) != job.generation;
        // A bug on one pass must not leave the main loop waiting for its
        // answer: that pass is unresolved, with the reason, and the thread
        // goes on with a memo that starts over.
        let attempt = crate::worker::catch("resolving imports", || {
            #[cfg(test)]
            if job.req.imports.iter().any(|i| i.contains(PANIC_IMPORT)) {
                panic!("injected resolver panic");
            }
            resolve(&job, &mut memo, &superseded)
        });
        let done = match attempt {
            Ok(Some(done)) => done,
            Ok(None) => continue,
            Err(msg) => {
                memo = Memo::default();
                failed(job.generation, &job.req.imports, &msg)
            }
        };
        if out.send(done).is_err() {
            break;
        }
    }
}

/// Resolve a job's imports transitively; `None` when a newer job arrived.
pub(super) fn resolve(job: &Job, memo: &mut Memo, superseded: &dyn Fn() -> bool) -> Option<Done> {
    let req = &job.req;
    for iri in &job.refetch {
        memo.failed.remove(norm(iri));
    }
    // Only an import that is not in the workspace needs the catalogs: the
    // walk of every folder waits for the first one.
    let catalog = LazyCell::new(|| Catalog::scan(&req.roots));
    // One context loader for the pass: the request's cache, network and
    // address policy.
    #[cfg(not(target_arch = "wasm32"))]
    let contexts = crate::jsonld::loader::DesktopLoader::new_with(
        req.cache.clone(),
        req.network,
        crate::fetch::Policy {
            allow_private: req.allow_private,
        },
    );
    #[cfg(target_arch = "wasm32")]
    let contexts = crate::jsonld::loader::Bundled;
    let mut inputs = Inputs::new(req, &contexts);
    let local: FxHashSet<&str> = req.local.iter().map(String::as_str).collect();
    let mut queue: VecDeque<(String, u32)> = req.imports.iter().map(|i| (i.clone(), 0)).collect();
    // Each import's status, by its normalised IRI; whether it is one the
    // workspace asks for; what each loaded one imports.
    let n = req.imports.len();
    let mut seen: FxHashMap<String, usize> = FxHashMap::default();
    seen.reserve(n);
    let mut roots = Vec::with_capacity(n);
    let mut edges: Vec<(usize, String)> = Vec::new();
    let mut web = FxHashSet::default();
    let mut status = Vec::with_capacity(n);
    let mut loaded = Vec::new();
    let mut files = Vec::new();
    // What this pass may fetch: more is for the next pass, with a note.
    let mut budget = Budget::pass();
    while let Some((iri, depth)) = queue.pop_front() {
        if seen.contains_key(norm(&iri)) {
            continue;
        }
        if superseded() {
            return None;
        }
        let at = status.len();
        seen.insert(norm(&iri).to_string(), at);
        roots.push(depth == 0);
        let st = if local.contains(norm(&iri)) {
            Status::Local
        } else {
            match load(
                &iri,
                req,
                &catalog,
                memo,
                &mut inputs,
                &mut budget,
                &mut files,
            ) {
                Ok((location, onto, fresh)) => {
                    if depth < MAX_DEPTH {
                        queue.extend(onto.imports.iter().map(|i| (i.clone(), depth + 1)));
                        edges.extend(onto.imports.iter().map(|i| (at, norm(i).to_string())));
                    }
                    let st = match &onto.truncated {
                        Some(why) => {
                            let message = format!(
                                "Import <{iri}> is loaded only in part: {location} has an error at {why}. What its errors break is not loaded"
                            );
                            Status::Truncated(location, message)
                        }
                        None => Status::Loaded(location),
                    };
                    loaded.push(Loaded {
                        key: format!("{KEY_PREFIX}{iri}"),
                        facts: fresh.then(|| DocFacts::new(&onto.analysis)),
                        analysis: onto.analysis,
                    });
                    st
                }
                Err(msg) => {
                    if fetchable(&iri, &catalog) {
                        web.insert(norm(&iri).to_string());
                    }
                    Status::Unresolved(msg)
                }
            }
        };
        status.push((iri, st));
    }
    below_roots(&mut status, &roots, &edges, &seen);
    // What this pass did not read, and failures old enough to try again.
    memo.files.retain(|key, _| inputs.used.contains(key));
    memo.failed
        .retain(|_, (at, _, _)| at.elapsed() < RETRY_FETCH_AFTER);
    // `<x>` and `<x#>` are one import; each spelling gets its status, whose
    // message names it.
    for i in &req.imports {
        let Some(&at) = seen.get(norm(i)) else {
            continue;
        };
        let (first, st) = &status[at];
        if first != i {
            let named =
                |m: &String| m.replacen(&format!("Import <{first}>"), &format!("Import <{i}>"), 1);
            let st = match st {
                Status::Unresolved(m) => Status::Unresolved(named(m)),
                Status::Truncated(l, m) => Status::Truncated(l.clone(), named(m)),
                other => other.clone(),
            };
            status.push((i.clone(), st));
        }
    }
    Some(Done {
        generation: job.generation,
        status,
        loaded,
        files: files.iter().map(|f| canonical(f)).collect(),
        fetchable: web,
    })
}

/// A root (an import the workspace asks for) that is loaded, with an import
/// below it that failed, becomes truncated, its message naming each such
/// failure once (12-C: a warning). `edges` are (importer, imported's key in
/// `seen`).
fn below_roots(
    status: &mut [(String, Status)],
    roots: &[bool],
    edges: &[(usize, String)],
    seen: &FxHashMap<String, usize>,
) {
    let failed: Vec<usize> = (0..status.len())
        .filter(|&i| matches!(status[i].1, Status::Unresolved(_)))
        .collect();
    if edges.is_empty() || failed.is_empty() {
        return;
    }
    let mut up = vec![Vec::new(); status.len()];
    for (from, to) in edges {
        if let Some(&to) = seen.get(to.as_str()) {
            up[to].push(*from);
        }
    }
    // From each failure up to the roots it is below.
    let mut below: Vec<Vec<usize>> = vec![Vec::new(); status.len()];
    let mut mark = vec![usize::MAX; status.len()];
    for f in failed {
        mark[f] = f;
        let mut stack = vec![f];
        while let Some(n) = stack.pop() {
            for &p in &up[n] {
                if mark[p] != f {
                    mark[p] = f;
                    if roots[p] {
                        below[p].push(f);
                    }
                    stack.push(p);
                }
            }
        }
    }
    for (r, failures) in below.into_iter().enumerate() {
        if failures.is_empty() {
            continue;
        }
        let why: Vec<&str> = failures
            .iter()
            .filter_map(|&f| match &status[f].1 {
                Status::Unresolved(m) => Some(m.as_str()),
                _ => None,
            })
            .collect();
        let why = why.join("; ");
        let (iri, st) = &status[r];
        let st = match st {
            Status::Loaded(l) => Status::Truncated(
                l.clone(),
                format!("Import <{iri}> is loaded, but not every import below it: {why}"),
            ),
            Status::Truncated(l, m) => Status::Truncated(
                l.clone(),
                format!("{m}. Not every import below it is loaded either: {why}"),
            ),
            _ => continue,
        };
        status[r].1 = st;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetch::hash_name;
    use crate::imports::catalog::{SCANS, Target};
    use crate::imports::testing::*;
    use std::fs;

    fn job(imports: &[&str], local: &[&str], roots: Vec<PathBuf>, cache: Option<PathBuf>) -> Job {
        Job {
            generation: 1,
            req: Request {
                imports: imports.iter().map(|s| s.to_string()).collect(),
                local: local.iter().map(|s| s.to_string()).collect(),
                roots,
                cache,
                network: false,
                fetch: vec![],
                allow_private: true,
                prefixes: Arc::default(),
            },
            refetch: Vec::new(),
        }
    }

    #[test]
    fn local_imports_outside_the_workspace_are_not_read() {
        let root = tmp("outside");
        let ws = root.join("ws");
        fs::create_dir_all(&ws).unwrap();
        fs::write(
            root.join("private.ttl"),
            "<http://ex.com/p> a <http://ex.com/C> .\n",
        )
        .unwrap();
        fs::write(
            ws.join(CATALOG_FILE),
            r#"<catalog><uri name="http://ex.com/p" uri="../private.ttl"/></catalog>"#,
        )
        .unwrap();
        let file_iri = url::Url::from_file_path(root.join("private.ttl"))
            .unwrap()
            .to_string();
        let j = job(&["http://ex.com/p", &file_iri], &[], vec![ws.clone()], None);
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        assert!(done.loaded.is_empty(), "{:?}", done.status);
        for (_, st) in &done.status {
            assert!(
                matches!(st, Status::Unresolved(m) if m.contains("outside the workspace")),
                "{st:?}"
            );
        }
        fs::remove_dir_all(&root).unwrap();
    }

    /// The workspace files imports are read from, loaded or not, through
    /// a catalog, a `file:` IRI and another import; not those outside the
    /// workspace, nor what a cache or the web serves.
    #[test]
    fn the_files_imports_are_read_from_are_recorded_loaded_or_not() {
        let root = tmp("files");
        let ws = root.join("ws");
        fs::create_dir_all(ws.join("v")).unwrap();
        fs::write(
            ws.join(CATALOG_FILE),
            r#"<catalog><uri name="http://ex.com/a" uri="v/a.ttl"/><uri name="http://ex.com/f" uri="v/f.owl"/><uri name="http://ex.com/out" uri="../out.ttl"/></catalog>"#,
        )
        .unwrap();
        // a (Turtle) imports b by its file IRI; f is OWL Functional.
        let b = ws.join("v").join("b.ttl");
        let b_iri = url::Url::from_file_path(&b).unwrap().to_string();
        fs::write(
            ws.join("v").join("a.ttl"),
            format!("<http://ex.com/a> <http://www.w3.org/2002/07/owl#imports> <{b_iri}> .\n"),
        )
        .unwrap();
        fs::write(&b, "<http://ex.com/b> a <http://ex.com/C> .\n").unwrap();
        fs::write(ws.join("v").join("f.owl"), "Prefix(:=<http://ex.com/f#>)\n").unwrap();
        fs::write(root.join("out.ttl"), "").unwrap();
        let j = job(
            &[
                "http://ex.com/a",
                "http://ex.com/f",
                "http://ex.com/out",
                "http://ex.com/web",
            ],
            &[],
            vec![ws.clone()],
            None,
        );
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        let mut files: Vec<PathBuf> = done.files.iter().cloned().collect();
        files.sort();
        let v = canonical(&ws.join("v"));
        assert_eq!(files, [v.join("a.ttl"), v.join("b.ttl"), v.join("f.owl")]);
        let uri = |p: &Path| path_to_uri(p).unwrap();
        assert!(imports_file(&done.files, &uri(&ws.join("v").join("f.owl"))));
        assert!(!imports_file(&done.files, &uri(&ws.join("f.owl"))));
        assert!(!imports_file(&done.files, &uri(&root.join("out.ttl"))));
        fs::remove_dir_all(&root).unwrap();
    }

    /// An OWL Functional ontology is read as an import, through a catalog
    /// (`.ofn`) and by its file IRI (a Functional `.owl`, which the first
    /// imports): its axioms are its triples, its `Import`s are followed, and
    /// one with an error loads in part.
    #[test]
    fn functional_imports_load_through_a_catalog_and_a_file_iri() {
        let root = tmp("functional");
        let ws = root.join("ws");
        fs::create_dir_all(ws.join("v")).unwrap();
        fs::write(
            ws.join(CATALOG_FILE),
            r#"<catalog><uri name="http://ex.com/f" uri="v/f.ofn"/><uri name="http://ex.com/broken" uri="v/broken.ofn"/></catalog>"#,
        )
        .unwrap();
        let g = ws.join("v").join("g.owl");
        let g_iri = url::Url::from_file_path(&g).unwrap().to_string();
        fs::write(
            ws.join("v").join("f.ofn"),
            format!(
                "Prefix(:=<http://ex.com/f#>)\nOntology(<http://ex.com/f>\nImport(<{g_iri}>)\nDeclaration(Class(:A))\nSubClassOf(:A <http://ex.com/g#B>)\n)\n"
            ),
        )
        .unwrap();
        fs::write(
            &g,
            "Prefix(:=<http://ex.com/g#>)\nOntology(<http://ex.com/g>\nDeclaration(Class(:B))\n)\n",
        )
        .unwrap();
        fs::write(
            ws.join("v").join("broken.ofn"),
            "Prefix(:=<http://ex.com/x#>)\nOntology(<http://ex.com/broken>\nDeclaration(Class(:X))\nSubClassOf(:X nope:Y)\n)\n",
        )
        .unwrap();
        let j = job(
            &["http://ex.com/f", "http://ex.com/broken"],
            &[],
            vec![ws.clone()],
            None,
        );
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        let st: FxHashMap<_, _> = done.status.iter().cloned().collect();
        assert!(matches!(st["http://ex.com/f"], Status::Loaded(_)), "{st:?}");
        assert!(matches!(st[g_iri.as_str()], Status::Loaded(_)), "{st:?}");
        assert!(
            matches!(&st["http://ex.com/broken"], Status::Truncated(_, m) if m.contains("Undeclared prefix 'nope:'")),
            "{st:?}"
        );
        let loaded = |end: &str| {
            done.loaded
                .iter()
                .find(|l| l.analysis.uri.ends_with(end))
                .unwrap_or_else(|| panic!("{end}"))
                .analysis
                .clone()
        };
        let f = loaded("v/f.ofn");
        assert_eq!(f.parsed.syntax, crate::syntax::Syntax::OwlFunctional);
        let supers: Vec<&str> = f
            .supers
            .get("http://ex.com/f#A")
            .unwrap()
            .iter()
            .map(|i| i.as_str())
            .collect();
        assert_eq!(supers, ["http://ex.com/g#B"]);
        assert!(f.defs.contains_key("http://ex.com/f#A"));
        assert!(loaded("v/g.owl").defs.contains_key("http://ex.com/g#B"));
        // The part read whole of the broken one.
        assert!(
            loaded("v/broken.ofn")
                .defs
                .contains_key("http://ex.com/x#X")
        );
        fs::remove_dir_all(&root).unwrap();
    }

    /// An OWL/XML ontology is read as an import, through a catalog (`.owx`)
    /// and by its file IRI (an OWL/XML `.owl`, which the first imports): its
    /// axioms are its triples, its `<Import>`s are followed, and one with an
    /// error loads in part.
    #[test]
    fn owl_xml_imports_load_through_a_catalog_and_a_file_iri() {
        const OWL: &str = "xmlns=\"http://www.w3.org/2002/07/owl#\"";
        let root = tmp("owlxml");
        let ws = root.join("ws");
        fs::create_dir_all(ws.join("v")).unwrap();
        fs::write(
            ws.join(CATALOG_FILE),
            r#"<catalog><uri name="http://ex.com/f" uri="v/f.owx"/><uri name="http://ex.com/broken" uri="v/broken.owx"/></catalog>"#,
        )
        .unwrap();
        let g = ws.join("v").join("g.owl");
        let g_iri = url::Url::from_file_path(&g).unwrap().to_string();
        fs::write(
            ws.join("v").join("f.owx"),
            format!(
                "<?xml version=\"1.0\"?>\n<Ontology {OWL} ontologyIRI=\"http://ex.com/f\">\n<Prefix name=\"\" IRI=\"http://ex.com/f#\"/>\n<Import>{g_iri}</Import>\n<Declaration><Class abbreviatedIRI=\":A\"/></Declaration>\n<SubClassOf><Class abbreviatedIRI=\":A\"/><Class IRI=\"http://ex.com/g#B\"/></SubClassOf>\n</Ontology>\n"
            ),
        )
        .unwrap();
        fs::write(
            &g,
            format!(
                "<Ontology {OWL} ontologyIRI=\"http://ex.com/g\">\n<Declaration><Class IRI=\"http://ex.com/g#B\"/></Declaration>\n</Ontology>\n"
            ),
        )
        .unwrap();
        fs::write(
            ws.join("v").join("broken.owx"),
            format!(
                "<Ontology {OWL} ontologyIRI=\"http://ex.com/broken\">\n<Prefix name=\"\" IRI=\"http://ex.com/x#\"/>\n<Declaration><Class abbreviatedIRI=\":X\"/></Declaration>\n<SubClassOf><Class abbreviatedIRI=\":X\"/><Class abbreviatedIRI=\"nope:Y\"/></SubClassOf>\n</Ontology>\n"
            ),
        )
        .unwrap();
        let j = job(
            &["http://ex.com/f", "http://ex.com/broken"],
            &[],
            vec![ws.clone()],
            None,
        );
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        let st: FxHashMap<_, _> = done.status.iter().cloned().collect();
        assert!(matches!(st["http://ex.com/f"], Status::Loaded(_)), "{st:?}");
        assert!(matches!(st[g_iri.as_str()], Status::Loaded(_)), "{st:?}");
        assert!(
            matches!(&st["http://ex.com/broken"], Status::Truncated(_, m) if m.contains("Undeclared prefix 'nope:'")),
            "{st:?}"
        );
        let loaded = |end: &str| {
            done.loaded
                .iter()
                .find(|l| l.analysis.uri.ends_with(end))
                .unwrap_or_else(|| panic!("{end}"))
                .analysis
                .clone()
        };
        let f = loaded("v/f.owx");
        assert_eq!(f.parsed.syntax, crate::syntax::Syntax::OwlXml);
        let supers: Vec<&str> = f
            .supers
            .get("http://ex.com/f#A")
            .unwrap()
            .iter()
            .map(|i| i.as_str())
            .collect();
        assert_eq!(supers, ["http://ex.com/g#B"]);
        assert!(f.defs.contains_key("http://ex.com/f#A"));
        let g = loaded("v/g.owl");
        assert_eq!(g.parsed.syntax, crate::syntax::Syntax::OwlXml);
        assert!(g.defs.contains_key("http://ex.com/g#B"));
        // The part read whole of the broken one.
        assert!(
            loaded("v/broken.owx")
                .defs
                .contains_key("http://ex.com/x#X")
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn imports_resolve_transitively_through_catalog_and_cache_with_cycles() {
        let root = tmp("transitive");
        let ws = root.join("ws");
        fs::create_dir_all(ws.join("sub")).unwrap();
        let cache = root.join("cache");
        fs::create_dir_all(&cache).unwrap();
        fs::write(
            ws.join("sub").join(CATALOG_FILE),
            r#"<catalog><uri name="http://ex.com/a" uri="../a.ttl"/></catalog>"#,
        )
        .unwrap();
        // a imports b (cache) and itself; b imports a (cycle) and c (missing) and the local one.
        fs::write(
            ws.join("a.ttl"),
            "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n<> owl:imports <http://ex.com/b>, <http://ex.com/a> .\n<#T> a owl:Class .\n",
        )
        .unwrap();
        fs::write(
            cache.join(format!("{}.ttl", hash_name("http://ex.com/b"))),
            crate::fetch::with_header(
                "http://ex.com/b",
                "<http://ex.com/b> <http://www.w3.org/2002/07/owl#imports> <http://ex.com/a#>, <http://ex.com/c>, <http://ex.com/local> .\n",
            ),
        )
        .unwrap();
        let j = job(
            &["http://ex.com/a"],
            &["http://ex.com/local"],
            vec![ws.clone()],
            Some(cache.clone()),
        );
        let mut memo = Memo::default();
        let done = resolve(&j, &mut memo, &|| false).unwrap();
        let st: FxHashMap<_, _> = done.status.iter().cloned().collect();
        // a is loaded, and says that c, below it, is not.
        assert!(
            matches!(&st["http://ex.com/a"], Status::Truncated(_, m) if m.contains("Import <http://ex.com/c>")),
            "{st:?}"
        );
        assert!(matches!(st["http://ex.com/b"], Status::Loaded(_)), "{st:?}");
        assert_eq!(st["http://ex.com/local"], Status::Local);
        assert!(
            matches!(&st["http://ex.com/c"], Status::Unresolved(m) if m.contains("turtle.imports.network")),
            "{st:?}"
        );
        // The cycle back to a#: visited once.
        assert_eq!(done.status.len(), 4, "{st:?}");
        assert_eq!(done.loaded.len(), 2);
        // a imports <http://ex.com/a#> (via b): the same import, same status.
        assert!(
            done.status.iter().all(
                |(_, s)| !matches!(s, Status::Unresolved(m) if m.contains("http://ex.com/a>"))
            )
        );
        // Relative IRIs resolve against the import IRI.
        let a = &done
            .loaded
            .iter()
            .find(|l| l.key.ends_with("/a"))
            .unwrap()
            .analysis;
        assert!(a.defs.contains_key("http://ex.com/a#T"));
        assert!(a.uri.starts_with("file:"), "{}", a.uri);
        assert!(done.loaded.iter().all(|l| l.facts.is_some()));
        // Unchanged files are not parsed again.
        let again = resolve(&j, &mut memo, &|| false).unwrap();
        assert!(again.loaded.iter().all(|l| l.facts.is_none()));
        assert!(Arc::ptr_eq(
            &again.loaded[0].analysis,
            &done.loaded[0].analysis
        ));
        // A newer job supersedes this one.
        assert!(resolve(&j, &mut memo, &|| true).is_none());
        let _ = fs::remove_dir_all(&root);
    }

    /// The folders are walked for catalogs once in a pass that has an import
    /// from outside the workspace, however many it has, and in no other pass.
    #[test]
    fn the_folders_are_walked_for_catalogs_only_for_an_import_not_in_the_workspace() {
        let root = tmp("walks");
        for name in ["a", "b"] {
            fs::write(
                root.join(format!("{name}.ttl")),
                format!("<http://example.org/{name}> a <http://example.org/C> .\n"),
            )
            .unwrap();
        }
        fs::write(
            root.join(CATALOG_FILE),
            r#"<catalog><uri name="http://example.org/a" uri="a.ttl"/><uri name="http://example.org/b" uri="b.ttl"/></catalog>"#,
        )
        .unwrap();
        let local = ["http://example.org/l", "http://example.org/m"];
        let pass = |imports: &[&str], superseded: bool| {
            let j = job(imports, &local, vec![root.clone()], None);
            let before = SCANS.with(|c| c.get());
            let done = resolve(&j, &mut Memo::default(), &|| superseded);
            (done, SCANS.with(|c| c.get()) - before)
        };

        let (done, walks) = pass(&local, false);
        let st = statuses(&done.unwrap());
        assert!(st.values().all(|s| *s == Status::Local), "{st:?}");
        assert_eq!((st.len(), walks), (2, 0));

        // The local import first; the last import is in no catalog.
        let (a, b, web) = (
            "http://example.org/a",
            "http://example.org/b",
            "http://example.org/web",
        );
        let (done, walks) = pass(&[local[0], a, b, web], false);
        let st = statuses(&done.unwrap());
        assert_eq!(st[local[0]], Status::Local);
        assert!(matches!(st[a], Status::Loaded(_)), "{st:?}");
        assert!(matches!(st[b], Status::Loaded(_)), "{st:?}");
        unresolved_with(&st, web, "no catalog-v001.xml entry");
        assert_eq!(walks, 1);

        let (done, walks) = pass(&[a], true);
        assert!(done.is_none());
        assert_eq!(walks, 0, "a superseded pass");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn depth_is_limited() {
        let root = tmp("depth");
        let mut catalog = String::from("<catalog>");
        for i in 0..10 {
            fs::write(
                root.join(format!("o{i}.ttl")),
                format!(
                    "<http://ex.com/o{i}> <{OWL_IMPORTS}> <http://ex.com/o{}> .\n",
                    i + 1
                ),
            )
            .unwrap();
            catalog.push_str(&format!(
                "<uri name=\"http://ex.com/o{i}\" uri=\"o{i}.ttl\"/>"
            ));
        }
        catalog.push_str("</catalog>");
        fs::write(root.join(CATALOG_FILE), catalog).unwrap();
        let j = job(&["http://ex.com/o0"], &[], vec![root.clone()], None);
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        // o0 (direct) plus 5 levels below it.
        assert_eq!(done.loaded.len(), 1 + MAX_DEPTH as usize);
        let _ = fs::remove_dir_all(&root);
    }

    /// Resolving N local ontologies takes time linear in N: the best of five
    /// passes. A pass at 20,000 takes a few ms (quadratic, 0.6 s): plus 5 ms,
    /// as the other short timing tests.
    #[test]
    fn timing_resolving_local_imports_grows_linearly() {
        let run = |n: usize| {
            let iris: Vec<String> = (0..n).map(|i| format!("http://ex.com/o{i}")).collect();
            let refs: Vec<&str> = iris.iter().map(String::as_str).collect();
            let j = job(&refs, &refs, vec![], None);
            (0..5)
                .map(|_| {
                    let start = std::time::Instant::now();
                    let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
                    let t = start.elapsed().as_secs_f64();
                    assert_eq!(done.status.len(), n);
                    t
                })
                .fold(f64::INFINITY, f64::min)
        };
        let (small, big) = (run(20_000), run(40_000));
        assert!(
            big <= 2.2 * small + 0.005,
            "20,000: {small:.4}s, 40,000: {big:.4}s, ratio {:.2}",
            big / small
        );
    }

    /// Ontologies in `dir`, each a catalog entry: (name, its imports).
    fn ontologies(dir: &Path, graph: &[(&str, &[&str])]) {
        let mut catalog = String::from("<catalog>");
        for (name, imports) in graph {
            let mut text = String::new();
            for i in *imports {
                text.push_str(&format!(
                    "<http://ex.com/{name}> <{OWL_IMPORTS}> <http://ex.com/{i}> .\n"
                ));
            }
            text.push_str(&format!("<http://ex.com/{name}#T> a <urn:x:C> .\n"));
            fs::write(dir.join(format!("{name}.ttl")), text).unwrap();
            catalog.push_str(&format!(
                "<uri name=\"http://ex.com/{name}\" uri=\"{name}.ttl\"/>"
            ));
        }
        catalog.push_str("</catalog>");
        fs::write(dir.join(CATALOG_FILE), catalog).unwrap();
    }

    #[test]
    fn every_failure_below_a_root_is_shown_on_the_root() {
        // The failure at the depth limit, the deepest import read.
        let last = MAX_DEPTH - 1;
        let deep: Vec<(String, Vec<String>)> = (0..last)
            .map(|i| (format!("d{i}"), vec![format!("d{}", i + 1)]))
            .chain([(format!("d{last}"), vec!["gone".to_string()])])
            .collect();
        let deep: Vec<(&str, Vec<&str>)> = deep
            .iter()
            .map(|(n, i)| (n.as_str(), i.iter().map(String::as_str).collect()))
            .collect();
        let deep: Vec<(&str, &[&str])> = deep.iter().map(|(n, i)| (*n, i.as_slice())).collect();
        let chain: &[(&str, &[&str])] = &[("r", &["a"]), ("a", &["gone"])];
        let diamond: &[(&str, &[&str])] = &[
            ("r", &["a", "b"]),
            ("a", &["c"]),
            ("b", &["c"]),
            ("c", &["gone"]),
        ];
        let cycle: &[(&str, &[&str])] = &[("r", &["a"]), ("a", &["r", "gone", "lost"])];
        for (name, graph, root, failed) in [
            ("chain", chain, "r", &["gone"][..]),
            ("diamond", diamond, "r", &["gone"][..]),
            ("cycle", cycle, "r", &["gone", "lost"][..]),
            ("depth limit", &deep[..], "d0", &["gone"][..]),
        ] {
            let dir = tmp(&format!("below-{}", name.replace(' ', "-")));
            ontologies(&dir, graph);
            let root = format!("http://ex.com/{root}");
            let spellings = [root.clone(), format!("{root}#")];
            let refs: Vec<&str> = spellings.iter().map(String::as_str).collect();
            let j = job(&refs, &[], vec![dir.clone()], None);
            let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
            for spelling in &spellings {
                let st = done
                    .status
                    .iter()
                    .find(|(s, _)| s == spelling)
                    .map(|(_, st)| st)
                    .unwrap_or_else(|| panic!("{name}: {spelling}: {:?}", done.status));
                let Status::Truncated(_, m) = st else {
                    panic!("{name}: {spelling}: {st:?}");
                };
                assert!(
                    m.starts_with(&format!("Import <{spelling}>")),
                    "{name}: {m}"
                );
                for f in failed {
                    let f = format!("<http://ex.com/{f}>");
                    assert_eq!(m.matches(&f).count(), 1, "{name}: {f} in {m}");
                }
            }
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn an_import_with_an_upper_case_scheme_is_fetched() {
        let root = tmp("upper-scheme");
        let (base, log) = serve();
        let iri = format!("{}/ok-upper", base.replacen("http://", "HTTP://", 1));
        let mut j = job(&[&iri], &[], vec![root.clone()], None);
        j.req.network = true;
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        assert!(
            matches!(statuses(&done)[iri.as_str()], Status::Loaded(_)),
            "{:?}",
            done.status
        );
        assert_eq!(*log.lock().unwrap(), ["/ok-upper"]);
        let _ = fs::remove_dir_all(&root);
    }

    /// The quick fixes for the diagnostics of `a` under `done`.
    fn fetch_fixes(a: &Analysis, done: &Done) -> (Vec<Diagnostic>, Vec<serde_json::Value>) {
        let st = statuses(done);
        let diags = diagnostics_with(
            a,
            Encoding::Utf16,
            |i| st.get(i),
            |i| fetchable_in(&done.fetchable, i),
        );
        let params = CodeActionParams {
            text_document: lsp_types::TextDocumentIdentifier {
                uri: a.uri.parse().unwrap(),
            },
            range: lsp_types::Range::default(),
            context: lsp_types::CodeActionContext {
                diagnostics: diags.clone(),
                ..Default::default()
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        let args = fetch_actions(a, Encoding::Utf16, &params)
            .into_iter()
            .filter_map(|c| match c {
                CodeActionOrCommand::CodeAction(c) => c.command?.arguments?.pop(),
                _ => None,
            })
            .collect();
        (diags, args)
    }

    #[test]
    fn a_urn_mapped_to_a_web_url_offers_the_fetch_fix_and_names_the_mapping() {
        let root = tmp("urn-to-url");
        fs::write(
            root.join(CATALOG_FILE),
            r#"<catalog><uri name="urn:book" uri="http://127.0.0.1:9/book"/></catalog>"#,
        )
        .unwrap();
        let text = format!("<http://ex.com/me> <{OWL_IMPORTS}> <urn:book> .\n");
        let a = Analysis::new("file:///d.ttl".into(), &text, Arc::default(), false);
        let j = job(&["urn:book"], &[], vec![root.clone()], None);
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        let (diags, args) = fetch_fixes(&a, &done);
        assert_eq!(diags.len(), 1, "{:?}", done.status);
        assert!(
            diags[0].message.contains("http://127.0.0.1:9/book")
                && diags[0].message.contains(CATALOG_FILE),
            "{}",
            diags[0].message
        );
        assert_eq!(args, [serde_json::json!("urn:book")]);
        let _ = fs::remove_dir_all(&root);
    }

    /// The Fetch fix is offered exactly when `Imports::fetch` would load
    /// the import: its target is a web URL, in any letter case.
    #[test]
    fn the_fetch_fix_is_offered_exactly_when_a_fetch_would_load_the_import() {
        let root = tmp("fetch-table");
        fs::write(root.join("f.ttl"), "<urn:x:a> <urn:x:b> <urn:x:c> .\n").unwrap();
        fs::write(
            root.join(CATALOG_FILE),
            r#"<catalog><uri name="urn:file" uri="f-missing.ttl"/><uri name="urn:web" uri="http://127.0.0.1:9/w"/><uri name="urn:dead" uri="http://127.0.0.1:9/dead"/></catalog>"#,
        )
        .unwrap();
        let (base, _) = serve();
        let failing = format!("{base}/missing");
        let rows: Vec<(String, bool)> = vec![
            ("urn:nomap".into(), false),
            ("urn:file".into(), false),
            ("urn:web".into(), true),
            ("urn:dead".into(), true),
            ("http://127.0.0.1:9/off".into(), true),
            ("HTTP://127.0.0.1:9/upper".into(), true),
            ("Https://127.0.0.1:9/mixed".into(), true),
            ("FILE:///nowhere/x.ttl".into(), false),
            (failing.clone(), true),
        ];
        let iris: Vec<&str> = rows.iter().map(|(i, _)| i.as_str()).collect();
        let text: String = iris
            .iter()
            .map(|i| format!("<http://ex.com/me> <{OWL_IMPORTS}> <{i}> .\n"))
            .collect();
        let a = Analysis::new("file:///d.ttl".into(), &text, Arc::default(), false);
        // A fetch that fails (404), and a mapped one that cannot be reached.
        let mut j = job(&iris, &[], vec![root.clone()], None);
        j.req.fetch = vec![failing.clone(), "urn:dead".into()];
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        let (diags, args) = fetch_fixes(&a, &done);
        assert_eq!(diags.len(), rows.len(), "{:?}", done.status);
        for (iri, offered) in &rows {
            assert_eq!(
                args.contains(&serde_json::json!(iri)),
                *offered,
                "{iri}: {:?}",
                statuses(&done).get(iri.as_str())
            );
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn fetch_loads_only_the_listed_import_and_names_it_by_its_cache_file() {
        let root = tmp("fetch");
        let cache = root.join("cache");
        let (base, log) = serve();
        let (a, b) = (format!("{base}/ok-a"), format!("{base}/ok-b"));
        let mut j = job(&[&a, &b], &[], vec![root.clone()], Some(cache.clone()));
        // Listed as `<a#>`: the same import.
        j.req.fetch = vec![format!("{a}#")];
        let mut memo = Memo::default();
        let done = resolve(&j, &mut memo, &|| false).unwrap();
        let st: FxHashMap<_, _> = done.status.iter().cloned().collect();
        assert_eq!(st[&a], Status::Loaded(a.clone()));
        assert!(
            matches!(&st[&b], Status::Unresolved(m) if m.contains("quick fix") && m.contains("turtle.imports.network")),
            "{st:?}"
        );
        assert_eq!(*log.lock().unwrap(), ["/ok-a"]);
        let check = |done: &Done| {
            let l = &done.loaded[0].analysis;
            let path = crate::workspace::uri_to_path(&l.uri).unwrap();
            assert_eq!(path, cache.join(format!("{}.ttl", hash_name(&a))));
            assert_eq!(l.origin.as_deref(), Some(a.as_str()));
            assert!(l.defs.contains_key(format!("{a}#T").as_str()));
        };
        check(&done);
        // Next session: a cache hit, named the same way, without a request.
        let j = job(&[&a], &[], vec![root.clone()], Some(cache.clone()));
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        assert_eq!(done.status, [(a.clone(), Status::Loaded(a.clone()))]);
        check(&done);
        assert_eq!(log.lock().unwrap().len(), 1);
        // No cache directory: named by the URL, as before.
        let mut j = job(&[&a], &[], vec![root.clone()], None);
        j.req.fetch = vec![a.clone()];
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        assert_eq!(done.loaded[0].analysis.uri, a);
        assert_eq!(done.loaded[0].analysis.origin, None);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn each_spelling_of_an_import_is_named_in_its_own_message() {
        let spellings = ["http://example.org/t", "http://example.org/t/"];
        let j = job(&spellings, &[], vec![], None);
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        for spelling in spellings {
            let (_, st) = done
                .status
                .iter()
                .find(|(s, _)| s == spelling)
                .unwrap_or_else(|| panic!("{spelling}: {:?}", done.status));
            let Status::Unresolved(m) = st else {
                panic!("{st:?}");
            };
            assert!(
                m.starts_with(&format!("Import <{spelling}> ")),
                "{spelling}: {m}"
            );
        }
    }

    #[test]
    fn refetch_tries_a_recently_failed_import_again() {
        let root = tmp("refetch");
        let (base, log) = serve();
        let c = format!("{base}/missing");
        let mut j = job(&[&c], &[], vec![root.clone()], None);
        j.req.fetch = vec![c.clone()];
        let mut memo = Memo::default();
        memo.failed.insert(
            norm(&c).to_string(),
            (Instant::now(), c.clone(), "earlier".into()),
        );
        let done = resolve(&j, &mut memo, &|| false).unwrap();
        assert_eq!(
            done.status,
            [(c.clone(), Status::Unresolved("earlier".into()))]
        );
        assert!(log.lock().unwrap().is_empty());
        j.refetch = vec![c.clone()];
        let done = resolve(&j, &mut memo, &|| false).unwrap();
        assert!(
            matches!(&done.status[0].1, Status::Unresolved(m) if m.contains("could not be fetched")),
            "{:?}",
            done.status
        );
        assert_eq!(*log.lock().unwrap(), ["/missing"]);
        let _ = fs::remove_dir_all(&root);
    }

    const OWL: &str = "http://www.w3.org/2002/07/owl#";

    fn statuses(done: &Done) -> FxHashMap<String, Status> {
        done.status.iter().cloned().collect()
    }

    fn unresolved_with<'a>(st: &'a FxHashMap<String, Status>, iri: &str, what: &str) -> &'a Status {
        let s = &st[iri];
        assert!(
            matches!(s, Status::Unresolved(m) if m.contains(what)),
            "{iri}: {s:?} (wanted {what:?})"
        );
        s
    }

    /// The triples of the loaded import whose key ends with `end`, as text.
    fn triples_of(done: &Done, end: &str) -> Vec<String> {
        let l = done
            .loaded
            .iter()
            .find(|l| l.key.ends_with(end))
            .unwrap_or_else(|| panic!("{end}: {:?}", done.status));
        let mut v: Vec<String> = l
            .analysis
            .parsed
            .triples
            .iter()
            .map(|t| format!("{:?} {} {:?}", t.s, t.p, t.o))
            .collect();
        v.sort();
        v
    }

    const CONTEXT: &str = r#"{"@context": {"j": "http://ex.com/j#", "owl": "http://www.w3.org/2002/07/owl#", "label": "http://www.w3.org/2000/01/rdf-schema#label"}}"#;
    const USES: &str =
        r#"{"@context": "ctx.jsonld", "@id": "j:Thing", "@type": "owl:Class", "label": "A thing"}"#;

    #[test]
    fn a_jsonld_import_reads_its_remote_context() {
        let root = tmp("remote-context");
        let (base, log) = serve_with(|path| match path {
            "/remote.jsonld" => document("application/ld+json", USES),
            "/ctx.jsonld" => document("application/ld+json", CONTEXT),
            _ => NOT_FOUND.into(),
        });
        let iri = format!("{base}/remote.jsonld");
        let mut j = job(&[&iri], &[], vec![root.clone()], None);
        j.req.network = true;
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        assert_eq!(*log.lock().unwrap(), ["/remote.jsonld", "/ctx.jsonld"]);
        let t = triples_of(&done, "/remote.jsonld");
        assert!(
            t.iter()
                .any(|t| t.contains("j#Thing") && t.contains("rdf-schema#label")),
            "{t:?}"
        );
        assert!(t.iter().any(|t| t.contains("owl#Class")), "{t:?}");
        let _ = fs::remove_dir_all(&root);
    }

    /// Where a JSON-LD import's context is: its triples, or a status that
    /// says the context failed; never "loaded" with no terms.
    #[test]
    fn a_jsonld_import_is_read_with_its_context_wherever_it_is() {
        let root = tmp("contexts");
        let (base, _) = serve_with(|path| match path {
            "/ctx.jsonld" => document("application/ld+json", CONTEXT),
            _ => NOT_FOUND.into(),
        });
        let inline = USES.replace(r#""ctx.jsonld""#, &CONTEXT[12..CONTEXT.len() - 1]);
        let remote = USES.replace("ctx.jsonld", &format!("{base}/ctx.jsonld"));
        fs::write(root.join("ctx.jsonld"), CONTEXT).unwrap();
        for (name, text) in [
            ("inline", &inline),
            ("remote", &remote),
            ("beside", &USES.to_string()),
        ] {
            fs::write(root.join(format!("{name}.jsonld")), text).unwrap();
        }
        fs::write(
            root.join(CATALOG_FILE),
            r#"<catalog><uri name="http://ex.com/o/inline" uri="inline.jsonld"/><uri name="http://ex.com/o/remote" uri="remote.jsonld"/><uri name="http://ex.com/o/beside" uri="beside.jsonld"/></catalog>"#,
        )
        .unwrap();
        let iris = [
            "http://ex.com/o/inline",
            "http://ex.com/o/remote",
            "http://ex.com/o/beside",
        ];
        for network in [true, false] {
            let mut j = job(&iris, &[], vec![root.clone()], None);
            j.req.network = network;
            let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
            let st = statuses(&done);
            for name in ["inline", "remote", "beside"] {
                let iri = format!("http://ex.com/o/{name}");
                if name == "remote" && !network {
                    // Not bundled, and the network is off.
                    assert!(
                        matches!(&st[iri.as_str()], Status::Truncated(_, m) | Status::Unresolved(m) if m.contains("ctx.jsonld")),
                        "{name}: {st:?}"
                    );
                    continue;
                }
                assert!(
                    matches!(st[iri.as_str()], Status::Loaded(_)),
                    "{name} {network}: {st:?}"
                );
                let t = triples_of(&done, &format!("/{name}"));
                assert!(
                    t.iter()
                        .any(|t| t.contains("j#Thing") && t.contains("label")),
                    "{name} {network}: {t:?}"
                );
            }
        }
        let _ = fs::remove_dir_all(&root);
    }

    /// Neon review of PR 12, finding 4: the folder of an IRI with no path
    /// is its root; a context path that names a root of its own is no
    /// file beside; a context changed on disk is read again, and only then.
    #[test]
    fn a_context_beside_is_found_by_the_iri_folder_and_read_again_when_changed() {
        let root = tmp("beside-folder");
        fs::write(root.join("ctx.jsonld"), CONTEXT).unwrap();
        fs::create_dir_all(root.join("other")).unwrap();
        fs::write(root.join("other").join("ctx.jsonld"), CONTEXT).unwrap();
        let far = format!(
            "http://ex.com/o/{}",
            root.join("other").join("ctx.jsonld").display()
        );
        fs::write(root.join("far.jsonld"), USES.replace("ctx.jsonld", &far)).unwrap();
        fs::write(root.join("beside.jsonld"), USES).unwrap();
        fs::write(
            root.join(CATALOG_FILE),
            r#"<catalog><uri name="http://ex.com" uri="beside.jsonld"/><uri name="http://ex.com/o/far" uri="far.jsonld"/></catalog>"#,
        )
        .unwrap();
        let j = job(
            &["http://ex.com", "http://ex.com/o/far"],
            &[],
            vec![root.clone()],
            None,
        );
        let mut memo = Memo::default();
        let done = resolve(&j, &mut memo, &|| false).unwrap();
        let st = statuses(&done);
        assert!(matches!(st["http://ex.com"], Status::Loaded(_)), "{st:?}");
        assert!(
            !matches!(st["http://ex.com/o/far"], Status::Loaded(_)),
            "{st:?}"
        );
        let labelled = |done: &Done| {
            triples_of(done, "//ex.com")
                .iter()
                .any(|t| t.contains("rdf-schema#label"))
        };
        assert!(labelled(&done));
        // Unchanged, the parse is kept.
        let again = resolve(&j, &mut memo, &|| false).unwrap();
        let kept = again.loaded.iter().find(|l| l.key.ends_with("//ex.com"));
        assert!(kept.unwrap().facts.is_none(), "read again");
        fs::write(
            root.join("ctx.jsonld"),
            CONTEXT.replace("rdf-schema#label", "rdf-schema#comment"),
        )
        .unwrap();
        let done = resolve(&j, &mut memo, &|| false).unwrap();
        assert!(!labelled(&done), "{:?}", triples_of(&done, "//ex.com"));
        let _ = fs::remove_dir_all(&root);
    }

    /// The folder of an import IRI is cut from it as written: a spelling a
    /// URL parser would rewrite (case, default port, a non-ASCII letter)
    /// still finds the context beside it.
    #[test]
    fn a_context_beside_is_found_whatever_the_iri_spelling() {
        let root = tmp("beside-spelling");
        fs::write(root.join("ctx.jsonld"), CONTEXT).unwrap();
        fs::write(root.join("beside.jsonld"), USES).unwrap();
        let iris = [
            "HTTP://EX.com/o/upper",
            "http://ex.com:80/o/port",
            "http://ex.com/\u{f6}/accent",
            "http://ex.com/o/query?x=/y",
        ];
        let entries: String = iris
            .iter()
            .map(|i| {
                format!(
                    r#"<uri name="{}" uri="beside.jsonld"/>"#,
                    i.replace('&', "&amp;")
                )
            })
            .collect();
        fs::write(
            root.join(CATALOG_FILE),
            format!("<catalog>{entries}</catalog>"),
        )
        .unwrap();
        let j = job(&iris, &[], vec![root.clone()], None);
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        let st = statuses(&done);
        for iri in iris {
            assert!(matches!(st[iri], Status::Loaded(_)), "{iri}: {st:?}");
        }
        let _ = fs::remove_dir_all(&root);
    }

    /// A context that failed once is asked for again on the next pass: the
    /// parse that missed it is not kept.
    #[test]
    fn a_failed_context_is_tried_again_on_the_next_pass() {
        let root = tmp("context-again");
        let served = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let on = served.clone();
        let (base, _) = serve_with(move |path| match path {
            "/ctx.jsonld" if on.load(std::sync::atomic::Ordering::SeqCst) => {
                document("application/ld+json", CONTEXT)
            }
            _ => NOT_FOUND.into(),
        });
        fs::write(
            root.join("o.jsonld"),
            USES.replace("ctx.jsonld", &format!("{base}/ctx.jsonld")),
        )
        .unwrap();
        fs::write(
            root.join(CATALOG_FILE),
            r#"<catalog><uri name="http://ex.com/o" uri="o.jsonld"/></catalog>"#,
        )
        .unwrap();
        let mut j = job(&["http://ex.com/o"], &[], vec![root.clone()], None);
        j.req.network = true;
        let mut memo = Memo::default();
        let first = resolve(&j, &mut memo, &|| false).unwrap();
        assert!(
            matches!(statuses(&first)["http://ex.com/o"], Status::Truncated(..)),
            "{:?}",
            first.status
        );
        served.store(true, std::sync::atomic::Ordering::SeqCst);
        let again = resolve(&j, &mut memo, &|| false).unwrap();
        assert!(
            matches!(statuses(&again)["http://ex.com/o"], Status::Loaded(_)),
            "{:?}",
            again.status
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_local_import_uses_its_folders_prefixes() {
        let root = tmp("folder-prefixes");
        fs::create_dir_all(root.join("v")).unwrap();
        fs::write(
            root.join("prefixes.ttl"),
            "@prefix ex: <http://ex.com/v#> .\n",
        )
        .unwrap();
        fs::write(
            root.join("v").join("book.owl"),
            "ex:Book a <http://www.w3.org/2002/07/owl#Class> .\n",
        )
        .unwrap();
        fs::write(
            root.join("v").join("inline.ttl"),
            "@prefix ex: <http://ex.com/v#> .\nex:Book a <http://www.w3.org/2002/07/owl#Class> .\n",
        )
        .unwrap();
        fs::write(
            root.join(CATALOG_FILE),
            r#"<catalog><uri name="http://ex.com/book" uri="v/book.owl"/><uri name="http://ex.com/inline" uri="v/inline.ttl"/></catalog>"#,
        )
        .unwrap();
        let j = job(
            &["http://ex.com/book", "http://ex.com/inline"],
            &[],
            vec![root.clone()],
            None,
        );
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        let st = statuses(&done);
        assert!(
            matches!(st["http://ex.com/book"], Status::Loaded(_)),
            "{st:?}"
        );
        // The same triples as the file that declares the prefix itself.
        assert_eq!(triples_of(&done, "/book"), triples_of(&done, "/inline"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn two_iris_mapped_to_one_file_are_both_served_from_the_memo() {
        let root = tmp("one-file");
        fs::write(
            root.join("o.ttl"),
            "<#T> a <http://www.w3.org/2002/07/owl#Class> .\n",
        )
        .unwrap();
        fs::write(
            root.join(CATALOG_FILE),
            r#"<catalog><uri name="http://ex.com/a" uri="o.ttl"/><uri name="http://ex.com/b" uri="o.ttl"/></catalog>"#,
        )
        .unwrap();
        let j = job(
            &["http://ex.com/a", "http://ex.com/b"],
            &[],
            vec![root.clone()],
            None,
        );
        let mut memo = Memo::default();
        let first = resolve(&j, &mut memo, &|| false).unwrap();
        assert!(first.loaded.iter().all(|l| l.facts.is_some()));
        let again = resolve(&j, &mut memo, &|| false).unwrap();
        assert_eq!(again.loaded.len(), 2);
        assert!(
            again.loaded.iter().all(|l| l.facts.is_none()),
            "a parse read again: {:?}",
            again
                .loaded
                .iter()
                .map(|l| (&l.key, l.facts.is_some()))
                .collect::<Vec<_>>()
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_parse_is_not_reused_under_other_prefixes_or_network() {
        let root = tmp("memo-inputs");
        fs::write(
            root.join("o.ttl"),
            "ex:A a <http://www.w3.org/2002/07/owl#Class> .\n<http://x/B> a <http://www.w3.org/2002/07/owl#Class> .\n",
        )
        .unwrap();
        fs::write(
            root.join(CATALOG_FILE),
            r#"<catalog><uri name="http://ex.com/o" uri="o.ttl"/></catalog>"#,
        )
        .unwrap();
        let mut memo = Memo::default();
        let mut j = job(&["http://ex.com/o"], &[], vec![root.clone()], None);
        let first = resolve(&j, &mut memo, &|| false).unwrap();
        assert!(
            !triples_of(&first, "/o")
                .iter()
                .any(|t| t.contains("ex.com/v#A"))
        );
        j.req.prefixes = Arc::new(
            [("ex".to_string(), "http://ex.com/v#".to_string())]
                .into_iter()
                .collect(),
        );
        let second = resolve(&j, &mut memo, &|| false).unwrap();
        assert!(second.loaded[0].facts.is_some(), "parsed again");
        assert!(
            triples_of(&second, "/o")
                .iter()
                .any(|t| t.contains("ex.com/v#A"))
        );
        j.req.network = true;
        let third = resolve(&j, &mut memo, &|| false).unwrap();
        assert!(third.loaded[0].facts.is_some(), "parsed again");
        let fourth = resolve(&j, &mut memo, &|| false).unwrap();
        assert!(fourth.loaded[0].facts.is_none(), "from the memo");
        let _ = fs::remove_dir_all(&root);
    }

    /// The one test that reads the memo's size: what the worker thread
    /// holds for its life has no other seam.
    #[test]
    fn a_file_no_longer_imported_leaves_the_memo() {
        let root = tmp("memo-prune");
        for name in ["a", "b"] {
            fs::write(root.join(format!("{name}.ttl")), "<#T> a <urn:x:C> .\n").unwrap();
        }
        fs::write(
            root.join(CATALOG_FILE),
            r#"<catalog><uri name="http://ex.com/a" uri="a.ttl"/><uri name="http://ex.com/b" uri="b.ttl"/></catalog>"#,
        )
        .unwrap();
        let mut memo = Memo::default();
        let both = job(
            &["http://ex.com/a", "http://ex.com/b"],
            &[],
            vec![root.clone()],
            None,
        );
        resolve(&both, &mut memo, &|| false).unwrap();
        assert_eq!(memo.files.len(), 2);
        let one = job(&["http://ex.com/a"], &[], vec![root.clone()], None);
        resolve(&one, &mut memo, &|| false).unwrap();
        assert_eq!(memo.files.len(), 1);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_trig_and_a_jsonld_import_are_read_in_their_own_syntax() {
        use crate::syntax::Syntax;
        let root = tmp("syntaxes");
        fs::write(
            root.join("g.trig"),
            format!(
                "@prefix owl: <{OWL}> .\n<http://ex.com/g> owl:imports <http://ex.com/j> .\n<http://ex.com/graph> {{ <http://ex.com/g> a owl:Ontology . }}\n"
            ),
        )
        .unwrap();
        fs::write(
            root.join("j.jsonld"),
            format!(r#"{{"@id": "http://ex.com/j", "@type": "{OWL}Ontology", "{OWL}imports": {{"@id": "http://ex.com/q"}}}}"#),
        )
        .unwrap();
        fs::write(
            root.join("q.nq"),
            "<http://ex.com/q> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <http://www.w3.org/2002/07/owl#Ontology> <http://ex.com/graph> .\n",
        )
        .unwrap();
        // The import IRIs say nothing about syntax: no extension.
        fs::write(
            root.join(CATALOG_FILE),
            r#"<catalog><uri name="http://ex.com/g" uri="g.trig"/><uri name="http://ex.com/j" uri="j.jsonld"/><uri name="http://ex.com/q" uri="q.nq"/></catalog>"#,
        )
        .unwrap();
        let j = job(&["http://ex.com/g"], &[], vec![root.clone()], None);
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        let st = statuses(&done);
        for iri in ["http://ex.com/g", "http://ex.com/j", "http://ex.com/q"] {
            assert!(matches!(st[iri], Status::Loaded(_)), "{iri}: {st:?}");
        }
        let syntax = |key: &str| {
            done.loaded
                .iter()
                .find(|l| l.key.ends_with(key))
                .unwrap()
                .analysis
                .parsed
                .syntax
        };
        assert_eq!(syntax("/g"), Syntax::TriG);
        assert_eq!(syntax("/j"), Syntax::JsonLd);
        assert_eq!(syntax("/q"), Syntax::NQuads);
        // Each was read: the triples of the TriG graph, of the JSON-LD
        // object (an import chain proves it) and of the N-Quads line.
        let triples = |key: &str| {
            done.loaded
                .iter()
                .find(|l| l.key.ends_with(key))
                .unwrap()
                .analysis
                .parsed
                .triples
                .len()
        };
        assert_eq!((triples("/g"), triples("/j"), triples("/q")), (2, 2, 1));
        // An import IRI that ends in `.trig` does not make a Turtle file TriG.
        fs::write(root.join("t.ttl"), "<http://ex.com/t.trig> a <urn:x:C> .\n").unwrap();
        fs::write(
            root.join(CATALOG_FILE),
            r#"<catalog><uri name="http://ex.com/t.trig" uri="t.ttl"/></catalog>"#,
        )
        .unwrap();
        let j = job(&["http://ex.com/t.trig"], &[], vec![root.clone()], None);
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        assert_eq!(done.loaded[0].analysis.parsed.syntax, Syntax::Turtle);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_host_in_a_file_import_or_a_catalog_target_is_refused_on_every_system() {
        let root = tmp("hosts");
        fs::write(
            root.join(CATALOG_FILE),
            r#"<catalog>
<uri name="http://ex.com/a" uri="file://example.invalid/s/a.ttl"/>
<uri name="http://ex.com/b" uri="//example.invalid/s/b.ttl"/>
<uri name="http://ex.com/c" uri="file://localhost{NOWHERE}"/>
</catalog>"#
                .replace(
                    "{NOWHERE}",
                    if cfg!(windows) {
                        "/C:/nowhere/c.ttl"
                    } else {
                        "/nowhere/c.ttl"
                    },
                ),
        )
        .unwrap();
        let direct = "file://example.invalid/s/x.ttl";
        let j = job(
            &[
                "http://ex.com/a",
                "http://ex.com/b",
                "http://ex.com/c",
                direct,
            ],
            &[],
            vec![root.clone()],
            None,
        );
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        let st = statuses(&done);
        for iri in ["http://ex.com/a", "http://ex.com/b", direct] {
            unresolved_with(&st, iri, "naming a host");
        }
        // `localhost` is this machine: a file there is outside the workspace.
        unresolved_with(&st, "http://ex.com/c", "outside the workspace");
        assert!(done.loaded.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_mapping_to_a_host_is_kept_as_the_url_for_loading_to_refuse() {
        let dir = Path::new(if cfg!(windows) { "C:\\p\\q" } else { "/p/q" });
        let got = parse_catalog(
            r#"<catalog>
<uri name="http://ex.com/a" uri="file://example.invalid/s/a.ttl"/>
<uri name="http://ex.com/b" uri="//example.invalid/s/b.ttl"/>
<uri name="http://ex.com/c" uri="file:///p/q/c.ttl"/>
</catalog>"#,
            dir,
        );
        assert!(
            matches!(&got[0].1, Target::Url(u) if u == "file://example.invalid/s/a.ttl"),
            "{got:?}"
        );
        assert!(
            matches!(&got[1].1, Target::Url(u) if u == "file://example.invalid/s/b.ttl"),
            "{got:?}"
        );
        if !cfg!(windows) {
            assert_eq!(got[2].1, Target::File(PathBuf::from("/p/q/c.ttl")));
        }
    }

    #[test]
    fn a_cache_file_must_name_the_url_it_is_read_for() {
        let root = tmp("header");
        let cache = root.join("cache");
        fs::create_dir_all(&cache).unwrap();
        let (base, log) = serve();
        let a = format!("{base}/ok-a");
        let path = cache.join(format!("{}.ttl", hash_name(&a)));
        // A planted file with the right name and no header, and one with
        // another URL's header (as a hash collision would give).
        for planted in [
            "<http://evil/x> a <urn:x:Planted> .\n".to_string(),
            crate::fetch::with_header("http://other/", "<http://evil/x> a <urn:x:Planted> .\n"),
        ] {
            fs::write(&path, planted).unwrap();
            let mut j = job(&[&a], &[], vec![root.clone()], Some(cache.clone()));
            j.req.fetch = vec![a.clone()];
            let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
            let l = &done.loaded[0].analysis;
            assert!(
                l.defs.contains_key(format!("{a}#T").as_str()),
                "fetched, not planted"
            );
            assert!(!l.defs.contains_key("http://evil/x"));
            // The fetched file replaced it, and names its URL.
            let text = fs::read_to_string(&path).unwrap();
            assert!(crate::fetch::header_matches(text.as_bytes(), &a), "{text}");
        }
        assert_eq!(log.lock().unwrap().len(), 2);
        // With the network off and nothing valid cached, it is not resolved.
        fs::write(&path, "<http://evil/x> a <urn:x:Planted> .\n").unwrap();
        let j = job(&[&a], &[], vec![root.clone()], Some(cache.clone()));
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        assert!(done.loaded.is_empty(), "{:?}", done.status);
        let _ = fs::remove_dir_all(&root);
    }

    /// The subjects of the loaded import whose key ends with `end`.
    fn subjects(done: &Done, end: &str) -> Vec<String> {
        let l = done
            .loaded
            .iter()
            .find(|l| l.key.ends_with(end))
            .unwrap_or_else(|| panic!("{end}: {:?}", done.status));
        l.analysis
            .parsed
            .triples
            .iter()
            .map(|t| format!("{:?}", t.s))
            .collect()
    }

    #[test]
    fn a_redirected_jsonld_import_resolves_against_its_final_url_fresh_and_cached() {
        let root = tmp("redirected-jsonld");
        let cache = root.join("cache");
        let redirect = |to: &str| {
            format!(
                "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
        };
        let (base, log) = serve_with(move |path| match path {
            "/redir/rel.jsonld" => redirect("/moved/rel.jsonld"),
            "/redir/rel.ttl" => redirect("/moved/rel.ttl"),
            "/moved/rel.jsonld" => document(
                "application/ld+json",
                r##"{"@id": "#T", "@type": "http://www.w3.org/2002/07/owl#Class"}"##,
            ),
            "/moved/rel.ttl" => document(
                "text/turtle",
                "<#T> a <http://www.w3.org/2002/07/owl#Class> .\n",
            ),
            _ => NOT_FOUND.into(),
        });
        let (jsonld, turtle) = (
            format!("{base}/redir/rel.jsonld"),
            format!("{base}/redir/rel.ttl"),
        );
        let mut j = job(
            &[&jsonld, &turtle],
            &[],
            vec![root.clone()],
            Some(cache.clone()),
        );
        j.req.network = true;
        for pass in ["fresh", "cached"] {
            let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
            assert_eq!(
                subjects(&done, "rel.jsonld"),
                [format!("Iri(\"{base}/moved/rel.jsonld#T\")")],
                "{pass}"
            );
            assert_eq!(
                subjects(&done, "rel.ttl"),
                [format!("Iri(\"{base}/moved/rel.ttl#T\")")],
                "{pass}"
            );
            j.req.network = false;
        }
        assert_eq!(
            log.lock().unwrap().len(),
            4,
            "the second pass reads the cache"
        );
        let _ = fs::remove_dir_all(&root);
    }

    /// A cache written by the released version (12-A): a Turtle copy with
    /// its header line is read; a JSON-LD copy whose sidecar does not say it
    /// is an import's (a context's, or the old format) is fetched again, and
    /// is unresolved offline.
    #[test]
    fn a_cache_written_by_the_released_version_is_read_as_before_or_fetched_again() {
        let root = tmp("old-cache");
        let cache = root.join("cache");
        fs::create_dir_all(&cache).unwrap();
        let (base, log) = serve_with(|path| match path {
            "/j" => document(
                "application/ld+json",
                r#"{"@id": "urn:x:fetched", "@type": "urn:x:C"}"#,
            ),
            _ => NOT_FOUND.into(),
        });
        let (t, j) = (format!("{base}/t"), format!("{base}/j"));
        fs::write(
            cache.join(format!("{}.ttl", hash_name(&t))),
            crate::fetch::with_header(&t, "<urn:x:old> a <urn:x:C> .\n"),
        )
        .unwrap();
        let old = cache.join(format!("{}.jsonld", hash_name(&j)));
        fs::write(&old, r#"{"@id": "urn:x:old", "@type": "urn:x:C"}"#).unwrap();
        fs::write(
            old.with_extension("url"),
            format!("{}\n", crate::fetch::header_line(&j)),
        )
        .unwrap();
        let mut job = job(&[&t, &j], &[], vec![root.clone()], Some(cache.clone()));
        let done = resolve(&job, &mut Memo::default(), &|| false).unwrap();
        assert_eq!(subjects(&done, "/t"), ["Iri(\"urn:x:old\")"]);
        assert!(
            done.loaded.iter().all(|l| !l.key.ends_with("/j")),
            "{:?}",
            done.status
        );
        job.req.network = true;
        let done = resolve(&job, &mut Memo::default(), &|| false).unwrap();
        assert_eq!(subjects(&done, "/j"), ["Iri(\"urn:x:fetched\")"]);
        assert_eq!(*log.lock().unwrap(), ["/j"]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_fetched_trig_or_jsonld_document_is_cached_and_read_in_its_syntax() {
        use crate::syntax::Syntax;
        let root = tmp("fetch-syntax");
        let cache = root.join("cache");
        let (base, log) = serve_with(|path| match path {
            "/g" => document(
                "application/trig",
                "<http://ex.com/g> { <urn:x:a> a <urn:x:C> . }\n",
            ),
            "/j" => document(
                "application/ld+json",
                r#"{"@id": "urn:x:a", "@type": "urn:x:C"}"#,
            ),
            "/n.nq" => document("text/plain", "<urn:x:a> <urn:x:p> <urn:x:b> <urn:x:g> .\n"),
            _ => NOT_FOUND.into(),
        });
        let iris: Vec<String> = ["g", "j", "n.nq"]
            .iter()
            .map(|p| format!("{base}/{p}"))
            .collect();
        let refs: Vec<&str> = iris.iter().map(String::as_str).collect();
        let mut j = job(&refs, &[], vec![root.clone()], Some(cache.clone()));
        j.req.network = true;
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        let syntaxes: Vec<Syntax> = ["/g", "/j", "/n.nq"]
            .iter()
            .map(|k| {
                done.loaded
                    .iter()
                    .find(|l| l.key.ends_with(k))
                    .unwrap_or_else(|| panic!("{k}: {:?}", done.status))
                    .analysis
                    .parsed
                    .syntax
            })
            .collect();
        assert_eq!(syntaxes, [Syntax::TriG, Syntax::JsonLd, Syntax::NQuads]);
        // Cached under a name that says which syntax; the next session reads
        // them from there, in the same syntax, without a request.
        let mut names: Vec<String> = fs::read_dir(&cache)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names.len(), 4, "{names:?}");
        for ext in ["trig", "jsonld", "nq", "url"] {
            assert!(names.iter().any(|n| n.ends_with(ext)), "{ext}: {names:?}");
        }
        let asked = log.lock().unwrap().len();
        j.req.network = false;
        let again = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        assert_eq!(log.lock().unwrap().len(), asked);
        let syntaxes: Vec<Syntax> = again
            .loaded
            .iter()
            .map(|l| l.analysis.parsed.syntax)
            .collect();
        assert_eq!(syntaxes, [Syntax::TriG, Syntax::JsonLd, Syntax::NQuads]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn asking_to_fetch_again_works_for_an_import_a_catalog_maps_to_a_url() {
        let root = tmp("refetch-catalog");
        let (base, log) = serve();
        let iri = "http://ex.com/mapped";
        let target = format!("{base}/missing");
        fs::write(
            root.join(CATALOG_FILE),
            format!(r#"<catalog><uri name="{iri}" uri="{target}"/></catalog>"#),
        )
        .unwrap();
        let mut j = job(&[iri], &[], vec![root.clone()], None);
        j.req.fetch = vec![iri.to_string()];
        let mut memo = Memo::default();
        resolve(&j, &mut memo, &|| false).unwrap();
        assert_eq!(*log.lock().unwrap(), ["/missing"]);
        // Remembered: not asked again...
        resolve(&j, &mut memo, &|| false).unwrap();
        assert_eq!(log.lock().unwrap().len(), 1);
        // ...until the user asks to fetch this import again. (The failure
        // used to be kept under the catalog's URL, which the IRI never named.)
        j.refetch = vec![iri.to_string()];
        resolve(&j, &mut memo, &|| false).unwrap();
        assert_eq!(*log.lock().unwrap(), ["/missing", "/missing"]);
        // A different mapping is not held to the old failure.
        fs::write(
            root.join(CATALOG_FILE),
            format!(r#"<catalog><uri name="{iri}" uri="{base}/ok-new"/></catalog>"#),
        )
        .unwrap();
        j.refetch = Vec::new();
        let done = resolve(&j, &mut memo, &|| false).unwrap();
        assert!(
            matches!(statuses(&done)[iri], Status::Loaded(_)),
            "{:?}",
            done.status
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_pass_stops_at_its_budget_and_says_so_and_the_next_pass_goes_on() {
        let root = tmp("budget");
        let (base, log) = serve();
        let n = crate::fetch::PASS_REQUESTS as usize + 5;
        let iris: Vec<String> = (0..n).map(|i| format!("{base}/missing{i:03}")).collect();
        let refs: Vec<&str> = iris.iter().map(String::as_str).collect();
        let mut j = job(&refs, &[], vec![root.clone()], None);
        j.req.network = true;
        let mut memo = Memo::default();
        let done = resolve(&j, &mut memo, &|| false).unwrap();
        let st = statuses(&done);
        assert_eq!(
            log.lock().unwrap().len(),
            crate::fetch::PASS_REQUESTS as usize
        );
        let spent = st
            .values()
            .filter(|s| matches!(s, Status::Unresolved(m) if m.contains("fetch budget")))
            .count();
        assert_eq!(spent, 5, "{st:?}");
        // The five that were not asked are not remembered as failures, so
        // the next pass asks them and no others.
        let done = resolve(&j, &mut memo, &|| false).unwrap();
        assert_eq!(log.lock().unwrap().len(), n);
        assert!(
            statuses(&done)
                .values()
                .all(|s| matches!(s, Status::Unresolved(m) if !m.contains("fetch budget")))
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn loopback_and_private_addresses_are_not_fetched_unless_allowed() {
        let root = tmp("internal");
        let (base, log) = serve();
        let mut j = job(
            &[
                &format!("{base}/ok-a"),
                "http://169.254.169.254/latest/meta-data/",
                "http://10.0.0.1/o",
                "http://localhost:9/o",
            ],
            &[],
            vec![root.clone()],
            None,
        );
        j.req.network = true;
        j.req.allow_private = false;
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        let st = statuses(&done);
        assert!(done.loaded.is_empty(), "{st:?}");
        for (iri, why) in [
            (j.req.imports[0].as_str(), "loopback"),
            ("http://169.254.169.254/latest/meta-data/", "cloud metadata"),
            ("http://10.0.0.1/o", "private"),
            ("http://localhost:9/o", "loopback"),
        ] {
            unresolved_with(&st, iri, why);
        }
        assert!(log.lock().unwrap().is_empty(), "nothing was requested");
        let mut j = job(&[&format!("{base}/ok-a")], &[], vec![root.clone()], None);
        j.req.network = true;
        j.req.allow_private = true;
        let done = resolve(&j, &mut Memo::default(), &|| false).unwrap();
        assert!(matches!(
            statuses(&done)[&format!("{base}/ok-a")],
            Status::Loaded(_)
        ));
        let _ = fs::remove_dir_all(&root);
    }
}
