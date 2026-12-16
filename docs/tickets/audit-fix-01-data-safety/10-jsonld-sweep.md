# 10: Class test: accepting any JSON-LD completion keeps the document

**What to build:** the class test of spec part 4, in `tests/chaos.rs`
beside `xml_completions_keep_the_parse` (~:793) and
`imports_keep_the_tokens` (~:641), over `jsonld_corpus()` (~:1797) and a
fixed list of half-typed texts (every red-test input of tickets 05 to 08).

At every byte offset on a character boundary, ask for completion and, for
every item, apply its edit and its additional edits. Then:

1. Every member value that was in the text before is in it after, byte for
   byte (T2-01).
2. The result has no `json-syntax` error and no `json-duplicate-key` that
   the text before did not have (T2-10, A2-11, S3-15).
3. An object that was a value object is still valid (T2-11).
4. The key or type the item wrote expands to the IRI the item names, read
   from the analysis of the result (T2-07, S3-14, S3-N4).
5. No item is offered in a comment or in a `@json` literal (A2-12).

The iteration count follows the file's `CHAOS_ITERS`, and a failure prints
the replay line the other chaos tests print. A failure is fixed in the
ticket that owns the code, with a unit test on the reduced input; no input
is exempted.

**Blocked by:** 05, 06, 07, 08. **Status:** todo. **Size:** S (test code
only; no source change is expected).

Files: `tests/chaos.rs` (one new check and its call in `checked` ~:761).

- [ ] The check fails on `main` on at least the inputs of T2-01 and T2-10
  (run it on `main` first and keep the two replay lines in this ticket).
- [ ] `timeout 120 cargo test --release --locked --test chaos` passes with
  the default seed and with one new seed.
- [ ] The watchdog budget per iteration (`CHAOS_ITERATION_BUDGET_MS`) is
  not raised.
