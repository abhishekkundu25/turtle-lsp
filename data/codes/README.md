# Diagnostic code examples

`examples.json` holds one example for each diagnostic code that turtle-lsp
reports. The code pages of the site show them. The codes and their one-line
descriptions come from the code table in `src/diagnose/codes.rs`
(`turtle-lsp codes` prints it); this file adds what a page needs beyond that.

`test/code-examples.test.mjs` checks the file against the checker:

- Every code in `turtle-lsp codes --format json` has an entry, and every
  entry is a code.
- `turtle-lsp check`, run on a copy of an entry's `input` in a temp folder,
  reports the code, and no other code except those in `also`.
- `turtle-lsp check` on the entry's `fixed` reports nothing.

## Format

```json
{
  "version": 1,
  "codes": {
    "undeclared-prefix": {
      "explanation": "What the problem is and why it matters.",
      "off": "How to turn the code off: a setting, or lint.ignore.",
      "input": { "people.ttl": ["ex:alice ex:knows ex:bob ."] },
      "fixed": { "people.ttl": ["@prefix ex: <http://example.org/> .", "", "ex:alice ex:knows ex:bob ."] }
    }
  }
}
```

Each entry has these keys:

| Key | Value |
|---|---|
| `explanation` | Required. A short paragraph: what the problem is, why it matters, and how to fix it. |
| `off` | Required. How to turn the code off: the setting in `turtle-lsp.json`, or `lint.ignore`. |
| `input` | The files that make `check` report the code. |
| `fixed` | The same files, fixed: `check` reports nothing on them. |
| `also` | Optional. Other codes that the input reports too, because the same mistake causes them. |
| `paths` | Optional. The paths that `check` is given, relative to the folder. Without it, `check` checks the whole folder. |
| `noExample` | Instead of `input` and `fixed`: why no local input can make `check` report the code. The test lists these codes too. |

`input` and `fixed` map a path, relative to the workspace root, to the
file's content:

- A list of lines: a UTF-8 text file, each line ended by a line feed.
- `{"latin1": [lines]}`: the same lines, written in Latin-1 (for `encoding`).
- `{"bytes": n}`: a file of `n` zero bytes (for `io`, a file larger than
  `check` reads).

The workspace root is the folder of the files: `check` runs with `--root`
set to it, so a `turtle-lsp.json` or `catalog-v001.xml` in the files applies.
An opt-in code (off by default) has a `turtle-lsp.json` that lists it in
`lint.enable`, in its `input` and in its `fixed`.

Use neutral names only: `http://example.org/`, the prefix `ex:`, and people
such as `ex:alice`.

## Add a code

1. Add the code to the table in `src/diagnose/codes.rs`.
2. Add its entry here.
3. Run `timeout 120 node --test test/code-examples.test.mjs`.
