# 08: A shared prefix is renamed, and found, by its binding

**What to build:** Track X, spec decision 2 "Shared prefixes". Findings:
`A1/A4/A4-06`, `B2/T1/b2-T1-5`.

- **A4-06.** The prefix branch of `rename`
  (`src/features/navigation.rs` ~:600-706) plans only the documents that
  use the old name (~:634-640: "A file that does not use it is not
  renamed, so its own prefixes cannot clash"). But a file the prefix file
  serves that already uses the *new* name, bound by a setting or declared
  nowhere, starts to read it as the renamed prefix: its IRIs change though
  it is not edited (`workspace::prefixes::prefix_file_map`,
  `src/workspace/prefixes.rs` ~:90-101, lets a folder binding override
  settings). Every served document is checked for uses of the new name
  before the list is filtered; a use that would change its binding refuses
  the rename, naming the file. (Ticket 01's check covers the same files as
  a backstop.)
- **b2-T1-5.** `references` (~:280-328) and `highlights` (~:387-443), and
  their SPARQL forms (`src/sparql/features/navigation.rs` ~:108-125,
  ~:198-215), collect prefix uses by spelling in one file. They use
  `prefixes::binding` as rename and definition do: a local declaration's
  uses in this file; a shared declaration's uses in every file it serves
  (`ide::Session::references`, `src/ide/navigation.rs` ~:62-110, collects
  the documents).

**Blocked by:** 01. **Status:** todo. **Size:** M.

Files: **`src/features/navigation.rs`** (~:280-328, ~:387-443, ~:600-706 and tests), `src/sparql/features/navigation.rs` (~:108-125, ~:198-215), **`src/ide/navigation.rs`** (~:62-110), `test/prefix-rename.test.mjs`, `test/sparql-navigation.test.mjs`.

- [ ] Red first: `test/prefix-rename.test.mjs` "a shared prefix is not renamed to a name another served file already uses" (`prefixes.ttl` with `a:`; `x.ttl` uses `a:`; `y.ttl` uses `b:` from the settings; rename `a` to `b`: an error that names `y.ttl`; no file changes). Fails on the base (`y.ttl`'s IRIs change).
- [ ] The same as a `tests/rename_oracle.rs` case, with the graph of `y.ttl` compared.
- [ ] Red first: `test/prefix-rename.test.mjs` "references of a shared prefix list the files it serves; of a local one, this file" and the highlights twin; `test/sparql-navigation.test.mjs` for a query that takes the prefix from `prefixes.ttl`.
- [ ] `a_shared_prefix_is_not_renamed_in_rdfxml_or_owl` (~:2073) and `definition_of_a_shared_prefix_is_its_last_declaration` (~:1066) pass unchanged.
- [ ] `src/features/navigation.rs` test `timing_a_shared_prefix_rename_scales_with_the_files_that_use_the_name` (N and 2N served files that use it; `t(2N) <= 2.2 * t(N)`).
- [ ] fmt, clippy, lib unit tests, the `timing_` test alone, `test/prefix-rename.test.mjs`, `test/sparql-navigation.test.mjs`, `test/project.test.mjs`, `tests/rename_oracle.rs`.
