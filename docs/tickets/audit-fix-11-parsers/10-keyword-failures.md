# 10: A syntax error is reported where the query stops making sense

**What to build:** spec decision 10. Finding: `A1/S2/S2-3` (with its
duplicate `A1/S2/S2-9`). spargebra's `keyword_text`
(`vendor/spargebra/src/parser.rs` ~:2603-2609) fails after it has read
the keyword's length, so the furthest failure of the grammar lies after
the real place. `locate` (`src/sparql/validate.rs` ~:131-221) takes the
length back off, but only for words that are all letters (~:167-177):
`ENCODE_FOR_URI` has `_`, so a missing operand is reported as "expected
ENCODE_FOR_URI", one token late (S2-3). And because every keyword failure
is marked further on, the grammar's own messages ("BIND is overriding an
existing variable") lose against them (S2-9).

Two steps, in this order:

1. The one-line fix for S2-3: the keyword test accepts `_` and digits.
   This alone closes S2-3.
2. A spike (half a day at most): rule `keyword_text` as a lookahead that
   fails at its start (`&(…) [_]*<n> / expected!(literal)`), as a patch
   `vendor/spargebra/keyword-start.patch`. If every expected set of the
   test suite is the same or better, it lands, `locate`'s length
   subtraction (~:172-177) is deleted, and S2-9's message is shown. If
   the spike shows worse messages for other errors, step 2 is not
   landed, S2-9's half stays open, and the README records it with the
   evidence.

**Blocked by:** 09 (lock: the vendored parser, `PATCH.md`, `locate`), 08
(lock: `located` and the messages). **Status:** todo. **Size:** S for
step 1; M with step 2 (the patch and its record).

Files: **`src/sparql/validate.rs`** (`locate` ~:162-178, module doc ~:1-17), **`vendor/spargebra/src/parser.rs`** (~:2598-2609), `vendor/spargebra/keyword-start.patch` (new, step 2), **`vendor/spargebra/PATCH.md`**, **`tools/check-vendor.sh`**, **`src/sparql/tests.rs`**.

- [ ] Red first: `a_missing_operand_is_marked_where_it_is_missing` in `src/sparql/tests.rs` beside `a_syntax_error_marks_the_token_where_the_query_stops_making_sense`: `SELECT * WHERE { ?s ?p ?o FILTER(?o > ) }` has its error on `)` and names no keyword. Fails on the base (on `}`, "expected ENCODE_FOR_URI").
- [ ] Step 2 only: `SELECT * WHERE { ?s ?p ?o . BIND(1 AS ?s) }` says "BIND is overriding an existing variable" (base: "unexpected '}'").
- [ ] Class test: `every_cut_query_has_one_error_at_or_before_the_cut`: each query of `known_queries()` cut after each of its tokens gets one syntax error, at or before the cut, and no message names `ENCODE_FOR_URI` or `<unreported>`.
- [ ] `tools/check-vendor.sh` passes when step 2 lands; the golden record of `tests/w3c_sparql.rs` is unchanged (it holds parsed queries, not errors).
- [ ] fmt, clippy, lib unit tests, `cargo test --test w3c_sparql`, `test/sparql.test.mjs`, `test/sparql-actions.test.mjs`.
