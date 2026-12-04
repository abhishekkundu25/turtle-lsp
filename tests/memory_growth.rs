//! Doing the same work again keeps no memory: parse, build the graph and
//! validate SHACL five times, and the live heap after the fifth run is the
//! heap after the second. (The first run may grow it: the IRI interner keeps
//! each new string, and lazily built tables stay.)
//!
//! The heap is counted by this test binary's allocator, in bytes, so the
//! check does not depend on the platform's allocator or on resident memory.
//! The file has one test: the count is process-wide, and a second test
//! running beside it would change it.
#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicIsize, Ordering};
use turtle_lsp::rdf::graph::Graph;
use turtle_lsp::syntax::{PrefixMap, Syntax, parse};

struct Counting;

static LIVE: AtomicIsize = AtomicIsize::new(0);

// SAFETY: each method forwards to `System` with the caller's arguments and
// only adds the size it was given to a counter.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            LIVE.fetch_add(l.size() as isize, Ordering::Relaxed);
        }
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(l) };
        if !p.is_null() {
            LIVE.fetch_add(l.size() as isize, Ordering::Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) };
        LIVE.fetch_sub(l.size() as isize, Ordering::Relaxed);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, n) };
        if !q.is_null() {
            LIVE.fetch_add(n as isize - l.size() as isize, Ordering::Relaxed);
        }
        q
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

const SHAPES: &str = r#"
@prefix sh: <http://www.w3.org/ns/shacl#> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
@prefix ex: <http://example.org/> .

ex:PersonShape a sh:NodeShape ;
  sh:targetClass ex:Person ;
  sh:property [ sh:path ex:name ; sh:minCount 1 ; sh:maxCount 1 ; sh:datatype xsd:string ] ;
  sh:property [ sh:path ex:email ; sh:pattern "^[^@ ]+@[^@ ]+$" ] ;
  sh:property [ sh:path ex:age ; sh:datatype xsd:integer ; sh:minInclusive 0 ] ;
  sh:property [ sh:path ex:role ; sh:in ( ex:Student ex:Staff ) ] ;
  sh:property [ sh:path ex:memberOf ; sh:minCount 1 ; sh:class ex:Group ;
                sh:node ex:GroupShape ] ;
  sh:property [ sh:path ( ex:knows ex:name ) ; sh:minCount 1 ] .

ex:GroupShape a sh:NodeShape ;
  sh:property [ sh:path ex:label ; sh:minCount 1 ; sh:uniqueLang true ] .
"#;

/// People in groups, one in ten with a violation of some kind.
fn data(people: usize) -> String {
    let mut out = String::from(
        "@prefix ex: <http://example.org/> .\n@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .\n",
    );
    for g in 0..people / 50 + 1 {
        let label = if g % 7 == 3 {
            ""
        } else {
            "ex:label \"Group\"@en ; "
        };
        writeln!(out, "ex:g{g} a ex:Group ; {label}ex:size {g} .").unwrap();
    }
    for i in 0..people {
        let email = if i % 10 == 1 {
            "not an email"
        } else {
            "p@example.org"
        };
        let age = if i % 10 == 2 { "-1" } else { "30" };
        let role = if i % 10 == 3 {
            "ex:Visitor"
        } else {
            "ex:Student"
        };
        let name = if i % 10 == 4 {
            String::new()
        } else {
            format!("ex:name \"Person {i}\" ; ")
        };
        writeln!(
            out,
            "ex:p{i} a ex:Person ; {name}ex:email \"{email}\" ; ex:age {age} ; ex:role {role} ; \
             ex:memberOf ex:g{} ; ex:knows ex:p{} .",
            i / 50,
            (i + 1) % people
        )
        .unwrap();
    }
    out
}

/// One run of the work an integrator repeats: parse the shapes and the data,
/// build the graph, validate every focus node, then validate a few of them.
/// Returns the number of results, so the run cannot be optimised away.
fn run(shapes: &str, data: &str) -> usize {
    let s = parse(shapes, &PrefixMap::default(), Syntax::Turtle);
    let d = parse(data, &PrefixMap::default(), Syntax::Turtle);
    assert!(
        s.errors.is_empty() && d.errors.is_empty(),
        "the test's Turtle parses"
    );
    let g = Graph::new(&[&s.triples, &d.triples]);
    let all = turtle_lsp::shacl::validate_report(
        &g,
        &|| false,
        None,
        turtle_lsp::jsonld::json::valid,
        turtle_lsp::clock::elapsed,
    )
    .expect("not cancelled");
    let mut some: Vec<_> = all.results.iter().map(|r| r.focus).take(20).collect();
    some.sort_unstable();
    some.dedup();
    let few = turtle_lsp::shacl::validate_report(
        &g,
        &|| false,
        Some(&some),
        turtle_lsp::jsonld::json::valid,
        turtle_lsp::clock::elapsed,
    )
    .expect("not cancelled");
    all.results.len() + few.results.len()
}

const RUNS: usize = 5;

#[test]
fn repeating_parse_graph_and_validation_keeps_no_memory() {
    let data = data(2_000);
    // Sized before the first run, so the test's own lists never grow.
    let mut live = Vec::with_capacity(RUNS);
    let mut results = Vec::with_capacity(RUNS);
    for _ in 0..RUNS {
        results.push(run(SHAPES, &data));
        live.push(LIVE.load(Ordering::Relaxed));
    }
    assert!(results[0] > 0, "the data has violations to report");
    assert!(
        results.iter().all(|&n| n == results[0]),
        "every run reports the same: {results:?}"
    );
    let grown = live[RUNS - 1] - live[1];
    assert!(grown <= 0, "runs 2 to {RUNS} kept {grown} bytes: {live:?}");
}
