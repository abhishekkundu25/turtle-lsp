# 13: `build.lua` replaces the server only with one that runs

**What to build:** four findings in the Neovim build script. Each lets a
bad or old binary replace a working one, or stops a good one from being
installed.

- `B2/T9/b2-T9-11`: `exec` (`build.lua` ~:32-38) treats a signal as a
  failure only for the timeout, and `run` (~:40-46) checks the exit code
  only. A `cargo build` stopped by a signal has code 0, so the build
  "succeeds" and an old `target/release` output is installed. Any non-zero
  signal is an error in `exec`.
- `B2/T9/b2-T9-5`: after a build, the script copies
  `target/release/turtle-lsp` (~:200-208). Cargo chooses its output folder
  (`CARGO_TARGET_DIR`, a `build.target` in the user's configuration), so a
  stale file at the hard-coded path is installed after a good build.
  **Open choice 05-D (not one of D1 to D8):** recommended: run
  `cargo build --release --locked --message-format=json-render-diagnostics`
  and take the `executable` of the `compiler-artifact` message for the
  `turtle-lsp` binary (about 10 lines; it covers every way Cargo can be
  configured). The one-line option, `--target-dir <plugin>/target`, covers
  `CARGO_TARGET_DIR` but not a configured target triple.
- `B2/T9/b2-T9-6`: `install` (~:128-134) renames the staged file into
  place, and only then is `--version` run, with its result printed whatever
  it is (~:223-224). A binary that cannot run replaces one that could, and
  the script reports success. `install` runs `<staged> --version` first and
  refuses unless it exits 0 with no signal, as `install.sh` (~:106) and
  `install.ps1` (~:95-96) do; the message at the end uses that result.
- `B2/T9/b2-T9-12`: on Windows the archive is unpacked with whichever `tar`
  is first on `PATH` (~:174). Git's GNU `tar` cannot read the release's zip.
  Use `%SystemRoot%\System32\tar.exe` on Windows, as the test helper
  already does (`test/nvim-release.mjs` ~:28-31).

**Blocked by:** none. `build.lua` and `test/nvim-plugin.test.mjs` are
shared with 12 (separate hunks: 12 edits `asset`, ~:61-73). **Status:**
todo. **Size:** S (about 35 lines).

Files: `build.lua` (~:32-46, ~:128-134, ~:174, ~:200-224), `test/nvim-plugin.test.mjs`.

- [ ] Red first, `B2/T9/b2-T9-11`: `test/nvim-plugin.test.mjs`, "a cargo build stopped by a signal installs nothing", beside "a cargo build that produces no binary is an error, not a silent success" (~:244): the fake cargo kills itself with TERM while a stale `target/release/turtle-lsp` exists; the script fails and `bin/` is unchanged. Fails on `main` before the fix (`success=true installed=old-output`). Repro: `sh $SP/audit3/repro/b2-T9/run.sh build`.
- [ ] Red first, `B2/T9/b2-T9-5`: the same file, "the server installed after a cargo build is the one cargo built, wherever cargo put it": with `CARGO_TARGET_DIR` set and a stale file at `target/release`, the installed bytes are the new build's. Fails on `main` before the fix (`installed=stale`). The fake cargo of the existing fallback tests (~:226, ~:244) prints the artifact message.
- [ ] Red first, `B2/T9/b2-T9-6`: the same file, "a new server that cannot run does not replace the installed one", beside "a failed update leaves the installed server in place" (~:253): the new binary exits 42 for `--version`; the script fails and the old binary's bytes are still in `bin/`. For the download path and for the build path. Fails on `main` before the fix (`installed=incompatible`, exit 0).
- [ ] Red first, `B2/T9/b2-T9-12` (Windows runner only; skipped elsewhere with the reason): "the release unpacks with Git's tar first on PATH", beside "build.lua installs the release's server in bin/, and vim.lsp.enable attaches it" (~:90). Fails on `main` before the fix on Windows.
- [ ] Class test: `test/nvim-plugin.test.mjs`, "only a server that ran replaces the installed one": a table of failure points (asset missing, checksum wrong, unpack fails, cargo fails, cargo stopped by a signal, cargo builds nothing, the new binary fails `--version`, the rename fails) for the download and the build path. For every row the exit is non-zero, the message names the step, and `bin/turtle-lsp` has the bytes it had before; only the row with no failure replaces them. No staged file is left behind in any row.
- [ ] `timeout 120 node --test --test-timeout=60000 test/nvim-plugin.test.mjs`, then `test/nvim-build-handles.test.mjs`.
