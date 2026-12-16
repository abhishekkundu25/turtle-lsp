# 02: One web-scheme check; the Fetch fix for an import mapped to a URL

**What to build:** spec decision 2. Findings: `B2/T7/b2-T7-8`,
`B2/T7/b2-T7-3`.

- b2-T7-8: five places compare a URL with the literal text `http://` or
  `https://` (`src/imports/load.rs` ~:210, `src/imports/mod.rs` ~:636,
  `src/jsonld/loader.rs` `NoNetwork::load` ~:81, `bundled` ~:154-156,
  `is_web` ~:186-188), so `HTTP://example.org/o` is "not a web address"
  for imports and for JSON-LD contexts. `is_web` becomes `pub(crate)` and
  compares the scheme without regard to case; the five sites call it and
  the literal checks are deleted. The IRI is kept as written.
- b2-T7-3: a catalog maps `urn:book` to an HTTP URL; with the network
  off the import is unresolved, but the Fetch quick fix is not offered,
  because `fetch_actions` (~:613-652) checks the scheme of the import IRI
  and the loader checked the mapped URL (`load` ~:189, ~:210-221).
  **Local choice 12-D: recommended "the worker's answer names the imports
  whose target is a web URL" (a set beside the statuses in `Done`,
  ~:123-130; the public `Status` keeps its shape).** `diagnostics_with`
  (~:577-609) marks such a diagnostic through the existing
  `quickfix::FixData` (`src/features/quickfix.rs` ~:38-75, one variant),
  and `fetch_actions` offers the fix when the mark is there or the IRI is
  a web IRI. The message names the mapping. The other option, a target
  field on `Status::Unresolved`, changes a public type and five matches.

**Blocked by:** 01 (lock: `loader.rs`); PR 08 ticket 08 (it gives
`fetch_actions` its range map first). **Status:** todo. **Size:** S
(about 50 lines; five literal checks go).

Files: **`src/jsonld/loader.rs`** (~:75-86, ~:153-164, ~:186-188), **`src/imports/load.rs`** (`load` ~:189, ~:210-221), **`src/imports/mod.rs`** (`Done` ~:123-130, `diagnostics_with` ~:577-609, `fetch_actions` ~:613-652), **`src/features/quickfix.rs`** (`FixData` ~:38-75), **`src/imports/worker.rs`** (tests, and the set in `resolve`).

- [ ] Red first, each fails on the base: `an_import_with_an_upper_case_scheme_is_fetched` in `src/imports/worker.rs` tests beside `fetch_loads_only_the_listed_import_and_names_it_by_its_cache_file` (`HTTP://127.0.0.1:port/ok` with the network on is loaded; base: "Map it to a local file in a catalog-v001.xml"); the context twin in `src/jsonld/loader.rs` tests beside `with_the_network_on_a_context_is_fetched_once_then_cached`; `a_urn_mapped_to_a_web_url_offers_the_fetch_fix_and_names_the_mapping` in `src/imports/mod.rs` tests beside `fetch_actions_are_offered_on_unresolved_web_imports` (a catalog maps `urn:book` to `http://127.0.0.1/book`, network off: the message names the mapping and one action has the argument `urn:book`; base: "no catalog-v001.xml entry" and no action).
- [ ] Class tests: for every case variant of `http`, `https` and `file`, `is_web` and the offered action agree with the lower-case form; a table over the ways an import fails (no mapping, URN to file, URN to URL, web with the network off, a fetch error, a mapped URN whose fetch failed): the action is offered exactly when `Imports::fetch` would load the import.
- [ ] `grep -n '"http://"\|"https://"' src/imports src/jsonld/loader.rs` finds no comparison outside `is_web` and tests.
- [ ] fmt, clippy, lib unit tests, `test/imports.test.mjs`, `test/jsonld.test.mjs`.
