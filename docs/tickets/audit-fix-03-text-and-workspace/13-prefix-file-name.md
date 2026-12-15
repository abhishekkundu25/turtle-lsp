# 13: A prefix file has one name rule

**What to build:** `B1/S9/B1-S9-1`. The name `prefixes.ttl` is compared in
three ways in `src/workspace/prefixes.rs`: `is_prefix_uri` (~:14-16, exact
`/prefixes.ttl`), `file_name == PREFIX_FILE` (~:56, exact) and
`find_prefix_file` (~:266-274, `d.join(PREFIX_FILE).is_file()`, which a
case-insensitive volume answers for `Prefixes.ttl`). On macOS and Windows a
`Prefixes.ttl` supplies prefixes, but no change to it reaches any file, and
`check` differs from Linux. One rule, in one function (`is_prefix_name`),
used by all three.

**Open choice 03-C (not one of D1 to D8):** recommended: the name is exact
on every volume. `find_prefix_file` takes the candidate only when the
directory entry's real name is `prefixes.ttl` (compare the file name of the
canonical path, which the import policy check beside it already computes).
A `Prefixes.ttl` then supplies nothing anywhere, as on Linux today; the
CHANGELOG says so. If the maintainer prefers any letter case, all three
tests become case-insensitive and the lookup lists the directory once per
cached directory; the tests below flip their expectation.

**Blocked by:** 08 (same file; that ticket rewrites the lookups this one
names). **Status:** todo. **Size:** S (about 20 lines).

Files: `src/workspace/prefixes.rs` (`is_prefix_uri` ~:14-16, ~:56, `find_prefix_file` ~:255-282), `src/workspace/tests.rs`, `test/cli.test.mjs`.

- [ ] Red first: `src/workspace/tests.rs`, `a_prefix_file_in_another_letter_case_is_treated_the_same_on_every_volume`, beside `prefixes_are_cached_by_file_and_a_change_reaches_only_the_files_it_serves` (~:857): with `Prefixes.ttl` beside `a.ttl` (`ex:a ex:p ex:b .`), `a.ttl` reports `undeclared-prefix` before and after a change to `Prefixes.ttl`. On a case-insensitive volume it fails on `main` before the fix (no diagnostic); on a case-sensitive volume it passes before and after, and the test says which case it ran. Repro: `$SP/audit3/repro/b1-S9/prefixcase.mjs`.
- [ ] `test/cli.test.mjs`, "check gives the same result for Prefixes.ttl on every platform" (the expected output is a literal, the same on Linux and macOS CI).
- [ ] The control with `prefixes.ttl` (three `undeclared-prefix` rows after the prefix is dropped) is in the same test.
- [ ] fmt, clippy, lib unit tests, `timeout 120 node --test --test-timeout=30000 test/cli.test.mjs`.
