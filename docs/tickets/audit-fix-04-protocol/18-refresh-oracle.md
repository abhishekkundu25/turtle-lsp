# 18: Refresh oracle (class test for 12 to 17)

**What to build:** the class-level test of the change channels: whatever
is edited in one document, every other open document ends up showing what a
fresh server shows for the same texts, once the debounce has fired; and a
pull with an old result ID says "unchanged" only when nothing the document
shows has changed. Test code only.

A seeded generator edits a small workspace of Turtle, JSON-LD and SPARQL
documents through `turtle_lsp::server::Embedded` (deterministic: the test
ticks the timers). The edits are drawn from the facts the channels carry: a
label or definition text; a predicate first or last used; `sh:path`, a type
or a SKOS link added to or taken from a described subject; a prefix binding
changed in one of several files; a term used or dropped in a query; an edit
above a SHACL result; open, close and save. After each step and tick, for
every other open document it compares with a fresh `Embedded` on the same
texts: published or pulled diagnostics, inlay hints, semantic tokens, the
resolved reference lenses. It also checks the refresh requests: one was
sent for each kind whose answer changed. In "busy" mode an unrelated
request is sent between every two steps (ticket 12).

**Blocked by:** 12, 13, 14, 15, 16, 17. **Status:** done (c32f279e, 183e3ddb, 524a9993). **Size:** source
0; the test is large (about 350 lines).

Files: `tests/refresh_oracle.rs` (new).

- [ ] `other_documents_show_what_a_fresh_server_shows`: 500 seeded sequences of up to 20 steps in quiet and in busy mode, under 60 s in release; `REFRESH_SEED`, `REFRESH_ITERS` and `REFRESH_ONLY` rerun one. A failure prints the replay line.
- [ ] `unchanged_only_when_nothing_changed`: the pull check above on the same sequences.
- [ ] One fixed case per finding, named for it: `A1/A5/A5-4`, `A1/A5/A5-11`, `B2/T5/b2-T5-1`, `B2/T5/b2-T5-3`, `B2/T6/b2-T6-2`, `B2/T6/b2-T6-14`, `B2/T4/b2-T4-K1`, `B1/S10/S10b-5`.
- [ ] Controls: the implementer reverts the fix of 13 and then of 15 locally and shows that the random test fails within its default iterations; the result is recorded in the README's Departures.
- [ ] The test uses only `Embedded`'s public methods and LSP messages.
- [ ] `timeout 120 cargo test --release --locked --test refresh_oracle`.
