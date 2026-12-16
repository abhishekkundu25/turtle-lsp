# 16: The JetBrains tests run on Windows

**What to build:** `B2/T9/b2-T9-16`. The Gradle build's default test
server is `../../target/release/turtle-lsp`
(`editors/jetbrains/build.gradle.kts` ~:146-147), with no `.exe`. The
sandbox copy is already named for the host (~:179-182), but the default is
passed to the tests as a system property (~:192-193), and both IDE test
classes first assert that this file exists (`IdeFeaturesTest.java` ~:91-92,
`ServerInTheIdeTest.java` ~:55-56). On Windows the documented
`./gradlew test` fails before any test runs. Compute the host's binary name
once, beside `hostPlatform` (~:149-158), and use it for the default and for
the sandbox name.

No CI job runs the JetBrains tests on Windows (`ci.yml` has one `jetbrains`
job, on Ubuntu, ~:330-365), so nothing can show this fault or keep it
fixed. Add a `jetbrains-windows` job that builds the server and runs the
plain JUnit tests (`ServerLocatorTest`) and one IDE test class on
`windows-latest`, and add it to the `ci-ok` list (~:753-772).

**Blocked by:** 12 and 15 (lock only: `build.gradle.kts` and
`ServerLocatorTest.java`). **Status:** done. **Size:** S (about 5 lines of
Gradle; about 30 lines of workflow).

Files: `editors/jetbrains/build.gradle.kts` (~:146-158, ~:179), `.github/workflows/ci.yml` (a new job beside `jetbrains`, and `ci-ok`), `editors/jetbrains/src/test/java/io/github/abhishekkundu25/turtlelsp/ServerLocatorTest.java` (a Windows case).

- [ ] Red first: the new `jetbrains-windows` job, added in the first commit with the Gradle file unchanged, fails at "the test server exists" (`IdeFeaturesTest.java` ~:91-92). It fails on `main` before the fix; the run is linked in the PR. The second commit makes it pass.
- [ ] `ServerLocatorTest.java`, `onWindowsTheBundledAndPathBinariesEndInExe`: runs on the Windows job (skipped elsewhere with the reason): the names `ServerLocator` looks for end in `.exe`, and a malformed `PATH` entry with a quote is skipped (the Windows form of ticket 15's case).
- [ ] The class test is the release-target parity of ticket 12: `hostPlatform` and the host binary name are read from the Gradle file and held to `test/fixtures/release-targets.json` for every target.
- [ ] The Ubuntu `jetbrains` job is unchanged and green. The new job is in the `ci-ok` list, and its time is recorded in the README (the IDE download is the cost).
