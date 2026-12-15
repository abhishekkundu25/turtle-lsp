# 09: Trimming a JSON-LD label edits its `@value`

**What to build:** spec part 4 (B2/T3/b2-T3-4). For
`{"…rdf-schema#label":{"@index":" X ","@value":" X "}}`, `check --fix`
trims the `@index` string first, which is the user's data, and the label
only in a second round. `curation::string_token`
(`src/features/curation.rs` ~:694-732) takes the first top-level string
token whose text equals the label, whatever its key.

The label's triple already has a source span for its object. Use the string
token at that span (the `@value` member's value, or the plain string of the
property), not a search by text. If the JSON-LD mapping gives the span of
the whole value object, carry the span of the `@value` string (aliases
included) from expansion to the triple's object span.

**Blocked by:** none. **Status:** todo. **Size:** S to M (M only if the
span must be added in `src/jsonld/expand.rs`).

Files: `src/features/curation.rs` (`string_token`, `whitespace` ~:654-680), **`src/jsonld/expand.rs`** only if the span is missing, **`test/cli.test.mjs`** (one test beside ~:194).

- [ ] Red: `src/features/curation.rs` test
  `a_value_object_is_trimmed_at_its_value_not_its_index`, beside
  `json_ld_string_values_are_trimmed` (~:1035): the text above gives one
  `label-whitespace` diagnostic, on the `@value` string; its fix gives
  `"@index":" X ","@value":"X"`. Fails on `main` (the range is the
  `@index` string).
- [ ] The same through the CLI in `test/cli.test.mjs`, beside `check:
  --fix applies the safe fixes` (~:194): one run, 1 fix, `@index`
  unchanged; a second run applies nothing.
- [ ] Table in the unit test: the label equal to another string of the
  object under `@index`, `@language`, `@type`, an alias of `@value`, and a
  sibling property with the same text: only the label's string changes.
- [ ] fmt, clippy, lib unit tests, `test/cli.test.mjs`, `test/label-lints.test.mjs`.
