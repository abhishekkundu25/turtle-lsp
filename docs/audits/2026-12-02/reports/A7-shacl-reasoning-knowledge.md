The editor and CLI share the SHACL evaluator, so a fix to validation or diagnostic placement reaches both. The highest-impact correctness problems arise when an optimization drops information: an overlay skips an affected focus node, a failed nested check becomes a Boolean answer, or diagnostic deduplication drops the only error. The validator has explicit limits, but path construction and several constraint loops can finish substantial work before those limits take effect. The reasoning worker separates pending and published results, while the knowledge index tracks changes per source. This assessment covers commit `e45b2821` by static inspection; examples describe predicted behavior and cost estimates come from loop bounds.

### A7-1 — One Core constraint can consume both validation budgets before the caller checks them

**Bug · high severity · high confidence · effort M**  
**Location** `src/shacl/validate.rs:845, 1195–1204, 1222–1241, 1321–1332`.

`sh:lessThan` compares every path value with every value of the comparison property. The inner loop neither charges steps nor polls cancellation, and it allocates a result for each failing pair. With cardinalities N and M, one focus node can therefore do N×M comparisons and retain N×M results before the 25,000-result cap takes effect. Even a nested check that needs one counterexample finishes the whole loop. Charge comparisons in batches, stop on cancellation or exhaustion, and let the result sink stop the producer as soon as it has the requested number of results plus the overflow indicator.

### A7-2 — A dataset can introduce a path violation on a shared focus node that validation skips

**Bug · high severity · high confidence · effort M**  
**Location** `src/features/shacl_validate.rs:478–486`, `src/shacl/validate.rs:1857–1863, 1933–1943`. See also `docs/specs/shacl-dataset-units.md:83–91`.

Suppose shared Turtle contains `:alice :manager :bob` and a shape targeting `:alice` with `sh:path (:manager :email)` and `sh:maxCount 0`. The shared graph conforms. A TriG dataset adds only `:bob :email "b@example.org"`. The union now violates the constraint, but its candidate set contains only `:bob` and the literal. The explicit target `:alice` fails the membership test, so neither unit reports the violation. Recheck all targets for shapes whose dependencies can extend beyond the added endpoints, including arbitrary SPARQL constraints. Keep the endpoint optimization where a local dependency can be proven.

### A7-3 — Building the shape model can expand shared path nodes exponentially before validation starts

**Bug · high severity · high confidence · effort M**  
**Location** `src/shacl/model.rs:26–36, 199–200, 257–286`, `src/shacl/validate.rs:1881–1895`, `src/features/shacl_lint.rs:117–120`.

RDF paths can share subexpressions. The model represents them as owned trees, and each reference recursively constructs another complete subtree. Thus memory and time follow the size of the expanded tree, which can be exponential in the number of distinct path nodes. The depth limit bounds nesting only. Both the synchronous shape lint and validation build this model before the validation step counter exists. Preserve shared nodes by ID, detect cycles while resolving them, and impose a total construction budget. Keep this bound through compilation and serialization as well.

### A7-4 — A warning can hide an error and change the CLI exit status

**Bug · high severity · high confidence · effort S**  
**Location** `src/features/shacl_validate.rs:293–301, 794–809, 817–839`, `src/cli/check.rs:253–257`.

Give two shapes the same focus, property path, failing value and explicit `sh:message "Bad code"`. Set the first shape to `sh:Warning` and the second to `sh:Violation`. They produce the same range and message. The final deduplication keeps whichever arrives first, before severity sorting, and discards the second shape’s related location. With the warning first and no other errors or warning limit, `check` can succeed. Include severity and constraint identity in the deduplication key, or explicitly merge the locations and retain the strongest severity.

### A7-5 — A failed nested validation can produce a false violation of sh:not

**Bug · high severity · high confidence · effort M**  
**Location** `src/shacl/validate.rs:1138–1152, 1336–1344, 1434–1452, 1558–1563`.

Consider a target with `sh:not :Inner`. Let the SELECT constraint on `:Inner` return a row binding `?failure` to Boolean true. The evaluator records a failure and emits no validation result for that row. The nested conformance check then reads the empty results vector as success, can cache that answer, and emits a violation of the outer `sh:not`. The query established no such violation. Return a distinct failed or incomplete outcome from nested evaluation. Propagate it through logical and qualified constraints, and cache only established conformance results.

### A7-6 — Substituting $PATH changes SPARQL string literals

**Bug · medium severity · high confidence · effort S**  
**Location** `src/shacl/sparql.rs:91–106, 349–368`.

The substitution scans raw text before tokenization. A property-shape query such as `SELECT $this WHERE { $this $PATH ?v . FILTER(?v = "$PATH") }` should report a value whose lexical form is literally `$PATH`. Both occurrences are replaced, so the filter compares the value with the printed path and the intended row disappears. Substitute only the complete variable token used in predicate position. Preserve literal and IRI tokens verbatim.

### A7-7 — SPARQL targets silently drop terms that the query constructs

**Bug · medium severity · high confidence · effort M**  
**Location** `src/shacl/validate.rs:1657–1667`, `src/rdf/dataset.rs:56–74`.

For a SPARQL target with `SELECT (IRI("urn:absent") AS ?this) WHERE {}`, assume the resulting IRI occurs in no RDF triple. Give the shape a property with `sh:minCount 1`. The query selects a focus node with zero property values and should yield a violation. The target converts solutions with `ix.id(t)` and filters out any term without a graph ID, so no check runs. Give query-produced RDF terms run-local IDs that support empty graph lookups and diagnostic fallback to the shape.

### A7-8 — A valid XPath regular expression can silently disable sh:pattern

**Bug · medium severity · high confidence · effort M**  
**Location** `src/shacl/validate.rs:448–477, 621–625, 660–662`.

The compiler passes the XPath expression to Rust’s regex engine. An XPath pattern using the XML name-start escape (for example the regex text `^\i$`) has no corresponding Rust escape. Compilation returns `None` and the shape gets no pattern check. A value such as `"7"` then passes without either a violation or a validation failure. Use an XPath-compatible implementation or translate supported syntax and explicitly report expressions that cannot be evaluated. Treat the regex compiler’s size-limit error as a failure as well.

### A7-9 — The knowledge generation misses a namespace change that controls shape warnings

**Bug · medium severity · high confidence · effort S**  
**Location** `src/knowledge/counts.rs:367–389`, `src/knowledge/update.rs:40–46, 362–369`, `src/knowledge/read.rs:399–409`, `src/features/shacl_lint.rs:52–58, 229–242`, `src/server.rs:1525–1535`.

With three described terms among 15 distinct referenced IRIs, a private namespace meets the 20% project threshold. Add a sixteenth reference in another document while keeping all described terms, bindings and curation facts unchanged. The unknown-class lint should now stop judging this namespace. Both versions fall below the separate 80% ownership threshold, the only state saved by `ns_step`, so the described generation need not move. With background validation disabled, a pull for the unchanged shape document can return its previous diagnostic report. Track changes to both namespace predicates and invalidate readers when either changes.

### A7-10 — Superclass caching can retain a quadratic number of IDs

**Performance · medium severity · high confidence · effort M**  
**Location** `src/shacl/validate.rs:1102–1122, 1244–1249, 1905–1909`.

For `sh:class`, the validator materializes and retains the complete ancestor set for each encountered direct type. In a chain of C classes, checking an instance at each level against the same required class stores roughly C(C+1)/2 entries across hash sets. The walks also run outside step charging and cancellation. Traverse subclasses once per required class and query membership, or use a bounded cache of tested pairs. Charge the hierarchy traversal to the run.

### A7-11 — Diagnostic placement scans the same property row for every offending value

**Performance · medium severity · high confidence · effort M**  
**Location** `src/features/shacl_validate.rs:293–301, 496–507, 691–713`.

A datatype mismatch on V values of the same predicate produces V results. For each result, the placer collects the entire matching row into a new vector before searching it for the exact object. With 5,000 distinct failing values this copies roughly 25 million candidate entries, even though the editor later keeps only 1,000 diagnostics for that document. Index exact placements with their workspace preference once per focus, predicate and direction. Retain the existing fallback for complex paths and counts.

### A7-12 — Data-only overlays recompile the shared shapes on every unit

**Performance · medium severity · high confidence · effort M**  
**Location** `src/features/shacl_validate.rs:279–291, 470–486`, `src/shacl/validate.rs:621–625, 681–699, 1881–1901`.

The shared RDF graph survives across datasets, but each call to `validate_report` rebuilds the shape model, discovers components and compiles all reachable root shapes. This includes parsing the same SPARQL and compiling the same regular expressions even when the dataset changes only instance data. With D data-only overlays and S shared shapes the compilation component costs about (D+1)×S shape builds per validation job, before focus filtering. Share the compiled model when an overlay does not change shape inputs. Invalidate conservatively for lists, prefixes, component declarations and subclass changes.

### A7-13 — A superseded reasoning job continues through base construction and diagnostic placement

**Bug · medium severity · high confidence · effort M**  
**Location** `src/reasoning/worker.rs:107–114, 206–218, 224–239, 260–274, 293–303`, `src/reasoning/base.rs:293–307, 338–350`, `src/reasoning/diagnostics.rs:63–89, 97–125`.

If an edit arrives during base construction, the old job still interns and sorts the workspace and can compare the whole previous base before observing cancellation. If the edit arrives while findings are placed, the placement loop gets no job cancellation handle at all. Its proof timer bounds proof searches only. Since one worker processes these jobs in sequence, the latest edit waits for obsolete work, even when the server correctly discards its results. Pass the stop check through base construction and finding placement, and check it before costly phases and before publication.

### A7-14 — Decimal bounds lose precision above the exact range of f64

**Bug · medium severity · high confidence · effort M**  
**Location** `src/shacl/literal.rs:121–127, 430–437, 449–455`, `src/shacl/validate.rs:1267–1274`.

The decimal value `9007199254740993.0` satisfies `sh:minExclusive 9007199254740992.0`. Both decimal operands become the same binary64 value, so validation emits a violation. The same conversion affects integer/decimal comparisons and large integers beyond i128. Compare integers and decimals exactly, for example by comparing normalized signs, scales and digits. Use floating-point promotion when one of the RDF operands requires it.

### A7-15 — Completion describes a deactivated requirement as mandatory

**Bug · medium severity · high confidence · effort S**  
**Location** `src/knowledge/facts.rs:606–626, 638–656`, `src/features/completion/ranking.rs:159–175`, `src/shacl/validate.rs:552–554, 580–582`.

For a shape targeting `:Person` with a required `:email` property, add `sh:deactivated true` to either the shape or its property shape. Validation stops enforcing it, but the knowledge builder still indexes its path and minimum count. Predicate completion still labels email “required by” the shape after the edit. Carry activation state into the completion facts and exclude deactivated constraints from ranking.

### A7-16 — Splitting a valid property shape across files produces a misplaced-parameter warning

**Bug · medium severity · high confidence · effort S**  
**Location** `src/features/shacl_lint.rs:117–119, 153–177, 316–328`.

One Turtle file states `:P sh:targetNode :x ; sh:minCount 1 .` and another states `:P sh:path :email .`. Together they describe a property shape. The lint builds a model for the first file alone, treats its targeted shape as a node shape, and warns that `sh:minCount` is misplaced. It already checks for a path elsewhere in the missing-path branch. Apply that check before inferring node shape status for an IRI, and include the cross-file dependency in invalidation.

### A7-17 — A singleton path list passes the well-formedness check

**Bug · medium severity · high confidence · effort S**  
**Location** `src/shacl/model.rs:224–246, 266–280`, `src/shacl/validate.rs:437–445, 555–568`.

A property shape with `sh:path (:p)` is read as a one-step sequence and validated like `sh:path :p`. A SHACL sequence or alternative path requires at least two members. The same code accepts singleton alternatives, and list traversal can return a prefix from an unterminated or cyclic list without indicating a malformed tail. Use a strict collection reader for path syntax and check the minimum member count. Emit the existing invalid-path diagnostic.

### A7-18 — A property definition in another document does not reach shape-based completion

**Bug · medium severity · high confidence · effort M**  
**Location** `src/knowledge/facts.rs:587–596, 623–656`, `src/knowledge/read.rs:292–305`, `src/features/completion/ranking.rs:159–174, 717–736`.

One file states `:S sh:targetClass :Person ; sh:property :P .`; a second states `:P sh:path :email ; sh:minCount 1 .`. Moving the definition to that second file removes the required-property ranking for email. The builder resolves `:P` only in the first file’s subject table, and completion’s fallback looks only around the reference in that same analysis. Preserve named property-shape references and resolve their facts through the workspace subject index. Keep blank-node references scoped to their source.
