# 09: Generated pages: tools and codes

**What to build:** spec stories 40–48 and 54; Implementation Decisions "Static site generation" and the code page parts of "Diagnostic code pages". A generator under `web/site/` turns page definitions (data) and one template into tool pages (the Toolbox with a preselected tool, a crawlable text section, questions and answers, metadata, OpenGraph and Twitter tags, one preview image, `SoftwareApplication` data) and code pages (from the engine's `codes` op, with "Try it" into the Toolbox), plus `sitemap.xml` and `robots.txt`, using the base address from 07. The front page gets its metadata and a phone card instead of the redirect; `?editor` still opens the Editor. Every page runs under the Toolbox content security policy.

**Blocked by:** 03, 05, 06, 07. **Status:** ready

- [ ] `web/test/site.test.mjs`: each definition gives a page with its title, description, canonical address, preview tags and structured data; the sitemap lists exactly the generated pages; each code has a page; "Try it" opens the Toolbox with the example.
- [ ] `web/test/csp.test.mjs` covers a generated tool page and a code page.
- [ ] `web/test/browser.test.mjs`: on a phone the front page shows the Toolbox card, not a redirect; `?editor` opens the Editor.
- [ ] `node web/build.mjs`, `web/test/site.test.mjs`, `web/test/csp.test.mjs`, `web/test/browser.test.mjs`.
