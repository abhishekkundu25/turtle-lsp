# 06: A folder walk skips a deep branch and stops at its budget

**What to build:** spec part 2 (B2/T10/b2-T10-19, B2/T10/b2-T10-20). The
two walkers of `web/app/files.js` each mix up their two limits.

- b2-T10-19, `walkHandle` (~:61-83): a folder deeper than `limits.depth`
  sets `truncated` and is skipped, which is right, but the caller one
  level up then reads `truncated` as "the scan budget is spent" and
  returns (~:76). A deep branch that comes before `top.ttl` makes Open
  Folder in Place leave `top.ttl` out. Keep two states: `deep` (a branch
  was skipped; the walk goes on with its siblings) and `spent` (the scan
  budget is used; every level returns). `skipped` is 1 when one of them is
  set, as today.
- b2-T10-20, `walkDropped` (~:30-52): a walk that hits `limits.scan`
  returns from one entry, and the loops over `readEntries` batches above
  it go on reading (~:44-48). Check the budget before each `readEntries`
  call and leave every loop when it is spent.

**Blocked by:** none. **Status:** todo. **Size:** S (about 15 source lines).

Files: `web/app/files.js` (the two walkers), `web/test/app-modules.test.mjs`.

- [ ] Red, b2-T10-19: `web/test/app-modules.test.mjs`, "a folder walk
  skips a branch past the depth limit and keeps the files after it", beside `walking a
  folder opened in place takes known files, skips hidden folders and
  node_modules, and stops at the limits` (~:261): a stand-in handle whose
  entries give a two-level folder and then `top.ttl`, `limits.depth: 1`:
  the entries hold `top.ttl` and `skipped` is 1. Fails on `main`
  (`entries: []`).
- [ ] Red, b2-T10-20: in the same file, "a dropped folder is read no
  further than the scan limit", beside `walking a dropped tree ends at the scan and
  depth limits instead of reading everything` (~:249): one folder whose
  reader gives ten batches of one file, `limits.scan: 2`: `readEntries`
  is called at most 2 times. Fails on `main` (11 calls).
- [ ] Class test in the same file: for generated trees (width, depth and
  batch size varied) and every budget from 1 to the tree's size: the walk
  reads at most `scan` entries and one batch more, never returns an entry
  deeper than `depth`, and returns every known file that is within both
  limits in a walk with the budget above the tree's size.
- [ ] `timeout 120 node --test web/test/app-modules.test.mjs`.
