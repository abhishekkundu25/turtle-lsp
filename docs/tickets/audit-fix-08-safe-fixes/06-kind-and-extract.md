# 06: An edit never changes what the file is read as; an empty Extract does nothing

**What to build:** Findings: `B2/T3/b2-T3-6`, `B2/T3/b2-T3-7`.

- **Kind stays (b2-T3-6).** `refactor::keeps_kind(a, enc, edits) -> bool`
  in `src/features/refactor.rs`, after `apply` (~:627-650). A document's
  syntax is decided by `Syntax::of(language_id, uri, text)`
  (`src/syntax/mod.rs` ~:171): a specific language id wins, then the
  extension, and only for a name `Syntax::by_content` accepts (`.owl`,
  `.rdf`, …) the content (`Syntax::of_content`, ~:146). The analysis keeps
  no language id, and needs none: the content decided exactly when
  `Syntax::by_content(&a.uri)` holds and
  `Syntax::of_content(&a.text) == a.parsed.syntax`. Only then the text
  after the edits is sniffed again, and the answer is `false` when it is
  not `a.parsed.syntax`. In every other case the edit cannot change the
  kind and the answer is `true` with no work.
  Callers: `Fixer::quick` (`src/features/quickfix.rs` ~:395, the one place
  every quick fix is built, so `check --fix` is covered through
  `Fixer::for_diagnostic`), `organise` (~:431-473) and `resolve` (~:138-164).
  A fix that fails it is not offered. The sniffer is not changed.
- **Empty Extract (b2-T3-7).** `extract_edits` (~:311-325) returns an empty
  list when no IRI is eligible, and `resolve` returns the action without an
  edit, as it does when the name is taken.

**Blocked by:** none; reads the file-kind table of PR 03 through
`Syntax::of` and edits nothing there. **Status:** todo. **Size:** S.

Files: **`src/features/refactor.rs`** (~:138-164, ~:311-325, ~:431-473, a helper beside ~:627, tests; PR 07 edits `leading_block` ~:573-616), **`src/features/quickfix.rs`** (~:386-400 only), `test/refactor.test.mjs`, `test/cli.test.mjs`.

- [ ] Red first: `test/cli.test.mjs` "check --fix: removing the last prefix of Turtle in a .rdf file keeps it Turtle" (`@prefix ex: <http://example.org/> .\n<s> <p> <o> .\n` saved as `a.rdf` and as `a.owl`; after `check --fix` a second `check` reports no error). Fails on the base: 7 `rdfxml-syntax` errors.
- [ ] Red first: `src/features/refactor.rs` test `organise_keeps_the_syntax_a_sniffed_file_is_read_as`, beside `organise_refuses_unsafe_or_useless_edits` (~:976).
- [ ] The same text in `a.ttl` still loses its unused prefix (the extension fixes the kind).
- [ ] Red first: `src/features/refactor.rs` test `an_extract_with_no_iri_left_resolves_to_nothing`, beside `an_extract_offered_before_the_syntax_changed_resolves_to_nothing` (~:790): offered on `<http://example.org/x> <urn:p> <urn:o> .`, resolved on `<urn:s> <urn:p> <urn:o> .`, no `edit`.
- [ ] `test/refactor.test.mjs`: both cases over `codeAction/resolve`.
- [ ] fmt, clippy, lib unit tests, `test/refactor.test.mjs`, `test/cli.test.mjs`, `cargo test --test chaos`.
