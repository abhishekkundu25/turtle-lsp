# 15: The rename oracle over a workspace of every syntax

**What to build:** the class-level test that spans both tracks. Findings:
none of its own (it keeps the 40 closed). In `tests/rename_oracle.rs`, on
the harness of ticket 01, one workspace that states the same small graph
in the eight RDF syntaxes (Turtle, TriG, N-Triples, N-Quads, JSON-LD with a
`file:` context, RDF/XML, OWL Functional, OWL/XML), with a `prefixes.ttl`, a SHACL shape
with an embedded query and two `.rq` files. For a fixed table of targets
(a class, a property, a datatype, an individual with a relative IRI, a
shared prefix, a local prefix, a JSON-LD term, a SPARQL variable) and new
names (a prefixed name, an absolute IRI, a name in another namespace, a
name that clashes), started from each file that names the target:

1. the answer is an edit or an error; after an edit, every document's
   graph equals the graph before under the effect (`old ↦ new`, or the
   same graph), and no document has a new syntax error;
2. an error leaves every file as it was;
3. `rename(A → B)` then `rename(B → A)` from the same place gives the
   first texts byte for byte;
4. the prepareRename placeholder, sent back, changes no graph;
5. references before the rename and references after it, from the same
   place, list the same ranges shifted by the edits.

And the scaling tests the budgets name that no ticket owns: a term rename
per edited file with N unrelated files beside them.

**Blocked by:** 01-14. Owner: track X writes the workspace and the rows of
its syntaxes; track J adds the JSON-LD targets. **Status:** done. **Size:** tests only (about 300
lines).

Files: `tests/rename_oracle.rs` (the workspace case; tickets 03-10 added their own cases above it), `tests/support/rename.rs` (helpers for properties 3 to 5).

- [ ] The five properties pass for every row; the number of renames that returned an edit and that were refused is printed per syntax, and each syntax has at least one edit that reaches the graph check.
- [ ] Each property is shown to fail when one fix is reverted locally (01 for property 1 on the JSON-LD rows, 06 for property 3, 05 for property 4, 08 or 13 for property 5), and the PR description says which revert was tried.
- [ ] A failure that is not one of the 40 findings is fixed here with a unit test on the reduced case, or, when it belongs to another PR's scope, reported in the README's Departures.
- [ ] `timeout 120 cargo test --release --locked --test rename_oracle` and `--test rename_oracle_jsonld` each run under 60 s; no server process is left.
- [ ] No new `pub` item: the files use `server::Embedded`, `analysis::Analysis` and paths already in the "Public interface" doctest of `src/lib.rs`.
