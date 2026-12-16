# Audit fix 01, data safety: lost work and crashes in the server and the CLI

Status: tickets 01-16 done. Open: the browser engine build and one case of
the JSON-LD completion sweep (see Validation in the tickets README); the
`bench/perf.mjs` run against `main` is the maintainer's.
Tickets, departures, follow-ups and validation:
[../tickets/audit-fix-01-data-safety/](../tickets/audit-fix-01-data-safety/README.md).
PR 01 of 12 of the audit-fix map, PR wave A, beside
[audit-fix-02-browser-save.md](audit-fix-02-browser-save.md). It is old PRs
1, 3, 4 and 5 of
[ROOT-CAUSE-PLAN.md](../audits/2026-12-15/ROOT-CAUSE-PLAN.md) (foundations
F1a, F2a, F3a, F5a), with the findings in
[all-bugs.tsv](../audits/2026-12-15/all-bugs.tsv) (issue #228). Base:
`main` at `8d0766c5`, which has #216, #219, #220, #221 and #227. Every
finding below was read again in that code (16 December 2026); the line
numbers of the TSV are from an older commit, the ones here are from the
base.

It closes 27 bugs: 5 of the 7 open critical ones, 3 high, 12 medium, 7 low.

## Problem Statement

A user loses text, or loses the server, in four ways.

1. **The CLI writes over work that is not its own.** `format` and `check
   --fix` compare the file with what they read only before they write
   their temporary file; an editor's save after that is replaced without a
   word (b2-T3-5, critical). When the temporary file's name is taken, the
   error path deletes the file that has it (A5-1). Three readers of disk
   files keep a byte order mark that the others drop, so a valid query
   file cannot be run (S2-7), a `turtle-lsp.json` is refused whole (S9-2),
   and an OWL Functional file gets no completion on its first word (S5-5).
2. **One file is two documents, or two files are one.** Two revisions of a
   file, opened under URIs that differ in the query, share one key: the
   server formats one with the other's text (b2-T6-7, critical). A file
   open as SPARQL keeps its saved RDF copy in the index, and a rename
   writes that copy's offsets into the query (b2-T1-11, critical). An
   import that is a workspace file is read beside the open buffer: the
   reasoner reports a contradiction between the saved and the unsaved text
   (A5-10), and go-to-definition lists the file twice (S9-1). Standard
   input named through a link is checked together with the file it
   replaces (A5-12). A SHACL result depends on which tabs are open
   (b2-T5-8). A context file written in another letter case is not
   followed (X-2).
3. **One message ends the server.** A message with a lone UTF-16 surrogate
   escape is "malformed", and the reader thread ends the process (X-1,
   critical). A notification between the `initialize` answer and
   `initialized` does the same (b2-T6-11). When the editor is gone and a
   bridge keeps the pipe open, the server stays for ever (b2-T6-16).
4. **Accepting a JSON-LD completion damages the data.** A key completion
   deletes the member's value (T2-01, critical), hides a value under a
   duplicate key (T2-10), makes a value object invalid (T2-11), or edits
   the inside of a JSON literal (A2-12). The prefix it adds goes to a
   context that is not in force (A2-11, S3-15, T2-07), and one prefix fix
   hides another (b2-T3-8). Half-typed keys that the parser reads get no
   items (S3-09, S3-14, S3-N4). Trimming a label changes its `@index`
   first (b2-T3-4).

## Solution

One rule for each part, fixed where the fault starts.

1. **A write-back owns what it removes and checks what it replaces.** The
   CLI removes a temporary file only if it made it, and compares the
   target with what it read as the last step before the rename. Every
   reader of a disk file drops one leading byte order mark.
2. **A document's key is its URI; a file has one active source.** The key
   keeps the query and the fragment. Of the sources that are the same
   file, one is read: the open buffer, else the disk copy, else the
   import, whatever the buffer's kind. Files are compared by the file, not
   by tab state or spelling.
3. **The transport fails one message, not the session.** The server reads
   its own frames, so the stream stays in step; a lone surrogate becomes
   U+FFFD at the same position; any other bad body is answered with an
   error. The handshake drops what it may drop. The server watches the
   client process it was told about.
4. **JSON-LD completion asks the parser where the cursor is, and what it
   writes reads back.** One walk over the parser's members replaces the
   second reader of JSON. An offered key fits the object it goes into, and
   the prefix goes to the context that reaches the cursor.

## User Stories

1. As a user who saves in the editor while `turtle-lsp format` runs on the same file, I want the formatter to leave my save and say the file changed, so that I do not lose the lines I just saved.
2. As a user who runs `check --fix` from a pre-commit hook, I want the same, so that a hook never undoes an edit.
3. As a user with a file named like the CLI's temporary file, I want a failed `format` to leave that file, so that the tool deletes nothing it did not make.
4. As a user whose run fails for any reason, I want no temporary file of the run left in my folder.
5. As a CLI user who formats 2,000 files, I want the run to take about as long as `format --check`, so that format-on-commit is usable.
6. As a user with a query file saved as "UTF-8 with BOM", I want Run query to run it when it is not open, as it does when it is open.
7. As a Windows user whose `turtle-lsp.json` starts with a byte order mark, I want its settings applied, in the editor and in `check`.
8. As a user of a client that sends the mark, I want completion on the first word of an OWL Functional file.
9. As a user who pipes a changed file to `check - --stdin-filename` with a name that is a link, I want the result I get after I save, so that the old text is not validated beside the new.
10. As a user comparing two revisions of a file in an editor that opens each as a buffer, I want formatting, hover and diagnostics of each revision to use its own text.
11. As that user, I want closing one revision to leave the other open.
12. As a user with a revision open, I want workspace features (rename, references, reasoning, SHACL) to read the file, not the revision, so that old text is not counted twice. (Decision D1.)
13. As a user who sets the language of an `.ttl` file to SPARQL and writes a query in it, I want a rename elsewhere to leave my query alone.
14. As that user, I want the file's saved triples back in the workspace when I close the buffer.
15. As a user who edits a file that another file imports by its `file:` IRI, I want reasoning to read my unsaved text only, so that it reports no contradiction between two versions of one file.
16. As a user of a project that imports its own files, I want go-to-definition to jump, and hover to name the file once.
17. As a SHACL user with `shacl.maxTriples` set, I want the same violations whether a data file is open or closed.
18. As a JSON-LD user on macOS or Windows who writes a context file's name in another letter case, I want my document to follow the file's changes.
19. As a user who pastes text with half of an emoji, I want the server to go on, with U+FFFD at that place, so that I do not lose every language feature.
20. As a user of any client, I want a message the server cannot read answered with an error, and the next message served.
21. As a user of a client that sends `$/setTrace` or a late `$/cancelRequest` before `initialized`, I want the session to start.
22. As a user whose editor crashed, I want no server process left running behind a bridge that keeps its pipe open.
23. As a JSON-LD author who completes a key written before its value, I want the value kept, whatever it is: a number, `true`, `null`, a string.
24. As a JSON-LD author, I want a key that the object already has not offered, so that accepting an item never hides a value.
25. As a JSON-LD author, I want only `@type`, `@language`, `@direction` and `@index` offered in a value object.
26. As a JSON-LD author with a `@json` literal, I want no completion inside it, and no edit to it.
27. As a JSON-LD author who forgot a comma, I want key completion on the next line, and no classes offered for a key.
28. As a JSON-LD author who types `foaf:na` without quotes, I want `foaf:name`, written in quotes.
29. As a JSON-LD author whose key has a JSON escape, I want the items I get for the same key without it.
30. As a JSON-LD author who accepts a term of a new prefix, I want the prefix declared where it is read: in an escaped `@context`, in the last of two `@context` members, and in my object when the parent's context does not propagate.
31. As a JSON-LD author with the same missing prefix in two objects, I want a quick fix for each.
32. As a JSON-LD author, I want the label-whitespace fix to change the label and not an `@index` with the same text.
33. As the maintainer, I want every critical to have a test that failed before its fix, so that the fix is shown and stays.
34. As the maintainer, I want one test per part that holds the whole class, so that the next instance fails a test and not a user.
35. As a contributor, I want one place that says where a JSON-LD cursor is, so that a new feature does not write a fourth scan.

## Implementation Decisions

### Part 1: CLI write-back and disk readers (F1a; tickets 01-03)

- **`cli::files::write_back` in two steps, same signature.** `Staged`
  makes the temporary file with `create_new` and is the only thing that
  removes it; `commit` compares the target's stamp with the stamp read and
  then renames. The callers in `cli::format` and `cli::check` do not
  change. The stamp is length and modification time, as today.
- **The reader already stamps before it reads.** `cli::files::read_text`
  takes the metadata from the open file before `read_to_end`; the plan's
  `read_file_stamped` is not needed and is not built.
- **No sync per file (decision D2), in its own ticket**, with a benchmark
  scenario `cli-format-write` that does not exist today.
- **Byte order marks: three one-line fixes with what exists.** `runQuery`
  maps its read through `workspace::without_bom`; `read_settings_file`
  strips the prefix before `serde_json`; `ofn::expected::word` starts
  after the mark. No `syntax::strip_bom` is added: it would have these
  three callers and two existing helpers beside it.

### Part 2: document identity and the active layer (F2a; tickets 04, 12-14)

- **The key keeps the query and the fragment.** `workspace::uri::normalize_uri`
  gives the path one spelling, as today, and puts `?…` and `#…` back. Its
  name and signature stay, so the 12 calls that key a document a client
  names do not change. The 9 calls that ask which file a JSON-LD context
  URL names (`workspace::contexts`, `features::navigation::jsonld`) move
  to a new `file_key`, today's behaviour under its own name: a context
  reference with a fragment is still its file. A `DocKey` type for every
  map is a deepening larger than the fix: follow-up.
- **`Standing` replaces `cached_import`** (decision D1): `Workspace`,
  `CachedImport`, `View`. A view is a `file:` URI with a query or a
  fragment. Only `Workspace` is registered with the knowledge index;
  `Workspace` and `View` are diagnosed. One enum, so the "analysed, not
  registered" state has one owner.
- **An open buffer supersedes the disk copy of its URI, whatever its
  kind.** A SPARQL buffer at an indexed RDF file's URI masks the copy;
  close restores it.
- **`Knowledge` keeps one active source per analysis URI.** An external
  source with the URI of a workspace source is held inactive and becomes
  active when the workspace source goes. Readers (`docs`, `sources`,
  `descriptions`, the counts) see active sources only. The filter that
  `extensions::query::sources` has for itself is deleted. `imports` does
  not change: what it loads is still right when the workspace file goes
  away.
- **File identity is the file.** The CLI's context filter compares
  canonical paths with the stdin path; `shacl_validate::run` orders by
  URI; `context_changed` compares the path the loader reads.

### Part 3: the LSP wire (F3a; tickets 11, 15)

- **`server::wire` reads frames itself**: header lines, then exactly
  `Content-Length` bytes, read as they come. lsp-server's `Message` type
  stays; only its `read` is no longer used.
- **Replace or reject, by what failed.** A lone surrogate escape is
  replaced with `�` (same bytes, same UTF-16 length) and the message
  is used: rejecting a `didChange` would leave the server's text behind
  the editor's. A body that is still no message is answered with
  `-32700` or `-32600` and a null id. A broken header ends the session, as
  today. The maintainer confirms this choice with the seams.
- **The error answer leaves from the reader.** lsp-server's `Response`
  cannot hold a null id, so `Out` gets one variant for it and the reader
  holds a clone of the sender. The writer ends when the server and the
  reader are both gone.
- **The repair runs only after a failed decode**, so the good path does
  not read a body twice.
- **`initialize_finish` is a loop**, as `initialize_start` is.
- **The client-process watcher** is one small file under `src/server/`,
  native build only, with the mechanism of decision N1.

### Part 4: JSON-LD completion and context edits (F5a; tickets 05-10)

- **`jsonld::json::path_to(doc, text, offset)`** is the one answer to
  "where is the cursor": the objects around it and the member it is in,
  from the parser's own members (`JsonDoc`), so its recovery (unquoted key,
  missing comma, unclosed string) is the parser's. It takes the text too:
  comments and commas are not in `JsonDoc`. Completion parses once per
  request, and only the innermost closed object that expansion read around
  the cursor, without the closed objects in it that the cursor is not in
  (`json::parse_skipping`); the analysis does not keep the document. `pub(crate)`; no
  doctest entry.
- **Subtract:** `scan`, `Cursor`, `Frame`, `Expect`, `is_bare_token`,
  `is_bare` and `context_child` in `features::completion::jsonld`, and
  `workspace_uris` in `extensions::query`. The token scans in
  `context_edit` (`Tokens`) and `features::navigation::jsonld` stay: no
  finding of this PR is in them once `member_value` compares decoded keys
  (follow-up).
- **The bare-word rule:** a colon is part of a bare word only when a word
  that is no JSON value touches it on the right.
- **What a key slot offers** is filtered by the object: no sibling key, a
  value object's keywords only, nothing in a `@json` literal (expansion
  records those spans in the `SourceIndex`).
- **The prefix member** goes to the last `@context` member, found by its
  decoded key, of the nearest object whose context reaches the cursor;
  else into a new `@context` of the cursor's object. Completion and the
  quick fix both take their objects from the index.
- **The label fix** edits the string of the member whose key expansion
  read as `@value` (the keyword or an alias), found in the source index.
  It stays an unsafe fix.

## Seams under test

The maintainer confirms this list with the plan. No test is written at
another seam, and none reads a private field.

| Seam | Driven by | Used for |
|---|---|---|
| The CLI process: `format`, `check --fix`, `check -`, `query` | `test/cli.test.mjs`, `test/cli-stdin.test.mjs`, `test/bom.test.mjs` (new) | A5-1, A5-12, S9-2, b2-T3-4 |
| `cli::files::write_back` and its two steps | unit tests in `src/cli/files.rs` | A5-1, b2-T3-5, the write-back class test |
| The stdio transport, raw frames | `session()` of `test/protocol-errors.test.mjs` | X-1, b2-T6-11 |
| A server process and its lifetime | `test/resources.test.mjs` with `test/procs.mjs` | b2-T6-16 |
| LSP requests on a server process | `startServer` of `test/lsp-client.mjs` | S2-7, A5-10, S9-1, T2-01 over the protocol |
| The in-process server | `Embedded` in `src/server/tests.rs` | b2-T6-7, b2-T1-11 |
| `Workspace` (`open_doc_in`, `change_doc`, `close_doc`, `analysis`, `knowledge`) | `src/workspace/tests.rs` | D1's standing, X-2, the key table |
| `Knowledge` (`set`, `remove`, `add_external`, `remove_external`, and its readers) | `src/knowledge/tests.rs` | the one-source class test |
| `features::completion` for JSON-LD (`complete`) and the public crate API | unit tests in `src/features/completion/jsonld.rs`, `tests/chaos.rs` | T2-01, T2-10, T2-11, A2-12, T2-07, S3-09, S3-14, S3-N4, the sweep |
| `jsonld::json::path_to` (new) | `src/jsonld/json/tests.rs` | the slot table |
| `jsonld::context_edit::{context_edit, add_member_in}` | unit tests in that file | A2-11, S3-15 |
| `features::quickfix` code actions, `features::curation` diagnostics | unit tests in those files | b2-T3-8, b2-T3-4 |
| `shacl_validate::run` | unit tests in that file | b2-T5-8 |
| `server::wire` frame reader | unit tests in `src/server/wire.rs` | the surrogate class test |

## Testing Decisions

- **Red first.** Each ticket's first test comes from the audit's repro and
  fails on `main`; the implementer shows the failing run. A finding whose
  test cannot be made to fail is reported as not reproduced and is not
  fixed.
- **Each critical has its own red test:** b2-T3-5
  (`a_save_between_staging_and_the_rename_is_kept`), T2-01
  (`a_key_completion_keeps_the_members_value`), X-1 (the lone-surrogate
  session), b2-T6-7 (`one_revision_is_formatted_with_its_own_text`),
  b2-T1-11 (`a_file_open_as_sparql_gets_no_edits_of_its_saved_rdf`).
- **Deterministic.** The write-back race is tested between the two steps,
  not with a large file and a poll. The temporary-file case uses the
  test's own PID in the unit test, and `sh -c '…; exec turtle-lsp …'` at
  the CLI.
- **One class test per part:**
  1. Write-back: a table over the target's state at commit, with and
     without a foreign temporary file: no bytes of another writer are
     lost, and nothing of ours is left.
  2. Byte order marks: one table in `test/bom.test.mjs`, a row per way a
     disk file reaches the server or the CLI: the answer with the mark is
     the answer without it.
  3. Identity: the key table (same key, other key, idempotent) and the
     `Knowledge` state test (every order of set and remove, compared with
     a new index of the one winning source).
  4. Wire: generated messages with lone surrogates, compared with
     lsp-server's reader where that one can read; and the protocol table
     "after any well-framed bad body, hover is answered".
  5. JSON-LD completion: the sweep in `tests/chaos.rs` (ticket 10).
- **Tests that pin today's behaviour are rewritten in the ticket that
  changes it:** the three `todo: "protocol:undecodable-body"` cases of
  `test/protocol-errors.test.mjs` are promoted (a passing `todo` fails
  `npm run test:node`); the second half of
  `sparql_documents_are_recognised_and_never_feed_the_index`
  (`src/workspace/tests.rs`); the tests of `scan` move to `path_to` with
  their inputs.
- **Prior art:** `src/cli/files.rs` (`write_back_*`), `test/cli.test.mjs`
  (`check --fix: a file that cannot be written…`), `test/cli-stdin.test.mjs`
  (`check -: the text replaces a file at its path…`),
  `test/settings-file.test.mjs`, `test/query-lsp.test.mjs`,
  `test/protocol-errors.test.mjs` (the `garbage` table),
  `test/resources.test.mjs`, `src/server/tests.rs`
  (`opening_or_closing_a_changed_buffer_validates_and_reasons_once`),
  `src/workspace/tests.rs` (`normalize_uri_is_stable`,
  `cached_imports_are_analyzed_but_not_registered`,
  `aliased_spellings_of_a_context_file_reach_its_users`),
  `src/knowledge/tests.rs`
  (`external_sources_describe_but_do_not_count_as_workspace`),
  `src/features/shacl_validate.rs` (`max_triples_bounds_the_whole_run`),
  `src/features/completion/jsonld.rs` (`a_term_is_inserted_as_json`,
  `adds_the_prefix_to_the_nearest_context`), `src/jsonld/context_edit.rs`
  (`a_null_context_keeps_its_reset`), `src/features/quickfix.rs`
  (`a_jsonld_context_member_is_added_from_the_documents_index`),
  `src/features/curation.rs` (`json_ld_string_values_are_trimmed`),
  `tests/chaos.rs` (`xml_completions_keep_the_parse`), `test/jsonld.test.mjs`,
  `test/reasoning.test.mjs`, `test/imports.test.mjs`.
- **Guards that stay green:** the chaos tests, the oracle's incremental
  tests, `tests/server_lifecycle.rs`, `test/resources.test.mjs` (idle CPU,
  no orphan), the browser engine build (the wire and watcher code is
  native only).
- Each run is under 120 s (`timeout 120`), release mode, one file at a
  time; a wall-clock lib test is named `timing_`.

## Budgets

Pass or fail, measured on a quiet machine against `main`, with the run
count, the spread and the limiter recorded beside each number.

- The gated keystroke rows of `bench/perf.mjs` (`keystroke`,
  `jsonld-keystroke`, `jsonld-contexts-keystroke`, `big-file-keystroke`)
  stay inside the bench's gate against `main` (no row over `--max-ratio`).
- `jsonld-completion` (completion in a key of the large JSON-LD file): p50
  no slower than `main` within the run-to-run spread. The maintainer's rule
  (no performance regression against `main`) replaced "at most 1.25 times
  `main`" during the work.
- `cli-format-write` (new): `format` on 2,000 files against `format
  --check` on the same tree. The ratio is a note against a 3x target, not
  a failure.
- The wire: a frame is read once on the good path; the `*-open` rows of
  the `big-file` and `jsonld` scenarios do not move by more than the
  run-to-run spread.
- An idle server uses no CPU: the idle test of `test/resources.test.mjs`
  passes with the watcher running.
- `big-file-peak` stays under 64 bytes per input byte.

## Decisions depended on

The maintainer approved the recommended option of each.

| Decision | Ticket | Recommended | If the other answer |
|---|---|---|---|
| D1, `?rev=` URIs | 12 | A view: its own diagnostics, hover and format; not in the workspace | Only the key change; revisions add their triples |
| D2, no `sync_all` per file | 02 | Remove it | Benchmark row only, not gated |
| N1 (new), how to watch the client process | 15 | `libc::kill(pid, 0)` in one `allow(unsafe_code)` function, Unix | `parent_id()` only; the finding stays open, narrowed |
| X-1, replace or reject (design choice of this spec) | 11 | Replace a lone surrogate, reject the rest | Reject all: the server must then ask for the document again, which LSP has no request for |

D3 to D8 do not touch this PR.

## Principles

- **fix-root-causes:** each part is fixed where the fault starts: the one
  function that makes the key, the one place that holds the sources, the
  one function that reads a frame, the one walk that places the cursor.
  The pattern is fixed, not the instance: every disk reader is in the
  byte-order-mark table, every reader of `Knowledge` gets one source.
- **test-behavior-not-implementation:** the tests drive the CLI, the
  protocol, `Workspace`, `Knowledge` and `complete`, and assert text on
  disk, edits returned and exit codes. The write-back test asserts the
  bytes of the files, not that a guard ran.
- **subtract-before-you-add:** `scan` and its five helpers go;
  `workspace_uris` goes; no `strip_bom`, no `read_file_stamped`, no
  `DocKey` type is added where an existing function does the work.
- **laziness-protocol:** the byte order mark fixes are one line each; the
  dataset order is one line; the key change is inside one function.
- **foundational-thinking, model-the-domain:** `Standing` replaces a flag
  before a second flag is needed; `Knowledge` holds "one active source per
  file" as state, so two versions of a file cannot both be read; `Path`
  names the slot.
- **type-system-discipline:** `Standing` is matched with no wildcard, so
  a new standing must say whether it is registered and diagnosed.
- **migrate-callers-then-delete-legacy-apis:** completion moves to
  `path_to` and `scan` is deleted in the same ticket; the query extension
  loses its own filter in the ticket that makes it redundant.
- **boundary-discipline:** bytes from the client are made into messages
  in `server::wire` and nowhere else; the surrogate repair lives at that
  boundary, and the rest of the server sees valid strings only.
- **make-operations-idempotent:** a write-back that stops at any step
  leaves the target as another writer left it and no file of its own; a
  second run converges.
- **separate-before-serializing-shared-state:** two lanes with no file in
  common; inside a lane, a lock file's hunks are named in the README.
- **sequence-verifiable-units:** red test, fix, class test, in that order
  in each ticket; the small fix for T2-01 lands before the seam that
  replaces its code; the split of `write_back` lands green before its red
  test.
- **explain-the-number:** each budget names its row, its base and its
  limit before a run; the write benchmark records the limiter.
- **encode-lessons-in-structure:** the sweep and the tables make "every
  reader" and "every item" a test, so the next reader or item is checked
  without a new instruction.

## What later PRs build on

- **The document key** is still a `String` made by
  `workspace::uri::normalize_uri`; after ticket 12 it keeps the query and
  the fragment. PR 03 (tickets 08, 09, 14) reads open documents by that
  key. No `DocKey` type lands here. A file's identity without query and
  fragment is `workspace::uri::file_key`.
- **`Standing`** (ticket 12) and **one active source per file** in
  `Knowledge` (ticket 13) are what "the active layer" means for PR 03 and
  PR 08.
- **`jsonld::json::path_to`** (ticket 06) gives the objects around an
  offset with their members and decoded keys; PR 08 (ticket 05) reads the
  sibling keys from it.
- **`cli::files::write_back`** keeps its signature; PR 08 writes through
  it.
- **The JSON-LD completion sweep** (ticket 10) is in `tests/chaos.rs`.
  PR 06 (its ticket 11) puts the other syntaxes in a new file,
  `tests/completion_oracle.rs`, and removes the exemption of
  `xml_completions_keep_the_parse` in `tests/chaos.rs`; it does not edit
  this sweep.

## Out of Scope

- The interval between `commit`'s stamp check and the rename. Closing it
  needs an exchange rename (`renameat2`, `renamex_np`), which is platform
  and unsafe code. The audit's window (the write and sync of the
  temporary file, seconds for a large file) is closed here.
- Parallel write-back with rayon: a follow-up. The hand check of ticket
  02 gave 7 to 11 times `format --check` on 2,000 files, over the 3x
  target.
- A `DocKey` type through the workspace's maps, `PhysicalPath`, and the
  rest of F2 (dependencies, `Effects`, the file-kind table): PR 03.
- The rest of F1 (line ends, positions, `LineStarts`), including S9-3:
  PR 03.
- `worker::Latest`, settings layers, `ClientCaps`, and guards around more
  main-loop phases (O12: no audit row and no repro): PR 04.
- The client-process watcher on Windows.
- XML, OFN, Turtle and SPARQL completion: PR 06. The JSON-LD rename and
  `SourceIndex` changes of F6c: PR 09. JSON-LD fault isolation and #217:
  PR 11.
- Replacing the token scans of `jsonld::context_edit` and
  `features::navigation::jsonld` with `path_to`.

## Audit bugs closed

27 distinct, by ticket (the check is in the tickets README).

- 01: `A1/A5/A5-1` (low, corrected from critical), `B2/T3/b2-T3-5` (critical)
- 03: `A1/S2/S2-7` (medium), `A1/S9/S9-2` (low), `A1/S5/S5-5` (low)
- 04: `A1/A5/A5-12` (medium)
- 05: `B2/T2/T2-01` (critical)
- 06: `A1/S3/S3-09` (medium), `A1/S3/S3-14` (low), `B1/S3/S3-N4` (low)
- 07: `B2/T2/T2-10` (high), `B2/T2/T2-11` (medium), `A1/A2/A2-12` (high)
- 08: `A1/A2/A2-11` (medium), `A1/S3/S3-15` (low), `B2/T2/T2-07` (medium), `B2/T3/b2-T3-8` (medium)
- 09: `B2/T3/b2-T3-4` (medium)
- 11: `B1/S3/X-1` (critical; duplicate `B1/S8/X1`), `B2/T6/b2-T6-11` (medium)
- 12: `B2/T6/b2-T6-7` (critical)
- 13: `B2/T1/b2-T1-11` (critical), `A1/A5/A5-10` (high), `A1/S9/S9-1` (medium)
- 14: `B2/T5/b2-T5-8` (medium), `B1/S3/X-2` (low)
- 15: `B2/T6/b2-T6-16` (medium)
