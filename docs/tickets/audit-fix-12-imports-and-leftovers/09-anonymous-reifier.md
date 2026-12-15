# 09: `~ []` is a reifier

**What to build:** spec decision 9. Finding: `A1/S1/S1-4`. RDF 1.2
Turtle allows an anonymous blank node as a reifier
(`ex:s ex:p ex:o ~ [] .`). The parser takes an IRI, a prefixed name or
`_:label` and leaves `[` unread (`P::reifier`,
`src/syntax/parser.rs` ~:1730-1739), so the statement is a syntax error;
the formatter's own grammar has the same gap (`Cst::reifier`,
`src/features/format.rs` ~:458-466). Each gets one arm for `[` `]` (the
parser as `rt_subject` does at ~:1670-1674, the formatter with
`empty_pair`). A reifier `[ ex:p ex:o ]` with content stays an error: the
grammar allows only the empty form. SPARQL already accepts `~ []`.

**Blocked by:** none. Builds on PR 07 (ticket 14 edits other functions of
`parser.rs`). **Status:** todo. **Size:** S (about 10 lines).

Files: `src/syntax/parser.rs` (~:1730-1739), `src/features/format.rs` (~:458-466), `src/syntax/parser/tests.rs`, `tests/format.rs`.

- [ ] Red first, each fails on the base: `an_anonymous_reifier_is_a_blank_node` in `src/syntax/parser/tests.rs` beside `rdf12_syntax` (`ex:s ex:p ex:o ~ [] .` and `ex:a ex:b << ex:s ex:p ex:o ~ [] >> .`: no error, one `rdf:reifies` triple with a blank subject; base: "Expected '.', ';' or ','"); `an_anonymous_reifier_formats` in `tests/format.rs` beside `rdf12_constructs` (`ex:s ex:p ex:o~[]{|ex:a ex:b|}.` formats to `ex:s ex:p ex:o ~ [] {| ex:a ex:b |} .` and formatting that again changes nothing).
- [ ] Class test in `tests/format.rs`: `every_rdf12_turtle_form_parses_and_formats`: one line per alternative of the RDF 1.2 Turtle grammar's triple-term, reifier and annotation rules; each parses with no error, formats, and the formatted text has the same triples (counted against `oxttl`, as `tests/oxttl_oracle.rs` does). The parser and the formatter's grammar cannot drift on these forms again.
- [ ] `~ [ ex:p ex:o ]` is still an error.
- [ ] fmt, clippy, lib unit tests, `cargo test --test format`, `cargo test --test w3c_conformance`, `cargo test --test oxttl_oracle`.
