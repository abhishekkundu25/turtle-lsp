// What a SHACL run says about the input, read from the codes the engine
// gives its results (src/features/shacl_validate.rs).

/** A result: some data does not conform to a shape. */
export const VIOLATION = "shacl-violation"

/** A shape, or the whole run, that could not be checked to the end. */
export const NOT_CHECKED = new Set(["shacl-invalid-path", "shacl-failure", "shacl-sparql-timeout", "shacl-skipped"])

/**
 * "does not conform" with a violation, else "incomplete" when something
 * could not be checked, else "conforms".
 */
export function shaclStatus(diagnostics) {
  if (diagnostics.some((d) => d.code === VIOLATION)) return "does not conform"
  if (diagnostics.some((d) => NOT_CHECKED.has(d.code))) return "incomplete"
  return "conforms"
}
