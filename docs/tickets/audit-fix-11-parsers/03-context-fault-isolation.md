# 03: One bad term definition does not undo the context; a bad default language is reported

**What to build:** spec decision 3. Findings: `A1/S3/S3-11` (with its
merged row `B1/S3/S3-K2`), `A1/A2/A2-16` (high). All in
`src/jsonld/context.rs`.

- S3-11: while a member of an expanded term definition is half typed
  (`"@ty"` with no value), its value is `Value::Invalid`, and two checks
  read `o.members` without skipping it (the `@type` check ~:1946-1953,
  step 26 ~:2315-2323). The whole context fails and every term is
  "undefined". Both filters skip `Value::Invalid`, as the helper `member`
  (~:1194) does.
- S3-K2 is not the same fix (the plan merged it): any one term error
  (`"age": ""`, `"@container": "@l"`) leaves the loop of step 5.13 with
  `?` (~:1829-1834) and drops the whole context. For the document's own
  context (`site` is none) the loop records the error, marks the term as
  defined-with-error (so that a dependent term does not report a false
  cycle) and goes on. `Processor` gets `take_errors` beside
  `take_warnings` (~:1238) and `src/jsonld/mod.rs` (~:163) reads it. A
  remote context keeps today's abort (it is cached whole).
- A2-16: an ill-formed default language (`"@language": "en_US"`) is
  stored (step 5.9 ~:1786-1799, step 22 ~:2248-2262); every string that
  inherits it is then dropped in RDF conversion, where the tag has no
  span, so nothing is reported and queries lose the strings. Both steps
  check the tag with `oxilangtag` and call the existing `Processor::warn`
  (~:1332-1342) at the tag. The literal is still dropped (the algorithm
  requires it). **Local choice 11-A: the warning's code is
  `invalid-language-tag` (recommended; the value lint uses it); the
  smaller option is `jsonld-context`, which `warn` emits today.**

**Blocked by:** 02 (lock: `context.rs`). **Status:** todo. **Size:** M
(about 120 lines; most of it is the per-term isolation).

Files: **`src/jsonld/context.rs`** (~:1238, ~:1786-1834, ~:1946-1953, ~:2248-2262, ~:2315-2323), **`src/jsonld/mod.rs`** (~:163 and tests), `src/jsonld/context/tests.rs`, `test/jsonld.test.mjs`.

- [ ] Red first, `src/jsonld/mod.rs` tests beside `context_errors_sit_on_the_term_key_once`, each fails on the base: `a_half_typed_member_of_a_term_definition_is_only_a_json_error` (`"name": {"@id": "ex:name", "@ty"}`: only `json-syntax`; base: also `jsonld-context` and `jsonld-undefined-term` on `name`); `one_bad_term_definition_leaves_the_others_defined` (the S3-K2 input with `"age": "e"`: one `jsonld-context` error, no undefined-term on `name` or `knows`).
- [ ] Red first: `test/jsonld.test.mjs`, "an ill-formed default language is reported at the tag": `{"@context":{"@language":"en_US"},"@id":"urn:s","urn:p":"Alice"}` gives one warning whose range is `en_US`. Fails on the base (no diagnostic, and the query returns no triple).
- [ ] Class tests: `typing_a_context_never_undefines_a_finished_term` in `src/jsonld/mod.rs` (a valid context typed one character at a time: for every prefix of the text, no term whose definition ends before the cut is reported undefined); a table over the three places a language tag is written (inline `@language`, a term's `@language`, a value's `@language`): each ill-formed tag gives exactly one diagnostic, at the tag.
- [ ] `context_errors_sit_on_the_term_key_once` (a cycle of two terms: one error) passes; `cargo test --test w3c_jsonld` passes (its negative tests accept the code among the errors).
- [ ] fmt, clippy, lib unit tests, `cargo test --test w3c_jsonld`, `cargo test --test jsonld_lints`, `test/jsonld.test.mjs`.
