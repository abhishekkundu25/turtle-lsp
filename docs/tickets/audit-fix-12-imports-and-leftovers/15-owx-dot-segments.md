# 15: OWL/XML: an absolute IRI whose dot segments are removed gets a warning

**What to build:** spec decision 15. Finding: `B1/S6/S6-N3`. The OWL/XML
reader resolves every IRI, so `http://example.org/a/./b/../J` is read as
`http://example.org/a/J`; OWL API keeps an absolute IRI as written. The
two tools then name different terms, and nothing says so
(`any_uri`, `src/owx/reader.rs` ~:1108-1135, makes such a value one that
is resolved; `joins` ~:962-990 warns only for relative references and
returns early when no `xml:base` is in scope).

**Decision D7(b): recommended "warn, with the code the reader's other
OWL API departures use, and name both IRIs".** `joins` tests the
absolute case first, before its early return: when the resolved form
differs from the written one, it warns once per place, inside the same
warning budget as the relative case. The IRI turtle-lsp reads does not
change. **If the maintainer chooses not to warn,** the finding is closed
as by design with one sentence in the module comment of
`src/owx/mod.rs` (with ticket 19's comment edits), and no code changes. Reading the IRI as written
(as OWL API does) is not offered: it would make OWL/XML differ from
RDF/XML and Turtle for the same text.

**Blocked by:** none. `src/owx/reader.rs` is in PR 11's area in this
wave: its tickets 16 and 17 edit `finish` and `literal_body`, not
`joins` (see the README). **Status:** todo. **Size:** S (about 15
lines).

Files: `src/owx/reader.rs` (`joins` ~:962-990), `src/owx/tests.rs` (~:636, ~:1558), `src/owx/timing.rs` (~:454, one test).

- [ ] Red first: `an_absolute_iri_with_dot_segments_warns_that_owl_api_keeps_them` in `src/owx/tests.rs` beside `a_reference_owl_api_joins_to_the_base_otherwise_is_a_warning`: `<Class IRI="http://example.org/a/./b/../J"/>` and `…/v1.0/../K` each get one warning that names both IRIs; `urn:x:./L` (its resolved form is the same) gets none. Fails on the base (no warning). With no `xml:base` in the document, as in the audit's input.
- [ ] `iris_resolve_against_the_base_in_scope` (~:636) has `http://example.org/a/../E` in its text: its expected list gains that one warning, in this ticket.
- [ ] Class test: `relative_iris_owl_api_reads_otherwise_warn_in_linear_work` (`src/owx/timing.rs` ~:454) also runs with dotted absolute IRIs: the warnings stay inside their budget and the work stays linear.
- [ ] fmt, clippy, lib unit tests, `timing_` tests one at a time, `cargo test --test owx_oracle`, `test/owx-editor.test.mjs`.
