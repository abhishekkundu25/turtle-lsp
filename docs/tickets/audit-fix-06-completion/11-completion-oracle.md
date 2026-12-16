# 11: The completion oracle: every offered item, accepted, keeps the document readable

**What to build:** the class-level test of this PR. Findings: none of its
own (it keeps the 32 closed). A new integration file
`tests/completion_oracle.rs`, through the public
`features::completion::complete`, `sparql::features::completion`,
`analysis::Analysis` and `sparql::Document`. For one small valid document
per syntax (Turtle, TriG, N-Triples, N-Quads, RDF/XML, OWL/XML, OWL
Functional, SPARQL query, SPARQL update; JSON-LD rows belong to PR 01),
written in the test (under 2 KB each, with a comment, a string, a
directive, a collection, a reified triple, a property path, an entity and
a split text run where the syntax has them), and for each truncation of it
at a token boundary: at every byte offset on a character boundary, each
offered item is accepted with its `additionalTextEdits`. Then:

1. the edits do not overlap;
2. the text outside the edit ranges is byte for byte the same;
3. the result has no syntax error that the document with a neutral
   placeholder typed at the cursor (a name the syntax allows there) does
   not have;
4. a term item (it carries `data.iri`) reads back as that IRI at the
   edited place; a keyword item lexes as that keyword.

And the chaos exemption goes: `xml_completions_keep_the_parse`
(`tests/chaos.rs` ~:838-858) skips an attribute-name item that has no
declaration (`(false, _, true, None) => continue`). Such an item is
checked with a value written into it (`attr="x"` for a literal attribute,
a valid IRI for an IRI attribute). A failure the oracle or the chaos test
then finds that is not one of the 32 findings is fixed here with a unit
test on the reduced input, or, when it belongs to another PR's scope,
reported in the README's Departures.

**Blocked by:** 01-10. **Status:** todo. **Size:** tests only (source 0;
the test file about 300 lines).

Files: `tests/completion_oracle.rs` (new), **`tests/chaos.rs`** (~:838-858 only; PR 08 edits ~:1318-1333).

- [ ] The four properties pass in all nine document kinds; the number of items accepted per syntax is printed, and none is 0.
- [ ] Each property is shown to fail when one fix is reverted locally (01 for XML attributes, 07 for comments, 09 for multiword keywords), and the PR description says which revert was tried.
- [ ] `timeout 120 cargo test --release --locked --test completion_oracle` runs under 60 s.
- [ ] `timeout 120 cargo test --release --locked --test chaos` passes without the exemption; a replay line is recorded for any failure fixed here.
- [ ] No new `pub` item: the file uses paths already in the "Public interface" doctest of `src/lib.rs`.
