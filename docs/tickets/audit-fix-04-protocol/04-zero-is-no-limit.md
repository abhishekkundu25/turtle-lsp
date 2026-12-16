# 04: `maxTriples: 0` means no limit, as the documents say

**What to build:** `B1/S9/B1-S9-2`. `shacl.maxTriples` and
`reasoning.maxTriples` are stored as written (`Settings::apply_at`,
`src/settings.rs` ~:332-339 and ~:349-360) and compared as a limit
(`src/features/shacl_validate.rs` ~:495, `src/reasoning/worker.rs` ~:201), so
`0` skips every run. `editors/vscode/package.json` (~:250),
`turtle-lsp.schema.json` and the README say `0` is "no limit", and
`query.maxRows` reads it so (~:410-419).

**Decision D4** (ROOT-CAUSE-PLAN.md section 6, not yet approved).
Recommended: `0` means no limit. In both arms, `0` is read as no limit; in
the file layer (`Layer::File`) a `0` counts as past the default, so an
untrusted `turtle-lsp.json` cannot lift the limit (it is clamped and
reported, as a value over the maximum is). The fields stay `u64`; no
`Option` is needed. If the maintainer chooses the other answer (`0` skips),
no code changes: the three documents are corrected in the close-out, and
this ticket keeps only its tests, with the expectation turned round.

**Blocked by:** none. **Status:** done (3703d6b7). **Size:** S (about 10 lines, and
one description line in the manifest).

Files: `src/settings.rs` (~:63-75 the `Layer` doc, ~:332-339, ~:349-360, tests ~:500-570), `editors/vscode/package.json` (~:279, the description of `turtle.reasoning.maxTriples`), `test/settings-file.test.mjs`, `test/shacl-validate.test.mjs`.

- [ ] Red first: `test/shacl-validate.test.mjs`, "shacl.maxTriples 0 validates, whatever the size", beside "over shacl.maxTriples, each file with shapes explains the skip" (~:217): the client section sets `0`; the violation is reported and there is no `shacl-skipped`. Fails on `main` before the fix ("limit of 0"). Repro: `$SP/audit3/repro/b1-S9/maxtriples0`, `…/maxtriples0r`.
- [ ] `test/settings-file.test.mjs`, "a turtle-lsp.json that sets maxTriples to 0 keeps the default limit and warns", beside "a turtle-lsp.json that asks for unlimited queries or a 1e300-second timeout starts the server and warns" (~:174).
- [ ] Class test: `src/settings.rs` tests, `zero_means_no_limit_for_every_limit_from_the_client_and_never_from_the_file`: a table of every limit key (`shacl.maxTriples`, `reasoning.maxTriples`, `query.maxRows`, `query.maxBufferedRows`, `query.timeoutSeconds`) by layer (client, file) by value (0, 1, the default, over the maximum), with the stored value written by hand.
- [ ] `editors/vscode/test/settings-schema.test.mjs` stays green (the manifest and `turtle-lsp.schema.json` describe the same keys).
- [ ] fmt, clippy, lib unit tests, `timeout 120 node --test --test-timeout=30000 test/settings-file.test.mjs test/shacl-validate.test.mjs test/reasoning.test.mjs`.
