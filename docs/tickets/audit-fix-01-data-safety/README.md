# Tickets: audit fix 01, data safety

Spec: [docs/specs/audit-fix-01-data-safety.md](../../specs/audit-fix-01-data-safety.md).
Findings: [ROOT-CAUSE-PLAN.md](../../audits/2026-12-15/ROOT-CAUSE-PLAN.md)
(old PRs 1, 3, 4 and 5: F1a, F2a, F3a, F5a) and
[all-bugs.tsv](../../audits/2026-12-15/all-bugs.tsv). Lock files in **bold**.
Integration branch: `fix/audit-01-data-safety`. PR wave A, with
[audit-fix-02-browser-save](../audit-fix-02-browser-save/README.md).

Every fix ticket is red, then green: the first acceptance line is a test
made from the audit's repro that fails on `main` (the implementer shows it
red), then the smallest fix at the root cause, then the class test named in
the ticket. The benchmark ticket (02) and the class-test ticket (10) state
the run that must fail on `main` in its place; the close-out (16) has none. Sizes are changed source lines without tests: S under about 100, M
100 to 300, L over 300.

| # | Ticket | Findings | Status | Blocked by | Files |
|---|---|---|---|---|---|
| 01 | [A write-back replaces only the file it read](01-write-back.md) | A1/A5/A5-1, B2/T3/b2-T3-5 | done | — | **`src/cli/files.rs`** (`write_back` ~:525-570 and its tests), **`test/cli.test.mjs`** |
| 02 | [Writing 2,000 files takes about as long as checking them](02-write-speed.md) | — (P8; decision D2) | done, budget not measured | 01 | **`src/cli/files.rs`** (one line in `write_back`), `bench/perf.mjs` (new scenario) |
| 03 | [Every reader of a disk file drops the byte order mark](03-bom-readers.md) | A1/S2/S2-7, A1/S9/S9-2, A1/S5/S5-5 | done | — | `src/extensions/run_query.rs` (~:342), `src/settings.rs` (~:48), `src/ofn/expected.rs` (`word` ~:79-91), `test/bom.test.mjs` (new), `test/settings-file.test.mjs` |
| 04 | [Standard input replaces the file it names, through a link too](04-stdin-link.md) | A1/A5/A5-12 | done | 01 | **`src/cli/files.rs`** (`Targets::read` ~:112-133, the context filter ~:362-368), `test/cli-stdin.test.mjs` |
| 05 | [A JSON-LD key completion keeps the member's value](05-jsonld-key-value.md) | B2/T2/T2-01 | done | — | **`src/features/completion/jsonld.rs`** (`scan` ~:502-640, its tests), `test/jsonld.test.mjs` |
| 06 | [JSON-LD completion reads the member the parser reads](06-jsonld-path.md) | A1/S3/S3-09, A1/S3/S3-14, B1/S3/S3-N4 | done, budget not measured | 05 | `src/jsonld/json.rs` (`path_to`, new), `src/jsonld/json/tests.rs`, **`src/features/completion/jsonld.rs`** (`scan` deleted, ~:108-118) |
| 07 | [A key slot offers only keys that fit the object](07-jsonld-offers.md) | B2/T2/T2-10, B2/T2/T2-11, A1/A2/A2-12 | todo | 06 | **`src/features/completion/jsonld.rs`** (candidates ~:150-215), `src/jsonld/source.rs`, **`src/jsonld/expand.rs`** (opaque spans) |
| 08 | [A prefix is added to the context in force](08-jsonld-context-edit.md) | A1/A2/A2-11, A1/S3/S3-15, B2/T2/T2-07, B2/T3/b2-T3-8 | todo | 06 | `src/jsonld/context_edit.rs`, **`src/features/completion/jsonld.rs`** (the edit closure ~:229-245), `src/features/quickfix.rs` (~:464-486, ~:670-694) |
| 09 | [Trimming a JSON-LD label edits its `@value`](09-label-trim.md) | B2/T3/b2-T3-4 | done | — | `src/features/curation.rs` (`string_token` ~:694-732, `whitespace` ~:654-680), **`src/jsonld/expand.rs`** (only if the `@value` span is missing), **`test/cli.test.mjs`** |
| 10 | [Class test: accepting any JSON-LD completion keeps the document](10-jsonld-sweep.md) | — (class test of 05-08) | todo | 05, 06, 07, 08 | `tests/chaos.rs` (beside `xml_completions_keep_the_parse` ~:793) |
| 11 | [One bad message does not end the server](11-wire-frames.md) | B1/S3/X-1 (+dup B1/S8/X1), B2/T6/b2-T6-11 | done | — | **`src/server/wire.rs`** (`read` ~:86-95, `initialize_finish` ~:195-206, tests), `test/protocol-errors.test.mjs` |
| 12 | [Two revisions of one file are two documents](12-doc-key.md) | B2/T6/b2-T6-7 (decision D1) | done | — | `src/workspace/uri.rs` (`normalize_uri` ~:79-86, `file_key` new), **`src/workspace.rs`** (~:399, ~:438-480, ~:590-644), `src/workspace/document.rs` (~:29), **`src/workspace/contexts.rs`** (~:23, ~:89, ~:221: the call only), `src/features/navigation/jsonld.rs` (six calls), **`src/server.rs`** (~:1467-1490), **`src/workspace/tests.rs`**, **`src/server/tests.rs`** |
| 13 | [One source per file: the buffer, else the disk copy, else the import](13-active-layer.md) | B2/T1/b2-T1-11, A1/A5/A5-10, A1/S9/S9-1 | done | 12 | **`src/workspace.rs`** (~:446-460, ~:594-606, ~:632), `src/knowledge/update.rs` (~:205-258), `src/knowledge.rs`, `src/extensions/query.rs` (~:113-138), `src/knowledge/tests.rs`, **`src/workspace/tests.rs`**, **`src/server/tests.rs`**, `test/{reasoning,imports}.test.mjs` |
| 14 | [The same file under another state or spelling gives the same result](14-identity-leftovers.md) | B2/T5/b2-T5-8, B1/S3/X-2 | done | 12, 13 | `src/features/shacl_validate.rs` (~:263), **`src/workspace/contexts.rs`** (~:217-222), **`src/workspace/tests.rs`** |
| 15 | [The server ends when the client process is gone](15-client-process.md) | B2/T6/b2-T6-16 (decision N1) | done | 11 | **`src/server.rs`** (`configure` ~:244, `run` ~:463-505, `main_loop` ~:667-674), `src/server/client_process.rs` (new), `Cargo.toml`, `Cargo.lock`, `web/engine/Cargo.lock` (its `turtle-lsp` entry), `test/resources.test.mjs` |
| 16 | [Close-out](16-close-out.md) | — | todo | 01-15 | `CHANGELOG.md`, `ARCHITECTURE.md`, `README.md`, `AGENTS.md`, the spec, this README |

## How the lock files stay apart

- **`src/cli/files.rs`**: 01 rewrites `write_back` (~:525-570) and adds
  tests beside `write_back_refuses_a_file_that_changed_since_it_was_read`
  (~:632). 02 removes one line inside the new `write_back`, after 01. 04
  edits `Targets::read` (~:112-133) and the context filter (~:362-368),
  after 01. One lane, in order.
- **`src/features/completion/jsonld.rs`**: 05 edits the forward run in
  `scan` (~:591-605). 06 deletes `scan`, `Frame`, `Expect` and
  `is_bare_token` (~:455-650) and changes the head of `complete_cut`
  (~:108-118). 07 edits the candidates (~:150-215). 08 edits the edit
  closure (~:229-245). 05, then 06; 07 and 08 after 06, separate hunks.
- **`src/server.rs`**: 12 edits `diagnostics_for` (~:1467-1490, the
  `cached_import` read). 15 edits `configure` (~:244), `run` (~:463-505) and
  one new `select!` arm in `main_loop` (~:667-674). 11 does not edit this
  file. Separate hunks.
- **`src/server/wire.rs`**: 11 only. 15 adds no code here: its watcher is a
  new file, with one new `mod` line in `src/server.rs`.
- **`src/workspace.rs`**: 12 replaces the `cached_import` flag (~:399,
  ~:446-471, ~:596, ~:632). 13, after 12, changes what a SPARQL buffer
  supersedes (~:450-460) and what `close_doc` and `sync` do for it
  (~:594-606, ~:632).
- **`src/workspace/tests.rs`**: 12 adds tests beside
  `normalize_uri_is_stable` (~:116) and
  `cached_imports_are_analyzed_but_not_registered` (~:202). 13 rewrites the
  second half of `sparql_documents_are_recognised_and_never_feed_the_index`
  (~:362). 14 adds one test beside
  `aliased_spellings_of_a_context_file_reach_its_users` (~:1781).
- **`src/workspace/contexts.rs`**: 12 changes the three calls that make a
  context file's key (~:23, ~:89, ~:221) to `file_key`, with no change of
  behaviour. 14, after it, changes what `context_changed` compares
  (~:217-222).
- **`src/server/tests.rs`**: 12 and 13 each add one test at the end of the
  file, in order.
- **`src/jsonld/expand.rs`**: 09 (wave 1) may add the span of a `@value`
  string where a value object is read; 07 (wave 3) records the span of a
  `@json` value. Separate hunks, one lane, in order.
- **`test/cli.test.mjs`**: 01 adds a test beside ~:547, 09 beside ~:194.
  Both are in wave 1 of one lane: separate places.
- **No file is in both lanes.** `src/extensions/run_query.rs` is lane A
  only (03 edits the read at ~:342): ticket 12 keeps `normalize_uri`'s name
  and signature for the document key, so the calls at ~:326 and ~:516 do
  not change. `src/features/navigation/jsonld.rs` is lane B only (12
  renames six calls); its token scan at ~:144 is a follow-up of lane A and
  is not edited here. This was checked with a script over the `Files:`
  lines of the tickets: the two lanes' sets do not meet.

## Lanes and waves

Two implementers, one lane each. The lanes share no source file and no test
file, so they can merge into the integration branch in any order.

- **Lane A, CLI and JSON-LD:** 01-10. Files under `src/cli/`,
  `src/jsonld/`, `src/features/{completion/jsonld,curation,quickfix}.rs`,
  `src/extensions/run_query.rs`, `src/settings.rs`, `src/ofn/expected.rs`,
  `tests/chaos.rs`, `bench/perf.mjs`.
- **Lane B, server and workspace:** 11-15. Files under `src/server/`,
  `src/server.rs`, `src/workspace/`, `src/workspace.rs`, `src/knowledge/`,
  `src/knowledge.rs`, `src/extensions/query.rs`,
  `src/features/shacl_validate.rs`, `Cargo.toml`.

| Wave | Lane A | Lane B |
|---|---|---|
| 1 | 01, 03, 05, 09 | 11, 12 |
| 2 | 02, 04, 06 | 13, 15 |
| 3 | 07, 08 | 14 |
| 4 | 10 | — |
| 5 | 16 (one implementer, after both lanes) | |

The five critical bugs are closed in waves 1 and 2: b2-T3-5 (01), T2-01
(05), X-1 (11), b2-T6-7 (12), b2-T1-11 (13). A decision that is not yet
approved blocks only its own ticket: D2 blocks 02, D1 changes 12, N1 blocks
15. No critical waits for a decision except b2-T6-7, whose red test and key
change hold under both answers to D1.

## Follow-ups known before the work

- The interval between `commit`'s stamp check and the rename in
  `write_back` (01): an exchange rename closes it; platform code.
- Parallel write-back (02), only if the `cli-format-write` budget fails.
- A `DocKey` type for the workspace's maps and a `PhysicalPath` (12): the
  key is right once `normalize_uri` is; the type would make a wrong key a
  compile error. PR 03 changes the same maps and may take it.
- The token scans of `jsonld::context_edit` (`Tokens`) and
  `features::navigation::jsonld` (~:144) on `json::path_to` (06, 08).
- The client-process watcher on Windows (15).
- Guards around more phases of the main loop (O12 of the plan): no audit
  row and no repro; PR 04 moves those state groups.
- `protocol:content-length-limit` (`test/protocol-errors.test.mjs` ~:250),
  if the new frame reader does not make it pass (11).

## Coverage

27 distinct bugs: 5 critical, 3 high, 12 medium, 7 low, plus 1 merged
duplicate (`B1/S8/X1`, with `B1/S3/X-1`). `A1/A5/A5-1` counts as low (the
maintainer's correction; the TSV still says critical). Checked with the
script below, run from the repository root: it builds the expected set from
ROOT-CAUSE-PLAN.md (the F1, F2, F3 and F5 lists, cut to old PRs 1, 3, 4 and
5 by the counts of section 4), reads the Findings column of this table, and
fails when an ID is missing, is in two tickets, or is not a row of
`all-bugs.tsv`.

<details><summary>The script (the same in both wave A READMEs; the argument names the PR)</summary>

```sh
python3 - 01-data-safety <<'PY'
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

Last run, 16 December 2026: `01-data-safety 27 bugs: 5 critical, 3 high, 12 medium, 7 low | tickets: 16`.

The whole plan (all 12 PRs, each open bug in exactly one ticket) is checked by
`python3 -I docs/audits/2026-12-15/coverage.py`; its last output, the PR waves
and the files shared between PRs are in [the map](../audit-fix/README.md).
