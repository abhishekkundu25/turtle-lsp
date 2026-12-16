# 14: `install.sh` prints the path it installed to, and reads a CRLF checksum list

**What to build:** two findings in the shell installer.

- `B2/T9/b2-T9-9`: the last line of output is the installed path, written
  with `echo` (`install.sh` ~:129). Under `dash` (`/bin/sh` on Ubuntu),
  `echo` reads `\c` in the path as "stop here", and the caller
  (`action.yml` ~:37 takes the last line) gets a cut path. Use
  `printf '%s\n'`.
- `B2/T9/b2-T9-10`: the checksum is found with an exact match on the file
  name field (`awk`, ~:89). A `SHA256SUMS` with CRLF line ends leaves a `\r`
  on that field, so a correct file is refused. Strip a final `\r` before the
  match. `install.ps1` is not affected (`Get-Content` strips it).

**Blocked by:** none. **Status:** done. **Size:** S (2 lines).

Files: `install.sh` (~:89, ~:129), `test/install.test.mjs`.

- [ ] Red first, `B2/T9/b2-T9-9`: `test/install.test.mjs` (it runs `sh install.sh` against a local HTTP release), "the path printed last is the path installed to, whatever characters it has", beside "installs the release's binary, checked against SHA256SUMS, and prints its path last" (~:86): the install folder is named `test\copy`; the last line is that folder's `turtle-lsp`, and the file is there. Fails on `main` before the fix where `sh` is `dash` (Ubuntu CI); the test prints which shell `sh` is. Repro: `sh $SP/audit3/repro/b2-T9/unix.sh`.
- [ ] Red first, `B2/T9/b2-T9-10`: the same file, "a SHA256SUMS with CRLF line ends is read", beside "a wrong checksum, a missing download or a SHA256SUMS without the archive installs nothing" (~:131). Fails on `main` before the fix.
- [ ] Class test: the same file, "the installer's answer does not depend on how the checksum list or the path is written": a table of `SHA256SUMS` forms (LF, CRLF, the `*name` binary marker, extra entries, the entry last with no final newline) by install folders (a space, a backslash, a percent sign, a leading dash): each installs and prints the exact path; a wrong hash in any form installs nothing.
- [ ] No `echo` with a variable is left in `install.sh` (`grep` shown in the PR).
- [ ] `timeout 120 node --test --test-timeout=30000 test/install.test.mjs`.
