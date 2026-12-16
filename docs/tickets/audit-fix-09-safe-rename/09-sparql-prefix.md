# 09: A SPARQL prefix rename follows the source of the prefix at the cursor

**What to build:** Track X. Findings: `A1/A1/A1-05`, `B2/T1/b2-T1-6`. In
`src/sparql/features/rename.rs`:

- **A1-05.** `rename_prefix` (~:163-232) takes the declared-use branch
  when a declaration of the name exists anywhere in the update
  (~:176-180, ~:208-227). With the cursor on an *undeclared* use in an
  earlier operation, only a later operation that declares the name is
  edited. The edit set is chosen by the `PrefixSource` of the reference at
  the cursor: an undeclared target renames the undeclared uses and leaves
  later declarations and their uses alone.
- **b2-T1-6.** `prepare_rename` (~:21-34) accepts every prefix, also an
  external one for which `rename_prefix` always refuses (~:176-192). It
  refuses `PrefixSource::External` with the same message.

**Blocked by:** 05 (same function `prepare_rename`). **Status:** todo.
**Size:** S.

Files: **`src/sparql/features/rename.rs`** (~:21-34 prefix branch, ~:163-232 and tests; PR 07 edits `sparql_term_edits` ~:299-322), `test/sparql-rename.test.mjs`.

- [ ] Red first: `src/sparql/features/rename.rs` test `an_undeclared_prefix_is_renamed_where_it_is_undeclared`, beside `a_prefix_rename_edits_only_the_uses_its_declaration_binds` (~:382): `INSERT DATA { ex:a ex:p 1 } ; PREFIX ex: <urn:x:> INSERT DATA { ex:b ex:p 2 }`, rename at the first `ex`: the first operation's uses change, the second's do not. Fails on the base.
- [ ] Red first: `prepare_refuses_an_external_prefix` (a prefix from `prefixes.ttl` or the settings); `test/sparql-rename.test.mjs` the same over `textDocument/prepareRename`.
- [ ] `a_shared_prefix_rename_edits_the_outside_names_of_a_query` (~:409) passes unchanged (the rename from the prefix file still reaches the query).
- [ ] `tests/rename_oracle.rs`: the A1-05 case, with the two operations' term references compared before and after.
- [ ] fmt, clippy, lib unit tests, `test/sparql-rename.test.mjs`, `tests/rename_oracle.rs`, `cargo test --test chaos`.
