# Less repeated work: smaller code that does less

Status: in progress. Tickets:
[../tickets/less-repeated-work/](../tickets/less-repeated-work/README.md).
One phase, one PR. The findings come from a static audit of 0.27.1
(23 December 2026) for complexity and duplication; the ids (B15-1, …) are the
audit's. Two reviewers tried to prove each one wrong by reading the code.
Nothing was run then, so this work measures every claim.

## Problem Statement

In seven places the server or a client finds or keeps the same fact twice, on
paths that run per answer, per keystroke, per opened file or per `check`:

1. **Each answer is written by a JSON serializer of our own** (B15-1). It
   gives the text `serde_json` gives, with the object members sorted by key.
   No client needs the order: a JSON object has none.
2. **The index counts what nobody counts** (B13-1). Eight lists of each
   source hold how often an item occurs. Only whether it occurs is read.
3. **The curation facts are kept twice** (B13-2): in three lists and in a
   summary for each IRI. A change of a source walks four lists, and looks one
   IRI up in the marks up to three times.
4. **An OWL document's declarations are read twice** (B06-1): once to know
   which IRIs are declared, then again to map them, with five pieces of state
   to put back between the passes. The OWL/XML reader also has its own copy of
   the name rules, and makes a `String` for each abbreviated IRI (B06-5).
5. **Completion in a SHACL query proves each item alone** (B03-1): it copies
   and lexes the whole literal for each of up to 200 items.
6. **The browser clients edit a second copy of each open text** (B16-2,
   B16-3) at every keystroke. The page needs it only when the worker dies, and
   Monaco has the text. VS Code for the Web holds it beside the server's own.
7. **Each `check` and each save walks the folders for XML catalogs** (B14-1),
   also when every import is an ontology of the workspace and no catalog can
   be asked.

## Solution

Remove the second copy, pass, walk or proof. No feature, setting, message or
limit changes. Each change deletes more than it adds, except the last, which
adds two lines and saves a walk.

## User Stories

1. As an editor user, I want each answer written once by the library the server already has, so that large answers come sooner.
2. As a user of any LSP client, I want every answer to hold the same members and values as before, so that nothing in my client changes.
3. As a user of the browser editor, I want the same from the embedded server.
4. As a user who types in a large document, I want the index to compare half the memory for each keystroke.
5. As a user of a large workspace, I want each indexed file to take less memory.
6. As a user of other open documents, I want their diagnostics refreshed for exactly the same changes as before: a term that appears or goes, a first or last definition, a deprecation.
7. As a Protégé user, I want OWL/XML files with thousands of declarations read in one pass.
8. As a ROBOT user, I want the same for OWL Functional files.
9. As an OWL author, I want go-to-definition to reach the `Declaration` wherever it stands in the file, and the first axiom when there is none.
10. As an OWL author, I want each reference to keep its role, so that rename, references and unused checks answer as before.
11. As an opener of a hostile OWL file, I want the IRI and size limits to hold as before.
12. As a SHACL author, I want completion in a long `sh:select` to answer in the time of one check of the query, not of 200.
13. As a SHACL author, I want an accepted item never to break the string literal: raw quotes, escapes and an unclosed string included.
14. As a SHACL author, I want an item whose edits would overlap never offered.
15. As a SHACL author, I want a rename in an embedded query refused as before when the literal has a fault.
16. As a browser user, I want each keystroke to cost one update of the text on the page's thread less.
17. As a browser user, I want every open file, with its last text and version, back when the worker crashes and starts again.
18. As a VS Code for the Web user, I want a closed file with unsaved changes to fall back to the text on disk, as before.
19. As a user of `check` in CI, I want no folder walk for catalogs when all imports are in the workspace.
20. As a Protégé user with a `catalog-v001.xml`, I want an import that is not in the workspace to resolve through it as before, and the folders walked once for each pass.
21. As a maintainer, I want one place for each of these facts, so that a change to one cannot miss the other.
22. As a maintainer, I want each gain measured against `main`, with the runs, the spread and what limits it.

## Implementation Decisions

- **JSON:** the writer of answers is one call to `serde_json`. Allowed
  differences: the order of members, and the order of the files in a rename's
  `changes`. That map is a hash map, so the order can change from run to run;
  LSP gives it none. An answer must not hold one key twice.
- **Index lists** hold each item once, sorted by id. The type that pairs an
  item with a count goes, with the functions that sum and count.
- **Curation marks:** the summary of an IRI holds five named facts (term,
  defined, deprecated, undeprecated, ontology) in the space its padding takes
  today, so it does not grow. One walk compares the old and the new summaries
  and steps one count for each fact. The three separate lists go. The set of
  changed IRIs is the same.
- **OWL mapping:** one pass. An IRI used before its declaration is noted as a
  guess, and the guesses are corrected at the end, by the reference's index
  and never by its span (elements read from one XML entity share a span). At a
  limit, a declaration that is past it no longer counts. Today such an IRI has
  no definition at all.
- **OWL/XML names:** the reader calls the name rules of the syntax module and
  the standard-prefix rule beside the standard prefixes, and keeps one buffer
  for expansions.
- **Embedded completion:** one proof for each request that the literal is one
  sound token, then a plain mapping of each edit. A completion item that
  deletes is refused (none does), and so are two edits that overlap. A rename
  may delete (`ex:prices` to `ex:price`), but not between two quote
  characters, which it could join.
- **Browser page:** the LSP client asks the page for its open documents when
  it starts a new worker. It keeps the last settings only.
- **VS Code for the Web:** the layer over the disk keeps which documents are
  open, not their text. The server's text is the one asked on close.
- **Catalogs** are scanned at the first import that is not in the workspace,
  once for each pass. The walk and its limits stay as they are.
- **No public interface changes**, and no module rule of `ARCHITECTURE.md`.
- **Budgets (pass/fail):**
  - no row of `bench/perf.mjs` that covers a changed path gets worse than
    `main` by more than the spread of alternating runs;
  - the memory rows (`document-symbol-rss`, `big-file-peak`) do not grow;
  - the browser engine does not grow;
  - each claimed gain is measured, or the close-out says that it did not show
    and why.

## Testing Decisions

A good test here compares an answer with the simple definition of it: the new
path against a rebuild, a full lexing or a parsed value. It does not look at
how the answer was made. Counters are used only where the claim is "this work
is not done".

- **JSON:** the tests that compare an answer with the value it was made from,
  and one that no answer of `initialize` holds a key twice.
- **Index:** the existing comparison of incremental updates with a rebuild,
  and the tests of the exact change set and of each document's generation. One
  new row: a nested JSON-LD node that has only a definition.
- **OWL:** the tests of roles and definitions, of the budgets, and the oracles
  of both syntaxes. New: a declaration after its first use, in both syntaxes
  and with an entity.
- **Embedded queries:** a table test over the four delimiters, raw quotes
  beside the cursor, a bad escape and an open string, compared with a full
  lexing of the edited literal.
- **Browser:** the host tests of a crash, with the documents given by the
  page, and the web worker test of VS Code.
- **Catalogs:** a counter of walks: none for local imports, one for several
  others. The Node tests of catalogs stay as they are.

## Out of Scope

- Every other finding of the audit, also in the files touched here.
- A second folder-walk shared with the index, and the size limit of a catalog.
- A cache of the catalogs between passes.
- Notifications as text: slower in the browser.
- The faults the audit found, which get their own PR.

## Principles

- **subtract-before-you-add:** every ticket deletes the second copy; none adds
  a layer.
- **foundational-thinking:** the summary of an IRI becomes the one shape of
  the curation facts (ticket 02).
- **migrate-callers-then-delete-legacy-apis:** the client's constructor, the
  index lists and the JSON writer change with all their callers and tests in
  one ticket; no old form stays.
- **separate-before-serializing-shared-state:** the tickets own disjoint
  files, so all run at once.
- **explain-the-number:** each gain is measured in alternating runs, with the
  spread and the limiter.

## Further Notes

The order of the files in a rename's answer is the one visible change.
