# 05: The browser clients keep no second text

**What to build:** a keystroke in the RDF Editor updates the text once less on
the page's thread, and in VS Code for the Web once less in the worker. A crash
and a close behave as before.

**Blocked by:** None (can start immediately). **Status:** ready-for-agent

Files: `web/app/{editor,editor-lsp}.js`, `web/test/`, `editors/vscode/src/web/`, `editors/vscode/test/`.

- [ ] `LspClient` takes a function that gives the open documents; it no longer tracks their text. After a crash each open file is opened again with its current text, language and version; the list of dropped files comes from the same function.
- [ ] The host tests of a crash pass the documents that way. A test edits a file and then lets the worker die.
- [ ] `Layers` keeps the set of open documents. On close, it compares the disk text with the server's text.
- [ ] An answer that is a list of numbers is not rebuilt by the two walks that translate URIs.
- [ ] The web tests, the VS Code tests and its type check pass.
