# 01: The shortener finds a prefix by lookup, not by scan

**What to build:** spec decision 1, `Shortener`. Local-name completion over
many described terms no longer tries every prefix for every term. Finding:
`B2/T2/T2-14`. In `src/syntax/names.rs`, `Shortener` (~:112-138) keeps
`names` sorted and `split` (~:133) runs `find` over all of them per IRI.
`new` builds a map from namespace to the name `shorten_order` (~:105)
prefers; `split` tries the IRI's cut points from the longest (after the
last `#`, `/` or `:`; then the ends of the namespaces that do not end
there, kept in a short list by length) and takes the first whose rest
`writes` (~:99) accepts. The choice is today's, byte for byte. Callers
(`features::completion::described_candidates`, ~:531-585, and the others)
do not change.

**Blocked by:** none. **Status:** todo. **Size:** S (about 60 lines).

Files: **`src/syntax/names.rs`** (~:105-138 and tests).

- [ ] Red first: `src/syntax/names.rs` test `timing_the_shortener_scales_with_the_iris_not_the_prefixes` (P and 2P prefixes with N and 2N IRIs spread over them; `t(2) <= 2.2 * t(1)`). Fails on the base (ratio near 4).
- [ ] Class test, beside `the_shortener_splits_as_shorten_writes` (~:578): for 2,000 random scopes from a fixed seed (nested namespaces, two names for one namespace, OBO `…/GO_`, namespaces ending in `:`, locals with `:`, `.` and `%`), `Shortener::split(iri)` equals what `shorten(iri, scope)` writes, for IRIs inside, beside and outside every namespace.
- [ ] `shorten_ties_are_decided_by_length_then_order_not_by_the_map` (~:527) and `shorten_takes_the_longest_namespace_that_leaves_a_pn_local` (~:549) pass unchanged.
- [ ] `test/completion-ranking.test.mjs` passes unchanged; `node bench/perf.mjs --only typed-completion` is not slower (figures in the PR description).
- [ ] fmt, clippy, lib unit tests, the `timing_` test alone, `cargo test --test chaos`.
