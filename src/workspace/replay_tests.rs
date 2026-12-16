//! The workspace replay oracle: after any order of file events and document
//! events, the workspace answers as a fresh workspace built from the disk
//! and the open buffers as they are at the end.
//!
//! A seeded generator makes event sequences over a temporary folder: files
//! and folders created, changed and deleted (also folders named as files),
//! a prefixes.ttl and a JSON-LD context file on disk and in a buffer
//! (opened, edited, saved, closed, changed on disk while open), a catalog,
//! the settings prefixes, and all of it before the initial index is read,
//! while it is on its way, and after it landed. The driver stands where the server stands: it
//! reports the file events in notifications, some late and some together,
//! starts a reparse for each `Effects::reparse` and lands it later, and
//! settles the contexts before it compares, as a request that reads other
//! files does (`Server::settle_cross_file`).
//!
//! It compares through what a user sees: every document's diagnostics, the
//! knowledge index (which documents it holds, each analysis by
//! `analysis::same_analysis`), the documents that refer to each IRI, and
//! the closed queries. A failure prints the events and a replay line:
//! `REPLAY_SEED`, `REPLAY_ITERS` and `REPLAY_ONLY=<iteration>` run that one
//! sequence again.

use super::disk::{ParseJob, Reader};
use super::*;
use crate::analysis::same_analysis;
use crate::settings::Settings;

// ---- the folder ----

/// The files a sequence writes, by kind. `x.ttl` and `vocab.json` are
/// folders: a deleted path is a folder whatever its name says.
const DATA: &[&str] = &[
    "a.ttl",
    "sub/b.ttl",
    "sub/deep/c.ttl",
    "x.ttl/in.ttl",
    "vocab.json/v.ttl",
];
const PREFIXES: &[&str] = &["prefixes.ttl", "sub/prefixes.ttl"];
const CONTEXT: &str = "ctx/c.jsonld";
const CONTEXT_USERS: &[&str] = &["d.jsonld", "sub/e.jsonld"];
const QUERIES: &[&str] = &["q.rq", "sub/q.rq"];
const CATALOG: &str = "maps/catalog-v001.xml";
/// The files of `sub/`, for a session that works there.
const SUB: &[&str] = &["sub/prefixes.ttl", "sub/b.ttl", "sub/q.rq", "sub/e.jsonld"];
const FOLDERS: &[&str] = &["sub", "sub/deep", "x.ttl", "vocab.json", "ctx", "maps"];

const ONE: &str = "@prefix ex: <http://example.org/one#> .\n";
const TWO: &str = "@prefix ex: <http://example.org/two#> .\n";
const NO_EX: &str = "@prefix other: <http://example.org/one#> .\n";
const RELATIVE: &str = "@prefix ex: <vocab/> .\n";
const USES_EX: &str = "ex:s ex:p ex:o .\n";
const QUERY: &str = "SELECT * WHERE { ?s ex:p ?o }\n";

fn context(namespace: &str) -> String {
    format!(r#"{{"@context": {{"name": "http://example.org/{namespace}#name"}}}}"#)
}

/// The settings prefixes (`turtle.prefixes`) of choice `n`: none, one that
/// a prefixes.ttl may declare too, and two.
fn settings_prefixes(n: usize) -> PrefixMap {
    let mut map = PrefixMap::default();
    if n >= 1 {
        map.insert("ex".into(), "http://example.org/three#".into());
    }
    if n >= 2 {
        map.insert("set".into(), "http://example.org/set#".into());
    }
    map
}

/// A JSON-LD document at `name` that uses [`CONTEXT`].
fn context_user(name: &str) -> String {
    let up = if name.contains('/') { "../" } else { "" };
    format!(r#"{{"@context": "{up}{CONTEXT}", "@id": "http://example.org/one#s", "name": "N"}}"#)
}

/// The texts a file at `name` may hold.
fn texts(name: &str) -> Vec<String> {
    if PREFIXES.contains(&name) {
        [ONE, TWO, NO_EX, RELATIVE].map(String::from).into()
    } else if name == CONTEXT {
        vec![
            context("one"),
            context("two"),
            r#"{"@context": {"name": null}}"#.into(),
        ]
    } else if CONTEXT_USERS.contains(&name) {
        vec![
            context_user(name),
            r#"{"@id": "http://example.org/one#s"}"#.into(),
        ]
    } else if QUERIES.contains(&name) {
        vec![
            QUERY.into(),
            "SELECT * WHERE { ?s <http://example.org/one#p> ?o }\n".into(),
        ]
    } else if name == CATALOG {
        vec!["<catalog/>\n".into()]
    } else {
        vec![
            USES_EX.into(),
            "ex:s a ex:C .\nex:t ex:p ex:s .\n".into(),
            "@prefix ex: <http://example.org/own#> .\nex:s ex:p ex:o .\n".into(),
            "set:s ex:p set:o .\n".into(),
            "<http://example.org/one#s> <http://example.org/one#p> <http://example.org/two#o> .\n"
                .into(),
        ]
    }
}

struct Rng(u64);

impl Rng {
    /// The generator of iteration `i` of a run seeded `seed` (splitmix64, as
    /// the chaos tests seed theirs; never 0, where xorshift stays).
    fn at(seed: u64, i: usize) -> Rng {
        let mut z = seed.wrapping_add((i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        Rng((z ^ (z >> 31)) | 1)
    }

    fn below(&mut self, n: usize) -> usize {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) % n.max(1) as u64) as usize
    }

    fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len())]
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

// ---- the events ----

#[derive(Clone, Debug)]
enum Event {
    /// The file is created or changed on disk.
    Write(&'static str, String),
    /// The file is deleted.
    Delete(&'static str),
    /// The folder is deleted, with everything below it.
    DeleteFolder(&'static str),
    /// The watcher reports what changed on disk since its last report, in
    /// one notification.
    Report,
    /// The watcher reports the oldest change it has not reported, alone.
    ReportOne,
    /// The document is opened: with this text, or the file's (`None`).
    Open(&'static str, Option<String>),
    /// The open document's text is replaced.
    Edit(&'static str, String),
    /// The buffer is written to the file, and the client says it saved.
    Save(&'static str),
    Close(&'static str),
    /// The index thread reads the folder.
    ReadIndex,
    /// The initial index lands.
    MergeIndex,
    /// The thread of the oldest reparse in flight reads its files.
    RunReparse,
    /// The oldest reparse in flight lands.
    LandReparse,
    /// A request that reads other files comes: everything settles.
    Settle,
    /// The client sends other settings prefixes ([`settings_prefixes`]).
    Settings(usize),
    /// The server publishes diagnostics, as it does when it has read the
    /// messages that were waiting: every open document is analyzed.
    Publish,
}

/// A reparse the workspace asked for (`Effects::reparse`), as the server
/// starts it: its jobs are made at once, its files are read on a thread
/// some time later, and it lands later still.
enum Flight {
    Started(Reader, Vec<ParseJob>),
    Read(Vec<Reparsed>),
}

/// The initial index: its thread has not read the folder yet, it read it
/// (these files), or the index was merged.
enum InitialIndex {
    Expected,
    Read(Vec<Parsed>),
    Merged,
}

/// One sequence's world: the folder, the workspace under test, and what
/// the driver holds for it as the server would.
struct World {
    root: PathBuf,
    ws: Workspace,
    /// The open documents, in the order they were opened: name, text and
    /// version.
    open: Vec<(&'static str, String, i32)>,
    /// What changed on disk that the watcher has not reported yet.
    unreported: Vec<(PathBuf, Change)>,
    in_flight: std::collections::VecDeque<Flight>,
    index: InitialIndex,
    /// The settings prefixes in effect.
    settings: PrefixMap,
    /// The session works in `sub/`: a random sequence takes half of its
    /// files and of its deleted folders there.
    in_sub: bool,
    /// The events applied, for the failure message.
    log: Vec<String>,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl World {
    fn new(label: &str) -> World {
        let root =
            std::env::temp_dir().join(format!("turtle-lsp-replay-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let root = canonical(&root);
        let mut ws = Workspace::new(vec![root.clone()], PrefixMap::default());
        // As the server does before its first message.
        ws.expect_initial_index();
        World {
            root,
            ws,
            open: Vec::new(),
            unreported: Vec::new(),
            in_flight: Default::default(),
            index: InitialIndex::Expected,
            settings: PrefixMap::default(),
            in_sub: false,
            log: Vec::new(),
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn uri(&self, name: &str) -> String {
        path_to_uri(&self.path(name)).unwrap()
    }

    fn is_open(&self, name: &str) -> bool {
        self.open.iter().any(|(n, ..)| *n == name)
    }

    /// Act on what a change means, as `Server::apply` does: a reparse
    /// starts, and lands later.
    fn act(&mut self, fx: Effects) {
        if !fx.reparse.is_empty() {
            let jobs = self.ws.prefix_jobs(fx.reparse);
            let reader = self.ws.reader();
            self.in_flight.push_back(Flight::Started(reader, jobs));
        }
    }

    fn write(&mut self, name: &'static str, text: &str) {
        let path = self.path(name);
        let change = if path.is_file() {
            Change::Changed
        } else {
            Change::Created
        };
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        // The clock of this file system does not move: every write has one
        // modification time, as writes within one tick of a coarse clock
        // have (NTFS, and the kernel's clock on Linux). Many of the texts
        // have one length too, so a file's modification time and length
        // say nothing of what it holds: only its text does.
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(at).unwrap();
        self.unreported.push((path, change));
    }

    fn apply(&mut self, event: Event) {
        self.log.push(format!("{event:?}"));
        match event {
            Event::Write(name, text) => self.write(name, &text),
            Event::Delete(name) => {
                let path = self.path(name);
                if std::fs::remove_file(&path).is_ok() {
                    self.unreported.push((path, Change::Deleted));
                }
            }
            Event::DeleteFolder(name) => {
                let path = self.path(name);
                if std::fs::remove_dir_all(&path).is_ok() {
                    self.unreported.push((path, Change::Deleted));
                }
            }
            Event::Report => {
                let changes = std::mem::take(&mut self.unreported);
                let fx = self.ws.files_changed(&changes);
                self.act(fx);
            }
            Event::ReportOne => {
                if !self.unreported.is_empty() {
                    let change = self.unreported.remove(0);
                    let fx = self.ws.files_changed(&[change]);
                    self.act(fx);
                }
            }
            Event::Open(name, text) => {
                if self.is_open(name) {
                    return;
                }
                let Some(text) = text.or_else(|| read_text(&self.path(name))) else {
                    return;
                };
                self.open.push((name, text.clone(), 1));
                let fx = self.ws.open_doc(self.uri(name), text, 1);
                self.act(fx);
            }
            Event::Edit(name, text) => {
                let uri = self.uri(name);
                let Some(doc) = self.open.iter_mut().find(|(n, ..)| *n == name) else {
                    return;
                };
                doc.1 = text.clone();
                doc.2 += 1;
                let change = TextDocumentContentChangeEvent {
                    range: None,
                    range_length: None,
                    text,
                };
                let fx = self
                    .ws
                    .change_doc(&uri, doc.2, vec![change], Encoding::Utf16);
                self.act(fx);
            }
            Event::Save(name) => {
                let Some((_, text, _)) = self.open.iter().find(|(n, ..)| *n == name) else {
                    return;
                };
                let text = text.clone();
                self.write(name, &text);
                let fx = self.ws.save_doc(&self.uri(name));
                self.act(fx);
            }
            Event::Close(name) => {
                if !self.is_open(name) {
                    return;
                }
                self.open.retain(|(n, ..)| *n != name);
                let fx = self.ws.close_doc(&self.uri(name));
                self.act(fx);
            }
            Event::ReadIndex => {
                if matches!(self.index, InitialIndex::Expected) {
                    // As the index thread of `server::run` reads it.
                    let roots = self.ws.roots().to_vec();
                    let mut reader = Workspace::new(roots.clone(), PrefixMap::default());
                    reader.use_shared_contexts(self.ws.shared_contexts());
                    let files = reader.parse_paths(Workspace::scan_roots(&roots));
                    self.index = InitialIndex::Read(files);
                }
            }
            Event::MergeIndex => {
                self.apply_quietly(Event::ReadIndex);
                if let InitialIndex::Read(files) =
                    std::mem::replace(&mut self.index, InitialIndex::Merged)
                {
                    let fx = self.ws.merge_initial_index(files);
                    self.act(fx);
                }
            }
            Event::RunReparse => {
                if let Some(flight) = self.in_flight.front_mut()
                    && let Flight::Started(reader, jobs) = flight
                {
                    let read = reader.parse(std::mem::take(jobs));
                    *flight = Flight::Read(read);
                }
            }
            Event::LandReparse => {
                self.apply_quietly(Event::RunReparse);
                if let Some(Flight::Read(files)) = self.in_flight.pop_front() {
                    let fx = self.ws.add_reparsed(files);
                    self.act(fx);
                }
            }
            Event::Settle => self.settle(),
            Event::Publish => {
                self.ws.knowledge();
                for (name, ..) in &self.open {
                    let uri = path_to_uri(&self.root.join(name)).unwrap();
                    if self.ws.sparql(&uri).is_none() {
                        self.ws.analysis(&uri);
                    }
                }
            }
            Event::Settings(n) => {
                // The server waits for the initial index first.
                self.apply_quietly(Event::MergeIndex);
                self.settings = settings_prefixes(n);
                let fx = self.ws.set_settings_prefixes(self.settings.clone());
                self.act(fx);
            }
        }
    }

    /// An event that is a step of another one: not logged by itself.
    fn apply_quietly(&mut self, event: Event) {
        self.apply(event);
        self.log.pop();
    }

    /// What the server does before it answers a request that reads other
    /// files: the watcher's reports were read (they came first), the
    /// initial index is merged (`ensure_indexed`), the reparses in flight
    /// land and the contexts settle (`settle_cross_file`).
    fn settle(&mut self) {
        self.apply_quietly(Event::Report);
        self.apply_quietly(Event::MergeIndex);
        while !self.in_flight.is_empty() {
            self.apply_quietly(Event::LandReparse);
        }
        let fx = self.ws.settle_contexts();
        self.act(fx);
        assert!(self.in_flight.is_empty(), "settling started a reparse");
    }

    /// A fresh workspace over the folder and the open buffers as they are.
    fn fresh(&self) -> Workspace {
        let roots = vec![self.root.clone()];
        let mut fresh = Workspace::new(roots.clone(), self.settings.clone());
        for (name, text, _) in &self.open {
            fresh.open_doc(self.uri(name), text.clone(), 1);
        }
        fresh.index_paths(Workspace::scan_roots(&roots));
        fresh
    }

    /// Settle, then compare with a fresh workspace. The first difference.
    fn check(&mut self) -> Result<(), String> {
        self.settle();
        let mut fresh = self.fresh();
        let open: Vec<String> = self.open.iter().map(|(n, ..)| self.uri(n)).collect();
        same_answers(&mut self.ws, &mut fresh, &open)?;
        // A file made in any folder next, there or not: the prefixes it
        // would read, which is what the workspace remembers of the folders.
        for folder in ["."].iter().chain(FOLDERS) {
            let probe = path_to_uri(&self.root.join(folder).join("probe.ttl")).unwrap();
            let ours = self.ws.external_prefixes_for(&probe);
            let theirs = fresh.external_prefixes_for(&probe);
            if *ours != *theirs {
                return Err(format!(
                    "a new file in {folder:?} would read {ours:?}, fresh {theirs:?}"
                ));
            }
        }
        Ok(())
    }
}

// ---- the comparison ----

/// What a workspace answers: the first difference between `got` and `want`.
fn same_answers(got: &mut Workspace, want: &mut Workspace, open: &[String]) -> Result<(), String> {
    let settings = Settings::default();
    let inputs = DiagnosticInputs::new(&settings);
    // The index: which files it holds.
    let indexed = |ws: &Workspace| {
        let mut uris: Vec<String> = ws.indexed_uris().map(str::to_owned).collect();
        uris.sort();
        uris
    };
    if indexed(got) != indexed(want) {
        return Err(format!(
            "indexed files: {:?}, fresh {:?}",
            indexed(got),
            indexed(want)
        ));
    }
    // The knowledge index: which documents, from where, and each analysis.
    let docs = |ws: &mut Workspace| {
        let docs = ws.knowledge().docs();
        let mut docs: Vec<(String, Source, Arc<Analysis>)> = docs
            .map(|(_, s, a)| (a.uri.clone(), s, a.clone()))
            .collect();
        docs.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
        docs
    };
    let (ours, theirs) = (docs(got), docs(want));
    let names = |docs: &[(String, Source, Arc<Analysis>)]| -> Vec<(String, Source)> {
        docs.iter().map(|(u, s, _)| (u.clone(), *s)).collect()
    };
    if names(&ours) != names(&theirs) {
        return Err(format!(
            "knowledge holds {:?}, fresh {:?}",
            names(&ours),
            names(&theirs)
        ));
    }
    let mut iris: Vec<String> = Vec::new();
    for ((uri, _, a), (_, _, b)) in ours.iter().zip(&theirs) {
        same_analysis(a, b).map_err(|why| format!("the analysis of {uri}: {why}"))?;
        iris.extend(a.refs_by_iri.keys().map(|i| i.to_string()));
    }
    // Every IRI: the documents that refer to it, and whether one describes it.
    iris.sort();
    iris.dedup();
    for iri in &iris {
        let referring = |ws: &mut Workspace| -> Vec<String> {
            let k = ws.knowledge();
            let mut docs: Vec<String> = k
                .docs_referencing(iri.as_str())
                .map(|(_, _, a)| a.uri.clone())
                .collect();
            docs.sort();
            docs.push(format!("described: {}", k.is_described(iri.as_str())));
            docs
        };
        let (ours, theirs) = (referring(got), referring(want));
        if ours != theirs {
            return Err(format!("references of <{iri}>: {ours:?}, fresh {theirs:?}"));
        }
    }
    // Every document: its diagnostics.
    let closed = ours.iter().filter(|(_, s, _)| *s == Source::Disk);
    for uri in open.iter().chain(closed.map(|(u, ..)| u)) {
        let diagnostics = |ws: &mut Workspace| -> Option<Vec<Diagnostic>> {
            if let Some(q) = ws.sparql(uri) {
                let doc = diagnose::Doc::Sparql(&q);
                let k = ws.knowledge();
                return Some(diagnose::document(doc, k, Encoding::Utf16, &inputs));
            }
            let a = ws.analysis(uri)?;
            Some(ws.diagnostics(uri, &a, Encoding::Utf16, &inputs))
        };
        let (ours, theirs) = (diagnostics(got), diagnostics(want));
        if ours != theirs {
            return Err(format!(
                "diagnostics of {uri}: {ours:#?}\nfresh: {theirs:#?}"
            ));
        }
    }
    // The queries: the open ones and the closed ones the scan shows.
    let queries = |ws: &mut Workspace| -> Vec<(String, Vec<Diagnostic>)> {
        let mut out = Vec::new();
        for q in ws.sparql_documents() {
            let doc = diagnose::Doc::Sparql(&q);
            let found = diagnose::document(doc, ws.knowledge(), Encoding::Utf16, &inputs);
            out.push((q.uri.clone(), found));
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    };
    let (ours, theirs) = (queries(got), queries(want));
    if ours != theirs {
        return Err(format!("the queries: {ours:#?}\nfresh: {theirs:#?}"));
    }
    Ok(())
}

// ---- the generator ----

/// The next event of a random sequence, from what the world holds.
fn random_event(world: &mut World, rng: &mut Rng) -> Event {
    let all: Vec<&'static str> = [DATA, PREFIXES, CONTEXT_USERS, QUERIES, &[CONTEXT, CATALOG]]
        .concat()
        .to_vec();
    // The prefixes.ttl files and the context are where the findings were.
    let in_sub = world.in_sub;
    let weighted = |rng: &mut Rng| match rng.below(10) {
        _ if in_sub && rng.chance(50) => rng.pick(SUB),
        0..=2 => rng.pick(PREFIXES),
        3..=4 => CONTEXT,
        _ => rng.pick(&all),
    };
    let text = |rng: &mut Rng, name: &'static str| {
        let texts = texts(name);
        texts[rng.below(texts.len())].clone()
    };
    match rng.below(100) {
        0..=21 => {
            let name = weighted(rng);
            Event::Write(name, text(rng, name))
        }
        22..=27 => Event::Publish,
        28..=33 => Event::Delete(weighted(rng)),
        34..=38 if in_sub && rng.chance(50) => Event::DeleteFolder("sub"),
        34..=38 => Event::DeleteFolder(rng.pick(FOLDERS)),
        39..=47 => Event::Report,
        48..=53 => Event::ReportOne,
        54..=63 => {
            let name = weighted(rng);
            let unsaved = rng.chance(50).then(|| text(rng, name));
            Event::Open(name, unsaved)
        }
        64..=73 => match world.open.len() {
            0 => Event::Report,
            n => {
                let name = world.open[rng.below(n)].0;
                // Sometimes the file's text: the editor read it again.
                match read_text(&world.path(name)).filter(|_| rng.chance(30)) {
                    Some(on_disk) => Event::Edit(name, on_disk),
                    None => Event::Edit(name, text(rng, name)),
                }
            }
        },
        74..=79 => match world.open.len() {
            0 => Event::Report,
            n => Event::Save(world.open[rng.below(n)].0),
        },
        80..=85 => match world.open.len() {
            0 => Event::Report,
            n => Event::Close(world.open[rng.below(n)].0),
        },
        86..=88 => Event::ReadIndex,
        89..=91 => Event::MergeIndex,
        92..=94 => Event::RunReparse,
        95..=96 => Event::LandReparse,
        97..=98 => Event::Settings(rng.below(3)),
        _ => Event::Settle,
    }
}

fn env_or<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// Run sequence `i` of the run seeded `seed`: a folder with some files,
/// then up to 30 random events. The events and the first difference when
/// the workspace does not answer as a fresh one.
fn run_sequence(seed: u64, i: usize) -> Result<(), String> {
    let mut rng = Rng::at(seed, i);
    let mut world = World::new(&format!("{seed:x}-{i}"));
    // What is on disk before the server starts.
    for name in [DATA, PREFIXES, CONTEXT_USERS, QUERIES, &[CONTEXT, CATALOG]].concat() {
        if rng.chance(60) {
            let texts = texts(name);
            let text = texts[rng.below(texts.len())].clone();
            world.write(name, &text);
        }
    }
    world.unreported.clear();
    // A sequence may begin after the index landed, as most of a session is.
    if rng.chance(40) {
        world.apply(Event::MergeIndex);
    }
    world.in_sub = rng.chance(50);
    for _ in 0..rng.below(30) + 1 {
        let event = random_event(&mut world, &mut rng);
        // An editor's open or edit is most often answered with diagnostics
        // before the next message comes.
        let answered = matches!(event, Event::Open(..) | Event::Edit(..)) && rng.chance(60);
        world.apply(event);
        if answered {
            world.apply(Event::Publish);
        }
    }
    world
        .check()
        .map_err(|why| format!("{why}\nevents:\n  {}", world.log.join("\n  ")))
}

/// 2,000 seeded sequences of up to 30 events. `REPLAY_SEED` and
/// `REPLAY_ITERS` set another run, and `REPLAY_ONLY=<i>` runs one sequence
/// of it.
#[test]
fn the_workspace_after_any_event_order_is_a_fresh_workspace() {
    let seed = env_or("REPLAY_SEED", 0x5EED_0311_u64);
    let iters = env_or("REPLAY_ITERS", 2000usize);
    let only: Option<usize> = std::env::var("REPLAY_ONLY")
        .ok()
        .and_then(|v| v.parse().ok());
    let sequences: Vec<usize> = match only {
        Some(i) => vec![i],
        None => (0..iters).collect(),
    };
    // Each sequence has a folder of its own: they run side by side.
    let failed = sequences
        .par_iter()
        .filter_map(|&i| run_sequence(seed, i).err().map(|why| (i, why)))
        .min_by_key(|(i, _)| *i);
    if let Some((i, why)) = failed {
        panic!(
            "sequence {i} (replay with REPLAY_SEED={seed} REPLAY_ITERS={iters} REPLAY_ONLY={i}) \
             does not answer as a fresh workspace: {why}"
        );
    }
}

// ---- one fixed case per finding ----

/// A world with `files` on disk, indexed, as a server long after start-up.
fn indexed(label: &str, files: &[(&'static str, &str)]) -> World {
    let mut world = started(label, files);
    world.apply(Event::MergeIndex);
    world
}

/// A world with `files` on disk, before the index thread read them.
fn started(label: &str, files: &[(&'static str, &str)]) -> World {
    let mut world = World::new(label);
    for (name, text) in files {
        world.write(name, text);
    }
    world.unreported.clear();
    world
}

/// Apply `events`, then hold the world to a fresh workspace.
fn replay(mut world: World, events: Vec<Event>) {
    for event in events {
        world.apply(event);
    }
    if let Err(why) = world.check() {
        panic!("{why}\nevents:\n  {}", world.log.join("\n  "));
    }
}

fn write(name: &'static str, text: &str) -> Event {
    Event::Write(name, text.into())
}

fn open(name: &'static str, text: &str) -> Event {
    Event::Open(name, Some(text.into()))
}

fn edit(name: &'static str, text: &str) -> Event {
    Event::Edit(name, text.into())
}

/// A1/S9/S9-5: the prefixes.ttl of a deleted folder goes with it, for the
/// open document that read it and for a file made there later.
#[test]
fn s9_5_a_deleted_folder_takes_its_prefix_file_along() {
    let world = indexed("s9-5", &[("sub/prefixes.ttl", ONE), ("sub/b.ttl", USES_EX)]);
    replay(
        world,
        vec![
            open("sub/q.rq", QUERY),
            Event::Publish,
            Event::DeleteFolder("sub"),
            Event::Report,
            write("sub/b.ttl", "ex:s ex:p ex:o2 .\n"),
            Event::Report,
        ],
    );
}

/// A1/S9/S9-6: the context file of a deleted folder goes with it.
#[test]
fn s9_6_a_deleted_folder_takes_its_context_file_along() {
    let user = context_user("d.jsonld");
    let files = [(CONTEXT, context("one")), ("d.jsonld", user.clone())];
    let files: Vec<(&str, &str)> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let world = indexed("s9-6", &files);
    replay(
        world,
        vec![
            open("sub/e.jsonld", &context_user("sub/e.jsonld")),
            Event::DeleteFolder("ctx"),
            Event::Report,
        ],
    );
}

/// A1/S9/S9-7: an open prefixes.ttl changes on disk, and the editor reads
/// it again.
#[test]
fn s9_7_an_open_prefix_file_changed_on_disk_reaches_the_closed_files() {
    for reload_first in [true, false] {
        let world = indexed("s9-7", &[("prefixes.ttl", ONE), ("a.ttl", USES_EX)]);
        let mut events = vec![open("prefixes.ttl", ONE), write("prefixes.ttl", TWO)];
        events.extend(if reload_first {
            [edit("prefixes.ttl", TWO), Event::Report]
        } else {
            [Event::Report, edit("prefixes.ttl", TWO)]
        });
        replay(world, events);
    }
}

/// A1/S9/S9-8 (dup A1/A5/A5-7): a request comes while the files below a
/// saved prefixes.ttl are parsed again.
#[test]
fn s9_8_a_request_during_a_prefix_reparse_reads_the_new_prefixes() {
    let world = indexed("s9-8", &[("prefixes.ttl", ONE), ("a.ttl", USES_EX)]);
    replay(
        world,
        vec![
            open("prefixes.ttl", ONE),
            edit("prefixes.ttl", TWO),
            Event::Save("prefixes.ttl"),
            Event::Settle,
        ],
    );
}

/// A1/S9/S9-9: a prefixes.ttl changes after the index thread read the
/// files below it, before the index lands.
#[test]
fn s9_9_a_prefix_file_changed_before_the_initial_index_lands() {
    let world = started("s9-9", &[("prefixes.ttl", ONE), ("a.ttl", USES_EX)]);
    replay(
        world,
        vec![
            Event::ReadIndex,
            write("prefixes.ttl", TWO),
            Event::Report,
            Event::MergeIndex,
        ],
    );
}

/// A1/A5/A5-2: a relative namespace in prefixes.ttl is one IRI in the
/// file itself and in the files it serves, open and closed.
#[test]
fn a5_2_a_relative_namespace_in_a_prefix_file_is_one_iri_everywhere() {
    let files = [
        ("prefixes.ttl", "@prefix ex: <vocab/> .\nex:s ex:p ex:o .\n"),
        ("a.ttl", USES_EX),
        ("sub/b.ttl", USES_EX),
    ];
    let mut world = indexed("a5-2", &files);
    world.apply(open("sub/b.ttl", USES_EX));
    world.settle();
    let p = format!("{}/vocab/p", path_to_uri(&world.root).unwrap());
    let k = world.ws.knowledge();
    let referring: Vec<String> = k
        .docs_referencing(p.as_str())
        .map(|d| d.2.uri.clone())
        .collect();
    assert_eq!(referring.len(), 3, "<{p}> is referred to in {referring:?}");
    replay(world, Vec::new());
}

/// A1/A5/A5-6: a new prefixes.ttl that is not saved supplies its prefixes
/// to the open documents, and to no closed file.
#[test]
fn a5_6_a_new_unsaved_prefix_file_supplies_prefixes_to_open_documents() {
    let mut world = indexed("a5-6", &[("a.ttl", USES_EX), ("sub/b.ttl", USES_EX)]);
    let events = [
        open("a.ttl", USES_EX),
        open("prefixes.ttl", ONE),
        write("sub/b.ttl", "ex:s ex:p ex:o2 .\n"),
        Event::Report,
    ];
    for event in events {
        world.apply(event);
    }
    world.settle();
    // The rule itself, which a fresh workspace shares: by the diagnostics.
    let settings = Settings::default();
    let inputs = DiagnosticInputs::new(&settings);
    let mut undeclared = |name: &str| {
        let uri = world.uri(name);
        let a = world.ws.analysis(&uri).unwrap();
        let found = world.ws.diagnostics(&uri, &a, Encoding::Utf16, &inputs);
        let code = Some(lsp_types::NumberOrString::String(
            "undeclared-prefix".into(),
        ));
        found.iter().filter(|d| d.code == code).count()
    };
    assert_eq!(undeclared("a.ttl"), 0, "the open document");
    assert_eq!(undeclared("sub/b.ttl"), 3, "the closed file");
    replay(world, Vec::new());
}

/// B1/S9/B1-S9-5: a closed file indexed again while prefixes.ttl has
/// unsaved edits reads the saved prefixes.
#[test]
fn b1_s9_5_an_indexed_file_parsed_again_reads_the_saved_prefixes() {
    let files = [
        ("prefixes.ttl", ONE),
        ("a.ttl", USES_EX),
        ("sub/b.ttl", USES_EX),
        // The closed file beside them, which nothing parses again.
        ("sub/deep/c.ttl", USES_EX),
    ];
    let world = indexed("b1-s9-5", &files);
    replay(
        world,
        vec![
            open("prefixes.ttl", ONE),
            edit("prefixes.ttl", NO_EX),
            write("sub/b.ttl", "ex:s ex:p ex:o2 .\n"),
            Event::Report,
            open("a.ttl", USES_EX),
            Event::Close("a.ttl"),
        ],
    );
}

/// B1/S9/B1-S9-6: the event of a data file comes before the event of the
/// prefixes.ttl written with it.
#[test]
fn b1_s9_6_a_prefix_file_event_after_a_lazy_read() {
    let files = [
        ("a.ttl", USES_EX),
        // The other file that the new prefixes.ttl serves.
        ("x.ttl/in.ttl", USES_EX),
        ("sub/prefixes.ttl", ONE),
    ];
    let world = indexed("b1-s9-6", &files);
    replay(
        world,
        vec![
            // An event elsewhere empties the folder cache.
            write("sub/prefixes.ttl", TWO),
            Event::Report,
            // A checkout writes both; the data file's event comes alone.
            write("a.ttl", "ex:s ex:p ex:o2 .\n"),
            write("prefixes.ttl", ONE),
            Event::ReportOne,
            Event::ReportOne,
        ],
    );
}

/// B1/S9/B1-S9-7: a context file changes after the index thread read its
/// users, before the index lands.
#[test]
fn b1_s9_7_a_context_changed_during_the_initial_index() {
    let user = context_user("d.jsonld");
    let files = [(CONTEXT, context("one")), ("d.jsonld", user)];
    let files: Vec<(&str, &str)> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let world = started("b1-s9-7", &files);
    replay(
        world,
        vec![
            Event::ReadIndex,
            write(CONTEXT, &context("two")),
            Event::Report,
            Event::MergeIndex,
        ],
    );
}

/// B2/T6/b2-T6-12: a deleted folder named as a file of a watched kind.
#[test]
fn b2_t6_12_a_deleted_folder_named_like_a_file() {
    for folder in ["x.ttl", "vocab.json"] {
        let files = [
            ("x.ttl/in.ttl", USES_EX),
            ("vocab.json/v.ttl", USES_EX),
            ("a.ttl", USES_EX),
        ];
        let world = indexed("b2-t6-12", &files);
        replay(world, vec![Event::DeleteFolder(folder), Event::Report]);
    }
}

/// B2/T1/b2-T1-12: an unsaved edit of an open context file, then a request
/// that reads its closed users. (The finding's edit is one space, which
/// moves the key that a rename reads; here the edit changes what the term
/// means, which the analysis of a closed user shows.)
#[test]
fn b2_t1_12_an_unsaved_context_edit_reaches_the_closed_users_when_asked() {
    let user = context_user("d.jsonld");
    let files = [(CONTEXT, context("one")), ("d.jsonld", user)];
    let files: Vec<(&str, &str)> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let world = indexed("b2-t1-12", &files);
    replay(
        world,
        vec![
            open(CONTEXT, &context("one")),
            edit(CONTEXT, &context("two")),
        ],
    );
}

/// Found by this oracle (sequence 74 of its first default run): the index
/// thread parses a closed user while its context file is open with other
/// text, and no edit of the context follows.
#[test]
fn a_user_parsed_off_the_main_loop_follows_the_open_context() {
    let user = context_user("d.jsonld");
    let files = [(CONTEXT, context("one")), ("d.jsonld", user)];
    let files: Vec<(&str, &str)> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let world = started("off-loop", &files);
    replay(
        world,
        vec![
            Event::ReadIndex,
            open(CONTEXT, &context("two")),
            Event::MergeIndex,
        ],
    );
}

/// Review of PR 03, finding 3: a folder is deleted whose prefixes.ttl was
/// open, so that only its buffer was ever read; the folder is made again
/// without it, and a closed file in it reads the prefixes.ttl above.
#[test]
fn a_deleted_folder_forgets_which_prefix_file_served_it() {
    let files = [("prefixes.ttl", ONE), ("sub/prefixes.ttl", NO_EX)];
    let world = indexed("folder-prefix-cache", &files);
    replay(
        world,
        vec![
            open("sub/prefixes.ttl", NO_EX),
            open("sub/q.rq", QUERY),
            Event::Publish,
            Event::DeleteFolder("sub"),
            Event::Report,
            write("sub/b.ttl", USES_EX),
            Event::Report,
        ],
    );
}

/// Found by the random run on Windows (sequence 186 of the default run):
/// a prefixes.ttl is saved, then deleted and written again with other text
/// of the same length, within one tick of the clock. Its modification time
/// and length are those of the save.
#[test]
fn a_prefix_file_rewritten_with_the_stamp_of_its_save_is_read_again() {
    let world = indexed("same-stamp", &[("prefixes.ttl", ONE), ("a.ttl", USES_EX)]);
    replay(
        world,
        vec![
            open("prefixes.ttl", ONE),
            edit("prefixes.ttl", TWO),
            Event::Save("prefixes.ttl"),
            Event::Report,
            Event::Delete("prefixes.ttl"),
            write("prefixes.ttl", ONE),
        ],
    );
}

/// Found by the random run once its clock stood still: a prefixes.ttl is
/// deleted and made again as it was, and a document below is analyzed in
/// between, before the events come.
#[test]
fn a_prefix_file_gone_and_back_as_it_was_reaches_what_was_read_meanwhile() {
    let files = [
        ("prefixes.ttl", ONE),
        ("a.ttl", USES_EX),
        ("sub/prefixes.ttl", TWO),
    ];
    let world = indexed("gone-and-back", &files);
    replay(
        world,
        vec![
            write("prefixes.ttl", TWO),
            Event::Report,
            // An event elsewhere empties the folder cache.
            write("sub/prefixes.ttl", NO_EX),
            Event::Report,
            Event::Delete("prefixes.ttl"),
            open("a.ttl", USES_EX),
            Event::Publish,
            write("prefixes.ttl", TWO),
        ],
    );
}
