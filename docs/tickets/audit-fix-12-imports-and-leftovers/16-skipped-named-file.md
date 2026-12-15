# 16: A file named on the command line and skipped makes the run incomplete

**What to build:** spec decision 16. Finding: `A1/S10/S10-5`.
`check notes.txt` prints "not an RDF or SPARQL file, skipped" and exits 0
(`load_lenient`, `src/cli/files.rs` ~:344-360; `incomplete` is declared
later, ~:371, and not set there). The help says exit 2 when "a file or
folder was skipped" (`src/cli/mod.rs` ~:107-109, ~:144-146); README
~:1501 lists only the 50 MB case.

**Decision D3(c): recommended "exit 2 for a file the user named; a file
found by a folder scan and skipped stays exit 0".** The flag is declared
before the loop and set in that arm (2 lines); README's exit-code table
gets the case in the close-out. Stated effect: `query` loads its files
with the strict loader, so `query notes.txt q.rq` then fails instead of
running over nothing; and a commit hook that passes every changed file
to `check` gets exit 2 for a `.txt`. **If the maintainer chooses exit
0,** the two help sentences are changed to say "a file over 50 MB or a
folder that cannot be read", and no code changes.

**Blocked by:** none. Builds on PR 01 (tickets 01 and 04 edit other
functions of `src/cli/files.rs`). **Status:** todo. **Size:** S (2 lines,
or 2 help sentences).

Files: `src/cli/files.rs` (~:344-371), **`src/cli/mod.rs`** (the help, only in the other branch), **`test/cli.test.mjs`**, `test/cli-help-examples.test.mjs`.

- [ ] Red first: `test/cli.test.mjs`, "check: a named file that is not RDF or SPARQL is skipped with a warning (exit 2)" beside "check: a file over 50 MB is skipped with a warning naming it (exit 2)": `check data.txt`, `check --format json data.txt` and `format data.txt` each exit 2 with the warning; `check .` over a folder that holds `data.txt` exits 0. Fails on the base (exit 0).
- [ ] Class test: `test/cli-help-examples.test.mjs` gets a table with one fixture per exit-code cause the help of `check` and `format` lists; each gives the code the help states.
- [ ] fmt, clippy, lib unit tests, `test/cli.test.mjs`, `test/cli-help-examples.test.mjs`, `test/query-cli.test.mjs`.
