# 05: The browser host and the Toolbox place an edit where the engine does

**What to build:** two findings where browser JavaScript converts a
position differently from the engine.

- `B2/T10/b2-T10-14`: `offsetOf` (`web/app/text.js` ~:88) adds the column
  to the line start and clamps to the document; the engine clamps to the
  line's content (`clamped`, `src/analysis.rs` ~:904). An edit with a column
  past its line is applied on the right line by the engine and on the next
  line by the host's copy (`change`, `web/app/lsp-host.js` ~:33-62), so a
  replay after a restart sends a different text. `offsetOf` clamps to the end
  of the line's content (before `\r\n`, `\n` or `\r`). The host also adds
  UTF-16 columns whatever encoding was negotiated: the host's `initialize`
  (~:134-139) sends `general.positionEncodings: ["utf-16"]`, whatever the
  client offered (JavaScript strings count in UTF-16; no caller needs UTF-8).
- `B2/T10/b2-T10-6`: `showLocation` (`web/app/app.js` ~:576-582) computes
  the selection in the file's text, but the `<textarea>` holds the text with
  CRLF made LF. The selection is late by one per CRLF before it. Compute the
  two offsets on the textarea's value.

**Blocked by:** `audit-fix-02/08-host-recovery` (it edits `EmbeddedServer` in
`web/app/lsp-host.js`: this ticket edits `initialize` and `change` as PR 02
leaves them). `audit-fix-02/13-worker-host` is optional in PR 02: if it was
built, `WorkerHost` is one more class in that file and the two hunks of this
ticket are the same; if it was cut, nothing here changes. `audit-fix-02/10-toolbox-removed-file` also edits
`showLocation` in `web/app/app.js`; it lands first. **Status:** done. **Size:** S (under 30 lines).

Files: `web/app/text.js` (~:88), `web/app/lsp-host.js` (`initialize`, ~:134-139), `web/app/app.js` (~:576-582), `web/test/host.test.mjs`, `web/test/toolbox.test.mjs`.

- [ ] Red first, `B2/T10/b2-T10-14`: `web/test/host.test.mjs`, "an edit past the end of its line is replayed where the engine applied it", beside "a document's lines end with \n, \r\n or \r when edits are applied to the host's copy" (~:264): open `#\n<urn:s> <urn:p> <urn:o> .`, insert `XXX` at line 0 column 100, restart: no diagnostics before or after. Fails on `main` before the fix (`syntax` after the restart). Repro: `$SP/audit3/repro/b2-T10/embedded.mjs`.
- [ ] Red first: `web/test/host.test.mjs`, "the host asks the engine for UTF-16 positions whatever the client offers": initialize with `positionEncodings: ["utf-8", "utf-16"]`, insert at a column after `#😀`, restart: the same text. Fails on `main` before the fix.
- [ ] Red first, `B2/T10/b2-T10-6`: `web/test/toolbox.test.mjs`, "a problem's location in a CRLF file selects the term", beside "5,000 problems draw in under half a second…" (~:75): `# one\r\n# two\r\nxxx:s <urn:p> <urn:o> .` selects `xxx:s`. Fails on `main` before the fix (offset 14, not 12).
- [ ] Class test: `web/test/host.test.mjs`, "random ranged changes leave the host's copy equal to the engine's text", beside "ranged changes in one didChange apply as they do one by one…" (~:335): seeded changes with columns past the line end, lines past the document end and all three line ends. After the batch, the server restarted from the host's copy (`host.open`) gives the same diagnostics and document symbols as the server that took the changes live.
- [ ] `node web/build.mjs && timeout 120 node --test --test-timeout=60000 web/test/host.test.mjs`, `web/test/toolbox.test.mjs`, `web/test/app-modules.test.mjs`.
