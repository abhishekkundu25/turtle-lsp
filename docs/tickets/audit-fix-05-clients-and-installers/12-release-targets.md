# 12: One list of release targets, and every selector held to it

**What to build:** the targets a release publishes are written in
`.github/workflows/release.yml` (~:139-145), and five other places choose
an archive or a binary name by operating system and architecture, each by
hand: `build.lua` (`asset`, ~:61-73), `install.sh` (`asset`, ~:33-47),
`install.ps1` (~:40-48), the JetBrains `ServerLocator.platform`
(`ServerLocator.java` ~:67-84) and `hostPlatform` in
`editors/jetbrains/build.gradle.kts` (~:149-158); the test helper
`test/nvim-release.mjs` (`ASSET`, ~:20-26) is a sixth. No test compares
them.

- `B2/T9/b2-T9-4`: `build.lua` knows no Windows ARM64 archive (~:71) and
  compares the architecture by exact case (`ARM64` is not matched,
  ~:64-65), though the release builds `turtle-lsp-win32-arm64.zip`. On a
  Windows ARM64 machine the plugin asks for Rust. Lower-case the machine
  name and add the target; add it to `ASSET` in `test/nvim-release.mjs`.
- The lever: `test/fixtures/release-targets.json` (new): for each target
  its operating system, its architecture names (`x86_64`, `amd64`, `AMD64`,
  `arm64`, `aarch64`, `ARM64`), its archive name and its binary name. It
  lists **archive targets** apart from VSIX-only targets: `alpine-x64` is in
  the release matrix (~:143) but has no server archive (~:270), so no
  installer may ask for it.

**Blocked by:** none. **Status:** done. **Size:** S (about 5 source lines;
the fixture and the parity test are about 120 lines).

Files: `test/fixtures/release-targets.json` (new), `test/release-targets.test.mjs` (new), `build.lua` (~:61-73), `test/nvim-release.mjs` (~:20-26), `test/nvim-plugin.test.mjs`, `editors/jetbrains/src/test/java/io/github/abhishekkundu25/turtlelsp/ServerLocatorTest.java`, `editors/jetbrains/build.gradle.kts` (~:192-193: one system property with the fixture's path).

- [ ] Red first, `B2/T9/b2-T9-4`: `test/nvim-plugin.test.mjs` (headless `nvim -l build.lua` against a local HTTP release), "build.lua asks for the win32-arm64 zip on Windows ARM64, however the machine name is cased", beside "build.lua asks for the win32-x64 zip on Windows" (~:195): with the machine reported as `ARM64` and as `arm64`, the request is `/turtle-lsp-win32-arm64.zip`. Fails on `main` before the fix (no request; "needs Rust"). Repro: `sh $SP/audit3/repro/b2-T9/run.sh build`.
- [ ] Class test: `test/release-targets.test.mjs`, "every selector names the archive the release publishes, for every target and every spelling of the architecture": the fixture's archive targets equal the release matrix's rows that have an archive step (read from the workflow file); then, for each target and architecture name: `build.lua` (run with `nvim -l` and the shim the plugin test uses), `install.sh` (its `asset` function run under `sh` with a fake `uname`), `install.ps1` (on Windows runners; elsewhere its mapping is read from the file), and `ASSET` give the fixture's archive name, or refuse where the fixture has none.
- [ ] `ServerLocatorTest.java`, `platformsAreNamedAsTheReleaseNamesThem` (~:61), reads the same fixture in place of its own list (the Gradle test task passes the path).
- [ ] A target added to the fixture alone makes the class test fail for each selector that lacks it (the implementer shows it once with a made-up target).
- [ ] `timeout 120 node --test --test-timeout=60000 test/release-targets.test.mjs test/nvim-plugin.test.mjs`.
