# 02: The index keeps each fact once

**What to build:** each source gives the index sorted lists of ids with no
counts, and one summary for each IRI that holds all its curation facts. The
index answers as before, for a full build and for each edit.

**Blocked by:** None (can start immediately). **Status:** ready-for-agent

Files: `src/knowledge.rs`, `src/knowledge/{counts,facts,update,read,mirror,tests}.rs`.

- [ ] `Counts`, `counted`, `summed` and `ByIri::counts` are gone; the lists are sorted by id with each item once.
- [ ] The lists of terms, definitions and deprecations are gone; `apply_curation` is one walk; the five facts have names.
- [ ] The summary of an IRI is not larger than before: a compile-time or test check of its size.
- [ ] `incremental_updates_match_a_rebuild`, `the_change_set_names_what_changed_for_other_documents`, `labels_subtract_exactly_on_replace_and_remove` and the `described_generation_…` tests pass with their assertions unchanged.
- [ ] `every_described_or_typed_subject_counts_as_a_subject` has a row for a nested JSON-LD node with only `skos:definition`, and readers find no description of it.
