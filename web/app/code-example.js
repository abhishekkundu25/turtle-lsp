// A diagnostic code's example (from the engine's `codes` operation, which
// reads data/codes/examples.json) as the Toolbox's input, and where the
// Toolbox shows the code. The Toolbox opens an example by `?code=`; the site
// generator (web/site) uses the same two functions to give a code page its
// "Try it" only when the Toolbox shows the code.

/** The settings file of an example: the engine gets it as settings, since the Toolbox reads no settings file. */
export const SETTINGS_FILE = "turtle-lsp.json"

/**
 * The example's files (`{ name, text }`) and its settings (its
 * turtle-lsp.json, parsed, or null), or null when it has no input that the
 * browser can hold: no example, or a file given as bytes or as Latin-1.
 */
export function exampleInput(example) {
  const input = example?.input
  if (!input) return null
  const files = []
  let settings = null
  for (const [name, lines] of Object.entries(input)) {
    if (!Array.isArray(lines)) return null
    const text = lines.map((l) => `${l}\n`).join("")
    if (name === SETTINGS_FILE) settings = JSON.parse(text)
    else files.push({ name, text })
  }
  return { files, settings }
}

/**
 * Where the Toolbox shows `code` in `result` (the engine's `analyse`
 * answer): the tab (as the Toolbox sorts problems: a query's under SPARQL,
 * `shacl-violation` under SHACL, the rest under Validate), and the file and
 * range of its first problem. Null when no file reports it.
 */
export function whereShown(code, result) {
  for (const f of result.files) {
    const d = f.diagnostics.find((x) => x.code === code)
    if (d) return { tool: f.kind === "sparql" ? "sparql" : code === "shacl-violation" ? "shacl" : "validate", file: f.name, range: d.range }
  }
  return null
}
