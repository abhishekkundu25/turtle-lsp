# 03: OWL documents are mapped in one pass

**What to build:** OWL Functional and OWL/XML documents get the same graph,
references, roles, definitions and errors as before from one pass over the
axioms. The OWL/XML reader uses the shared name rules and one buffer.

**Blocked by:** None (can start immediately). **Status:** ready-for-agent

Files: `src/ofn/`, `src/owx/`, `src/syntax/names.rs` (visibility only).

- [ ] The declaration pass and its reset of state are gone. Early guesses are corrected by the reference's index.
- [ ] `references_are_exact_with_their_roles_and_definitions`, `a_prefix_binds_where_it_is_declared_in_both_passes`, `declarations_do_not_spend_an_earlier_axiom_s_budget` and `a_terms_own_axioms_are_not_uses_of_it` pass; only comments and names may change.
- [ ] New tests: a declaration after the first use and after two uses, in both syntaxes; in OWL/XML also with the use inside an entity, where spans are equal.
- [ ] `owx/reader.rs` has no name rules of its own, and makes no `String` for each abbreviated IRI.
- [ ] The OWL oracles and the `ofn` and `owx` chaos tests pass.
