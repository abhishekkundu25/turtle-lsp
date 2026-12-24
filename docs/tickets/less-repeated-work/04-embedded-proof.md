# 04: An embedded query is proved once

**What to build:** completion and rename in a SHACL query prove once that the
string literal is sound, then map each edit into the document. The items
offered are the same.

**Blocked by:** None (can start immediately). **Status:** ready-for-agent

Files: `src/features/embedded.rs`, `test/shacl-sparql-editor.test.mjs`.

- [ ] The proof for each item is gone, with its helper types and the arm for insert-and-replace edits that no code makes.
- [ ] A table test compares each mapped edit with a full lexing of the edited literal: four delimiters, raw quotes on both sides of the cursor, an escaped quote, a `\q`, a line break in a short string, an open string that ends in quotes.
- [ ] A completion item that deletes, a rename that deletes between two quote characters and an item with overlapping edits are refused, each with a test.
- [ ] `a_rename_refuses_a_query_not_yet_closed` and the Node tests of the SHACL query editor pass unchanged.
