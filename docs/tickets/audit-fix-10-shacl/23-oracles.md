# 23: The SHACL oracles that span tickets

**What to build:** spec "Testing Decisions", the class-level tests that
no single ticket owns. Test code only; a failure found here is fixed in
the ticket that owns the code, with a unit test on the reduced input.

1. **Order independence** (`src/shacl/validate/tests.rs`): for every
   shapes-and-data input of the unit tests that has more than one shape, a
   seeded shuffle of the statements and of the values of each parameter
   gives the same sorted results and failures (tickets 01 to 05).
2. **`check` and the editor agree with settings**
   (`tests/diagnostics_agree.rs`): one workspace with `lint.ignore`,
   `shacl.maxTriples` and `reasoning.diagnostics` set, checked whole, file
   by file, and open in `Embedded`: the three lists agree for each file
   (tickets 11 and 12).
3. **One message in every syntax** (`test/shacl-validate.test.mjs`): the
   same shapes and data in Turtle, JSON-LD and OWL Functional give the
   same message text for a literal with a combining mark, a typed literal
   and a computed SPARQL value (tickets 15, 16 and 19).
4. **Cost** (`src/features/shacl_validate.rs` tests): one `timing_` test
   over the whole `run` with N documents, N datasets, recursive shapes and
   a custom component, N and 2N, `t(2N) <= 2.2 * t(N)` (tickets 04 to 07).

**Blocked by:** 05, 07, 12, 16, 19. **Status:** done. **Size:** tests
only (about 250 lines).

Files: **`src/shacl/validate/tests.rs`**, **`tests/diagnostics_agree.rs`**, `test/shacl-validate.test.mjs`, **`src/features/shacl_validate.rs`** (tests).

- [ ] Each of the four tests is shown to fail when its ticket's fix is reverted (one seeded bad change per test, named in the PR description): the cache line of ticket 05, the filter of ticket 11, the writer of ticket 15, the compile reuse of ticket 07.
- [ ] The shuffle prints its seed on failure and takes `SHACL_SHUFFLE_SEED` to replay it.
- [ ] fmt, clippy, lib unit tests, `timing_` tests one at a time, `cargo test --test diagnostics_agree`, `test/shacl-validate.test.mjs`.
