# 01: The test client reads a large response in linear time

**What to build:** the test harness's frame reader (`framer`,
`test/lsp-client.mjs` ~:337-365) joins its whole buffer with every 64 KiB
chunk (`Buffer.concat([buf, chunk])` ~:341), so one large response costs
time quadratic in its size and every LSP scaling test measures the harness
(root-cause plan, CI gap 1; it explains the non-linear `references` control
in audit report S9). Keep the chunks in a list and join once per complete
frame. Export `framer` so a test can drive it. No server code changes.

**Blocked by:** none. **Status:** done. **Size:** S (about 20 lines).

Files: `test/lsp-client.mjs` (~:337-365 only), `test/harness.test.mjs`.

- [ ] Red first: `test/harness.test.mjs`, new test "the frame reader takes a response twice as large in about twice the time", beside "a server a test never stops fails its file instead of hanging it" (~:76). It feeds `framer` one frame of 16 MiB and one of 32 MiB in 64 KiB chunks and takes the best of three runs each. It fails on `main` before the fix (ratio near 4); it passes at a ratio of at most 2.2.
- [ ] The same test checks behaviour: every frame comes out whole and in order, text before a `Content-Length:` goes to `stray`, a `raw-` response is recorded, and a frame split inside its header is read.
- [ ] `timeout 120 node --test --test-timeout=30000 test/harness.test.mjs` and `test/protocol.test.mjs` pass.
