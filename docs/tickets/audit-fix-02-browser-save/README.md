# Tickets: audit fix 02, browser save

Spec: [docs/specs/audit-fix-02-browser-save.md](../../specs/audit-fix-02-browser-save.md).
Findings: [ROOT-CAUSE-PLAN.md](../../audits/2026-12-15/ROOT-CAUSE-PLAN.md)
(old PRs 2 and 11: F4a, F4b) and
[all-bugs.tsv](../../audits/2026-12-15/all-bugs.tsv). Lock files in **bold**.
Integration branch: `fix/audit-02-browser-save`. PR wave A, with
[audit-fix-01-data-safety](../audit-fix-01-data-safety/README.md).

Every fix ticket is red, then green: the first acceptance line is a test
made from the audit's repro that fails on `main` (the implementer shows it
red), then the smallest fix at the root cause, then the class test named in
the ticket. The class-test ticket (07) names the rows that must fail on
`main`; the refactor (13) and the close-out (14) have no red test and say
what holds them. Sizes are changed source lines without tests: S under about 100, M
100 to 300, L over 300. No ticket is L.

| # | Ticket | Findings | Status | Blocked by | Files |
|---|---|---|---|---|---|
| 01 | [Opening the same folder again keeps unsaved edits](01-reopen-folder.md) | B2/T10/b2-T10-7 | done (168f02ac) | — | **`web/app/editor.js`** (`addFile` ~:142-148, `importEntries` ~:646-675, `openInPlace` ~:683-705), `web/app/files.js` (`refreshed`, new), `web/test/editor.test.mjs`, `web/test/app-modules.test.mjs` |
| 02 | [A browser save that failed is said, and leaving asks](02-failed-browser-save.md) | B2/T10/b2-T10-8 | done (fc455485, 7ba00587, bc53c69a) | 01 | **`web/app/editor.js`** (`saveAll` ~:792-798, `beforeunload` ~:1707-1709), `web/app/workspace-store.js` (`atRisk`, new getter ~:266), `web/test/editor-workspace.test.mjs` |
| 03 | [A linked folder moved into another keeps its disk folder](03-linked-roots.md) | B2/T10/b2-T10-11 (decision D6b) | done (fb638bf1) | 02 | **`web/app/editor.js`** (`rootOf` ~:113-116), `web/test/editor.test.mjs` |
| 04 | [Replace All replaces every match](04-replace-all.md) | B2/T10/b2-T10-4 | done (879b56ca) | — | `web/app/search.js` (~:9-10, ~:86-123, ~:186-198, ~:238), `web/test/editor-search.test.mjs` |
| 05 | [A fetched import is valid in its syntax and keeps its base](05-fetch-import.md) | B2/T10/b2-T10-9, B2/T10/b2-T10-10 | done (1617dd72) | 03 | **`web/app/editor.js`** (`fetchImport` ~:849-889), `web/test/editor.test.mjs` |
| 06 | [A folder walk skips a deep branch and stops at its budget](06-folder-walks.md) | B2/T10/b2-T10-19, B2/T10/b2-T10-20 | done (306f0a64) | — | `web/app/files.js` (`walkDropped` ~:30-52, `walkHandle` ~:61-83), `web/test/app-modules.test.mjs` |
| 07 | [Class test: no fault loses typed text without a word](07-persistence-faults.md) | — (class test of 01-03) | done (157dd820) | 01, 02, 03 | `web/test/editor-persistence.test.mjs` (new) |
| 08 | [One recovery path for the language server in the page](08-host-recovery.md) | B2/T10/b2-T10-12, B2/T10/b2-T10-13, B2/T10/b2-T10-21 | done (66d9d822) | — | `web/app/lsp-host.js` (`track` ~:201-204, `run` ~:213-247, `received` ~:313-315), `web/app/lsp-worker.js` (~:113), `web/app/editor-lsp.js` (`died` ~:90-110), **`web/app/editor.js`** (the diagnostics handler ~:1607-1614), `web/test/host.test.mjs`, `web/test/editor-startup.test.mjs` |
| 09 | [A view shows the document it is for](09-views-follow-documents.md) | B2/T10/b2-T10-3, B2/T10/b2-T10-2 | done (4013a1c5) | 05 | **`web/app/editor.js`** (the content listener ~:160-165, `removeFile` ~:173-188, `renderOutline` ~:624-640), `web/app/query-pane.js` (~:221-261), `web/test/editor.test.mjs`, `web/test/editor-query.test.mjs` |
| 10 | [The Toolbox drops a removed file's problems at once](10-toolbox-removed-file.md) | B2/T10/b2-T10-5 | done (ba517441) | — | `web/app/app.js` (`showLocation` ~:576-585, the remove handler ~:697-706), `web/test/toolbox.test.mjs` |
| 11 | [The graph page: loops, cycles, pages and marks](11-graph-page.md) | B2/T10/b2-T10-16, B2/T10/b2-T10-17, B2/T10/b2-T10-18, B2/T10/b2-T10-22 | done (a0888158) | — | `web/app/graph/model.js` (`triplesOf` ~:76-88, `diagnosticMarks` ~:145-168), `web/app/graph/tree.js` (~:28-64, ~:130-141), `web/test/graph-ui.test.mjs` |
| 12 | [`turtle/graph` ids name the node, not its position](12-graph-ids.md) | A1/S10/S10-4 | done (29170e10, 567026ab) | — | `src/extensions/graph.rs` (`Key` ~:476-507), `test/graph.test.mjs`, `web/test/graph-engine.test.mjs` |
| 13 | [One pump for the page's worker and VS Code for the Web (`WorkerHost`)](13-worker-host.md) | — (O13; refactor) | done (495071fb) | 08 | `web/app/lsp-host.js`, `web/app/lsp-worker.js`, `editors/vscode/src/web/handler.ts`, `web/test/host.test.mjs` (source lines 813 → 762 across the three modules) |
| 14 | [Close-out](14-close-out.md) | — | done (this close-out) | 01-13 | `CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`, `docs/specs/web-editor.md`, the spec, this README |

## How the lock files stay apart

- **`web/app/editor.js`** is in six tickets. Five of them are one lane, in
  order: 01 (`addFile`'s branch for a file that exists ~:142-148,
  `importEntries` ~:646-675, `openInPlace` ~:683-705), then 02 (`saveAll`
  ~:792-798 and the `beforeunload` listener ~:1707-1709), then 03 (`rootOf`
  ~:113-116), then 05 (`fetchImport` ~:849-889), then 09 (the content
  listener in `addFile` ~:160-165, `removeFile` ~:173-188, `renderOutline`
  ~:624-640). 08, in the other lane, edits only the diagnostics handler in
  `startServer` (~:1607-1614): a hunk more than 700 lines from any hunk of
  01-05 and 900 from 09's.
- **`web/app/files.js`**: 01 adds one exported function at the end of the
  file; 06 edits the two walkers (~:30-83). Separate hunks, two lanes.
- **`web/test/editor.test.mjs`**: 01 and 03 add tests beside the `inPlace`
  tests (~:652-905), 05 beside the fetch tests (~:1099-1135), 09 beside
  `Go to File finds symbols…` (~:489). One lane.
- **`web/test/app-modules.test.mjs`**: 01 adds a test for `refreshed`
  beside `one set of limits…` (~:155); 06 edits the walk tests
  (~:233-270). Separate places.
- `web/app/lsp-host.js` and `web/app/lsp-worker.js`: 08, then 13.
  `editors/vscode/src/web/handler.ts` is in 13 only.
- The Rust file of 12 is in no other ticket of this PR and in no ticket of
  PR 01.

## Lanes and waves

Two implementers. Lane A owns `web/app/editor.js` but for one hunk.

- **Lane A, the workspace in the page:** 01, 02, 03, 05, 09, then 07.
- **Lane B, the modules around it:** 04, 06, 08, 10, 11, 12, then 13.

| Wave | Lane A | Lane B |
|---|---|---|
| 1 | 01 | 04, 06, 08, 10, 11, 12 (files disjoint; any order) |
| 2 | 02 | 13 (after 08) |
| 3 | 03 | |
| 4 | 05, then 09 | |
| 5 | 07 | |
| 6 | 14 (one implementer, after both lanes) | |

The two critical bugs are closed in waves 1 and 2 (01, 02). Decision D6b
changes only ticket 03.

## Departures from the plan

- **02.** In Chrome a reload during the 300 ms pause could end the page
  before the revision checks completed, so a write that only waits for
  its timer is not safe. `atRisk` is therefore true whenever `unsaved`
  is not empty, also for the owner: a reload right after typing asks
  first. This replaces the plan's "no question inside the debounce"
  (spec story 7). A first version kept the waiting batch in the layout
  record on `pagehide` and restored it on load; review found that a page
  which stayed after `pagehide` restored stale text over newer revisions,
  and that a read-only tab asked for files it had not edited. That
  mechanism was removed. Save All uses the result
  of `flush()` after a retry. Only `beforeunload` needs the `atRisk`
  getter.
- **07.** All 38 applicable cases fit in one file. On the base, reopening
  a linked folder lost the edit, moving it produced a false deletion
  warning, and refused browser storage gave both “No unsaved changes” on
  Save All and no warning on reload. On the branch, six cases checked the
  original file on disk, 23 recovered the text after reload and nine kept
  the text after cancelling a reload.
- **09.** Monaco's sticky scroll asks for symbols independently. The
  request-count test turns it off to measure the Outline alone.
- **11.** For each severity the graph sorts the starts and keeps the
  furthest end seen so far. One binary search suffices for each severity.
- **12.** Equal literal triples in a document get an occurrence number.
  The new ids also exposed file names to graph search. Commit `567026ab`
  limits search to names, labels and IRIs.
- **13.** Both workers now use `WorkerHost`. The three source modules
  went from 813 to 762 lines, so the refactor met its deletion rule.

## Follow-ups

- **02.** Spec story 7 (no question when leaving right after typing)
  needs a write that Chrome completes after the page is gone. Neither a
  write started at `beforeunload` nor a batch kept in the layout record
  did that safely.
- PR 03's ticket 05 and PR 04's ticket 06 can use the shared `WorkerHost`.
- An anonymous blank node's `turtle/graph` id still changes when a blank
  node is added above it in the same file (12): the parser numbers them in
  order.
- A file deleted on disk while its folder is linked stays in the workspace
  after a reopen (01).
- A three-way merge for a `conflict` (01): today the buffer is kept and
  Save asks.
- PR 03 (wave B) edits `showLocation` in `web/app/app.js` (b2-T10-6) and
  `change`, `initialize` and `restart` in `web/app/lsp-host.js`
  (b2-T10-14) after tickets 10 and 08 here: file overlap only, no code of
  this PR waits for it.
- PR 05 (wave B) edits the VS Code graph webview
  (`editors/vscode/src/graph.ts`, `graph-webview.js`), which loads the
  modules of ticket 11 and reads the ids of ticket 12.

- Review note (not fixed, low): on a first visit with no stored workspace, the sample files are written after the 300 ms pause, so leaving in that pause asks once.

## Validation (16 December 2026)

The checks ran on `157dd820`, one at a time, with `timeout 120` on each
test run. Native builds used release mode without LTO, as in CI.

| Check | Result |
|---|---|
| Release build, `cargo fmt --check`, Clippy on all targets with warnings denied | Passed |
| Rust library and public interface | 1,666 ordinary tests, 65 timing tests run serially and 1 doctest passed |
| `test/graph.test.mjs` | 11 passed |
| `node web/build.mjs` | Passed with four unused-code warnings. Engine gzip 3,817,378 bytes of 3,900,000 |
| All 23 `web/test/*.test.mjs` files, including Chrome and the CSP checks | 356 passed, no skips (on `157dd820`; the review fix `7ba00587` adds 3 tests to `editor-workspace.test.mjs`: 20 of 20 pass there, and `editor-persistence` 38 of 38, `app-modules` 37 of 37 and the reload and save tests of `editor.test.mjs` pass on `bc53c69a`) |
| VS Code build and type check | Passed |
| VS Code Node tests in 11 files | 156 passed, no skips |
| VS Code for the Web in Chrome | 13 checks passed |
| Coverage and changelog | All 19 findings in the ticket table, each once under Unreleased |

Only `web/test/editor.test.mjs` needed two runs. The name patterns selected
tests 1–22 (sample workspace through dragging a file onto a folder, 63 s)
and 23–44 (Copy Path through dropping a folder from the desktop, 72 s).
The tests used local responses and a cached VS Code runtime. The local
server stopped and the temporary Chrome profiles, including the test
folders in OPFS, were removed.

| Budget | Result |
|---|---|
| Diagnostic range reads for 500, 1,000 and 2,000 nodes | 500, 1,000 and 2,000 reads. Each doubling cost 2×, below 2.2× |
| Outline requests during 20 rapid keystrokes | 1 visible, 0 hidden |
| Search rows | At most 2,000 per file and 10,000 in all. Replace All reached matches beyond both limits |
| Dropped folder with a scan limit of 2 | 1 call to `readEntries` for the folder and its first file |
| Host after opening and closing 100 documents | 0 retained diagnostic entries |
| Keystroke to diagnostics, six keys per case | Graph closed, median 16 ms and max 31 ms. Graph beside the editor, median 13 ms and max 20 ms (limit 1 s) |
| Drawing 2,000 nodes | Median 1.20 ms (limit 16 ms), max 2.30 ms |

`bench/web-track.mjs` checked the resulting text on every run. On Node
26.10.0 (macOS arm64), 16 pairs alternated which host ran first. Each
number below is the median of 16 p50s in ms, with their range. Each p50
covers three runs on a fresh 100,000-line document.

| Document tracking | `main` at `8d0766c5` | `157dd820` |
|---|---|---|
| 200 keystrokes on the last line | 18.44 (15.98–26.21) | 18.82 (16.67–25.96) |
| Replace All, 10,000 changes | 5.86 (5.01–8.06) | 6.10 (5.22–7.29) |

Both differences were within the run-to-run spread. The tests had ended
but the shared machine still reported a one-minute load of 18.79 on 12
cores. These figures are provisional. Repeat on a quiet machine to
confirm the timing budget.

## Coverage

19 distinct bugs: 2 critical, 7 high, 8 medium, 2 low; no merged duplicate.
Checked with the script below, run from the repository root: it builds the
expected set from ROOT-CAUSE-PLAN.md (the F4 list, cut to old PRs 2 and 11
by the counts of section 4), reads the Findings column of this table, and
fails when an ID is missing, is in two tickets, or is not a row of
`all-bugs.tsv`.

<details><summary>The script (the same in both wave A READMEs; the argument names the PR)</summary>

```sh
python3 - 02-browser-save <<'PY'
import csv, re, sys
from collections import Counter
A = "docs/audits/2026-12-15/"
rows = {f"{r['audit']}/{r['report']}/{r['id']}": r["severity"]
        for r in csv.DictReader(open(A + "all-bugs.tsv"), delimiter="\t", quoting=csv.QUOTE_NONE)}
rows["A1/A5/A5-1"] = "low"  # the maintainer's correction
# Old PR of ROOT-CAUSE-PLAN.md section 4 -> (foundation, C/H/M/L of section 4, bugs).
OLD = {
  1: ("F1", "2/0/1/2", "A1/A5/A5-1 B2/T3/b2-T3-5 A1/S2/S2-7 A1/S5/S5-5 A1/S9/S9-2"),
  3: ("F2", "2/1/3/1", "B2/T6/b2-T6-7 B2/T1/b2-T1-11 A1/A5/A5-10 A1/S9/S9-1 A1/A5/A5-12 B2/T5/b2-T5-8 B1/S3/X-2"),
  4: ("F3", "1/0/2/0", "B1/S3/X-1 B2/T6/b2-T6-11 B2/T6/b2-T6-16"),
  5: ("F5", "1/2/6/3", "B2/T2/T2-01 A1/A2/A2-12 B2/T2/T2-10 A1/S3/S3-09 A1/A2/A2-11 B2/T2/T2-07 B2/T2/T2-11 "
                       "B2/T3/b2-T3-4 B2/T3/b2-T3-8 A1/S3/S3-14 A1/S3/S3-15 B1/S3/S3-N4"),
  2: ("F4", "2/4/2/0", "B2/T10/b2-T10-7 B2/T10/b2-T10-8 B2/T10/b2-T10-4 B2/T10/b2-T10-9 B2/T10/b2-T10-10 "
                       "B2/T10/b2-T10-11 B2/T10/b2-T10-19 B2/T10/b2-T10-20"),
  11: ("F4", "0/3/6/2", "B2/T10/b2-T10-3 B2/T10/b2-T10-12 B2/T10/b2-T10-13 B2/T10/b2-T10-2 B2/T10/b2-T10-5 "
                        "B2/T10/b2-T10-16 B2/T10/b2-T10-17 B2/T10/b2-T10-18 B2/T10/b2-T10-22 B2/T10/b2-T10-21 A1/S10/S10-4"),
}
PRS = {"01-data-safety": [1, 3, 4, 5], "02-browser-save": [2, 11]}
DUPS = {"B1/S8/X1": "B1/S3/X-1"}
ID = re.compile(r"(?:A1|B1|B2)/[A-Za-z0-9]+/[A-Za-z0-9-]+")
plan = open(A + "ROOT-CAUSE-PLAN.md").read()
sec2 = plan.split("## 2. The 12 Foundations")[1].split("## 3. Built on the Foundations")[0]
parts = re.split(r"^### (F\d+) — ", sec2, flags=re.M)
found = {parts[i]: set(ID.findall(parts[i + 1].split("- **IDs closed")[1].split("- **Property test")[0]))
         for i in range(1, len(parts), 2)}
tsv = {k: r["severity"] for k, r in ((f"{r['audit']}/{r['report']}/{r['id']}", r) for r in
       csv.DictReader(open(A + "all-bugs.tsv"), delimiter="\t", quoting=csv.QUOTE_NONE))}
order = ["critical", "high", "medium", "low"]
slug = sys.argv[1]
expected = []
for n in PRS[slug]:
    f, counts, ids = OLD[n]
    ids = ids.split()
    assert all(i in rows for i in ids), [i for i in ids if i not in rows]
    assert set(ids) <= found[f], (n, set(ids) - found[f])
    c = Counter(tsv[i] for i in ids)  # section 4 counts use the TSV's severities
    assert "/".join(str(c[s]) for s in order) == counts, (n, c)
    expected += ids
table = [l for l in open(f"docs/tickets/audit-fix-{slug}/README.md") if re.match(r"\| \d\d \|", l)]
seen = Counter()
for l in table:
    cell = l.split("|")[3]
    for i in ID.findall(cell):
        if i in DUPS:
            assert DUPS[i] in ID.findall(cell), f"{i} is not with its primary"
        else:
            seen[i] += 1
assert not [i for i, n in seen.items() if n > 1], "in two tickets"
assert set(seen) == set(expected), (set(expected) - set(seen), set(seen) - set(expected))
c = Counter(rows[i] for i in seen)
print(slug, len(seen), "bugs:", ", ".join(f"{c[s]} {s}" for s in order), "| tickets:", len(table))
PY
```

</details>

Last run, 16 December 2026: `02-browser-save 19 bugs: 2 critical, 7 high, 8 medium, 2 low | tickets: 14`.

The whole plan (all 12 PRs, each open bug in exactly one ticket) is checked by
`python3 -I docs/audits/2026-12-15/coverage.py`; its last output, the PR waves
and the files shared between PRs are in [the map](../audit-fix/README.md).
