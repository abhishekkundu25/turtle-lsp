# 02: RDF/XML interns each name once per parse

**What to build:** A4-2. In `src/rdfxml/grammar.rs`, a per-parse map from
namespace text to `FxHashMap<&str, Iri>` (by content, like Turtle's
`iri_cache`, `src/syntax/parser.rs` ~:390) used by `name_iri` (~:861-867),
and a second for the prefix interned in `name_ref` (~:895-896). A miss
interns (keeps the budget); `None` is never cached; a hit still runs
`check_absolute` (~:760).

**Blocked by:** phase 1 ticket 06 (same file). **Status:** ready-for-agent

Files: **`src/rdfxml/grammar.rs`** (`name_iri`, `name_ref`, the parse state), `src/rdfxml/grammar/tests.rs`.

- [ ] Tests: one namespace under two prefixes plus an inner rebinding of the same prefix give the expected triples; an invalid IRI used twice gives two errors; a `cfg(test)` intern counter shows one intern per distinct name.
- [ ] `big-rdfxml` rows before/after (close-out measures).
- [ ] fmt, clippy, lib unit tests, the RDF/XML W3C and corpus tests, `tests/owx_oracle.rs`.
