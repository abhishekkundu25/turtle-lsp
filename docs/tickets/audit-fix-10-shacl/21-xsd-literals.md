# 21: Dates, times and durations compare as XSD says

**What to build:** spec decision 21. Findings: `A1/S7/S7-16`,
`A1/A4/A4-18`, `A1/A4/A4-19`, `B1/S7/B1-S7-9`, all in
`src/shacl/literal.rs`.

- S7-16: the day count is computed in `i64` (`date_part` ~:189-207) and
  wraps for a year above about 2.5e16. It is computed in `i128`, as the
  nanoseconds are (`year()` caps a year at `i64`, so no checked
  arithmetic is needed).
- A4-18: `time_part` (~:210-234) keeps nine fraction digits and drops the
  rest, so `24:00:00.0000000001` is "midnight" and two instants that
  differ past a nanosecond are equal. It also returns the digits after the
  ninth (trailing zeros cut); `compare` (~:449-462) breaks a tie with
  them, and the end-of-day check needs every fraction digit zero.
- A4-19: for `xsd:time`, `24:00:00` is `00:00:00`; the `Kind::Time` arm of
  `instant` (~:250) takes the time modulo one day (a dateTime keeps the
  carry to the next day).
- B1-S7-9: a duration's seconds need a digit on both sides of the point
  (`components` ~:359-381): `PT1.S` and `PT.5S` are refused.

**Blocked by:** none (01 changes one visibility in the file: separate
hunk). **Status:** done. **Size:** S (about 40 lines).

Files: **`src/shacl/literal.rs`** (~:189-258, ~:359-381, ~:417-462), `test/invalid-literal.test.mjs`.

- [ ] Red first, `src/shacl/literal.rs` tests, each fails on the base: `dates_far_in_the_future_keep_their_order` beside `ordering` (`2020-01-01` is less than `30000000000000000-01-01`; base: greater); `fractions_past_nanoseconds_count` (`24:00:00.0000000001` is not well formed; `…T00:00:00.0000000001Z` is greater than `…T00:00:00Z`; base: well formed, equal); `midnight_written_as_24_is_midnight` (`24:00:00` equals `00:00:00` as `xsd:time`; base: greater); `a_duration_fraction_has_digits_on_both_sides` beside `lexical_forms` (`PT1.S`, `PT.5S` refused, `PT1.5S` accepted; base: all accepted).
- [ ] Class test: `compare_is_an_order_on_the_boundary_forms`: over a table of boundary lexical forms (years ±1e4, ±2.5e16, ±9e18; `24:00:00`; fractions of 9, 10 and 30 digits; time zones), `compare` is antisymmetric and transitive and agrees with the expected order written in the table; and the duration forms agree with the XSD pattern run through the `regex` crate.
- [ ] `test/invalid-literal.test.mjs`: the `invalid-literal` lint reports `"PT1.S"^^xsd:duration`.
- [ ] fmt, clippy, lib unit tests, `cargo test --test w3c_shacl`, `test/invalid-literal.test.mjs`.
