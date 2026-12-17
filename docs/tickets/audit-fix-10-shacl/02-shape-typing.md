# 02: A shape is a SHACL instance of its shape class

**What to build:** spec decision 2. Findings: `A1/A4/A4-02`,
`A1/S7/S7-3`. Shape discovery, the typed flags and the roots compare the
exact IRI `sh:NodeShape` or `sh:PropertyShape` (`src/shacl/model.rs`,
`Shapes::new` ~:109-116 and ~:186-192; `src/shacl/validate.rs`, `roots`
~:1974-1984), and the implicit class target asks only "is it a class"
(`Run::focus_nodes` ~:1853). One helper `model::subclasses(g, class)` (the
walk `components` has inline at ~:297-305, which then calls it) gives the
classes whose instances are shapes. `Shapes::new` types a node through any
of them and records the typing triples on `model::Shape`, so `roots` reads
them and its own exact-IRI closure goes. `focus_nodes` gives the implicit
class target only when `typed_node_shape || typed_property_shape` holds
too.

**Blocked by:** 01 (lock: `validate.rs`, `model.rs`). **Status:** done.
**Size:** S (about 50 lines; the inline walk and the `shape_class` closure
go).

Files: `src/shacl/model.rs` (`Shapes::new` ~:90-214), **`src/shacl/validate.rs`** (`components` ~:297-305, `focus_nodes` ~:1853, `roots` ~:1961-1992), **`src/shacl/validate/tests.rs`**.

- [ ] Red first, `src/shacl/validate/tests.rs` beside `owl_class_is_an_implicit_target`: `a_subclass_of_node_shape_is_an_implicit_class_target` (`ex:Kind rdfs:subClassOf sh:NodeShape . ex:C a rdfs:Class, ex:Kind ; sh:nodeKind sh:Literal . ex:x a ex:C .`: 1 result, base 0) and `an_untyped_class_with_a_target_has_no_implicit_class_target` (`ex:Person a owl:Class ; sh:targetNode ex:bob ; sh:property [...]`, `ex:alice a ex:Person`: 1 result on `ex:bob`, base 2). Both fail on the base.
- [ ] Class test: a table "implicit class target if and only if (typed, directly or through `rdfs:subClassOf*`) and class", four rows.
- [ ] `roots_come_in_the_order_the_graph_lists_them` and `same_shapes_as_the_model_it_replaced` pass; `grep -rn "sh:targetNode" test/fixtures` shows no fixture that relied on an untyped class target (list any in Departures).
- [ ] fmt, clippy, lib unit tests, `cargo test --test w3c_shacl`, `test/shacl-validate.test.mjs`.
