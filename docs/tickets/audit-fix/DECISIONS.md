# Decisions for the maintainer: audit-fix plan

One list of every decision that the 12 specs and their tickets leave open.
The map is [README.md](README.md). `Dn` is a row of section 6 of
[ROOT-CAUSE-PLAN.md](../../audits/2026-12-15/ROOT-CAUSE-PLAN.md), split by
its parts where the parts belong to different PRs. The other names (`N1`,
`X-1`, `03-A` and so on) are the names the specs and tickets use. `M-n` is a
decision that the map check found; no spec names it.

Every ticket is written for the recommended answer and says what changes
with the other one. "Before the start" says whether the answer is needed
before the ticket in "Blocks" can start: **yes** means the ticket builds
different code under the two answers; **no** means the work shows the answer
or the ticket holds under both.

The order is the order of need: wave A first.

Counts: 59 decisions. 15 are the parts of D1 to D8, 38 are local choices of
the specs and tickets, 6 come from the map check.

**Wave A:** 9 decisions (1 to 9). None stops PR 01 or PR 02 from starting.
One is needed at the start: the seams of specs 01 and 02 (1). Five hold one
ticket each until they are answered: D1 (the `Standing` half of 01/12), D2
(01/02), N1 (01/15), D6(b) (02/03) and the graph ids (02/12). Two confirm
what the spec or ticket already chooses and hold nothing: X-1 (01/11) and
M-2 (01/01). One is answered by the work: 02/13. Of the 7 critical bugs,
only `b2-T6-7` (01/12) waits for an answer, and its red test and key change
can start without it. This is what PR 01's and PR 02's READMEs say.

## Wave A (PRs 01 and 02)

| # | Name | Question | Options | Recommendation | Blocks | Before the start |
|---:|---|---|---|---|---|---|
| 1 | M-1, seams | Are the "Seams under test" of each spec the seams you accept for red tests? About half of the red tests are unit tests on `pub(crate)` feature functions (PRs 06, 07 and 11 most of all) | Accept the seams as listed. Or require a protocol or CLI test as the red test of every ticket | Accept as listed for wave A now; confirm each later spec before its wave. Each spec says "The maintainer confirms these when approving the plan" | every PR; wave A first | yes |
| 2 | D1 | Does a `file:` URI with a query or a fragment (`a.ttl?rev=1`) take part in the workspace? | A view: analysed alone, not indexed, never a rename target (`Standing::View`). Or a document like any other: only the key change is built, and each revision adds its triples | A view | 01/12 (critical `b2-T6-7`). The tests of 03/08, 03/09 and 03/14 get one more case each under the other answer. No ticket of PR 09 changes | yes, for the `Standing` half. The red test and the key change hold under both answers and can start |
| 3 | D2 | May `check --fix` and `format` stop calling `sync_all` for each file they write? | Remove it (2,000 files in about 0.1 s, not 9.45 s; a power loss just after the run can lose the new text). Or keep it: only the benchmark row is added, not gated | Remove it | 01/02 | yes |
| 4 | N1 | How does the server learn that the client process named in `initialize` is gone? | `libc::kill(pid, 0)` on Unix, in one function with `#[allow(unsafe_code)]`; `libc` becomes a direct `cfg(unix)` dependency (it is in `Cargo.lock` already); Windows is a follow-up. Or `std::os::unix::process::parent_id()` only: no unsafe code, and `B2/T6/b2-T6-16` stays open, narrowed | `libc::kill` | 01/15 | yes |
| 5 | X-1 | A message whose JSON holds a lone UTF-16 surrogate escape: repair it or reject it? | Replace the escape with U+FFFD (same UTF-16 length) and use the message; reject only a body that is still no message. Or reject every such message: the server's text is then behind the editor's, and LSP has no request to ask for the document again | Replace a lone surrogate, reject the rest | 01/11 (critical `X-1`) | no: it is the spec's design choice, confirmed with the seams (1). The ticket starts on it; say so before the start only if the answer is "reject all" |
| 6 | M-2 | The red test of the critical `B2/T3/b2-T3-5` cannot fail on `main`: it needs the `Staged::new` / `commit` split, which 01/01 makes first with no change of behaviour. Is "red after the split, before the second check" accepted? | Accept. Or port the audit's timing repro (an 8 MB file and a poll) as a slow, flaky-prone test on `main` | Accept | 01/01 | no: the ticket starts with the `A5-1` red test and the split. The answer is needed before the ticket is accepted as done |
| 7 | D6(b) | In the browser Editor, may one linked folder lie inside another? | `rootOf` takes the longest matching root, so nested folders work. Or moving or opening a linked folder inside another is refused | Longest matching root | 02/03 | yes |
| 8 | graph ids | The new `turtle/graph` ids of blank nodes and literals are not compatible with ids an older page stored (a stored focus is then an unknown focus, which the request handles). Accept? | Accept the new form. Or keep reading the old form too | Accept; ids of IRI nodes do not change | 02/12 | yes, with the seams of spec 02 (1) |
| 9 | 02/13 | Is `WorkerHost` (one loop for the page's worker and VS Code for the Web) built? It closes no finding | Build it if the net change in source lines is negative (the ticket's rule). Or cut it now | Let the rule decide in the ticket | 02/13 only. 03/05 and 04/06 hold under both | no |

## Wave B (PRs 03, 04 and 05)

| # | Name | Question | Options | Recommendation | Blocks | Before the start |
|---:|---|---|---|---|---|---|
| 10 | D4 | Does `shacl.maxTriples: 0` (and `reasoning.maxTriples: 0`) mean "no limit"? The code skips every run at 0; the manifest, the schema and the README say "no limit" | 0 is no limit. Or 0 skips: no code changes, the three documents are corrected | 0 is no limit | 04/04; the table of 04/06 follows it | yes |
| 11 | D5 | Are the thirteen session-wide VS Code settings `window` scope? | `window`, and `manifest.test.mjs` follows. Or keep `resource`: 04/05 is not built and `B2/T8/b2-T8-9` stays open for a spec on per-folder settings | `window` | 04/05 | yes |
| 12 | D6(a) | A Neovim buffer with no project root: its own client, or the client of the parent folder? | Per-buffer isolation (needs a `root_dir` function that does not start a second client for a buffer). Or the parent folder as root: one client per folder | Per-buffer isolation; if a supported Neovim cannot start a client with no root, the ticket takes the parent folder and records the departure | 05/08 | yes |
| 13 | 03-A | Is a `didChange` with a lower version than the document's refused? | Refuse it whole, and count accepted changes in the result ID. Or also refuse an equal version. Or refuse nothing: only the revision counter is built | Refuse a lower version | 03/04 | yes |
| 14 | 03-B | Are the SPARQL extensions (`.rq`, `.sparql`, `.ru`) read in any letter case, like every other extension? | Any case (three tests in `kinds.rs` change). Or keep them exact | Any case | 03/12, 03/18 | yes |
| 15 | 03-C | Is the name `prefixes.ttl` exact on every volume? | Exact everywhere: `Prefixes.ttl` supplies nothing, also on macOS and Windows (a behaviour change, in the CHANGELOG). Or any letter case everywhere | Exact | 03/13 | yes |
| 16 | 03-D | In VS Code for the Web, who finds the JSON context files a document names? | The extension walks them; no protocol change. Or the server reports the contexts it did not get and the extension answers (one notification each way) | The extension | 03/16 | yes |
| 17 | 04-A | Do stored SHACL and reasoning results move with the text while the user types? | Map each stored range through the edit; a range the edit touches is left out. Or leave out every stored result of an edited document until the next run (about 40 lines) | Results move | 04/17 | yes |
| 18 | 04-B | In VS Code for the Web, who reads `turtle-lsp.json`? | The engine, through a new file layer (`Layers::set_file`, `Embedded::set_settings_file`, which joins the public interface); the TypeScript copy is deleted. Or a four-line union in the TypeScript copy; two readers stay | The engine | 04/06 | yes |
| 19 | 04-C | A client without code-action literal support: what does it get? | No code-action provider and an empty answer; delivery as commands is a follow-up. Or build command delivery now | No code actions | 04/08 | yes |
| 20 | 04-D | Where are `worker::Latest` (04/19) and `knowledge::Mirror` (04/21) built? They close no finding | In PR 04. Or in PR 12, then after PR 10 is merged (04/19 edits `shacl_validate.rs`, `server/shacl.rs`, `reasoning/worker.rs`). Or not in this plan | In PR 04; move only if PR 04 is late | 04/19, 04/21 | no |
| 21 | 05-A | How are the VS Code lifecycle faults tested in Node? | A stand-in for the `vscode` module (about 200 lines of test code). Or move each decision into a pure function and test that | The stand-in; pure functions where one already fits | 05/01, which blocks 05/02 to 05/07 | yes |
| 22 | 05-B | How does the Neovim plugin bring XML ontology buffers back after `vim.lsp.enable`? | Wrap `vim.lsp.enable`. Or scan on `LspAttach` of `turtle_lsp` (misses the case with no Turtle buffer open) | Wrap `vim.lsp.enable` | 05/09 | yes |
| 23 | 05-C | Does `B2/T8/b2-T8-8` show in real VS Code for a single-folder window? | The first test of 05/04 settles it. If only multi-root: the same fix, and the maintainer may lower the severity. If not at all: the ticket reports it | Let the test decide | 05/04 | no |
| 24 | 05-D | How does `build.lua` find the binary it built? | Cargo's JSON messages (about 10 lines; every Cargo configuration). Or `--target-dir <plugin>/target` (one line; not a configured target triple) | Cargo's JSON messages | 05/13 | yes |
| 25 | M-3 | Merge order inside wave B | 03, then 05, then 04. Or 03, 04, 05 | 03, 05, 04 (the map says why) | the rebases of 04 and 05 | no |
| 26 | turbowl#22 | Where is the in-round cancel built? | In PR 04 (04/22) if turbowl#22 is released in time. Else PR 04's close-out moves it to 12/20. Else the next release | Follow the release; no PR waits | 04/22, 12/20 | no |

## Wave C (PRs 06, 07, 08 and 09)

| # | Name | Question | Options | Recommendation | Blocks | Before the start |
|---:|---|---|---|---|---|---|
| 27 | D7(c) | Are the project's `prefixes.ttl` prefixes offered in `.ofn` completion (with the `Prefix(…)` line added on accept)? | Yes. Or no: `B1/S5/S5b-5` closes as documented behaviour | Yes | 07/06 | yes |
| 28 | D7(d) | The outline's `detail` for a subject with many types | The label, else the first 3 types and `, … (+N)`. Or another cap | 3 types and `(+N)` | 07/11 | yes |
| 29 | D3(b) | Does the `jsonld-undefined-prefix` fix need `--unsafe-fixes`? | Yes: a plain `check --fix` never changes which IRI a compact name means. Or keep it safe: no code, the contract text and the README say that it rebinds compact IRIs | Yes | 08/03 | yes |
| 30 | rename refuses | A rename whose result does not read back as the renamed graph now returns an error where it returned a wrong edit. Accept this change of behaviour? | Accept (the CHANGELOG says so). The spec has no second design: the other answer is not to build the check | Accept: it is the subject of PR 09 | 09/01 and every ticket of PR 09 | yes |
| 31 | M-4, split of PR 09 | Is PR 09 (about 1,200 to 1,400 source lines, 40 bugs) split along its tracks? | One PR with two tracks. Or 09a (track X: tickets 01 to 10; 27 bugs) and then 09b (track J: tickets 11 to 14; 13 bugs) on top of it | Split, if one review of this size is too much; the proposal is in the map. Nothing is renumbered | the branch plan of PR 09 | yes |
| 32 | M-5 | Merge order inside wave C | 07, 06, 08, 09 (the plan's dependency order). Or any other | 07, 06, 08, 09 | the rebases | no |

## Wave D (PRs 10, 11 and 12)

| # | Name | Question | Options | Recommendation | Blocks | Before the start |
|---:|---|---|---|---|---|---|
| 33 | D3(a) | Does CLI `check` run reasoning when the settings enable it? | Yes: editor and `check` agree, and the `turbowl/` codes are known. Or no: documents only | Yes | 10/12 | yes |
| 34 | 10-A | Order of the sources of a SHACL result message | The shape's `sh:message`, else the constraint's or validator's, else the component's (SHACL 2.1.5). Or the reverse order the plan wrote | The specification's order. Users see it | 10/03 | yes |
| 35 | 10-B | The validator's step budget | An allowance for each root focus node. Or one global budget that grows with the focus nodes | Per root focus node. Users see it | 10/06 | yes |
| 36 | 10-C | A computed SPARQL target that is not in the data graph | A failure. Or validate it (L; a follow-up) | A failure | 10/19 | yes |
| 37 | 10-D | How does `--select` know the reasoning codes? | It accepts the `turbowl/` prefix. Or it lists the 17 rule codes | The prefix | 10/12 | yes |
| 38 | 10-E | XSD character class subtraction in `sh:pattern` | Translate it. Or report it as unsupported (smaller) | Translate | 10/22 | yes |
| 39 | 10-F | Does `shacl-misplaced` wait for the workspace index? | Yes: only the cross-file arm waits, a local finding gets its own code. Or no | Yes | 10/10 | yes |
| 40 | 10-G | Is `"1"^^xsd:boolean` in `?failure` true? | Yes. Or no | Yes | 10/19 | yes |
| 41 | D7(a) | RDF/XML `its:dir`: follow the RDF/XML 1.2 specification, away from `oxrdfxml`? | Follow 1.2 and update `oxrdfxml_departures`. Or keep: `A1/S4/S4-2` closes as by design, one sentence in the module doc | Follow 1.2 | 11/13 | yes |
| 42 | 11-A | The code of the warning for an ill-formed default language in a JSON-LD context | `invalid-language-tag`. Or `jsonld-context` (smaller) | `invalid-language-tag` | 11/03 | yes |
| 43 | 11-B | An attribute on `rdf:RDF` that the grammar refuses | An error (it blocks rename). Or a warning | An error. Users see it | 11/13 | yes |
| 44 | 11-C | `rdf:langString` with no language in OWL | An error. Or the OWL API's split at the last `@` | An error. Users see it | 11/17 | yes |
| 45 | 11-D | An empty query | Refused with the "unsupported" kind. Or a syntax error at the end of the text | "unsupported" | 11/08 | yes |
| 46 | 11-E | How far is one bad term definition isolated? | Only in the document's own context; a remote context still fails whole. Or in a remote context too | Own context only | 11/03 | yes |
| 47 | 11-F | The new limits: RDF/XML depth 16,384, triple-term depth 128, entity floor 1 MiB | These numbers. Or others | These | 11/14 | yes |
| 48 | D8(a) | Issue #217, the 10 ms JSON-LD keystroke on x86 | Measure after #219 and after the borrowed strings (11/18, 11/19); build the `@graph` splice (11/20) only if x86 is still over 10 ms. Or state the reference hardware in `docs/specs/jsonld.md` and close 11/20 unbuilt | Measure first | 11/18 to 11/20 | no (the numbers of 11/18 and 11/19 come first) |
| 49 | 11-G | If the splice is not built: does the JSON-LD budget become the portable allocation ratio? | Yes, plus 10 ms on a named machine. Or keep 10 ms on every machine | It is the second branch of D8(a); decide with it | 11/21 (the close-out), issue #217 | no |
| 50 | M-6 | If 11/20 is built, where? It must come after 12/17 (`src/oracle.rs`, `tests/chaos.rs`), and 12/19 waits for PR 11's merge | A PR of its own on `main` after PR 12 (two L tickets, 20a and 20b). Or inside PR 11, and 12/17 rebases on it | Its own PR; PR 11's close-out does not wait for it. The tickets now say this | 11/20, 11/21, 12/17 | no |
| 51 | D3(c) | A file named on the command line and skipped (over 50 MB, unreadable) | Exit 2, as `--help` says; a file skipped by a scan stays 0. Or change the help text to 0 | Exit 2 | 12/16 | yes |
| 52 | D7(b) | OWL/XML: an absolute IRI whose dot segments the reader removes | A warning with the reader's code. Or by design: `B1/S6/S6-N3` closes | Warn | 12/15 | yes |
| 53 | D8(b) | Replace the formatter's own Turtle grammar (`features::format::Cst`)? | Defer. Or do it now | Defer; the grammar table of 12/09 is the guard | nothing | no |
| 54 | 12-A | A cache written by the released version | A context is still found under its old name; an old JSON-LD import copy is fetched again. Or keep old import copies, with their possible wrong content | Fetch again. Users see it | 12/03 | yes |
| 55 | 12-B | A context written relative to a catalog-mapped file | Found beside the file. Or the import is reported as truncated | Found beside the file | 12/04 | yes |
| 56 | 12-C | A failed import of an import | A warning on the importing line. Or information level | A warning. Users see it | 12/07 | yes |
| 57 | 12-D | How does the Fetch fix know that an import is mapped to a web URL? | The worker's answer names such imports. Or a field on the public `Status` (a public type and five matches change) | The worker's answer | 12/02 | yes |
| 58 | 12-E | An empty HTTP 204 answer | It is a document. Or it is not | A document | 12/01 | yes |
| 59 | PR 12 last | PR 12 merges after PRs 10 and 11: its ticket 19 edits their files only after their merge | This order. Or drop 12/19 to a later release | This order | 12/19, 12/21 | no |

## Section 6 of the plan, by row

| Row | Parts | Decisions here |
|---|---|---|
| D1 | one | 2 |
| D2 | one | 3 |
| D3 | (a) `check` runs reasoning, (b) unsafe JSON-LD fix, (c) exit code of a skipped named file | 33, 29, 51 |
| D4 | one | 10 |
| D5 | one | 11 |
| D6 | (a) Neovim, (b) browser | 12, 7 |
| D7 | (a) `its:dir`, (b) dot segments, (c) `.ofn` prefixes, (d) outline cap | 41, 52, 27, 28 |
| D8 | (a) #217, (b) formatter grammar | 48 (with 49 and 50), 53 |
