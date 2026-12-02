The query runner and SHACL validator share one indexed RDF graph, which keeps document origins available while exposing set semantics to SPARQL. The main correctness gap is at the dataset boundary, where some RDF terms acquire different internal identities depending on how they enter the evaluator. The cancellation and memory patches cover several expensive operators, but there are still stages that complete long scans, build indexes or retain tuples without consulting the relevant limit. This review used static inspection of `main` at `e45b2821` (0.21.3). The examples are predictions from source, and the cost estimates count operations rather than elapsed time.

## A6-1 — Ground triple terms fail constant matching

**Category** Bug · **Severity** high · **Confidence** high · **Effort** M

**Location** [src/rdf/dataset.rs:65](../../../../src/rdf/dataset.rs:65), [src/rdf/dataset.rs:119](../../../../src/rdf/dataset.rs:119), [src/rdf/dataset.rs:146](../../../../src/rdf/dataset.rs:146)

**Problem** The dataset gives a stored triple term an `STerm::Id`. It gives the same term supplied by the evaluator an `STerm::Other`. An object lookup accepts only an ID.

**Evidence / scenario** With `ex:` declared, store `ex:s ex:p <<( ex:a ex:b ex:c )>> .` and ask `ASK { ex:s ex:p <<( ex:a ex:b ex:c )>> }`. The ground selector internalizes the constant and the object lookup returns no candidates. The expected answer is true. A variable in the object position can retrieve and display the stored term. All five names are IRIs, so document scoping of blank nodes plays no part.

**Suggested fix** Look up triple terms by RDF term identity, as the adapter already does for literals. Cover a ground object and a join to a triple term supplied by `VALUES`.

## A6-2 — SHACL’s blank-node aliases shadow legal IRIs in ordinary queries

**Category** Bug · **Severity** high · **Confidence** high · **Effort** M

**Location** [src/rdf/dataset.rs:16](../../../../src/rdf/dataset.rs:16), [src/rdf/dataset.rs:68](../../../../src/rdf/dataset.rs:68), [src/rdf/dataset.rs:124](../../../../src/rdf/dataset.rs:124), [src/query/mod.rs:313](../../../../src/query/mod.rs:313), [src/shacl/sparql.rs:1225](../../../../src/shacl/sparql.rs:1225)

**Problem** Every query interprets a named node starting with the private blank-node prefix as a possible alias. If alias decoding fails, lookup skips the normal IRI path. If decoding succeeds, the query can select a blank node for an IRI constant.

**Evidence / scenario** Store `<urn:x-shacl:blank:person> <urn:p> <urn:o> .`. The identical ground `ASK` should be true. The suffix `person` fails alias decoding, so the subject is `Other` and the query returns false. A variable subject still reads the IRI.

**Suggested fix** Keep SHACL substitutions in an explicit map or pass the focus node as a bound term. Always look up genuine named nodes by RDF identity.

## A6-3 — Distinct aggregate state escapes the buffered-row limit

**Category** Bug · **Severity** high · **Confidence** high · **Effort** M

**Location** [vendor/spareval/src/eval.rs:1752](../../../../vendor/spareval/src/eval.rs:1752), [vendor/spareval/src/eval.rs:1774](../../../../vendor/spareval/src/eval.rs:1774), [vendor/spareval/src/eval.rs:2442](../../../../vendor/spareval/src/eval.rs:2442), [vendor/spareval/src/eval.rs:2460](../../../../vendor/spareval/src/eval.rs:2460), [src/query/mod.rs:514](../../../../src/query/mod.rs:514)

**Problem** The local budget patch charges a new group. Each aggregate inside the group maintains its own distinct set without charging the shared counter. The implicit group is created before the charge site.

**Evidence / scenario** With three distinct subjects and a buffer limit of two, `SELECT (COUNT(DISTINCT ?s) AS ?n) WHERE { ?s <urn:p> ?o }` can retain all three subjects and return one result. The expected outcome at the third retained distinct value is `TooManyRows(2)`. `COUNT(DISTINCT *)` also retains entire tuples.

**Suggested fix** Charge each new distinct entry to the shared counter before retaining it. Stop the accumulator when the reservation fails and release its charges on drop.

## A6-4 — A cancelled query still builds the entire graph

**Category** Bug · **Severity** high · **Confidence** high · **Effort** M

**Location** [src/query/mod.rs:302](../../../../src/query/mod.rs:302), [src/query/mod.rs:311](../../../../src/query/mod.rs:311), [src/query/mod.rs:329](../../../../src/query/mod.rs:329), [src/rdf/graph.rs:240](../../../../src/rdf/graph.rs:240), [src/rdf/graph.rs:321](../../../../src/rdf/graph.rs:321)

**Problem** With reasoning off, the first unconditional deadline or cancellation check follows parsing, term interning, both adjacency indexes and repeat marking.

**Evidence / scenario** Pass an already-set cancel flag with `ASK {}` and an ordinary multi-document workspace. The run eventually returns `Cancelled`, but it first reads and indexes every input triple. A deadline that expires during construction has the same delay. Concurrent cancelled runs can each hold their own graph.

**Suggested fix** Check the watch at entry and after parsing. Give graph construction a fallible, periodically checked path through ingestion, row construction and repeat marking.

## A6-5 — A high-degree subject makes later small rows expensive to index

**Category** Performance · **Severity** high · **Confidence** high · **Effort** S

**Location** [src/rdf/graph.rs:487](../../../../src/rdf/graph.rs:487), [src/rdf/graph.rs:500](../../../../src/rdf/graph.rs:500), [src/rdf/graph.rs:522](../../../../src/rdf/graph.rs:522)

**Problem** Whole-graph repeat marking reuses one hash set across subject rows. Clearing a populated hash table resets its control storage across its retained capacity. The overlay branch already discards an oversized table.

**Evidence / scenario** If an early subject has H distinct predicate/object pairs, then S later subjects each have two triples, the small rows repeatedly clear storage sized for H. The cost can grow as H × S for H + 2S input triples. Both queries and SHACL pay during graph construction. This concerns build cost on unique triples.

**Suggested fix** Discard or resize an oversized set when the next row is small. Verify the skewed degree distribution alongside the existing repeat-mark correctness cases.

## A6-6 — A graph-name sentinel changes the identity of an RDF term

**Category** Bug · **Severity** medium · **Confidence** high · **Effort** M

**Location** [src/rdf/dataset.rs:67](../../../../src/rdf/dataset.rs:67), [src/rdf/dataset.rs:114](../../../../src/rdf/dataset.rs:114), [src/rdf/dataset.rs:124](../../../../src/rdf/dataset.rs:124), [src/shacl/sparql.rs:38](../../../../src/shacl/sparql.rs:38), [src/shacl/validate.rs:1901](../../../../src/shacl/validate.rs:1901)

**Problem** In the SHACL dataset the named graph IRI always internalizes as `STerm::Graph`. The same IRI in a stored subject or object is an `STerm::Id`. Bound subject and object lookups reject the sentinel.

**Evidence / scenario** In a SHACL-SPARQL constraint, a default-graph pattern with subject `<urn:x-shacl:shapes-graph>` misses a stored triple with exactly that subject. A pattern with a variable subject can read it. The named graph and an RDF subject are allowed to use the same IRI.

**Suggested fix** Give the IRI one internal identity. Recognize the graph name when matching the graph position.

## A6-7 — The planning-width check skips aggregate arguments

**Category** Bug · **Severity** medium · **Confidence** high · **Effort** S

**Location** [src/sparql/spargebra_input.rs:87](../../../../src/sparql/spargebra_input.rs:87), [src/sparql/spargebra_input.rs:115](../../../../src/sparql/spargebra_input.rs:115), [src/query/mod.rs:403](../../../../src/query/mod.rs:403), [src/shacl/sparql.rs:269](../../../../src/shacl/sparql.rs:269)

**Problem** The width visitor descends into a group's input and skips its aggregate expressions. An `EXISTS` expression can itself contain a graph pattern that needs planning.

**Evidence / scenario** For a group whose aggregate argument contains `EXISTS`, the visitor measures only the input to the group. The identical nested pattern is measured when placed in a filter. An over-limit inner join should produce the same complexity error in either position.

**Suggested fix** Visit the expression of every `AggregateExpression::FunctionCall`, using the existing expression-width visitor. The SHACL walker already has the corresponding match.

## A6-8 — The build buffer and join output buffers use separate accounting

**Category** Bug · **Severity** medium · **Confidence** high · **Effort** M

**Location** [vendor/spareval/src/eval.rs:1244](../../../../vendor/spareval/src/eval.rs:1244), [vendor/spareval/src/eval.rs:3833](../../../../vendor/spareval/src/eval.rs:3833), [vendor/spareval/src/eval.rs:3880](../../../../vendor/spareval/src/eval.rs:3880), [vendor/spareval/src/eval.rs:3930](../../../../vendor/spareval/src/eval.rs:3930), [src/query/mod.rs:559](../../../../src/query/mod.rs:559)

**Problem** The local patch charges build tuples. Each join also materializes all matches for the current probe in `buffered_results` without a charge. The SELECT collector compares its own length against the full limit independently.

**Evidence / scenario** At the join iterator, a build of three tuples plus three compatible matches for one probe holds six tuples under a limit of four. The iterator can construct all three matches before yielding the first one. Further retained output can overlap these buffers.

**Suggested fix** Yield matches incrementally from the current probe. Use the same reservation counter for retained output and operator buffers.

## A6-9 — MINUS can scan buffered candidates without checking cancellation

**Category** Bug · **Severity** medium · **Confidence** high · **Effort** M

**Location** [vendor/spareval/src/eval.rs:1373](../../../../vendor/spareval/src/eval.rs:1373), [vendor/spareval/src/eval.rs:1380](../../../../vendor/spareval/src/eval.rs:1380), [vendor/spareval/src/eval.rs:1409](../../../../vendor/spareval/src/eval.rs:1409), [vendor/spareval/src/eval.rs:4938](../../../../vendor/spareval/src/eval.rs:4938)

**Problem** The patched MINUS build counts rows. Neither probe branch checks the token inside its compatibility scan.

**Evidence / scenario** For a left row with no compatible right candidate, the unkeyed branch inspects every buffered right row. The keyed branch does the same within its selected bucket. A stop requested after the scan begins waits for it to finish. In-memory left rows filtered out by MINUS can trigger further scans before control returns to the result collector.

**Suggested fix** Check a ticker across candidate comparisons and left rows. Propagate a single cancellation error and end the iterator.

## A6-10 — ORDER BY cannot stop a sort already in progress

**Category** Bug · **Severity** medium · **Confidence** high · **Effort** M

**Location** [vendor/spareval/src/eval.rs:1603](../../../../vendor/spareval/src/eval.rs:1603), [vendor/spareval/src/eval.rs:1607](../../../../vendor/spareval/src/eval.rs:1607), [vendor/spareval/src/eval.rs:1629](../../../../vendor/spareval/src/eval.rs:1629), [src/query/mod.rs:774](../../../../src/query/mod.rs:774)

**Problem** The local patch checks cancellation once after collection. The entire comparison sort then runs without a required checkpoint.

**Evidence / scenario** For `ORDER BY ?label` over materialized string values, a stop just after the pre-sort check can wait for the remainder of an O(N log N) comparison sort. Reading a bound value for comparison does not require another quad read.

**Suggested fix** Sort in bounded chunks and merge with periodic checks, or use an interruptible sorting implementation. Compute order keys once per row.

## A6-11 — Update diagnostics erase declarations inside an operation

**Category** Bug · **Severity** medium · **Confidence** high · **Effort** M

**Location** [src/sparql/structure.rs:563](../../../../src/sparql/structure.rs:563), [src/sparql/structure.rs:1299](../../../../src/sparql/structure.rs:1299), [src/sparql/diagnostics.rs:87](../../../../src/sparql/diagnostics.rs:87), [src/sparql/diagnostics.rs:103](../../../../src/sparql/diagnostics.rs:103), [src/sparql/format.rs:177](../../../../src/sparql/format.rs:177)

**Problem** The tolerant walker records declarations it encounters during group recovery. The validator blanks every recorded declaration after the first operation keyword, including declarations in illegal positions, and preloads their prefixes.

**Evidence / scenario** `INSERT DATA { PREFIX ex: <http://example.org/> ex:s ex:p ex:o }` should have a syntax error at `PREFIX`. The rewrite removes the declaration from the group and validates a legal `INSERT DATA` under the preloaded prefix. The formatter's algebra check uses the same position rule.

**Suggested fix** Mark declarations that start an actual update prologue. Apply the compatibility rewrite only there and preserve the base and prefix bindings in effect for each operation.

## A6-12 — Renaming a local prefix also renames earlier external uses

**Category** Bug · **Severity** medium · **Confidence** high · **Effort** S

**Location** [src/sparql/features/rename.rs:171](../../../../src/sparql/features/rename.rs:171), [src/sparql/features/rename.rs:205](../../../../src/sparql/features/rename.rs:205), [src/sparql/features/rename.rs:215](../../../../src/sparql/features/rename.rs:215)

**Problem** Once any local declaration of the selected name exists, `declared || …` admits all occurrences, including those that resolved through the project prefix map before the declaration.

**Evidence / scenario** Give the project `ex:` and use it in the first `INSERT DATA`. After the operation separator, declare a different `PREFIX ex:` and use it in the second operation. Renaming the later declaration to `local` also changes the earlier references to `local:`, where no such binding exists.

**Suggested fix** Filter by each occurrence's `PrefixSource`. When rename starts on an external use, direct the user to its external declaration.

## A6-13 — A fixed index priority makes selective lookups scan broad subject rows

**Category** Performance · **Severity** medium · **Confidence** high · **Effort** S

**Location** [src/rdf/dataset.rs:132](../../../../src/rdf/dataset.rs:132), [src/rdf/dataset.rs:140](../../../../src/rdf/dataset.rs:140), [src/rdf/graph.rs:658](../../../../src/rdf/graph.rs:658), [src/query/mod.rs:748](../../../../src/query/mod.rs:748)

**Problem** A bound subject always selects the outgoing row, even when the object or predicate has a much smaller index row. The remaining restrictions and repeat marks run in a filter below the query watch.

**Evidence / scenario** For a subject with H outgoing triples and a bound object with one incoming triple, lookup may inspect H candidates instead of one. Repeated bound lookups multiply this cost. Rejected candidates do not yield a quad for the watch to check.

**Suggested fix** Compare lengths of the available bound-position rows and iterate the shortest. Check cancellation periodically while filtering long runs of rejected candidates.

## A6-14 — Every edit copies a growing parser prefix table

**Category** Performance · **Severity** medium · **Confidence** high · **Effort** S

**Location** [src/sparql/diagnostics.rs:67](../../../../src/sparql/diagnostics.rs:67), [src/query/mod.rs:446](../../../../src/query/mod.rs:446), [src/sparql/format.rs:165](../../../../src/sparql/format.rs:165), [vendor/spargebra/src/parser.rs:33](../../../../vendor/spargebra/src/parser.rs:33), [vendor/spargebra/src/parser.rs:89](../../../../vendor/spargebra/src/parser.rs:89)

**Problem** Each external prefix insertion first clones the entire parser, which owns a `HashMap<String, String>`. SPARQL document analysis runs this loop even for a tiny query.

**Evidence / scenario** With P valid external prefixes, one diagnostics pass copies P(P−1)/2 existing entries. At 1,000 prefixes that is 499,500 entry copies per edit before grammar validation. Query execution and formatting repeat the same construction.

**Suggested fix** Validate the namespace first, choose the existing fallback where needed, then move the parser through each insertion. Share the prefix setup across callers.

## A6-15 — The prefix organiser can remove a declaration that is in use

**Category** Bug · **Severity** medium · **Confidence** high · **Effort** S

**Location** [src/sparql/lexer.rs:695](../../../../src/sparql/lexer.rs:695), [src/sparql/structure.rs:563](../../../../src/sparql/structure.rs:563), [src/sparql/structure.rs:733](../../../../src/sparql/structure.rs:733), [src/sparql/features/actions.rs:413](../../../../src/sparql/features/actions.rs:413)

**Problem** The lexer interprets `PREFIX:` followed by whitespace as the declaration keyword and `:` outside a declaration too. A valid use of the empty local name under a prefix literally named `PREFIX` disappears from the reference list.

**Evidence / scenario** Put `PREFIX PREFIX: <http://example.org/>` on the first line and `SELECT * { ?s ?p PREFIX: }` on the second. The final `PREFIX:` denotes `<http://example.org/>`. The tolerant walker consumes the split tokens as an incomplete declaration. The unused-prefix fix and the prefix organiser can then delete the only declaration for that term.

**Suggested fix** Recognize the prefixed name in term positions. Test diagnostics, reference lookup and prefix removal for a prefix named `PREFIX` with an empty local part.

## A6-16 — Turtle result rendering groups predicates in quadratic time

**Category** Performance · **Severity** medium · **Confidence** high · **Effort** S

**Location** [src/query/render.rs:455](../../../../src/query/render.rs:455), [src/query/render.rs:464](../../../../src/query/render.rs:464), [src/query/render.rs:496](../../../../src/query/render.rs:496)

**Problem** The renderer indexes subjects, then searches a vector for each predicate of each subject. It does this before reparsing and formatting the generated Turtle.

**Evidence / scenario** A CONSTRUCT result with one subject and 10,000 distinct predicates requires 49,995,000 failed predicate comparisons during grouping. The result itself has only 10,000 triples. The CLI Turtle export and Markdown triple view share this path.

**Suggested fix** Index predicates by subject and retain the vector for output order. Build the extra index lazily for large rows if most subjects have few predicates.

## A6-17 — Query error positions ignore bare carriage returns

**Category** Bug · **Severity** low · **Confidence** high · **Effort** S

**Location** [src/query/mod.rs:470](../../../../src/query/mod.rs:470), [src/sparql/lexer.rs:536](../../../../src/sparql/lexer.rs:536)

**Problem** The query error formatter recognizes LF as a line break and counts a standalone CR as a column. The lexer accepts CR as whitespace, and the editor supports CR-ended documents.

**Evidence / scenario** In `SELECT * {\r?s missing:p ?o\r}` with no `missing` prefix, the offending name starts at line 2, column 4. The query error reports line 1, column 15. The byte offset still identifies the correct token.

**Suggested fix** Use the common line-start calculation for LF, CRLF and CR. Keep the public error column in Unicode scalar values.
