# AGENTS.md

turtle-lsp is a Rust language server and command-line checker for RDF and
SPARQL, with a VS Code extension, a Neovim plugin and a browser build.
[ARCHITECTURE.md](ARCHITECTURE.md) maps the modules and the rules between
them; each file's `//!` doc says what it owns.

## Where things live

- An editor request: its routing by document kind is in `ide::Session`
  (`src/ide/{navigation,display,edit}.rs`), its feature code in `features`
  (RDF) or `sparql::features` (SPARQL). `src/server.rs` only decodes the
  params and encodes the answer.
- Formatting: what the Turtle and SPARQL formatters share (options, token
  document, triple terms, printer) is in `src/layout/`; each formatter's
  walk of its syntax stays in `features::format` or `sparql::format`.
- File extensions and file names: the one table in
  `src/workspace/kinds.rs`. The watcher glob (`kinds::watched_glob()`) is
  built from it, and `Syntax::from_extension` must match it (a test checks
  it). `data/file-kinds.json` is the same table for the clients (VS Code,
  JetBrains, Neovim, the browser): a test in `kinds.rs` holds it equal to
  the Rust table, and a test in each client holds that client's lists to
  it. A new row goes in both, then in each client.
- Where a line ends (`\n`, `\r\n` or a lone `\r`): `syntax::lines`. A
  reader of line breaks asks it, never `\n` alone.
- A workspace change: the `Workspace` method returns `Effects`, and
  `Server::apply` acts on them. A request that reads other files calls
  `Server::settle_cross_file` first.
- Server state: the groups in `src/server/{client,caps,progress,shacl,reasoning,hovers,refresh,layers,index,workspace_diagnostics}.rs`;
  what goes out on stdio, written as JSON text, in `src/server/wire.rs`.
  What the client declared it accepts is `ClientCaps` (`src/server/caps.rs`),
  read once from `initialize`: an answer whose shape depends on it asks
  it, never the params. Hover and completion documentation is written in
  Markdown only; `src/ide/plain.rs` turns it into plain text where
  `ide::Session` hands it out. SHACL results and reasoning findings move
  with the text in `src/server/results.rs`. A thread that reads the
  knowledge index works on a `knowledge::Mirror` (`src/knowledge/mirror.rs`).
- What an edit of one document changes for the others: a change channel,
  acted on in `src/server/refresh.rs`. Lints: `knowledge::Changes` and the
  described generation. Display (inlay hints, semantic tokens, lenses):
  the display generation. Reference lenses of queries:
  `Refresh::query_changed`. A new cross-file fact goes on one of them, and
  `tests/refresh_oracle.rs` gets a case for it.
  How jobs run (`Spawn::Thread`, `Spawn::Inline`): `src/worker.rs`, which
  every module that starts a job uses.
- SHACL shapes and IRIs: `src/shacl/model.rs` and `src/shacl/vocab.rs`,
  read by the shape lint and the validator.
- A request, command or lens beyond the LSP standard: a file of its own in
  `src/extensions/`, listed in `extensions::{handles, capabilities,
  request}`. It reads the session's documents, the settings and the
  libraries. Core code never names `extensions`, except `src/server.rs` and
  the Run query lens in `src/features/lens.rs`. An extension never changes
  shared code to suit itself: what it lacks is a core or library change,
  proposed on its own.
- The libraries name only libraries: `syntax` and `sparql::lexer` only
  `syntax`; `rdf`, `shacl` and `sparql::spargebra_input` only `syntax`,
  `rdf`, `shacl` and those two `sparql` files. `sparql::{structure,
  validate, diagnostics, format}` have layers of their own in the same
  test, and are not libraries. The libraries name no LSP or
  JSON crate (`lsp_types`, `lsp_server`, `serde_json`). Nothing below
  `server` names `crate::server` (only `server` and `extensions` do).
  Product code never names `crate::oracle`. The test `boundaries` in
  `src/lib.rs` fails on a line that breaks any of these rules.

Make a new item `pub(crate)`. Make it `pub` only when a consumer uses it
(`web/engine`, `examples/`, `tests/` or `src/main.rs`), and add its path to
the "Public interface" doctest in the crate doc of `src/lib.rs`.
`cargo test --release --locked --doc` fails when a listed path stops being
public.

## Build and test

Build and test in release mode only: timing tests and budgets mean nothing
in a debug build. The Node tests run the binary in `target/release`, so
build it first.

```sh
cargo build --release --locked      # about a minute (whole-program optimisation)
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
```

Keep every test run under two minutes: wrap it in `timeout 120`, and run one
file at a time when a whole suite takes longer. Compiling is not a test run.

```sh
timeout 120 cargo test --release --locked --lib -- --skip timing_   # unit tests
timeout 120 cargo test --release --locked --lib -- timing_ --test-threads=1  # wall-clock unit tests, one at a time
timeout 120 cargo test --release --locked --test chaos     # one integration test file
timeout 120 cargo test --release --locked --doc            # the public-interface list in src/lib.rs
timeout 120 node --test --test-timeout=30000 test/cli.test.mjs
timeout 120 npm run test:latency                           # wall-clock checks, one at a time
node web/build.mjs && timeout 120 node --test --test-timeout=60000 web/test/engine.test.mjs
(cd editors/vscode && timeout 120 node --test test/*.test.mjs)
(cd editors/vscode && npm run build && timeout 120 npm run test:web)  # the browser entry in VS Code for the Web; needs web/build.mjs first and Google Chrome
```

- The VS Code Node tests load the extension's own source through
  `editors/vscode/test/host.mjs`, a stand-in for the `vscode` module whose
  fakes hold any asynchronous call until the test settles it. Test a race
  of the extension there, not with timers.
  `editors/vscode/test/lifecycle-orders.test.mjs` runs every order in which
  the completions of a flow can come; a new flow goes there too.
- The Neovim tests (`test/nvim.test.mjs`, `test/nvim-plugin.test.mjs`) run
  the `nvim` on `PATH`; CI runs them on Neovim 0.12.6, and on Linux also on
  0.11.7. The JetBrains tests (`editors/jetbrains`, `./gradlew test`, JDK
  21) download an IDE, so they are CI's: the `jetbrains` job on Linux and
  `jetbrains-windows` on Windows.

- Name a wall-clock lib test `timing_…`: CI runs those serially, apart
  from the parallel run. CI's Tests, VS Code and Browser jobs build without
  fat LTO; a nightly run (`schedule` in `ci.yml`) builds with the shipped
  profile and runs the chaos tests with a new seed and 200,000 iterations.
- A chaos failure prints a replay line: `CHAOS_SEED`, `CHAOS_ITERS` and
  `CHAOS_ONLY=<iteration>` rerun that one input. A watchdog fails any
  iteration over its budget (`CHAOS_ITERATION_BUDGET_MS` overrides it) and
  saves the input under `target/tmp`. Fix what the chaos tests find, with a
  unit test on the reduced input; never `#[ignore]` a test or exempt a check.
  The workspace replay oracle (`src/workspace/replay_tests.rs`) prints
  `REPLAY_SEED`, `REPLAY_ITERS` and `REPLAY_ONLY=<iteration>` the same way.

- Leave `TMPDIR` at its default, outside the repository. The tests make
  their workspaces in the system temp folder and run `check --fix` there
  without `--root`, so the root is the nearest folder with a `.git`: under
  the repository, that is the repository, and the fixes rewrite tracked
  fixtures.
- A test that changes files works on a copy in a temp folder;
  `test/fixtures/` stays as committed. Fixtures use neutral names
  (`ex:`, `http://example.org/`): no employer or private project.
  `test/fixtures/real/` is private and gitignored; tests skip it when it is
  absent.
- The corpus tests read `test/corpus/` (downloaded by `npm run corpus`,
  gitignored). Without it they print `skipped`; with `CI=true` they fail.
- Nothing uses the network by default, and no test reaches the internet. A
  test that fetches serves the document from a local listener; the servers
  that `test/lsp-client.mjs` starts get `TURTLE_LSP_ALLOW_PRIVATE_HOSTS=1`
  (loopback is refused otherwise) and a private `TURTLE_LSP_CACHE_DIR`, so
  no test writes the user's cache. Start servers through it. It declares
  code-action literals and document symbols as a tree, as VS Code and
  Neovim do; a test of a client without them sets its own
  `textDocument` entries.
- A pending (`todo`) test that starts passing fails `npm run test:node`,
  which names it; promote it by removing its `todo`.
- Run the benchmark (`node bench/perf.mjs`) only on a quiet machine (load
  average under 1, nothing else building), never next to a test run.
  `--only big-file-peak` measures the peak memory mimalloc commits for
  `format --check` and `check --no-shacl` on a 2.5 MB file and fails over 64
  bytes per input byte. The resident memory it prints beside it is not
  checked: Linux counts about 40% more than macOS for the same commit. `--only document-symbol-rss` reports the server's memory before and
  after 20 `documentSymbol` requests on a 100,000-triple file. Its budget is
  1.3 times the memory before; the bench prints both figures and does not
  check the ratio. `--only cli-format-write` times `format` rewriting
  2,000 unformatted files against `format --check` on the same tree; the
  row `format-write-tree` notes the ratio against its 3x target and does
  not fail on it. `--list` names every scenario.

## Release

1. Set one version in `Cargo.toml`, `Cargo.lock`, `web/engine/Cargo.lock`
   (its `turtle-lsp` entry), `editors/vscode/package.json`,
   `editors/vscode/package-lock.json` (two fields),
   `editors/jetbrains/gradle.properties` (`pluginVersion`) and the top heading of
   `CHANGELOG.md`: rename `## Unreleased` to `## X.Y.Z — YYYY-MM-DD`.
   `web/engine/Cargo.toml` stays `0.0.0`.
   `RELEASE_TAG=vX.Y.Z node --test test/versions.test.mjs` checks all of
   them.
2. When `rust-toolchain.toml` moves to a new compiler, run clippy on it;
   lower `rust-version` in `Cargo.toml` only after clippy passes on the
   lower number (its comment says why it is 1.91).
3. When spareval or spargebra moves to a new release, re-apply the patches in
   `vendor/spareval` (`vendor/spareval/PATCH.md`) or `vendor/spargebra`
   (`vendor/spargebra/PATCH.md`), update that crate's row in
   `tools/check-vendor.sh`, keep the exact `=` pin in `Cargo.toml` (the
   `[patch.crates-io]` entry applies only while it matches), and run
   `tools/check-vendor.sh`.
4. To refresh a vocabulary, set its row's URL and version in
   `data/vocab-sources.tsv` and run `tools/check-vocab.sh --write`. It fails
   and prints the new file's SHA-256: copy it into the row and run the
   script again. Read the removed terms it prints against the publisher's
   release notes. A term the publisher's file lacks goes in
   `data/vocab-patches.tsv` with its reason, never in an extract.
5. A target added to or removed from the release goes first in
   `test/fixtures/release-targets.json`, the one list of the archives a
   release publishes. `test/release-targets.test.mjs` then fails for each
   place that chooses an archive and disagrees (`release.yml`, `build.lua`,
   `install.sh`, `install.ps1`), and `ServerLocatorTest` for the JetBrains
   plugin.
6. Push the tag `vX.Y.Z` on a commit of `main` whose CI passed. The release
   workflow publishes to the Marketplace from the GitHub environment
   `release`, which must hold the `VSCE_PAT` secret, and to Open VSX and
   JetBrains Marketplace when the repository variables `OVSX_PUBLISH` and
   `JETBRAINS_PUBLISH` are `true` (secrets `OVSX_PAT` and
   `JETBRAINS_MARKETPLACE_TOKEN` in the same environment).

## Talking to the maintainer

- Write your replies to the maintainer in ASD-STE100 (Simplified
  Technical English). Code, commits, docs and PR descriptions keep their
  usual style.
