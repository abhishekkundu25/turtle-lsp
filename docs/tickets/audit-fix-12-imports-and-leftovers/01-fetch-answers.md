# 01: A fetch answer is a document only when it is one; every `Link` field is read

**What to build:** spec decision 1, the fetch seam. Findings:
`B2/T7/b2-T7-7`, `B2/T7/b2-T7-4`, `B2/T7/b2-T7-5`.

- b2-T7-7: after the redirect codes, `fetch::get_from`
  (`src/fetch.rs` ~:172-256) returns any status the HTTP client does not
  raise. An HTTP 300 with an empty body is cached as a resolved ontology,
  and the import is never asked for again. One check after the redirect
  block (~:231): a status outside 200-299 is an error with that status.
  The import loader already remembers a failure for five minutes and does
  not cache it. **Local choice 12-E: an empty 204 stays a document
  (recommended: it is a 2xx; the parser then reports "no triples").**
- b2-T7-4: `header("link")` reads only the first `Link` field (~:233); a
  JSON-LD context named in a second field is lost. All fields are joined
  with `, ` (RFC 9110 allows it).
- b2-T7-5: `alternate_jsonld` (`src/jsonld/loader.rs` ~:693-711) splits
  on every comma and semicolon, also inside `<…>` and `"…"`. One small
  splitter that skips both is used for the two levels.

**Blocked by:** none. **Status:** todo. **Size:** S (about 30 lines).

Files: **`src/fetch.rs`** (`get_from` ~:212-249), **`src/jsonld/loader.rs`** (`alternate_jsonld` ~:693-711 and tests), **`test/cli.test.mjs`**.

- [ ] Red first, each fails on the base: `only_a_2xx_answer_is_a_document` in `src/fetch.rs` tests beside `a_document_is_fetched_with_its_type_and_final_url` (a route that answers `300 Multiple Choices` with no body: an error with status 300; base: `Ok` with an empty body); in `src/jsonld/loader.rs` tests, `a_jsonld_alternate_in_a_second_link_field_is_followed` beside `the_link_alternate_is_fetched_through_the_same_rules` (requests `/separate` then `/ctx`; base: only `/separate`) and `a_comma_inside_the_link_target_is_part_of_it` beside `link_headers_name_the_jsonld_alternate` (`</ctx,a>; rel="alternate"; type="application/ld+json"` gives `/ctx,a`; base: none).
- [ ] Red first, through the CLI: `test/cli.test.mjs`, "check: an import answered with HTTP 300 is not cached as loaded" beside "check: turtle-lsp.json cannot turn on the network; --network can": two `check --network` runs against a local listener; the second run asks for `/book` again. Fails on the base (no request).
- [ ] Class tests: a status table through `fetch::get` (200, 203, 204, 300, 304, 305, 400, 404, 500: only 2xx is a document); a `Link` table for `alternate_jsonld` (several fields joined, a comma in the target, `title="a, b"`, `rel="alternate preload"`, parameter names in upper case).
- [ ] The tests serve from a local listener (`fetch.rs` tests' `serve`, `loader.rs` tests' `serve_with`); the CLI test uses `runAsync` with its private cache directory. No test reaches the internet.
- [ ] fmt, clippy, lib unit tests, `test/cli.test.mjs`, `test/imports.test.mjs`, `test/jsonld.test.mjs`.
