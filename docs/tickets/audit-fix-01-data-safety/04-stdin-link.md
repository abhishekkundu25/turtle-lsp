# 04: Standard input replaces the file it names, through a link too

**What to build:** spec part 2 (A1/A5/A5-12). `check -
--stdin-filename alias.ttl`, where `alias.ttl` is a symbolic link to
`data.ttl`, validates the text from standard input and also the old
`data.ttl`. `Targets::read` resolves the links of the folder only
(`src/cli/files.rs` ~:119-124), and the context filter compares paths as
written (~:362-368: `p != path`), so the scan's `data.ttl` stays as
context.

Compare file identities: the context filter leaves out a path whose
`canonical` form equals the `canonical` form of the stdin path. The name
shown and the URI stay the ones the user gave.

**Blocked by:** 01 (same file, other hunks). **Status:** todo. **Size:** S.

Files: **`src/cli/files.rs`** (`Targets::read` ~:112-133 and the context filter ~:362-368 only), `test/cli-stdin.test.mjs`.

- [ ] Red: `test/cli-stdin.test.mjs`, "check -: a stdin name that is a
  link to a file replaces that file", beside `check -: the text replaces a
  file at its path, which is neither context nor reported` (~:129): a
  shape allows one `urn:p` value; `data.ttl` has one; standard input
  changes the value, named `alias.ttl` (a link to `data.ttl`). Expected:
  exit 0, as for `--stdin-filename data.ttl`. Fails on `main` with
  `expected at most 1 value(s)`. Skipped on Windows.
- [ ] Table in the same test: the stdin name is the file, a link to it, a
  link in a linked folder, and a name with `./` and `..`: one result for
  all.
- [ ] fmt, clippy, `test/cli-stdin.test.mjs`, `test/cli.test.mjs`.
