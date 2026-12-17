# 12: Inlay hints sit after the term and inside the range asked

**What to build:** spec decision 7, "Inlay". Findings: `A1/S8/S8-9`,
`A1/A4/A4-14`. `inlay::placed` (`src/features/inlay.rs` ~:45-60) returns
`r.span.end` for JSON-LD, which is the end of the string's content, so the
hint is drawn before the closing quote; it returns the offset after the
quote that follows the span. `inlay_hints` (~:24-34) keeps a reference
that overlaps the requested range; it also drops a hint whose placed
position is outside the range.

**Blocked by:** none. **Status:** done. **Size:** S.

Files: `src/features/inlay.rs` (~:24-60 and tests), `test/jsonld.test.mjs` is NOT edited (PR 09 owns it): the protocol case goes in `test/display.test.mjs`.

- [ ] Red first: `src/features/inlay.rs` test `a_jsonld_hint_follows_the_closing_quote` (`{"@type": "ex:Person"}` with a label for the class: the hint's position is after the `"`). Fails on the base.
- [ ] Red first: `no_hint_is_placed_outside_the_range` (a range that ends inside a reference whose hint goes after it).
- [ ] An escaped JSON-LD string (`ex:Person`) still gets its hint after the quote and no panic (the audit-essentials test of this module passes unchanged).
- [ ] fmt, clippy, lib unit tests, `test/display.test.mjs`, `cargo test --test chaos`.
