//! The reader's wall-clock test: a large OWL/XML document is scanned, read
//! and mapped within its budget. Run it (`timing_*`) alone
//! (`--test-threads=1`) in release mode. The large document is the
//! Functional `large` shape written as OWL/XML by the test-only printer.
//!
//! Reading under a long base or a long prefix IRI, and reading many
//! prefixes, are checked by the work they count ([`work`]), not by the
//! clock, so those tests run with the others.
//!
//! `owx_real_files` reads the OWL/XML that ROBOT writes from the Functional
//! corpus (`test/corpus-ofn/robot-owx/`, opt-in with `OWX_REAL=1`) and
//! prints the same numbers for each file.

use super::source::OwlXml;
use super::{CODE, printer, reader};
use crate::rdfxml::xml::{Event, Prolog, Scanner};
use crate::syntax::{IRI_BYTES_PER_BYTE, MIN_IRI_BYTES, Parsed, SyntaxError};
use std::time::{Duration, Instant};

/// The time of each stage of one reading of `text`: the scanner alone,
/// then the reader (which scans as it reads) and the mapping, which are
/// what [`super::parse`] does.
struct Stages {
    scan: Duration,
    read: Duration,
    map: Duration,
    nodes: usize,
    parsed: Parsed,
}

impl Stages {
    fn of(text: &str) -> Stages {
        let start = Instant::now();
        let prolog = Prolog::read(text);
        let mut s = Scanner::new(text, &prolog);
        while !matches!(s.next(), Event::Eof) {}
        let (xml_errors, _) = s.finish();
        let scan = start.elapsed();
        assert!(xml_errors.is_empty(), "{:?}", xml_errors.first());
        let start = Instant::now();
        let (doc, terms) = reader::read(text, None);
        let read = start.elapsed();
        let nodes = doc.nodes.len();
        let start = Instant::now();
        let parsed = crate::ofn::rdf::map_with(&OwlXml::new(text, &terms), doc, None);
        let map = start.elapsed();
        Stages {
            scan,
            read,
            map,
            nodes,
            parsed,
        }
    }

    /// What the budget counts: the reader and the mapping.
    fn total(&self) -> Duration {
        self.read + self.map
    }

    fn show(&self, name: &str, bytes: usize) {
        eprintln!(
            "{name}: {bytes} bytes, {} nodes, {} triples, {} references; scanned alone in {:?}, read (scan included) in {:?}, mapped in {:?}, read and mapped in {:?}",
            self.nodes,
            self.parsed.triples.len(),
            self.parsed.refs.len(),
            self.scan,
            self.read,
            self.map,
            self.total()
        );
    }
}

/// A generated OWL/XML document of 32 MiB, the size of `hp-edit.owl`, in
/// the shape of the Functional `large`, is scanned, read and mapped with no
/// error within [`LARGE_BUDGET`].
#[test]
fn timing_a_large_owl_xml_document_reads_within_budget() {
    let text = large(32 << 20);
    let s = Stages::of(&text);
    s.show("generated", text.len());
    assert!(
        s.parsed.errors.is_empty(),
        "{:?}",
        &s.parsed.errors[..s.parsed.errors.len().min(3)]
    );
    // One statement per item and the header's: every item was mapped. The
    // printer writes each item on a line of its own, between the root's
    // start and end tags.
    let items = text.matches("\n<").count() - 2;
    assert_eq!(s.parsed.statements.len(), items + 1);
    assert!(
        s.total() < LARGE_BUDGET,
        "{:?} over {LARGE_BUDGET:?}",
        s.total()
    );
}

/// One `xml:lang` on the root, `1000·s` characters long, inherited by
/// `1000·s` literals (s = 4, then 8): the mapping takes the tag once, not
/// once per literal, so twice the input allocates at most 2.05 times the
/// bytes ([`work`]).
#[test]
fn literals_under_a_long_inherited_xml_lang_map_in_linear_work() {
    let make = |s: usize| {
        let tag = format!("en-x{}", "-aaaaaaaa".repeat(1000 * s / 9));
        let items: String = (0..1000 * s)
            .map(|k| format!("<AnnotationAssertion><AnnotationProperty abbreviatedIRI=\"rdfs:label\"/><IRI>c{k}</IRI><Literal>v{k}</Literal></AnnotationAssertion>\n"))
            .collect();
        format!(
            "{OPEN} xml:lang=\"{tag}\" xml:base=\"http://example.org/\">\n<Prefix name=\"rdfs\" IRI=\"http://www.w3.org/2000/01/rdf-schema#\"/>\n{items}{CLOSE}"
        )
    };
    let p = super::parse(&make(1), None);
    assert!(
        p.errors.is_empty(),
        "{:?}",
        &p.errors[..p.errors.len().min(3)]
    );
    assert!(
        p.triples
            .iter()
            .any(|t| matches!(&t.o, crate::syntax::Node::Literal { lang: Some(_), .. })),
        "the literals take the root's language"
    );
    work::doubles_within(
        "inherited xml:lang: bytes",
        4,
        2.05,
        |w| w.bytes,
        |s| {
            let text = make(s);
            drop(super::parse(&text, None));
            work::counted(|| drop(super::parse(&text, None))).1
        },
    );
}

/// The three shapes the mapper once took superlinear time on (the
/// annotation of a pairwise axiom with a long IRI, one huge item before
/// many small ones, and a long inherited `xml:lang`) allocate in
/// proportion to the text: twice the input, at most 2.2 times the bytes
/// ([`work`]), whatever the machine. A first parse, not counted, interns
/// the IRIs.
#[test]
fn the_mapper_s_hard_shapes_allocate_in_proportion_to_the_text() {
    const HEAD: &str = "Prefix(:=<http://example.org/o#>)\nOntology(<http://example.org/o>\n";
    let pairwise = |n: usize| {
        let operands: String = (0..n).map(|i| format!(" :i{i}")).collect();
        let iri = format!("http://x/{}", "a".repeat(16 * n));
        format!("{HEAD}SameIndividual(Annotation(rdfs:seeAlso <{iri}>){operands})\n)")
    };
    let huge = |n: usize| {
        let annotations: String = (0..n)
            .map(|i| format!("Annotation(rdfs:label \"{i}\")"))
            .collect();
        let small: String = (0..n).map(|i| format!("SubClassOf(:C{i} :D)\n")).collect();
        format!("{HEAD}SubClassOf({annotations} :A :B)\n{small})")
    };
    let lang = |s: usize| {
        let tag = format!("en-x{}", "-aaaaaaaa".repeat(1000 * s / 9));
        let items: String = (0..1000 * s)
            .map(|k| format!("<AnnotationAssertion><AnnotationProperty abbreviatedIRI=\"rdfs:label\"/><IRI>c{k}</IRI><Literal>v{k}</Literal></AnnotationAssertion>\n"))
            .collect();
        format!(
            "{OPEN} xml:lang=\"{tag}\" xml:base=\"http://example.org/\">\n<Prefix name=\"rdfs\" IRI=\"http://www.w3.org/2000/01/rdf-schema#\"/>\n{items}{CLOSE}"
        )
    };
    let ofn = |t: &str| drop(crate::ofn::parse(t, None));
    let owx = |t: &str| drop(super::parse(t, None));
    type Shape<'f> = (
        &'f str,
        &'f dyn Fn(usize) -> String,
        &'f dyn Fn(&str),
        usize,
    );
    let shapes: [Shape; 3] = [
        ("pairwise annotation", &pairwise, &ofn, 4_000),
        ("a huge item, then small ones", &huge, &ofn, 8_000),
        ("inherited xml:lang", &lang, &owx, 4),
    ];
    for (what, make, parse, n) in shapes {
        let bytes = |n: usize| {
            let text = make(n);
            parse(&text);
            work::counted(|| parse(&text)).1.bytes
        };
        let (small, big) = (bytes(n), bytes(2 * n));
        eprintln!("{what}: {small} bytes at {n}, {big} at {}", 2 * n);
        assert!(
            big as f64 <= 2.2 * small as f64,
            "{what}: {big} bytes at {}, {small} at {n}",
            2 * n
        );
    }
}

/// The budget of [`timing_a_large_owl_xml_document_reads_within_budget`],
/// the reader and the mapping together. Measured on 2026-11-23, release
/// build with the shipped profile (fat LTO), on an Apple M6 (12 cores),
/// each run alone (`--exact --test-threads=1`) at load average 3.3 (other
/// worktrees building before and after: provisional until a quiet run).
/// Five runs, best and spread, for 33,676,779 bytes (658,106 nodes,
/// 302,013 triples): the scanner alone 48.4 ms (48.4 to 49.3), the reader,
/// which scans as it reads, 82.4 ms (82.4 to 84.4), the mapping 26.6 ms
/// (26.6 to 26.9), the total 109.1 ms (109.1 to 111.1). The printer writes
/// every IRI in full, so the document holds 111 bytes per triple, against
/// 43 in the Functional `large`. The reader limits the total (three
/// quarters of the samples of a profile of 30 readings), and the XML
/// scanner limits the reader (57% of its samples: the name and markup
/// loop, namespace resolution, the attribute vectors it allocates and
/// frees); the IRI checks take about a tenth. `hp-edit.owl` as ROBOT writes
/// it in OWL/XML (52.6 MB, 438,110 triples): read in 133 ms and mapped in
/// 34 ms. The budget is ten times the total.
const LARGE_BUDGET: Duration = Duration::from_millis(1100);

/// The Functional `large` of `src/ofn/tests.rs` with `n` classes: labels,
/// definitions, cross-references, annotated assertions, subclass axioms
/// and, for one class in four, an equivalence with a class expression.
fn functional(n: u32) -> String {
    let mut out = String::from(
        "Prefix(:=<http://purl.obolibrary.org/obo/hp.owl#>)\nPrefix(dc:=<http://purl.org/dc/elements/1.1/>)\nPrefix(obo:=<http://purl.obolibrary.org/obo/>)\nPrefix(owl:=<http://www.w3.org/2002/07/owl#>)\nPrefix(rdf:=<http://www.w3.org/1999/02/22-rdf-syntax-ns#>)\nPrefix(xml:=<http://www.w3.org/XML/1998/namespace>)\nPrefix(xsd:=<http://www.w3.org/2001/XMLSchema#>)\nPrefix(rdfs:=<http://www.w3.org/2000/01/rdf-schema#>)\nPrefix(oboInOwl:=<http://www.geneontology.org/formats/oboInOwl#>)\n\n\nOntology(<http://purl.obolibrary.org/obo/hp.owl>\nImport(<http://purl.obolibrary.org/obo/hp/imports/pato_import.owl>)\nAnnotation(dc:title \"Human Phenotype Ontology\")\n\n",
    );
    for i in 0..n {
        let c = format!("obo:HP_{i:07}");
        let p = format!("obo:HP_{:07}", i / 2);
        out.push_str(&format!(
            "# Class: {c} (Abnormality number {i})\n\n\
             AnnotationAssertion(Annotation(oboInOwl:hasDbXref \"PMID:{i}\") Annotation(oboInOwl:hasDbXref \"HPO:probinson\") obo:IAO_0000115 {c} \"An abnormality of a structure, number {i}, with a \\\"quoted\\\" word.\")\n\
             AnnotationAssertion(oboInOwl:created_by {c} \"doe\"^^xsd:string)\n\
             AnnotationAssertion(oboInOwl:creation_date {c} \"2009-01-01T00:00:00Z\"^^xsd:dateTime)\n\
             AnnotationAssertion(oboInOwl:hasExactSynonym {c} \"Abnormality {i}\"@en)\n\
             AnnotationAssertion(rdfs:label {c} \"Abnormality number {i}\"@en)\n\
             SubClassOf({c} {p})\n"
        ));
        if i.is_multiple_of(4) {
            out.push_str(&format!(
                "EquivalentClasses({c} ObjectIntersectionOf(obo:PATO_0000001 ObjectSomeValuesFrom(obo:RO_0000052 {p}) ObjectSomeValuesFrom(obo:RO_0002573 obo:PATO_0000460)))\n"
            ));
        }
        out.push_str(&format!("Declaration(Class({c}))\n\n"));
    }
    out.push_str(")\n");
    out
}

/// [`functional`] with `n` classes, written as OWL/XML.
fn printed(n: u32) -> String {
    let text = functional(n);
    printer::print(&text, &crate::ofn::tree(&text))
}

/// An OWL/XML document of at least `bytes` bytes: [`functional`] with as
/// many classes as it takes, printed.
fn large(bytes: usize) -> String {
    let (empty, sample) = (printed(0).len(), printed(1000).len());
    let per_class = (sample - empty) / 1000;
    let mut n = ((bytes - empty) / per_class) as u32;
    loop {
        let text = printed(n);
        if text.len() >= bytes {
            return text;
        }
        n += n / 100 + 1;
    }
}

/// The start of a document with an ontology IRI, open inside the root's
/// start tag for more attributes, and its end.
const OPEN: &str = "<?xml version=\"1.0\"?>\n<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\" ontologyIRI=\"http://example.org/o\"";
const CLOSE: &str = "</Ontology>\n";

/// The work counted on this thread while [`work::counted`] runs: the lib
/// test binary's allocator, which counts allocations, the key of the
/// reader's prefix map, which counts its hashes and comparisons, and the
/// reader's bases, which count the bytes read through them. The counts of
/// allocations are every module's tests' to use: they are the same on every
/// machine.
#[allow(unsafe_code)]
pub(crate) mod work {
    use super::super::reader::Str;
    use std::alloc::{GlobalAlloc, Layout};
    use std::cell::Cell;
    use std::hash::{Hash, Hasher};

    /// What one reading did.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub(crate) struct Work {
        /// Calls to allocate or reallocate.
        pub allocations: u64,
        /// Bytes allocated, and those a reallocation added.
        pub bytes: u64,
        /// Prefix names hashed: a lookup, an insertion, or a move when the
        /// map grows.
        pub hashes: u64,
        /// Prefix names compared.
        pub comparisons: u64,
        /// Bytes of bases read, resolved or as written ([`base_read`]).
        pub base_bytes: u64,
        /// Units of work a test-only hook in product code counts where
        /// nothing allocates ([`unit`]): names compared, bytes hashed, map
        /// capacity cleared.
        pub units: u64,
    }

    thread_local! {
        /// Counting is on for this thread. A constant with no destructor, so
        /// the allocator reads it without allocating.
        static ON: Cell<bool> = const { Cell::new(false) };
        static WORK: Cell<Work> = const {
            Cell::new(Work { allocations: 0, bytes: 0, hashes: 0, comparisons: 0, base_bytes: 0, units: 0 })
        };
    }

    fn add(f: impl FnOnce(&mut Work)) {
        if ON.try_with(Cell::get).unwrap_or(false) {
            let mut w = WORK.get();
            f(&mut w);
            WORK.set(w);
        }
    }

    /// `f`'s result and the work it did on this thread.
    pub(crate) fn counted<T>(f: impl FnOnce() -> T) -> (T, Work) {
        WORK.set(Work::default());
        ON.set(true);
        let out = f();
        ON.set(false);
        (out, WORK.get())
    }

    /// `n` units of work done on this thread, counted while [`counted`]
    /// runs: the hook product code calls under `#[cfg(test)]` where the work
    /// it bounds allocates nothing.
    pub(crate) fn unit(n: usize) {
        add(|w| w.units += n as u64);
    }

    /// `run(n)` and `run(2 * n)` do work in proportion by `measure` (bytes
    /// allocated, or units): the larger at most `max` times the smaller,
    /// whatever the machine and its load. Returns the work of each.
    #[track_caller]
    pub(crate) fn doubles_within(
        what: &str,
        n: usize,
        max: f64,
        measure: impl Fn(&Work) -> u64,
        run: impl Fn(usize) -> Work,
    ) -> [Work; 2] {
        let [small, big] = [run(n), run(2 * n)];
        let (s, b) = (measure(&small), measure(&big));
        eprintln!(
            "{what}: {s} at {n}, {b} at {}, x{:.3}",
            2 * n,
            b as f64 / s as f64
        );
        assert!(
            b as f64 <= s as f64 * max,
            "{what}: {b} at {}, {s} at {n}: more than {max} times",
            2 * n
        );
        [small, big]
    }

    /// `run(n)` and `run(2 * n)` allocate in proportion: the larger at most
    /// 2.2 times the bytes of the smaller. Returns the work of each.
    #[track_caller]
    pub(crate) fn doubles(what: &str, n: usize, run: impl Fn(usize) -> Work) -> [Work; 2] {
        let [small, big] = [run(n), run(2 * n)];
        eprintln!("{what}: {small:?} at {n}, {big:?} at {}", 2 * n);
        assert!(
            big.bytes as f64 <= small.bytes as f64 * 2.2,
            "{what}: {} bytes at {}, {} at {n}",
            big.bytes,
            2 * n,
            small.bytes
        );
        [small, big]
    }

    /// The server's allocator (mimalloc, as `main.rs` sets it), counting on
    /// the threads that count. The lib tests then time what the server
    /// runs: with the system allocator a parse that allocates more is slower
    /// still, by an amount that depends on the platform (JSON-LD makes 5.5x
    /// the allocations of Turtle on the same data).
    struct Counting;

    const ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

    #[global_allocator]
    static ALLOCATOR: Counting = Counting;

    // SAFETY: every call goes to mimalloc with its arguments unchanged.
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            add(|w| (w.allocations, w.bytes) = (w.allocations + 1, w.bytes + layout.size() as u64));
            unsafe { ALLOC.alloc(layout) }
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            add(|w| (w.allocations, w.bytes) = (w.allocations + 1, w.bytes + layout.size() as u64));
            unsafe { ALLOC.alloc_zeroed(layout) }
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            unsafe { ALLOC.dealloc(ptr, layout) }
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            let grown = new_size.saturating_sub(layout.size()) as u64;
            add(|w| (w.allocations, w.bytes) = (w.allocations + 1, w.bytes + grown));
            unsafe { ALLOC.realloc(ptr, layout, new_size) }
        }
    }

    /// A prefix name, the key of the reader's prefix map, whose hashes and
    /// comparisons count.
    #[repr(transparent)]
    pub(in crate::owx) struct PrefixKey(str);

    pub(in crate::owx) fn prefix_key(s: &str) -> &PrefixKey {
        // SAFETY: `PrefixKey` is a transparent `str`.
        unsafe { &*(s as *const str as *const PrefixKey) }
    }

    impl From<&PrefixKey> for Box<PrefixKey> {
        fn from(key: &PrefixKey) -> Box<PrefixKey> {
            let s: Box<str> = key.0.into();
            // SAFETY: `PrefixKey` is a transparent `str`.
            unsafe { Box::from_raw(Box::into_raw(s) as *mut PrefixKey) }
        }
    }

    impl Hash for PrefixKey {
        fn hash<H: Hasher>(&self, state: &mut H) {
            add(|w| w.hashes += 1);
            self.0.hash(state);
        }
    }

    impl PartialEq for PrefixKey {
        fn eq(&self, other: &PrefixKey) -> bool {
            add(|w| w.comparisons += 1);
            self.0 == other.0
        }
    }

    impl Eq for PrefixKey {}

    /// A base of the reader's `Terms::bases`, or an `xml:base` as written,
    /// whose reads count their bytes.
    #[derive(Clone, Copy, Debug)]
    pub(in crate::owx) struct BaseStr(Str);

    impl BaseStr {
        /// Its length in bytes, not read.
        pub(in crate::owx) fn len(self) -> usize {
            self.0.len()
        }
    }

    pub(in crate::owx) fn base_str(s: Str) -> BaseStr {
        BaseStr(s)
    }

    /// Where base `b` is, to read it: its bytes count.
    pub(in crate::owx) fn base_read(b: BaseStr) -> Str {
        add(|w| w.base_bytes += b.len() as u64);
        b.0
    }
}

/// The work of reading `text` on this thread, and the reading's errors,
/// each `owx-syntax`. A first reading, not counted, interns the IRIs, so
/// that the counted one does not depend on what other threads interned.
fn work_of(text: &str) -> (work::Work, Vec<SyntaxError>) {
    drop(reader::read(text, None));
    let ((doc, terms), work) = work::counted(|| reader::read(text, None));
    drop(terms);
    assert!(
        doc.errors.iter().all(|e| e.code == CODE),
        "{:?}",
        doc.errors.iter().find(|e| e.code != CODE)
    );
    (work, doc.errors)
}

/// One counted reading ([`work_of`]) of a text of `bytes` bytes and `items`
/// items.
struct Counted {
    bytes: usize,
    items: usize,
    work: work::Work,
    errors: Vec<SyntaxError>,
}

impl Counted {
    /// Each count of [`work::Work`], per item.
    fn per_item(&self) -> [(&'static str, f64); 5] {
        let w = self.work;
        [
            ("allocations", w.allocations),
            ("bytes", w.bytes),
            ("hashes", w.hashes),
            ("comparisons", w.comparisons),
            ("base bytes", w.base_bytes),
        ]
        .map(|(name, c)| (name, c as f64 / self.items as f64))
    }
}

/// `make(1)` and `make(4)` read and counted, with `want` errors each (by
/// the number of items `make` gives).
#[track_caller]
fn counted_1x_4x(
    what: &str,
    make: impl Fn(usize) -> (String, usize),
    want: impl Fn(usize) -> usize,
) -> [Counted; 2] {
    let [small, big] = [1, 4].map(|s| {
        let (text, items) = make(s);
        let (work, errors) = work_of(&text);
        Counted {
            bytes: text.len(),
            items,
            work,
            errors,
        }
    });
    assert_eq!(
        (small.errors.len(), big.errors.len()),
        (want(small.items), want(big.items)),
        "{what}"
    );
    eprintln!(
        "{what}: {} items {:?} at 1x, {} items {:?} at 4x",
        small.items, small.work, big.items, big.work
    );
    [small, big]
}

/// `make(1)` and `make(4)` read in linear work, with `want` errors each (by
/// the number of items `make` gives): per item, the larger makes as many
/// allocations of as many bytes, hashes and compares as many prefix names,
/// and reads as many bytes of bases, as the smaller, within 1%. Returns the
/// work of each. This holds on any machine, unlike a bar on the clock; it
/// misses superlinear work that neither allocates nor goes through the
/// prefix map or a base.
#[track_caller]
fn linear_work(
    what: &str,
    make: impl Fn(usize) -> (String, usize),
    want: impl Fn(usize) -> usize,
) -> (work::Work, work::Work) {
    let [small, big] = counted_1x_4x(what, make, want);
    for ((name, s), (_, b)) in small.per_item().into_iter().zip(big.per_item()) {
        assert!(
            (b - s).abs() <= s * 0.01,
            "{what}: {b} {name} per item at 4x, {s} at 1x"
        );
    }
    (small.work, big.work)
}

/// Relative IRIs under a base of 40,000 bytes are read in linear work,
/// valid or not: 2,000 distinct relative IRIs, then four times both
/// ([`linear_work`]). The reader keeps each reference and the base's place,
/// and reads the base once, for its shape; one that resolved or copied the
/// base per IRI would allocate, and read, four times the bytes per item at
/// 4x. The mapping, which resolves them, stops at its IRI budget.
#[test]
fn relative_iris_under_a_long_base_read_in_linear_work() {
    for bad in ["", "\u{FFF0}"] {
        let base = |s: usize| format!("http://example.org/{}/", "a".repeat(40_000 * s));
        let make = |s: usize| {
            let items: String = (0..2_000 * s)
                .map(|k| format!("<Declaration><Class IRI=\"c{k}{bad}\"/></Declaration>\n"))
                .collect();
            (
                format!("{OPEN} xml:base=\"{}\">\n{items}{CLOSE}", base(s)),
                2_000 * s,
            )
        };
        let want = |n| if bad.is_empty() { 0 } else { n };
        let (small, _) = linear_work(&format!("base, {bad:?}"), make, want);
        // The base was read through its counted place: no reading went
        // around it.
        assert!(
            small.base_bytes >= base(1).len() as u64,
            "{bad:?}: {small:?}"
        );
    }
}

/// Relative IRIs that OWL API reads otherwise, under an `xml:base` of
/// 40,000 bytes whose path does not end in `/`, each get their warning in
/// linear work: 2,000 distinct ones, then four times both. A warning that
/// names the IRIs reads the base, resolved and as written, and copies it
/// twice; past a budget of the reader's size, a warning names none. The budget is 16 bytes per byte of
/// text and 1 MiB more, so the larger text names fewer IRIs per item: per
/// item, it does at most the work of the smaller (1% more). Without the
/// budget, every warning would name its IRIs, at four times the bytes per
/// item at 4x.
#[test]
fn relative_iris_owl_api_reads_otherwise_warn_in_linear_work() {
    let make = |s: usize| {
        let base = format!("http://example.org/{}", "a".repeat(40_000 * s));
        let items: String = (0..2_000 * s)
            .map(|k| format!("<Declaration><Class IRI=\"c{k}\"/></Declaration>\n"))
            .collect();
        (
            format!("{OPEN} xml:base=\"{base}\">\n{items}{CLOSE}"),
            2_000 * s,
        )
    };
    let what = "warnings under a long base";
    let [small, big] = counted_1x_4x(what, make, |n| n);
    for ((name, s), (_, b)) in small.per_item().into_iter().zip(big.per_item()) {
        assert!(
            b <= s * 1.01,
            "{what}: {b} {name} per item at 4x, {s} at 1x"
        );
    }
    // Absolute IRIs whose dot segments are removed: one warning each, in
    // linear work.
    let dotted = |s: usize| {
        let items: String = (0..2_000 * s)
            .map(|k| {
                format!(
                    "<Declaration><Class IRI=\"http://example.org/a/./b/../c{k}\"/></Declaration>\n"
                )
            })
            .collect();
        // A base in scope, read once for its shape, as long per item.
        let base = format!("http://example.org/{}/", "a".repeat(40_000 * s));
        (
            format!("{OPEN} xml:base=\"{base}\">\n{items}{CLOSE}"),
            2_000 * s,
        )
    };
    linear_work("absolute IRIs with dot segments", dotted, |n| n);
    for c in [&small, &big] {
        // The budget named some warnings' IRIs, not all.
        let named = c
            .errors
            .iter()
            .filter(|e| e.message.contains("OWL API reads <"))
            .count();
        assert!((1..c.items).contains(&named), "{what}: {named} named");
        // The bases read: the one in scope, once for its shape, then the
        // warnings', resolved and as written, within their budget.
        let budget = c.bytes * IRI_BYTES_PER_BYTE + MIN_IRI_BYTES;
        assert!(
            c.work.base_bytes <= (budget + c.bytes) as u64,
            "{what}: {:?}, budget {budget}",
            c.work
        );
    }
}

/// Abbreviated IRIs under a prefix IRI of 40,000 bytes are checked in
/// linear work, valid or not: 2,000 distinct abbreviated IRIs, then four
/// times both, each looked up once ([`linear_work`]). A check that copied the
/// prefix IRI per use would allocate four times the bytes per item at 4x.
/// The mapping, which expands them, stops at its IRI budget.
#[test]
fn abbreviated_iris_with_a_long_prefix_iri_read_in_linear_work() {
    for bad in ["", "\u{FFF0}"] {
        let make = |s: usize| {
            let ns = format!("http://example.org/{}/", "a".repeat(40_000 * s));
            let items: String = (0..2_000 * s)
                .map(|k| {
                    format!("<Declaration><Class abbreviatedIRI=\"ex:c{k}{bad}\"/></Declaration>\n")
                })
                .collect();
            (
                format!("{OPEN}>\n<Prefix name=\"ex\" IRI=\"{ns}\"/>\n{items}{CLOSE}"),
                2_000 * s,
            )
        };
        let want = |n| if bad.is_empty() { 0 } else { n };
        let (small, _) = linear_work(&format!("prefix IRI, {bad:?}"), make, want);
        // Every use compared its prefix name: no lookup went around the map.
        assert!(small.comparisons >= 2_000, "{bad:?}: {small:?}");
    }
}

/// 2,000 `Prefix` elements and ten uses of each are read in linear work:
/// then four times that ([`linear_work`]). Each use is looked up in the
/// prefix map with one comparison or so; a lookup that scanned the prefixes
/// would compare four times as many names per item at 4x. Real files
/// declare tens of prefixes.
#[test]
fn many_prefix_declarations_read_in_linear_work() {
    let make = |s: usize| {
        let n = 2_000 * s;
        let prefixes: String = (0..n)
            .map(|k| format!("<Prefix name=\"p{k}\" IRI=\"http://example.org/{k}/\"/>\n"))
            .collect();
        let items: String = (0..n)
            .flat_map(|k| (0..10).map(move |c| (k, c)))
            .map(|(k, c)| {
                format!("<Declaration><Class abbreviatedIRI=\"p{k}:c{c}\"/></Declaration>\n")
            })
            .collect();
        (format!("{OPEN}>\n{prefixes}{items}{CLOSE}"), n)
    };
    let (small, _) = linear_work("prefixes", make, |_| 0);
    // Every use compared its prefix name, and few compared more than one.
    let uses = 10 * 2_000;
    assert!((uses..uses * 2).contains(&small.comparisons), "{small:?}");
}

/// The OWL/XML files under `test/corpus-ofn/robot-owx/`, which ROBOT
/// writes from the Functional corpus (`tools/corpus/fetch-ofn.sh`, then
/// ROBOT's `convert` to `owx`), read and mapped with no error: their size,
/// nodes, triples and references, and the time of each stage, five times.
/// Opt-in with `OWX_REAL=1`.
#[test]
fn owx_real_files() {
    if std::env::var("OWX_REAL").as_deref() != Ok("1") {
        eprintln!("skipped: set OWX_REAL=1 (after ROBOT converted test/corpus-ofn/ to OWL/XML)");
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("test/corpus-ofn/robot-owx");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file())
        .collect();
    files.sort();
    assert!(!files.is_empty(), "{}: no file", dir.display());
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        for _ in 0..5 {
            let s = Stages::of(&text);
            assert!(
                s.parsed.errors.is_empty(),
                "{name}: {} errors: {:?}",
                s.parsed.errors.len(),
                &s.parsed.errors[..s.parsed.errors.len().min(5)]
            );
            s.show(&name, text.len());
        }
    }
}

/// Completion asks [`super::expected::declarable`] at almost every
/// keystroke in an `abbreviatedIRI` whose well-known prefix the document
/// does not declare. When the reader declared every `<Prefix>` element of
/// the document, the names are those of the parse, and the document is not
/// read again: the 4 MiB document takes no more work than the 1 MiB one.
/// So too after a DOCTYPE whose entities are IRIs, as Protégé and OWL API
/// write it: no entity holds markup, so none holds a `<Prefix>`.
#[test]
fn declarable_reads_the_parse_when_every_prefix_element_is_declared() {
    let doctype = "<!DOCTYPE Ontology [\n    <!ENTITY xsd \"http://www.w3.org/2001/XMLSchema#\" >\n    <!ENTITY obo \"http://purl.obolibrary.org/obo/\" >\n]>\n";
    for prolog in ["", doctype] {
        let [small, big] = [1, 4].map(|s| {
            let text = large(s << 20);
            let start = text.find("<Ontology").unwrap();
            let end = start + text[start..].find('>').unwrap() + 1;
            // The IRI through its entity, where the DOCTYPE declares it.
            let obo = if prolog.is_empty() {
                "http://purl.obolibrary.org/obo/"
            } else {
                "&obo;"
            };
            let text = format!(
                "{}{prolog}{}\n<Prefix name=\"\" IRI=\"http://example.org/o#\"/>\n<Prefix name=\"obo\" IRI=\"{obo}\"/>{}",
                &text[..start],
                &text[start..end],
                &text[end..]
            );
            let (start, end) = (start + prolog.len(), end + prolog.len());
            let parsed = super::parse(&text, None);
            let declared: Vec<String> = parsed.prefixes.iter().map(|p| p.name.clone()).collect();
            assert_eq!(declared, ["", "obo"], "{prolog:?}: {:?}", parsed.errors.first());
            let root = crate::syntax::Span::new(start as u32, end as u32);
            let (named, work) =
                work::counted(|| super::expected::declarable(&text, &parsed, root));
            assert_eq!(named, Some(declared));
            work
        });
        assert_eq!(
            (big.allocations, big.bytes),
            (small.allocations, small.bytes),
            "{prolog:?}: {small:?} at 1 MiB, {big:?} at 4 MiB"
        );
    }
}
