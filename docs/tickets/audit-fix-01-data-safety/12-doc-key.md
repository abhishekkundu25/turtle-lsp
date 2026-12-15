# 12: Two revisions of one file are two documents

**What to build:** spec part 2, the first critical (B2/T6/b2-T6-7). An
editor opens `file:///w/a.ttl?revision=1` and `file:///w/a.ttl?revision=2`
as two buffers. `normalize_uri` (`src/workspace/uri.rs` ~:79-86) turns each
into a path and back, which drops the query and the fragment, so the
second `didOpen` replaces the first under one key. Formatting the first
then returns an edit that writes the second's text over it, and closing
the second removes both.

**The key.** `normalize_uri` has two kinds of caller today, and they
need different answers:

- *The key of a document a client names* (12 calls): `src/server.rs`
  ~:1023, ~:1047, ~:1070, ~:1075, ~:1537; `src/ide/mod.rs` ~:119;
  `src/ide/display.rs` ~:100; `src/ide/navigation.rs` ~:200;
  `src/extensions/run_query.rs` ~:326, ~:516; `src/extensions/query.rs`
  ~:205. For these, `normalize_uri` keeps the query and the fragment: the
  path part gets one spelling as today, and `?…` and `#…` are put back as
  written. Name and signature stay, so none of these lines changes.
- *The file a JSON-LD context URL names* (9 calls):
  `src/workspace/contexts.rs` ~:23, ~:89, ~:221 and
  `src/features/navigation/jsonld.rs` ~:80, ~:101, ~:265, ~:282, ~:289,
  ~:311. A context reference `ctx.jsonld#x` is the file `ctx.jsonld`: the
  fragment is not part of what is loaded. These call a new
  `workspace::uri::file_key`, which is today's body of `normalize_uri`
  (path there and back, query and fragment dropped). No behaviour changes
  for them; ticket 14 then changes what `context_changed` compares.

The doc of `record_contexts` (`contexts.rs` ~:16-18, "the spelling
documents are keyed by") is corrected with the call.

**Decision D1 (not yet approved): what such a buffer adds to the
workspace.** Recommended: nothing. A `file:` URI with a query or a
fragment is a view of a file (a revision in a diff), not the file. It is
analysed alone, with its own diagnostics, hover and formatting; it is not
registered with the knowledge index, supersedes no disk copy, is never a
rename target, and closing it indexes nothing. The code has this state for
one case already: `Doc::cached_import`
(`src/workspace/document.rs` ~:29; test
`cached_imports_are_analyzed_but_not_registered`,
`src/workspace/tests.rs` ~:202). Replace the flag with one enum, so there
is no second flag to keep in step:

```rust
// Sketch, for the decision only.
pub(super) enum Standing { Workspace, CachedImport, View }
// registered with Knowledge:  Workspace only
// diagnosed:                  Workspace and View
```

Its readers: `open_doc_from` (`src/workspace.rs` ~:446-471), `close_doc`
(~:596), `sync` (~:632), `is_cached_import` (~:399, used by
`src/server.rs` ~:1467-1490) and `analyze_open`
(`src/workspace/document.rs` ~:277-291).

If the maintainer chooses the other answer (a revision takes part in the
workspace): only the key change is built, `Standing` is not added, both
revisions and the disk copy add their triples, and a rename edits every
revision. The red test below holds under both answers.

A full `DocKey` type for every map of the workspace is not in this ticket
(follow-up in the README): the fault is in the one function that makes the
key.

**Blocked by:** none. **Status:** todo. **Size:** M.

Files: `src/workspace/uri.rs`, **`src/workspace.rs`**, `src/workspace/document.rs`, **`src/workspace/contexts.rs`** (three calls), `src/features/navigation/jsonld.rs` (six calls), **`src/server.rs`** (~:1467-1490 only), **`src/workspace/tests.rs`**, **`src/server/tests.rs`**.

- [ ] Red: `src/server/tests.rs`, with `Embedded` and `open` (~:16-25):
  `one_revision_is_formatted_with_its_own_text`: open the two URIs with
  the audit's two texts, format the first: every edit's new text has the
  first's subject; close the second: the first still answers hover. Fails
  on `main` (the repro `$SP/audit3/repro/b2-T6/state.mjs` prints the
  other revision's triple, then `revision 1 undefined`).
- [ ] D1 as recommended: `src/workspace/tests.rs`, beside
  `cached_imports_are_analyzed_but_not_registered` (~:202): a revision
  buffer has an analysis and diagnostics, `knowledge()` has no source for
  it, the disk copy of `a.ttl` stays the registered one, and a rename
  from another document gives no edit for the revision's URI.
- [ ] Class test, table-driven, `src/workspace/tests.rs` beside
  `normalize_uri_is_stable` (~:116) and
  `vscode_and_url_spellings_of_a_windows_path_match` (~:932): pairs that
  must have one key (`c%3A`, `C:`, `c:`; an escaped and a plain letter)
  and pairs that must not (two queries, a query and none, two fragments,
  two `untitled:` names). For every URI in the table, `normalize_uri` of
  its result is the result.
- [ ] Context files keep one key: `aliased_spellings_of_a_context_file_reach_its_users`
  (~:1781) and `a_file_context_comes_from_the_open_document_then_the_disk_inside_the_roots_only`
  (~:293) pass unchanged, and one new case beside the first: a document
  that writes `ctx.jsonld#x` reads the open buffer of `ctx.jsonld` and
  follows its edits (it does on `main`; the case pins it through the
  change).
- [ ] `self.spelling` (`src/server.rs` ~:1023-1029) still answers under
  the client's spelling: a test in `src/server/tests.rs` opens
  `file:///c%3A/x/a.ttl?r=1` and reads the URI of the published
  diagnostics.
- [ ] fmt, clippy, lib unit tests, `cargo test --test server_lifecycle`, `test/lsp.test.mjs`, `test/imports.test.mjs` (cached imports).
