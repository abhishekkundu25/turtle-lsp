# 15: The JetBrains plugin knows where its server came from

**What to build:** two findings in `ServerLocator.find`
(`editors/jetbrains/src/main/java/io/github/abhishekkundu25/turtlelsp/ServerLocator.java`
~:36-58) and its caller.

- `B2/T9/b2-T9-13`: `find` returns a path with no record of its source
  (the configured path, the bundled binary, or `PATH`), and the factory
  makes whatever it got executable (`TurtleLanguageServerFactory.java`
  ~:62-65). So the plugin changes the mode of a user's own file, and on
  `PATH` it takes the first regular file named `turtle-lsp` even when it
  cannot run, skipping a working one later (~:56). The result carries its
  source. Only the bundled copy is made executable; a `PATH` entry must be
  executable to be taken; a configured path that is not executable is an
  error that says so.
- `B2/T9/b2-T9-14`: `Path.of` (~:38, ~:53) throws `InvalidPathException`
  for a malformed entry, and nothing catches it: one bad `PATH` entry (a
  quote on Windows) ends discovery with an exception. A malformed configured
  path is an error that names it; a malformed `PATH` entry is skipped.

**Blocked by:** 12 (lock only: `ServerLocatorTest.java`). **Status:** todo.
**Size:** S (about 30 lines).

Files: `ServerLocator.java` (~:36-58), `TurtleLanguageServerFactory.java` (~:56-66), `editors/jetbrains/src/test/java/io/github/abhishekkundu25/turtlelsp/ServerLocatorTest.java`.

- [ ] Red first, `B2/T9/b2-T9-13`: `ServerLocatorTest.java` (plain JUnit, inside `./gradlew test`), `aFileOnThePathThatCannotRunIsSkippedAndNeverMadeExecutable`, beside `onlyAbsolutePathEntriesCount` (~:53): the first `PATH` folder holds a non-executable `turtle-lsp`, the second an executable one: the second is returned, and the first file's mode is unchanged after the factory used the result. Fails on `main` before the fix. The helper `exe()` (~:18-22) makes its files executable from now on.
- [ ] `aConfiguredPathThatCannotRunIsAnError`: the error names the path; the file's mode is unchanged.
- [ ] Red first, `B2/T9/b2-T9-14`: `aMalformedPathEntryIsSkippedAndAMalformedConfiguredPathIsAnError`, beside `aConfiguredPathThatIsMissingOrRelativeIsAnErrorNotAFallBack` (~:36): a NUL character in an entry (it throws on Linux, where CI runs; a quote does on Windows). Fails on `main` before the fix (an exception).
- [ ] Class test: `everySourceOrderAndFileStateGivesOneAnswerAndChangesNoUserFile`: a table of configured path (unset, good, missing, relative, not executable, malformed) by bundled (present, absent) by `PATH` (empty, malformed entry, non-executable, good): the answer is the expected source or the expected error, written by hand per row, and no file outside the bundled folder changes mode.
- [ ] `(cd editors/jetbrains && ./gradlew --no-daemon test)`.
