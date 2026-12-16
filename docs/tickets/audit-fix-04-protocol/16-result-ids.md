# 16: A result ID of a closed file names the text on disk

**What to build:** `A1/A5/A5-11`. The pull-diagnostics result ID of a
document that is not open starts with the literal `disk`
(`pull_diagnostics`, `src/server.rs` ~:1537-1541), then the refresh
generation and the described generation (`Refresh::report_id`,
`src/server/refresh.rs` ~:74-77). Open the file, change it, save it, close
it: the watcher skipped the open file, no described term changed, and a pull
with the old ID says "unchanged" for a different text. The `disk` part
carries the knowledge index's change counter (`Knowledge::generation`,
`src/knowledge/update.rs` ~:19-21), which moves each time a source is set,
the close-time sync included. The cost is a full report where an unchanged
one was possible, for closed files only. A closed SPARQL file is not in
the knowledge index, so this counter does not name its text: it has no
result ID at all (`audit-fix-03`, ticket 14, sets it to none one statement
below, ~:1543). This ticket does not give it one.

**Blocked by:** none. The same statement is edited by `audit-fix-03`
(ticket 04 there replaces the open document's version with its revision,
~:1538-1539; this ticket edits the `disk` arm, ~:1540). **Status:** done (c20201f8).
**Size:** S (2 lines).

Files: `src/server.rs` (~:1540 only), `src/server/tests.rs`.

- [ ] Red first: `src/server/tests.rs`, `a_closed_file_saved_with_new_errors_is_not_reported_unchanged`, beside `a_pulled_report_after_close_and_reopen_is_full` (~:612): pull closed `a.ttl`; open it, replace the text, save, send the watcher event while it is open, close; a pull with the first ID is a full report with the new items. Fails on `main` before the fix (`unchanged`). Repro: `$SP/audit2/repro/astra-A5/disk-id.mjs`.
- [ ] In the same test: a closed `.rq` file pulled twice gets no `unchanged` answer (it has no result ID before or after this ticket).
- [ ] `test/protocol.test.mjs`, "a pull returns the diagnostics, then unchanged" (~:40), stays green: with nothing changed, a closed file's second pull is still `unchanged`.
- [ ] Class test: `src/server/tests.rs`, `unchanged_is_answered_only_for_the_text_and_knowledge_the_id_was_made_for`: a table of steps between two pulls of one document (nothing; edit; edit and undo; save; close; reopen; a change of another file that changes this one's diagnostics; a change that does not), open and closed; for each row the second pull is `unchanged` exactly when a fresh server's full report equals the first report. Ticket 18 runs the same check on random steps.
- [ ] fmt, clippy, lib unit tests.
