# 07: One function says what a type makes its subject

**What to build:** spec decision 5. Findings: `B1/S8/B6`, `A1/S10/S10-6`,
`A1/A3/A3-4`. `knowledge` exports one `pub(crate)` function: the kind bits
a type IRI gives its subject (`TERM_CLASS`, `TERM_PROPERTY`,
`TERM_CONCEPT`, and shape and ontology for icons), from the exact lists
`curate` already uses (`src/knowledge/facts.rs` ~:166-168, ~:770-790:
`class_types`, `property_types`, `concept`, `ontology`). The suffix tests
are deleted and their callers use it, with `Knowledge::term_kind`
(`src/knowledge/read.rs` ~:359) where they hold a knowledge:
`symbols::kind_of` (`src/features/symbols.rs` ~:17-29),
`hierarchy::{is_property, kind_of}` (`src/features/hierarchy.rs` ~:49-68),
`completion::guess_kind` (`src/features/completion.rs` ~:886-899),
`graph::kind_of_types` (`src/extensions/graph.rs` ~:894-903; its shape
test stays bound to the SHACL namespace). A subject of `rdfs:subClassOf`
or `rdfs:subPropertyOf` gets its kind through `term_kind`.
`semantic::meta_type` (`src/features/semantic.rs` ~:379-395) moves to the
same function only if its tokens do not change.

A3-4: `completion/ofn.rs::kinds` (~:264-290) unions `Entity::typed_by`
(`src/ofn/signature.rs` ~:226-240) over the types;
`owl:FunctionalProperty` gives both property kinds. A type that names one
kind wins; the ambiguous type counts only when no other type decides.

**Blocked by:** none. **Status:** todo. **Size:** M (net deletion).

Files: `src/knowledge/facts.rs` and `src/knowledge.rs` (the export), **`src/features/symbols.rs`** (~:13-29), `src/features/hierarchy.rs` (~:44-68), **`src/features/completion.rs`** (~:886-899 only; PR 06 edits other functions), **`src/features/completion/ofn.rs`** (~:264-290; PR 06 edits ~:97-102, ~:222-232), `src/extensions/graph.rs` (~:894-903), `src/features/semantic.rs` (~:379-395, optional), `test/hierarchy.test.mjs`, `test/graph.test.mjs`.

- [ ] Red first: `src/features/symbols.rs` test `a_kind_comes_from_the_meta_class_not_from_a_name` (`ex:a a ex:BusinessClass . ex:b a ex:RentalProperty . ex:Puppy rdfs:subClassOf ex:Dog . ex:C a owl:Class .`: `ex:a` and `ex:b` are OBJECT; `ex:C` CLASS; `ex:Puppy` CLASS when asked with the knowledge, per the outline's inputs). Fails on the base.
- [ ] Red first: `test/hierarchy.test.mjs` and `test/graph.test.mjs`, in each "an instance whose type is named like a class or a property is neither": the same two instances are no class and no property in `typeHierarchy` and `turtle/graph`.
- [ ] Red first: `src/features/completion/ofn.rs` test `a_functional_data_property_is_no_object_property` (`ex:p a owl:DatatypeProperty, owl:FunctionalProperty`: offered in `DataPropertyAssertion(|`, not in `ObjectPropertyAssertion(|`); the OWL/XML twin in `src/features/completion/owx.rs` tests (test only; the code is shared).
- [ ] `grep -rnE 'ends_with\("(Class|Property|Shape|Ontology)"\)' src` finds only `graph.rs`'s SHACL-bound shape test.
- [ ] fmt, clippy, lib unit tests, `test/hierarchy.test.mjs`, `test/graph.test.mjs`, `test/knowledge.test.mjs`, `test/completion-ranking.test.mjs`, `test/ofn-completion.test.mjs`, `cargo test --test chaos`.
