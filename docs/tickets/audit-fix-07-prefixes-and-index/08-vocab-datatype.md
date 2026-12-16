# 08: The vocabulary data records datatypes

**What to build:** spec decision 5, last item. Finding: `A1/S7/S7-15`.
`data/vocab.tsv` has the kinds `C`, `P` and `I`, so `geo:wktLiteral` is a
class there and `shacl_lint::is_datatype` (`src/features/shacl_lint.rs`
~:343-361) lets every vocabulary class pass as a datatype.
`tools/build-vocab.mjs` (with `tools/vocab-lib.mjs`) writes kind `D` for a
term typed `rdfs:Datatype`. `src/vocab.rs` reads `D` as `TermKind::Class`
with a new `datatype: bool` on `Term` (~:24-32): no fourth `TermKind`, so
no `match` in another file changes. `is_datatype` accepts a vocabulary
term only when the flag is set; `NOT_DATATYPES` is deleted if nothing else
reads it. `data/vocab.tsv` is regenerated with
`tools/check-vocab.sh --write` (needs the network once, when the ticket is
built; no test fetches) and differs only in the kind column of datatype
rows. A datatype the publisher's file does not type goes in
`data/vocab-patches.tsv` with its reason (AGENTS.md, Release step 4).

**Blocked by:** none. **Status:** done. **Size:** S in Rust and JavaScript;
the data diff is generated.

Files: `tools/build-vocab.mjs`, `tools/vocab-lib.mjs`, `data/vocab.tsv` (generated), `data/vocab-patches.tsv` (if needed), `src/vocab.rs` (~:17-60 and the row parser), `src/features/shacl_lint.rs` (~:330-361), `test/vocab-build.test.mjs`, `tests/vocabulary.rs`, `test/shacl-lint.test.mjs`.

- [ ] Red first: `test/shacl-lint.test.mjs` "sh:datatype with a vocabulary class is flagged; with a vocabulary datatype it is not" (`sh:datatype foaf:Person` gets `shacl-bad-datatype`; `sh:datatype geo:wktLiteral` and `rdf:langString` do not). The first half fails on the base.
- [ ] Red first: `test/vocab-build.test.mjs` "a datatype in a vocabulary source builds a D row": a source with `ex:T a rdfs:Datatype` builds a `D` row.
- [ ] `tests/vocabulary.rs`: every `D` row of the bundled list is typed `rdfs:Datatype` in its frozen extract or is a patch row; no row lost.
- [ ] `git diff --stat data/vocab.tsv` shows only kind-column changes (checked by a one-line `awk` in the PR description); `tools/check-vocab.sh` exits 0.
- [ ] Completion and hover still show a datatype term as before (`test/completion-ranking.test.mjs`, `test/display.test.mjs` unchanged).
- [ ] fmt, clippy, lib unit tests, `cargo test --test vocabulary`, the three Node files.
