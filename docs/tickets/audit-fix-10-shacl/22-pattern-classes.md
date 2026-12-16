# 22: `sh:pattern` reads a character class as XSD reads it

**What to build:** spec decision 22. Finding: `A1/S7/S7-8`. The pattern
goes to the `regex` crate as written (`regex`,
`src/shacl/validate.rs` ~:488-528). XSD class subtraction
`[a-z-[aeiou]]` is then a union, and `&&`, `--` and `~~` inside a class
are set operators of the crate, not characters. The loop that already
tracks class depth for the `x` flag (~:491-506) also rewrites a
subtraction `-[` to the crate's `--[` and escapes `&&`, `~~` and a `--`
that is no subtraction.

**Local choice 10-E: recommended "translate".** If the maintainer prefers
the smaller change, then the function returns an error for a class that
holds these forms, which is already a `Constraint` failure (about 10
lines), and the red test expects one failure instead of the match.

**Blocked by:** 01 (lock: the `Pattern` arm calls `regex`). **Status:**
todo. **Size:** S (about 35 lines).

Files: **`src/shacl/validate.rs`** (`regex` ~:488-528), **`src/shacl/validate/tests.rs`**.

- [ ] Red first: `xsd_class_subtraction_and_set_characters_read_as_xsd_reads_them` in `src/shacl/validate/tests.rs` beside `pattern_flags`: `sh:pattern "^[a-z-[aeiou]]+$"` with `"abc"` gives 1 result (base 0) and with `"bcd"` gives 0; `"^[a&&b]$"` with `"&"` gives 0 results (base 1). Fails on the base.
- [ ] Class test: a table of XSD regular expressions with classes (subtraction, nested subtraction, a literal `-` at the start and end of a class, `&&`, `~~`, `--`, the `x` and `q` flags) with a matching and a non-matching value each.
- [ ] `pattern_flags` and `a_pattern_that_does_not_compile_is_a_failure` pass unchanged.
- [ ] fmt, clippy, lib unit tests, `cargo test --test w3c_shacl`.
