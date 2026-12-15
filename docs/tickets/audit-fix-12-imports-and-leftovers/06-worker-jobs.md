# 06: Import jobs: retries add up, and an empty request stops the queue

**What to build:** spec decision 6. Findings: `B2/T7/b2-T7-2`,
`B2/T7/b2-T7-6`. Both are in how `Imports` hands jobs to its worker
(`src/imports/mod.rs`, `src/imports/worker.rs` `worker` ~:58-101).

- b2-T7-2: a job has one optional import to fetch again. Two Fetch
  commands in quick succession keep only the last
  (`Imports::fetch` ~:520-525 overwrites it; the worker merges jobs with
  `Option::or`, ~:63-66), so only one failure leaves the five-minute
  memo. The field is a list in `Job` (~:107-112) and in `Imports`
  (~:303): `fetch` pushes, `sync` takes it, the worker's merge extends
  it, and `resolve` (~:106-108) clears every listed failure.
- b2-T7-6: when the last import is removed, `sync` (~:448-458) raises
  the generation and returns, without telling the worker; the downloads
  still queued go on. The worker knows it was replaced only by a new job
  in its queue (~:78). `Imports` (~:277-304) and the worker share the
  latest generation (an atomic); `sync` stores it on every bump, and the
  worker stops between imports when it differs. No empty job is sent (it
  would scan the catalogs and answer a generation already applied). A
  request already on the wire is not cut.

PR 04's `worker::Latest` is not used: its README lists "the imports
worker on `worker::Latest`" as a follow-up, because this worker merges
replaced jobs.

**Blocked by:** none. **Status:** todo. **Size:** S (about 30 lines).

Files: **`src/imports/mod.rs`** (`Job` ~:107-112, `Imports` ~:277-304, `sync` ~:448-504, `fetch` ~:520-525, `resolve_now` ~:245), **`src/imports/worker.rs`** (`worker` ~:58-101, `resolve` ~:106-108), **`test/imports.test.mjs`**.

- [ ] Red first, `test/imports.test.mjs` beside "a fetch on request that fails keeps the diagnostic and the fix, and asking again retries at once", each fails on the base: "two fetch commands in quick succession retry both failed imports" (`/A` and `/B` answer 404 then 200; both `turtle.fetchImport` commands within 300 ms: both are requested again; base: only `/B`) and "removing every import stops the downloads still queued" (`/a` is held open; the document loses both imports; after its diagnostics are empty `/a` answers: the requests are `/a` only; base: `/a` and `/b`).
- [ ] The servers are started through `test/lsp-client.mjs` (private cache directory, private hosts allowed); no orphaned server or listener stays after the tests (`test/resources.test.mjs` passes).
- [ ] fmt, clippy, lib unit tests, `test/imports.test.mjs`, `test/resources.test.mjs`.
