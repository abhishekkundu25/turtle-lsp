# 10: SPARQL slots inside paths, collections and after GRAPH

**What to build:** spec decision 6, "Slots". Findings: `B1/S2/S2b-4`,
`B1/S2/S2b-5`. In `src/sparql/features/completion.rs`:

- **Paths (S2b-4).** `slot_at` (~:473-537) has no case for the path
  operators, so after one the open predicate reads as written and the
  position becomes an object. It returns `Slot::Predicate` when the token
  before the cursor is `/`, `|`, `^` or `!`, or a `(` or `|` inside a
  path's brackets, while the triple's predicate span is still open at the
  cursor.
- **Where a pattern can start (S2b-5).** `Slot::Subject` stands for two
  things: a place where a pattern may start, and the first term of a
  bracket. `context` (~:330-410) adds `PATTERN` only when the token before
  the cursor is `{`, `.`, `}` or the `)` of a `FILTER` or `BIND`; after
  `GRAPH` or `SERVICE` and inside `( )` or `<<( )>>` it gives the term
  list alone.

**Blocked by:** none. **Status:** done. **Size:** S.

Files: **`src/sparql/features/completion.rs`** (~:330-410, ~:473-537 and tests; ticket 09 edits ~:79-232), `test/sparql-completion.test.mjs`.

- [ ] Red first: `src/sparql/features/completion.rs` test `a_path_position_is_a_predicate`, beside `slots_follow_the_triple` (~:949): after `?s ex:p/|`, `?s ex:p|ex:q|` … `^|`, `!|`, `(ex:p|` the list has `a`, ranks properties first and has no pattern keyword. Fails on the base.
- [ ] Red first: `pattern_keywords_only_where_a_pattern_starts`, beside `pattern_keywords_after_nested_groups_and_filters` (~:868): no `OPTIONAL`/`FILTER` in `( | )`, in `<<( | )>>` and after `GRAPH |`; still offered after `{`, `.`, `}` and after `FILTER(…) |`.
- [ ] `test/sparql-completion.test.mjs`: one path case and one `GRAPH` case over the protocol.
- [ ] fmt, clippy, lib unit tests, `test/sparql-completion.test.mjs`, `cargo test --test chaos`.
