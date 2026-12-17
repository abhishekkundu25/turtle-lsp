# 03: `check --fix` fixes only what the run reports

**What to build:** `--select`, `--ignore` and `--min-severity` limit the
fixes as they limit the report, and a plain `--fix` never changes what a
valid JSON-LD document means. Findings: `B1/S10/S10b-2`, `B1/S10/S10b-8`.
`cli::check::run` (`src/cli/check.rs`) builds one predicate over a
diagnostic from the three flags (today `keep` at ~:114-116 and the severity
test at ~:133, report only) before the fix step (~:52-53) and uses it in
both places. `batch::fix_all_on_disk` and `fix_all_in` (`src/batch.rs`
~:438-452) take it as `&dyn Fn(&Diagnostic) -> bool` and skip a diagnostic
it rejects before asking for its fixes; the public `batch::fix_all` keeps
its signature and keeps all.

**Decision D3(b):** recommended, `jsonld-undefined-prefix` joins the codes
whose fixes are unsafe (`as_fixes`, `src/batch.rs` ~:749-754, beside
`RENAME_CODES` and `VALUE_CODES`, ~:44-49). If the maintainer chooses to
keep it safe: this ticket changes nothing for S10b-8, and ticket 10 changes
the contract text (~:206-209) and the README row of `--fix` to say that the
fix rebinds compact IRIs in JSON-LD.

**Blocked by:** 02 (same function, one hunk after the other). **Status:**
done. **Size:** S.

Files: **`src/batch.rs`** (~:44-49, ~:438-452, the diagnostic loop of `fix_all_in`, ~:749-754), `src/cli/check.rs` (~:52-53, ~:114-116, ~:133), `test/cli.test.mjs`, `test/cli-codes.test.mjs` (if it lists the safe codes).

- [ ] Red first: `test/cli.test.mjs` "check --fix: --ignore, --select and --min-severity limit the fixes", beside "check: --select, --ignore and --no-shacl" (~:233): `--fix --ignore unused-prefix` keeps the unused prefix; `--fix --select undeclared-prefix` declares the prefix and keeps the unused one; `--fix --min-severity warning` keeps a hint-level finding's text; `--fix --unsafe-fixes --ignore unknown-term` renames nothing. Each fails on the base.
- [ ] Red first (D3b as recommended): `test/cli.test.mjs` "check --fix: a JSON-LD prefix is added only with --unsafe-fixes" (a valid document with `{"rdfs:label":"x"}` and a loaded context; plain `--fix` leaves the bytes; `--unsafe-fixes` adds the member).
- [ ] Class table in the same file: for each code that has a fix (the list `test/cli-codes.test.mjs` reads), `--fix --unsafe-fixes --ignore <code>` leaves that code's findings and the text under them.
- [ ] `src/batch.rs` test `fix_all_applies_unsafe_fixes_only_when_asked` (~:1122) gains the JSON-LD case.
- [ ] fmt, clippy, lib unit tests, `test/cli.test.mjs`, `test/cli-codes.test.mjs`, `test/cli-json.test.mjs`, `web/test/engine.test.mjs`.
