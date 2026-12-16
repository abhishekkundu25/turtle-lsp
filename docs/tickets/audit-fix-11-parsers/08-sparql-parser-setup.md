# 08: One set-up of the SPARQL parser; a bad prefix setting is one readable error

**What to build:** spec decision 8, a seam. Findings: `A1/S2/S2-8`,
`A1/S2/S2-6`. A `spargebra::SparqlParser` is set up in five places of the
product, with three different rules for a `prefixes` setting whose
namespace spargebra refuses: the checks bind it to a placeholder
(`src/sparql/diagnostics.rs` ~:57-79, `src/sparql/format.rs` ~:159-196),
the run leaves it out (`src/query/mod.rs` ~:442-452), SHACL fails or skips
(`src/shacl/sparql.rs` ~:101-106, `src/features/shacl_lint/sparql.rs`
~:70-75). So `check` accepts a query that "Run query" refuses with the
parser's raw message.

- `src/sparql/spargebra_input.rs` (the one SPARQL file `shacl` may name)
  gets `parser_with(base, prefixes) -> (SparqlParser, Vec<&str>)`: the
  parser, and the names whose namespace was refused, not bound.
- This ticket moves the three callers outside SHACL to it: diagnostics,
  format, query. The diagnostics report each use of a refused setting
  prefix as an error at the use; `query::parse` then refuses through its
  existing first-error path. The run never binds a placeholder (the query
  would match nothing in silence). `located` (~:461-470) cleans the
  parser's message with `diagnostics::syntax_message` (~:204-227).
- The two SHACL call sites are files of PR 10 in this wave; PR 12
  ticket 19 moves them after both PRs are merged. Until then they keep
  their inline set-up.
- S2-6: an empty query (nothing, a comment, only a prologue) is refused
  as "SPARQL UPDATE is not supported", because a text with no operation
  counts as an update. `query::parse` (~:433-438) refuses a text with no
  operation first, with its own message. **Local choice 11-D: the error
  kind is the existing "unsupported" kind (recommended); the other option
  is a syntax error at the end of the text.**

**Blocked by:** none. Builds on PR 03 (ticket 02 edits other lines of
`src/query/mod.rs`) and PR 07 (the scope sweep in SPARQL diagnostics).
**Status:** todo. **Size:** M (about 120 lines; three inline set-ups go).

Files: `src/sparql/spargebra_input.rs`, **`src/sparql/diagnostics.rs`** (~:56-79, `syntax_message` ~:204-227), `src/sparql/format.rs` (~:157-172), **`src/query/mod.rs`** (`parse` ~:429-459, `located` ~:461-470), **`src/query/tests.rs`**, **`src/sparql/tests.rs`**, `test/query-cli.test.mjs`.

- [ ] Red first: `test/query-cli.test.mjs`, "a prefixes setting with a relative namespace is one readable error in check and in query": `turtle-lsp.json` `{"prefixes":{"rel":"rel/"}}` and `SELECT * WHERE { ?s rel:p ?o }`: `check q.rq` reports one error on `rel:p` and exits 1; `query q.rq` fails with the same message and no `['%']` list. Fails on the base (`check` exits 0; `query` prints "expected one of Prefix not found, ['%'], …").
- [ ] Red first: `a_text_with_no_query_is_refused_as_empty` in `src/query/tests.rs` beside `update_is_unsupported`: `""`, `"# just a comment"`, `"PREFIX x: <http://x/>"` give an error that does not name UPDATE. Fails on the base.
- [ ] Class test (check and query agree) in `src/query/tests.rs`: over `known_queries()` (`src/sparql/tests.rs` ~:1637) and the query fixtures, crossed with a good and a bad prefix setting: `Document::diagnostics` has an error exactly when `query::run` refuses the text as a syntax error.
- [ ] `a_fallback_syntax_error_is_placed_in_the_written_text` (`src/query/tests.rs` ~:825) is updated to the new `located`; `grep -n "SparqlParser::new" src/sparql/diagnostics.rs src/sparql/format.rs src/query/mod.rs` finds nothing outside tests.
- [ ] Budget: `node bench/perf.mjs --only typed-completion` (row `typed-sparql-word`) and `--only editing` do not move outside the spread.
- [ ] fmt, clippy, lib unit tests, `cargo test --test w3c_sparql`, `cargo test --test w3c_sparql_eval`, `test/query-cli.test.mjs`, `test/sparql.test.mjs`, `test/sparql-format.test.mjs`.
