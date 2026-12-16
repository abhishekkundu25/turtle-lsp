# 07: Import statuses: found by index, named by their own spelling, and a failure below is shown above

**What to build:** spec decision 7. Findings: `A1/A5/A5-13`,
`B1/S9/B1-S9-9`, `B2/T7/b2-T7-13`. All three are the end of `resolve`
(`src/imports/worker.rs` ~:111-164).

- A5-13: for each import of the request the alias pass searches all
  earlier statuses, by spelling and then by normalised IRI (~:155-164):
  quadratic in the number of local ontologies. The set `seen` (~:112)
  becomes a map from the normalised IRI to its status index, filled
  while the loop runs; the pass is one lookup per spelling.
- B1-S9-9: an import written in a second spelling (`<x>` and `<x/>`)
  gets a copy of the first one's status, message included, so its
  diagnostic names the other spelling. The pass writes the message for
  each spelling (every message starts with `Import <iri>`; a test pins
  that).
- b2-T7-13: A is loaded and A imports B, which fails. B's failure has no
  route back to the workspace: the editor and `check` say nothing. The
  queue carries the root import of each entry; after the loop a root
  that is loaded and has a failed descendant becomes `Truncated` with a
  message that names the root and the failed import. **Local choice 12-C:
  recommended "a warning, as for a truncated import"; the other option is
  the information level of a direct unresolved import.** A descendant
  reached from two roots is reported on both (an edge map from each
  ontology's own imports).

**Blocked by:** 06 (lock: `resolve` ~:106-108 and the worker loop), 02
(lock: it adds the web-target set to `resolve`'s answer).
**Status:** todo. **Size:** M (about 80 lines).

Files: **`src/imports/worker.rs`** (`resolve` ~:111-164 and tests), **`test/cli.test.mjs`**.

- [ ] Red first, each fails on the base: `timing_resolving_local_imports_grows_linearly` in `src/imports/worker.rs` tests beside `depth_is_limited` (N local ontologies, each importing the next, N = 20,000 and 40,000, best of three, `t(2N) <= 2.2 * t(N)`; base about 4x); `each_spelling_of_an_import_is_named_in_its_own_message` beside `refetch_tries_a_recently_failed_import_again` (`<http://example.org/t>` and `<http://example.org/t/>`, both unresolved: each message holds its own IRI); `test/cli.test.mjs`, "check: an import whose own import fails says so on the importing line" (`main.ttl` imports `/a`, `/a` imports `/b`, `/b` answers 404: the output names `/b` at `main.ttl`'s import; base: no output).
- [ ] Class test: `every_failure_below_a_root_is_shown_on_the_root`: a table of import graphs (a chain, a diamond, a cycle, a chain of the depth limit): every failure below a root appears on that root, once, and every spelling of the root gets its own message.
- [ ] Budget: `node bench/perf.mjs --only check-cli` (row `check-workspace`) does not move outside the spread.
- [ ] fmt, clippy, lib unit tests, the `timing_` test alone, `test/imports.test.mjs`, `test/cli.test.mjs`.
