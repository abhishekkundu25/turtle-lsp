# 18: Issue #217: measure the JSON-LD keystroke on x86, and name what limits it

**What to build:** spec decision 18, the first step of decision D8. This
ticket fixes nothing and so has no red test: it produces the numbers that
decide whether tickets 19 and 20 are built, and the counting harness
ticket 19's red test uses.

Issue #217: `docs/specs/jsonld.md` (~:150-154) sets 10 ms for a keystroke
in a 30,000-line JSON-LD document. On the GitHub x86 runners it took
17-24 ms; `tests/jsonld_budget.rs` checks relative budgets only (JSON-LD
open at most 3x Turtle's; a keystroke at most 1.5x a JSON-LD open and 2x a
Turtle open; ~:190-203), and `bench/perf.mjs` only prints the 10 ms
(~:1612-1615). PR #219 (merged) put mimalloc under the lib tests;
`tests/jsonld_budget.rs` already had it (~:32-34). The audit counted
99,250 allocations for the JSON-LD parse against 18,092 for Turtle.

1. **x86 after #219.** From CI runs of `main` (the test prints its
   medians): the keystroke and open medians on the Linux x86 and Windows
   x86 runners, at least 5 runs each, with the spread. From one x86
   machine or runner, `node bench/perf.mjs --only jsonld` (row `jsonld-keystroke`), 5
   runs.
2. **The limiter.** A per-stage split of one parse of the bench document
   (`bench/jsonld-people.tpl`, 1,500 people): time and allocation count
   for the JSON reader, expansion, RDF conversion, the source index, and
   then `Knowledge::set` and diagnostics for the keystroke. The
   allocation counts use the counter of ticket 01 and are the same on
   every machine; the times are taken on x86.
3. **The record.** The tickets README gets the table (run count, spread,
   machine), the sentence that names the limiter, and the gate result
   below.

**The gate (decision D8(a)):**
- x86 keystroke median at or under 10 ms: tickets 19 and 20 close
  unbuilt; the close-out states in `docs/specs/jsonld.md` what the 10 ms
  was measured on.
- over 10 ms, and the JSON reader's strings are a real part of it:
  ticket 19 is built, then measured the same way.
- over 10 ms, and the JSON reader's strings are not a real part of it
  (the table names another limiter): ticket 19 closes unbuilt, the
  limiter the table names is recorded as a follow-up with its numbers,
  and decision D8(a) decides ticket 20.
- over 10 ms after ticket 19: decision D8(a) applies to ticket 20.

**Blocked by:** 01 (the counter). **Status:** todo. **Size:** tests and
numbers only (about 60 lines of test code).

Files: **`src/jsonld/mod.rs`** (tests, beside `timing_parses_30000_lines_within_4x_of_turtle` ~:902), this README.

- [ ] `the_stages_of_a_30000_line_parse_are_counted` in `src/jsonld/mod.rs` tests: prints the allocation count per stage and asserts only that the stages sum to the whole (it is the harness, not a budget).
- [ ] The README table holds: 5 or more CI runs per x86 runner kind with median and min-max; the per-stage counts; the per-stage x86 times; the allocator of each binary measured.
- [ ] What else the number could be measuring is ruled out in the README: the allocator (#219), a debug build, a noisy runner (spread), the test's own generation of the document, cached work on the second keystroke.
- [ ] The gate result is written as one of the four lines above, and tickets 19 and 20 are marked "todo" or "closed, not needed" from it.
- [ ] fmt, clippy, lib unit tests, `timeout 120 cargo test --release --locked --test jsonld_budget`.
