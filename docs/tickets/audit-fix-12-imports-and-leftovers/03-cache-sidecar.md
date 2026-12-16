# 03: The cache: a copy is read against the URL it came from, and a context is not an ontology

**What to build:** spec decision 3, a seam: one reader and one writer of
the cache sidecar in `src/fetch.rs` (~:571-598). Findings: `A1/S9/S9-4`
(with its duplicate `A1/A5/A5-5`), `B2/T7/b2-T7-12`, `B2/T7/b2-T7-10`.

- S9-4: a fetched JSON-LD import that was redirected resolves its
  relative IRIs against the import IRI; Turtle and RDF/XML use the final
  URL. `load` (`src/imports/load.rs` ~:252-264) passes the final URL as
  the base; `belongs_to` (~:484-495) returns the sidecar's URL instead of
  dropping it, and `cached` (~:420-429) and `load_file` (~:504-551) use
  it for a cached `.jsonld`.
- b2-T7-12: opening a cached JSON-LD copy (go to definition) parses it
  with the cache file's own `file:` URL as the base, so its terms change
  IRI and lose their references. `Doc` (`src/workspace/document.rs`
  ~:16-33) gets a base, set by `open_doc_from` (`src/workspace.rs`
  ~:438-479) from the sidecar for a cached `.jsonld`; `analyze_open`
  (~:226-301) parses with it and keeps the document's URI as its
  location, as the import path already does.
- b2-T7-10: the context loader and the import loader send different
  `Accept` headers and share one cache name per URL; a cached context
  stands in for the ontology an import would negotiate at the same URL,
  and each writer deletes the other's file (`store` ~:450-469,
  `Inner::save` in `src/jsonld/loader.rs` ~:497-511). Each representation
  gets its own file: a context is `<hash>.context.jsonld`; an import's
  sidecar gets a third line `import`.

**Local choice 12-A (cache written by a released version): recommended**
"a context is still found under the old name, unless its sidecar has the
`import` line; an old `.jsonld` import copy with no `import` line is
fetched again when the network allows and is unresolved offline". The
sidecar's line 1 and line 2 keep their meaning, so a released binary
reads a new cache as "fetch again". If the maintainer prefers to accept
old import copies as they are, the entries that are already wrong stay
wrong until the cache is cleared. README "Contexts" says contexts come
from "the import cache"; the close-out keeps or changes that sentence by
this choice.

**Blocked by:** 02 (lock: `load`, `loader.rs`). Builds on PR 01
(the document key of `workspace::uri::normalize_uri` and the active layer
in `workspace.rs`, its tickets 12 and 13) and PR 04 (ticket 17 edits
`workspace/document.rs`). **Status:** todo. **Size:** M (about 120
lines).

Files: **`src/fetch.rs`** (~:571-598), **`src/imports/load.rs`** (`load` ~:252-264, `cached` ~:420-429, `store` ~:450-469, `belongs_to` ~:484-495, `load_file` ~:504-551), **`src/jsonld/loader.rs`** (`Inner::cached` ~:481-494, `Inner::save` ~:497-511), `src/workspace.rs` (`open_doc_from` ~:438-479), `src/workspace/document.rs` (~:16-33, ~:226-301), **`src/imports/worker.rs`** (tests), **`test/imports.test.mjs`**, **`test/cli.test.mjs`**.

- [ ] Red first, each fails on the base: `a_redirected_jsonld_import_resolves_against_its_final_url_fresh_and_cached` in `src/imports/worker.rs` tests beside `a_fetched_trig_or_jsonld_document_is_cached_and_read_in_its_syntax` (`/redir/rel.jsonld` answers 302 to `/moved/rel.jsonld` with `{"@id":"#T",…}`: the subject is `…/moved/rel.jsonld#T`, fresh and from the cache; base: `…/redir/…` both times); `test/imports.test.mjs`, "a cached JSON-LD import opened from definition names its terms by their web IRI and finds their references" beside "the quick fix fetches one import on request; its cached copy is what definition opens, read-only" (hover shows the web IRI and references include the use in `main.ttl`; base: a `file:///…/cache/…` IRI and no reference); `test/cli.test.mjs`, "check: a context cached for a URL does not stand in for the ontology an import negotiates there" (a listener that answers by `Accept`: after a `.jsonld` used the URL as its context, `main.ttl` that imports it gets the Turtle and `ex:Book` is described; base: no second request, `ex:Book` undescribed).
- [ ] Class tests: the same ontology served as Turtle and as JSON-LD behind one redirect gives equal subject IRIs, fresh, cached, and in the opened copy; context-then-import and import-then-context over one cache give what fresh fetches give, and each still works offline afterwards.
- [ ] A cache directory written by the released version (a fixture made by hand: a context `.jsonld` with its two-line sidecar, a Turtle import copy with its header line) is read as 12-A says.
- [ ] fmt, clippy, lib unit tests, `test/imports.test.mjs`, `test/cli.test.mjs`, `test/jsonld.test.mjs`.
