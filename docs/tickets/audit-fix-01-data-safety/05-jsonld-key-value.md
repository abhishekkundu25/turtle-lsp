# 05: A JSON-LD key completion keeps the member's value

**What to build:** spec part 4, the critical (B2/T2/T2-01). In
`{"@context":{"name":"http://example.org/name"},na|:123}`, accepting `name`
replaces `na:123` and leaves `"name"}`: the value is gone. The word that
the edit replaces is the run of touching bare tokens around the cursor, and
`is_bare_token` counts a `Colon` as part of the run
(`src/features/completion/jsonld.rs` ~:485-490), both before the cursor
(~:517-521) and after it (~:591-605).

The rule, which ticket 06 keeps: a colon belongs to a bare word only when
the token that touches it on the right is a word that is no JSON value (the
lexer's `Invalid`, as the `na` of `foaf:na`). A colon followed by a number,
`true`, `false`, `null`, a string, a bracket, white space or nothing is the
member's separator: the word ends before it. So `na|:123`, `na|:-1.5e+10`,
`na|:true`, `na|:null`, `na|:"x"` and `na|: 123` all replace `na` only, and
`foaf:na|` (ticket 06) still replaces `foaf:na`.

This is the small fix in `scan`. Ticket 06 then deletes `scan`; the tests
of this ticket stay as they are and must stay green there.

**Blocked by:** none. **Status:** todo. **Size:** S (about 15 source lines).

Files: **`src/features/completion/jsonld.rs`** (`scan` and its tests), `test/jsonld.test.mjs`.

- [ ] Red: `src/features/completion/jsonld.rs` test
  `a_key_completion_keeps_the_members_value`, beside
  `a_term_is_inserted_as_json` (~:736), through `complete`: for each of
  the six texts above, apply the item `name`; the result parses with no
  `json-syntax` error and the member's value is the value written. Fails
  on `main`: the repro `$SP/audit3/repro/b2-T2/check.mjs` prints
  `T2-01 {"replaced":"na:123"`.
- [ ] The same case over the protocol in `test/jsonld.test.mjs`, beside
  `completion in a half-typed key (an unclosed string) offers the
  context's terms inside the quotes` (~:834): the edit's range covers `na`
  only.
- [ ] `a_bare_word_is_the_parser_s_tokens` (~:720) and
  `finds_the_slot_in_half_typed_json` (~:664) pass unchanged.
- [ ] fmt, clippy, lib unit tests, `test/jsonld.test.mjs`. The class test
  is ticket 10.
