# 20: Issue #217: re-read one `@graph` item on a keystroke (gated by decision D8)

**What to build:** spec decision 20. **Not built by default.**

**Decision D8(a): recommended "measure after #219 and after the borrowed
strings (tickets 18 and 19); add the splice only if the x86 keystroke is
still over 10 ms".** If the maintainer chooses instead to state the
hardware the 10 ms refers to, then this ticket closes unbuilt and the
close-out changes `docs/specs/jsonld.md` (~:150-154): the budget becomes
the portable allocation ratio of ticket 19 plus the 10 ms on the named
reference machine.

If it is built, it is two tickets in order, each **L**:

- **20a, the oracle first.** Today every JSON-LD edit is a full parse:
  `splice::applies` answers `Fallback::Syntax` for the JSON-LD family
  (`src/syntax/splice.rs` ~:201-204). A splice must be proved equal to a
  full parse by `oracle::check`, which compares through `same_analysis`
  (`src/analysis.rs` ~:1072); that compares the parse, the dropped
  values, the used terms and the maps, but not the JSON-LD source index.
  It compares the source index first, with a test that a wrong index
  fails it.
- **20b, the splice.** When the edit lies inside one item of a top-level
  `@graph` array and outside every `@context`, only that item is read,
  expanded and converted again, and its statements, references, dropped
  values, used terms and index entries replace the old ones. It needs the
  active context at the item (the scopes the index holds,
  `src/jsonld/source.rs` ~:405), a shift of blank node numbers
  (`Rdf::fresh`, `src/jsonld/to_rdf.rs` ~:158-161) and a fall back to a
  full parse for document-wide `_:` labels (~:146), for an edit that
  touches a brace or a comma between items, and for a document with no
  top-level `@graph`. (The bench document is one `@graph`; a document
  that is one large node object gains nothing.)

**Blocked by:** 19 and its measurement; decision D8(a). If it is built:
the merge of PR 12 (its ticket 17 edits `src/oracle.rs` and
`tests/chaos.rs` first, and its ticket 19 waits for this PR's merge), so
20a and 20b are then a PR of their own on `main`, not part of this PR's
merge. **Status:** todo
(gated).

Files (if built): `src/analysis.rs` (`same_analysis` ~:1072-1116), `src/oracle.rs`, `src/syntax/splice.rs` (~:201-204), `src/jsonld/mod.rs`, `src/jsonld/expand.rs`, `src/jsonld/to_rdf.rs`, `src/jsonld/source.rs`, `tests/chaos.rs`, `tests/jsonld_budget.rs`.

- [ ] The gate is recorded in the README with ticket 19's x86 numbers (run count, spread): "built" or "closed, not needed".
- [ ] If built, red first (20a): a test in `tests/chaos.rs` that hands `oracle::check` a JSON-LD analysis with one wrong index entry and expects a refusal. Fails on the base (the index is not compared).
- [ ] If built, red first (20b): `tests/jsonld_budget.rs`, the keystroke median is at most 0.5x a JSON-LD open on the 30,000-line document (today at most 1.5x is asserted and about 1.0x is measured). Fails on the base.
- [ ] If built, class test: the chaos edit sessions for JSON-LD (`cargo test --test chaos`, `--test corpus_edits`) run with the splice on, and every spliced analysis equals a full parse; `CHAOS_ITERS=200000` once by hand.
- [ ] If built, budget: the x86 keystroke median is at or under 10 ms, measured as in ticket 18.
