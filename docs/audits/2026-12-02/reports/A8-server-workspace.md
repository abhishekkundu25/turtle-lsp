The server gives one main loop ownership of workspace state. The session routes editor requests by document kind, and the background reparse path checks both the source analysis and its prefixes before accepting a result. The initial index and the query-result writer lack equivalent checks, which can make a later request use old data or display another query’s results. The main loop also waits for disk work on several paths that serve local editor actions. This assessment is based on static inspection of commit `e45b2821`. The cost estimates count operations and do not represent timings.

## A8-1. The initial index can restore obsolete prefix and context bindings

**Bug · high severity · high confidence · effort M**

**Location** — `src/server.rs:481`, `src/server.rs:1427`, `src/workspace/disk.rs:171`, `src/workspace/prefixes.rs:215`, `src/workspace/contexts.rs:222`.

**Problem and evidence** — The startup worker parses in a separate workspace. Suppose it parses a closed Turtle file with the old binding from `prefixes.ttl`. The main loop then receives a change to the prefix file before it merges the worker’s results. It can find dependent files only in its current disk index, which does not yet contain this file. The merge excludes touched paths and deleted directories, so it accepts the untouched dependent file with the old IRI. Definition, rename and queries can then use that IRI until a separate event reparses the file. A watched local JSON-LD context has the same race before its users have been registered.

**Suggested fix** — At merge, compare the parsed external bindings with current bindings. Record changed context URLs during startup and reparse incoming documents that used them. Cover a dependency change between parse and merge.

## A8-2. Native SHACL diagnostics survive a discarded edit

**Bug · high severity · high confidence · effort M**

**Location** — `src/server.rs:1053`, `src/server.rs:1074`, `src/server.rs:1135`, `src/server.rs:1393`, `src/workspace.rs:568`, `src/workspace.rs:583`.

**Problem and evidence** — With on-type validation enabled, edit a shape so that an open data file fails it. Let validation finish, then close the shape and discard the edit. The workspace reloads the saved shape. An ordinary close returns default effects, and the open/close SHACL timer runs only in embedded mode. The diagnostic on the data file still comes from the discarded shape, even if the client pulls diagnostics again. It persists until another validation trigger.

**Suggested fix** — Schedule native SHACL validation when opening or closing an RDF buffer changes the effective data, and supersede a run that used the previous data. Test the diagnostics on the *other* document after discard.

## A8-3. Independent server processes overwrite each other’s query reports

**Bug · high severity · high confidence · effort S**

**Location** — `src/extensions/run_query.rs:261`, `src/extensions/run_query.rs:293`, `src/extensions/run_query.rs:368`, `src/extensions/run_query.rs:674`.

**Problem and evidence** — Stem allocation tracks collisions inside one server process. The output directory is shared across processes that use the same cache. Two editor windows can each run their own `summary.rq` and independently select `query-results/summary.md`. Both clients receive the same file URI. The second write replaces the first workspace’s report, and a client opening the URI can display data from the other workspace.

**Suggested fix** — Give each server session its own result directory or use a unique file per run. Verify two independent sessions with the same query basename and cache directory.

## A8-4. Watcher registration misses mixed-case RDF and context files

**Bug · medium severity · high confidence · effort S**

**Location** — `src/server.rs:102`, `src/server.rs:1571`, `src/workspace/kinds.rs:70`, `src/workspace/kinds.rs:234`.

**Problem and evidence** — The scan accepts case variants of RDF, ontology and JSON extensions. The registration contains lowercase suffixes. With a case-sensitive watcher, a closed `model.TtL` is indexed at startup, but subsequent changes fail to match the change watcher. The wildcard watcher covers deletions only. Definitions and query answers keep the old triples. The consistency test compares generated glob text and misses this difference in matching behavior.

**Suggested fix** — Generate the watcher from each row’s case rule, using character classes for case-insensitive letters. Check actual matching for lowercase, uppercase and mixed-case names.

## A8-5. A failed disk read leaves the previous RDF facts active

**Bug · medium severity · high confidence · effort M**

**Location** — `src/workspace/disk.rs:33`, `src/workspace/disk.rs:133`, `src/workspace/disk.rs:290`, `src/workspace/disk.rs:476`.

**Problem and evidence** — Replace a previously indexed closed Turtle file with non-UTF-8 content of an allowed size. The watcher admits the regular file by metadata. The parser drops the failed read through `filter_map`, and the merge visits only successful parses. The former analysis therefore remains in both the disk map and the knowledge index. A query can still return a triple that the file no longer contains. A fresh scan omits the file.

**Suggested fix** — Return an outcome for each requested path. Remove the previous contribution on an unreadable current file and distinguish a transient read failure if a retry is appropriate. The SPARQL path already reconciles failed reads at `src/workspace/sparql_files.rs:169`.

## A8-6. A replaced query can overwrite the newer run’s report

**Bug · medium severity · high confidence · effort M**

**Location** — `src/extensions/run_query.rs:392`, `src/extensions/run_query.rs:442`, `src/extensions/run_query.rs:651`, `src/extensions/run_query.rs:673`.

**Problem and evidence** — A worker checks cancellation once, then renders and writes the Markdown file. Start a replacement run while the first is rendering a large report. If the second run writes first, the superseded worker can overwrite it. The main loop correctly rejects the old completion by run ID, but that check happens after the write. The displayed summary and the file it opens can disagree.

**Suggested fix** — Write each worker’s result to a private path. Publish the path, or atomically replace a stable destination, only after the main loop accepts the run ID.

## A8-7. Two closed-query read paths skip workspace file checks

**Bug · medium severity · high confidence · effort S**

**Location** — `src/extensions/run_query.rs:331`, `src/server/workspace_diagnostics.rs:435`, `src/server/workspace_diagnostics.rs:448`, `src/workspace/disk.rs:80`.

**Problem and evidence** — Run Query on a closed query checks the suffix and open status, then reads the whole path. The close handler for SPARQL diagnostics checks lexical root membership, then reads the whole path. Neither uses the scan’s regular-file, symlink and size checks. For example, closing a query in a skipped directory with workspace diagnostics enabled can publish findings there, although the next full scan excludes it. Both reads occur on the main loop and can exceed the 50 MiB scan limit.

**Suggested fix** — Reuse scan eligibility for closed workspace diagnostics. Define the allowed scope for executing a closed query, apply bounded regular-file reads there, and use the workspace text reader’s BOM handling.

## A8-8. An older configuration response can undo a newer settings change

**Bug · medium severity · high confidence · effort S**

**Location** — `src/server.rs:1006`, `src/server.rs:1087`, `src/server/layers.rs:104`, `src/server/layers.rs:133`.

**Problem and evidence** — A notification without a section starts a configuration pull. Before its answer arrives, a notification carrying the full section sets newer values. Applying that section leaves the old request ID pending. A delayed answer for the old ID is then accepted and restores the previous settings, including an earlier network preference.

**Suggested fix** — Invalidate the outstanding configuration request when a newer explicit section is accepted. Test the two notifications followed by the old response.

## A8-9. A folder deletion can leave indexed descendants behind

**Bug · medium severity · high confidence · effort S**

**Location** — `src/server.rs:1576`, `src/workspace/disk.rs:319`, `src/workspace/disk.rs:365`, `src/workspace/kinds.rs:161`.

**Problem and evidence** — The wildcard deletion watcher exists for clients that report a folder without reporting each child. Delete a folder named `archive.ttl` that contains indexed RDF files. The suffix makes the handler treat the deleted path as a file. It tries to remove an entry for `archive.ttl` itself and never removes its descendants. Their triples remain queryable after the folder has gone.

**Suggested fix** — Reconcile indexed descendants for every eligible deleted path in one batch, in addition to removing any exact file entry.

## A8-10. Cancelling a query frees its concurrency slot before the worker exits

**Bug · medium severity · high confidence · effort S**

**Location** — `src/extensions/query.rs:73`, `src/extensions/query.rs:170`, `src/extensions/query.rs:332`, `src/extensions/query.rs:346`.

**Problem and evidence** — With four workers active, cancel one while it is converting completed results to JSON, then start a replacement. Cancellation immediately removes the flag from the map used to count workers. The first worker continues converting or serializing while the replacement starts. This exceeds the advertised limit of four and can return success for the cancelled request because result conversion does not check the flag.

**Suggested fix** — Keep the entry until the worker finishes. Cancellation should set its flag in place. Check the flag before sending a completed result.

## A8-11. Interrupting a full diagnostics pass can prevent deletion cleanup

**Bug · medium severity · high confidence · effort M**

**Location** — `src/server/workspace_diagnostics.rs:200`, `src/server/workspace_diagnostics.rs:217`, `src/server/workspace_diagnostics.rs:555`, `src/server/workspace_diagnostics.rs:622`.

**Problem and evidence** — Delete a closed SPARQL file with published diagnostics. Its watcher schedules a full pass. Edit an unrelated open query while that pass is running. Interruption retains unfinished RDF targets and the SPARQL flag, but drops the full-pass flag. The resumed pass scans SPARQL and finds no deleted file. Cleanup of previously shown URIs requires both flags, so the old diagnostic stays in the client until another uninterrupted full pass.

**Suggested fix** — Clear diagnostics for deleted SPARQL URIs directly, and preserve full reconciliation across interrupted passes, including the set of already accounted-for files.

## A8-12. Cross-file reference counts do not refresh after SPARQL edits

**Bug · medium severity · high confidence · effort S**

**Location** — `src/ide/display.rs:158`, `src/ide/navigation.rs:95`, `src/server.rs:916`, `src/server.rs:1386`, `src/workspace/disk.rs:409`.

**Problem and evidence** — Enable reference lenses. Resolve a term’s lens in an RDF document, then add a use of that term to an ordinary open SPARQL document. The count includes SPARQL uses, but the edit does not change the RDF described generation or mark displays stale. A closed query’s watcher also marks only closed diagnostics due. The RDF document can continue displaying the old count while Find References returns the new use.

**Suggested fix** — Request a debounced code-lens refresh when SPARQL references may have changed, including edits, closes and watcher events.

## A8-13. A local editor request waits for the entire startup index

**Performance · medium severity · high confidence · effort S**

**Location** — `src/server.rs:483`, `src/server.rs:981`, `src/server.rs:1438`, `src/ide/display.rs:65`, `src/workspace.rs:89`.

**Problem and evidence** — Every regular request waits for the background index. Request folding ranges for an open buffer immediately after startup. The answer uses that document’s analysis, yet the main loop waits for the scan and parse of up to 20,000 files, plus the merge. Other inbound messages also wait during this interval. The extra latency scales with the workspace rather than the buffer.

**Suggested fix** — Wait only for requests whose answers depend on a complete workspace. Retain the barrier for rename and references. Check that folding a known open document can finish with the initial worker still pending.

## A8-14. Resolving visible lenses repeats a full SPARQL file check per lens

**Performance · medium severity · high confidence · effort M**

**Location** — `src/ide/display.rs:158`, `src/ide/navigation.rs:100`, `src/workspace/sparql_files.rs:72`, `src/workspace/sparql_files.rs:95`.

**Problem and evidence** — Each reference lens calls `sparql_documents`, which stats every cached query file. Without a watcher it also walks the directories. Resolving 100 lenses in a workspace with 1,000 cached query files therefore makes about 100,000 file metadata checks on the main loop before counting the references. This work recurs with no edits.

**Suggested fix** — Share one refreshed query snapshot across a batch or generation of lens resolves. Keep explicit refresh behavior for a rename that needs current disk contents.

## A8-15. Query file selection takes quadratic time on the main loop

**Performance · medium severity · high confidence · effort S**

**Location** — `src/extensions/query.rs:250`, `src/extensions/query.rs:261`, `src/extensions/query.rs:283`, `src/extensions/query.rs:321`.

**Problem and evidence** — The handler creates a hash set to deduplicate requested URIs, discards it, and uses a vector membership scan for every workspace document. Selecting all 20,000 files from 20,000 sources can take about 200 million URI comparisons before the worker starts. Only the first requested URI needs to retain its special position for prefix lookup.

**Suggested fix** — Retain the deduplicated membership set and the first URI. Use set lookup for selection and validation.

## A8-16. A query thread startup failure leaves a phantom run

**Bug · low severity · high confidence · effort S**

**Location** — `src/extensions/run_query.rs:398`, `src/extensions/run_query.rs:402`, `src/extensions/run_query.rs:419`, `src/extensions/run_query.rs:434`, `src/extensions/run_query.rs:515`.

**Problem and evidence** — The command records a running query, starts progress and refreshes its lens before it asks for a worker. If the operating system refuses the thread, the client gets an error, but the run remains registered. Its lens can still offer Cancel. A subsequent run replaces the phantom and sends a second response for the already failed request.

**Suggested fix** — Roll back the running entry, progress and lens state on spawn error, or commit them only after thread creation succeeds.

## A8-17. A rename at the file cap loses its destination

**Bug · low severity · high confidence · effort S**

**Location** — `src/workspace/disk.rs:278`, `src/workspace/disk.rs:290`, `src/workspace/disk.rs:301`, `src/workspace/sparql_files.rs:150`.

**Problem and evidence** — With the RDF index at its cap, rename one closed file. Receive the delete and create in one watcher batch. Available room starts at zero and the old entry is removed only after new paths have been considered. The new path is dropped and the old path is removed, leaving a spare slot and missing triples. The SPARQL cache similarly fails to increase its room count when removing a path.

**Suggested fix** — Reconcile removals before allocating slots to additions, using the final filesystem state. Check both event orders with a small injected cap.
