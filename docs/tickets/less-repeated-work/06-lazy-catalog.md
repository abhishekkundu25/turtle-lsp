# 06: Catalogs are scanned when an import needs one

**What to build:** `check` and a save walk the folders for catalogs only when
an import is not an ontology of the workspace, and then once.

**Blocked by:** None (can start immediately). **Status:** ready-for-agent

Files: `src/imports/{worker,catalog}.rs`, `bench/perf.mjs`.

- [ ] The scan is lazy within a pass. Nothing is kept between passes, and the walk itself does not change.
- [ ] A test counts the walks: none when all imports are local, one when two are not.
- [ ] A scenario `check-imports` in `bench/perf.mjs` runs `check` on a tree of many folders whose imports are all local. It is not gated.
- [ ] The Node tests of imports and catalogs pass unchanged.
