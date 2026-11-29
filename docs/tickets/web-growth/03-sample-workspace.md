# 03: Sample workspace folder

**What to build:** spec "Sample workspace" and stories 55–72. A folder of real files is the one source of the sample. The web build generates the module the Editor and Toolbox import from it; `web/app/samples.js` keeps only the set definitions (labels and paths) and gains "All formats". Keep the existing files' text where existing tests read it, and add the missing formats, imports, SHACL-SPARQL, query forms and `turtle-lsp.json`. Each deliberate mistake has a comment that names it and its fix. The folder holds the list of problems it promises.

Check whether `owl:imports` of a workspace file works in the browser server. If it does not, keep the import and say in `start-here.ttl` that the import resolves in VS Code and Neovim.

**Blocked by:** none. **Status:** ready

- [ ] `test/sample.test.mjs`: `check` on a temp copy of the folder reports exactly the promised codes and counts per file, and nothing else.
- [ ] The folder has one file of every extension in the file-kinds table and the settings file and catalog file names (a test reads the table's extensions from `turtle-lsp codes`/source or a fixed list kept beside it).
- [ ] The generated module matches the folder file for file (a test), and the sample strings are gone from the app code.
- [ ] Existing Editor and Toolbox browser tests pass; `web/test/browser.test.mjs` is not edited.
- [ ] fmt for JS, `node web/build.mjs`, `test/sample.test.mjs`, `web/test/editor-startup.test.mjs`, `web/test/app-modules.test.mjs`.
