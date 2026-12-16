# 06: JSON-LD completion reads the member the parser reads

**What to build:** spec part 4, the seam (A1/S3/S3-09, A1/S3/S3-14,
B1/S3/S3-N4). Completion finds its slot with `scan`
(`src/features/completion/jsonld.rs` ~:502-640), a second reader of JSON
with its own recovery rules, which differ from the parser's
(`src/jsonld/json.rs` ~:1165-1270):

- S3-09: after a member with no comma, the parser starts a new member at
  the next string (~:1250-1256); `scan` still expects a value, so a key
  gets no items, and after `"@type": "foaf:Person"` a key gets classes.
- S3-14: `foaf:na|` without quotes gets no items: every colon sets
  `expect = Value` (~:578-582).
- S3-N4: the typed word is raw source (~:113), so `"ex:n|"` is split
  into the prefix `ex`; an escaped `"@type"` is not a type slot
  (~:608).

Add `jsonld::json::path_to(doc, offset)`, a walk over the parser's own
result (`JsonDoc`, `src/jsonld/json.rs` ~:55), and make completion ask it.
The analysis does not keep the `JsonDoc` (it would cost memory on every
JSON-LD file), so `complete_cut` parses the text once per request
(`json::parse`, ~:291) and gives the document to `path_to`:

```rust
// Sketch, for the decision only.
pub(crate) fn path_to(doc: &JsonDoc, offset: u32) -> Path<'_>;
pub(crate) struct Path<'a> { pub(crate) objects: Vec<&'a Object>, pub(crate) at: At<'a> }
pub(crate) enum At<'a> {
    Key { member: Option<&'a Member> },          // in a key, or where one goes
    Value { member: &'a Member, in_array: bool }, // in a member's value
    Comment, Outside,
}
```

- The members come from the parser, with its recovery: an unquoted key, a
  member after a missing comma, an unclosed string that ends at its line.
- `Member::key` is the decoded key, so the type test and the sibling list
  compare decoded text. The typed word is decoded with `json::value` to the
  cursor before it is matched.
- The bare-word rule of ticket 05 is applied to the parser's member: an
  unquoted key, a touching colon and a touching `Invalid` value are one
  word (`foaf:na`).
- `Path::objects` replaces `Cursor::objects`.

Delete `scan`, `Cursor`, `Frame`, `Expect`, `is_bare_token`, `is_bare` and
`context_child` (~:455-650). `Place` stays. The tests of `scan` that call
`place()` (~:656) move to the new seam with the same inputs and expected
slots.

Cost: `scan` lexes the text up to the cursor; a parse reads all of it. The
budget line is in the spec (`jsonld-completion` of `bench/perf.mjs`, at
most 1.25 times `main`). If it fails, completion parses only the text up
to the end of the outermost member around the cursor (found with
`json::lex`), not the whole text; `path_to` does not change.

**Size: L, flagged.** About 150 new lines (`path_to`, the adapter) and
about 190 deleted; the net change is negative. It cannot be split further
without two readers living side by side. Ticket 05 was split off so the
critical does not wait for this.

**Blocked by:** 05. **Status:** todo.

Files: `src/jsonld/json.rs` (`path_to` and its tests in `src/jsonld/json/tests.rs`), **`src/features/completion/jsonld.rs`**.

- [ ] Red, S3-09: `src/features/completion/jsonld.rs` test
  `a_key_after_a_member_with_no_comma`, through `complete`:
  `"foaf:mbox": "x"⏎ "foaf:na|"` offers what the text with the comma
  offers, and after `"@type": "foaf:Person"⏎ "foaf:na|"` no class item is
  offered. Fails on `main` (0 items; 6 classes).
- [ ] Red, S3-14: in the same file, `a_bare_key_is_completed_and_quoted`:
  `foaf:na|` without quotes offers `foaf:name`, and the
  edit writes `"foaf:name"` over `foaf:na`. Fails on `main` (0 items).
- [ ] Red, S3-N4: in the same file,
  `a_prefixed_key_a_vocab_key_and_a_type_value_find_their_slot`:
  `"ex:n|"` offers `ex:name`; `"na|"` under
  `@vocab` offers what `"na|"` offers; the value of `"@type"` is a
  type slot. Fails on `main` (0 items each).
- [ ] `path_to` table test in `src/jsonld/json/tests.rs`: for a list of
  texts with `|`, the path's objects, slot and member key. It includes
  every input of `finds_the_slot_in_half_typed_json` (~:664),
  `comments_are_read_as_the_parser_reads_them` (~:703) and
  `a_bare_word_is_the_parser_s_tokens` (~:720).
- [ ] Ticket 05's tests pass unchanged.
- [ ] `jsonld-completion` in `node bench/perf.mjs --only jsonld`: p50 at
  most 1.25 times `main` (quiet machine; record both).
- [ ] fmt, clippy, lib unit tests, `test/jsonld.test.mjs`, `cargo test --test chaos`.
