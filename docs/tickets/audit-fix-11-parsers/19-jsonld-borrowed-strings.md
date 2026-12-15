# 19: Issue #217: the JSON reader borrows its strings from the text

**What to build:** spec decision 19. Built only when ticket 18's gate
says so. The JSON reader makes one heap string for every key and every
string value, also when the text has no escape
(`src/jsonld/json.rs`, `Parser::decode` ~:1006-1042; `Value::String(Box<str>)`
~:86, `Member::key: Box<str>` ~:119, numbers ~:1069). In the bench
document that is about 22 of the 66 allocations per person (Turtle makes
12). `Json`, `Value`, `Member`, `Object`, `Array` and `JsonDoc` get a
lifetime: a string or key with no escape is a borrowed slice
(`Cow<'a, str>`), a number is a slice. A tree kept past its text is made
owned once, where it is stored: the cached remote contexts and scoped
contexts in `src/jsonld/context.rs` (`ScopedContext` ~:496, `CachedDoc`
~:881, `ContextCache::parsed` ~:963, `Loaded` ~:1084, ~:1105, ~:1395,
~:1653; the clone at ~:2242 already copies). The plan's "intern directly
in expand" adds nothing: expansions and interned strings are already
cached.

**Size: L** (about 250 to 400 changed lines, nearly all signatures in
seven files). It is one type change that the compiler lists site by site
and that cannot land in halves; no behaviour changes. This is why it is
the last source ticket of the PR: every other JSON-LD ticket edits these
files first. An arena of handles was looked at and is larger (every
`as_str` would need the document).

**Blocked by:** 18 (the gate), 03, 04, 05, 06, 07 (lock: every JSON-LD
file). Builds on PR 01 (`json::path_to`) and PR 09 (`SourceIndex`,
`rename.rs`). **Status:** todo.

Files: **`src/jsonld/json.rs`**, **`src/jsonld/context.rs`**, **`src/jsonld/expand.rs`**, `src/jsonld/to_rdf.rs`, `src/jsonld/source.rs`, `src/jsonld/rename.rs`, **`src/jsonld/mod.rs`**, `src/jsonld/format.rs` (it names `Json` and `Value`: `write` ~:63 and `same` ~:112; not `format` ~:21-26, which PR 12 ticket 14 edits), `tests/format.rs` (~:555-556, the only place outside `src/jsonld` that names the tree types; checked by grep). `src/jsonld/context_edit.rs`, `src/jsonld/loader.rs` and the features use only the token and `valid` functions and are not edited.

- [ ] Red first: `json_strings_without_escapes_are_not_copied` in `src/jsonld/json.rs` tests: `json::parse` of the 30,000-line bench document makes fewer allocations than the document has keys and strings (counter of ticket 01). Fails on the base (one allocation per key and per string, and more).
- [ ] Red first: `parses_30000_lines_with_at_most_4x_turtles_allocations` in `src/jsonld/mod.rs` tests beside `timing_parses_30000_lines_within_4x_of_turtle`: the JSON-LD parse allocates at most 4.0 times what the Turtle parse of the same data allocates. Fails on the base (5.5x). The bound is the measured count after the change (about 44 per person against 12) with a tenth of margin; if ticket 18's per-stage table gives another number, the bound is set from it and the README says how.
- [ ] Class test: `a_parse_borrows_or_owns_the_same_tree`: for the W3C expand inputs and the escape fixtures, the tree of a text and the tree made owned are equal, and a string with an escape is owned.
- [ ] No behaviour changes: `cargo test --test w3c_jsonld`, `--test jsonld_oracle`, `--test jsonld_lints`, `--test jsonld_budget`, `--test format`, `--test chaos` pass unchanged; the paths of the public-interface doctest still compile (`cargo test --doc`).
- [ ] Budget: measured as in ticket 18 (same runners, 5 runs, spread): the x86 keystroke median before and after, in the README. `node bench/perf.mjs --only jsonld` (rows `jsonld-open`, `jsonld-keystroke`, `jsonld-completion`, `jsonld-format`) and `--only jsonld-contexts` do not get slower; `--only big-file-peak` stays under 64 bytes per input byte.
- [ ] fmt, clippy, lib unit tests, `test/jsonld.test.mjs`, `node web/build.mjs` and `web/test/engine.test.mjs`.
