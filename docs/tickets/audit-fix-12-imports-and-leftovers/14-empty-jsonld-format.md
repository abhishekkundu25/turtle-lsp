# 14: An empty JSON-LD file is formatted (it has nothing to format)

**What to build:** spec decision 14. Finding: `A1/S3/S3-10`.
`jsonld::format::format` returns "no result" for three different reasons:
syntax errors, a document with no value, and its safety net
(`src/jsonld/format.rs` ~:21-50; the empty case is the `?` at ~:26). The
CLI prints the safety net's message for all of them, so
`format --check empty.jsonld` fails with exit 2 and "the formatted text
would not have the same graph". An empty, white-space-only or
byte-order-mark-only document returns its own text (one line); the CLI
then reports it as unchanged. The enum the row also offers would edit
`src/batch.rs`, which PR 10 edits in this wave; it is not needed.

**Blocked by:** none. `src/jsonld/format.rs` is in PR 11's area in this
wave: no PR 11 ticket edits this function (see the README). **Status:**
todo. **Size:** S (one line).

Files: `src/jsonld/format.rs` (~:21-26 and one test), **`test/cli.test.mjs`**.

- [ ] Red first: `test/cli.test.mjs`, "format --check: an empty JSON-LD file is formatted (exit 0)" beside "format --check: exit 1, the files listed, nothing changed": `empty.jsonld` with `""`, with `"  \n"` and with a byte order mark alone: exit 0 and no output; `format` leaves the file as it is. Fails on the base (exit 2).
- [ ] `text_with_errors_is_left_alone` (`src/jsonld/format.rs` ~:165-168) pins this bug under a wrong name (a byte order mark alone has no error): that line moves to a new `an_empty_document_is_left_as_it_is`.
- [ ] Class test in `tests/format.rs`: `an_empty_text_is_formatted_in_every_syntax`: for each syntax the formatter knows, `""`, `" \n"` and a byte order mark alone give a result (the text or the empty text), never "not formatted".
- [ ] fmt, clippy, lib unit tests, `cargo test --test format`, `test/cli.test.mjs`, `test/format.test.mjs`.
