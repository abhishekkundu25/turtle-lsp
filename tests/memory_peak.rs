//! The most heap a small file takes while it is read stays in proportion to
//! the file, when its `xml:base`s are long or nested deep: RDF/XML with an
//! `xml:base` on each of many nested elements, and an XML catalog with a
//! long one over many entries.
//!
//! The heap is counted by this test binary's allocator, in bytes, as in
//! `memory_growth.rs`. The file has one test: the count is process-wide.
#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use turtle_lsp::analysis::Analysis;
use turtle_lsp::imports::parse_catalog;

struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

// SAFETY: each method forwards to `System` with the caller's arguments and
// only counts the size it was given. The default `realloc` and
// `alloc_zeroed` call these two.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            PEAK.fetch_max(LIVE.fetch_add(l.size(), Relaxed) + l.size(), Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) };
        LIVE.fetch_sub(l.size(), Relaxed);
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

/// Check that the most `read` holds at once, past what was held before it, is
/// in proportion to `text`. `read` returns how many triples or entries it
/// gave: some, or nothing was measured.
fn bounded(what: &str, text: &str, read: impl FnOnce(&str) -> usize) {
    let before = LIVE.load(Relaxed);
    PEAK.store(before, Relaxed);
    let gave = read(text);
    let peak = PEAK.load(Relaxed) - before;
    eprintln!("{what}: {peak} bytes for {} of text", text.len());
    assert!(gave > 10, "{what}: {gave} read");
    // The budget is 16 bytes of IRIs per byte of text and 1 MiB; the lists
    // that hold them and the rest of the parse take the same again and more.
    let limit = 64 * text.len() + (4 << 20);
    assert!(peak < limit, "{what}: {peak} bytes, over {limit}");
}

#[test]
fn xml_bases_take_memory_in_proportion_to_the_file() {
    let depth = 8_000;
    let nested = format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/" xml:base="http://example.org/"><rdf:Description rdf:about="s">{}{}</rdf:Description></rdf:RDF>"#,
        r#"<ex:p rdf:parseType="Resource" xml:base="aaaaaaaaaaaaaaaaaaa/">"#.repeat(depth),
        "</ex:p>".repeat(depth)
    );
    bounded("nested elements", &nested, |text| {
        let uri = "file:///a.rdf".to_string();
        let a = Analysis::new(uri, text, Arc::default(), false);
        a.parsed.triples.len()
    });
    let entries: String = (0..3_000)
        .map(|i| format!(r#"<uri name="http://example.org/{i}" uri="{i}"/>"#))
        .collect();
    let catalog = format!(
        r#"<catalog xml:base="http://example.org/{}/">{entries}</catalog>"#,
        "a".repeat(130_000)
    );
    bounded("catalog", &catalog, |text| {
        parse_catalog(text, Path::new("/p")).len()
    });
}
