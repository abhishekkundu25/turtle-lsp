// The graph page's requests to the extension (src/graph-webview.js) and the
// answers that settle them, apart from the page so Node tests load it.

/**
 * Requests posted with `post`; `receive` settles the one a `response`
 * message answers, and the answer's diagnostics replace the last ones. The
 * panel outlives a page (hiding it unloads the page): each page has its own
 * token, so an answer to an earlier page's request is not taken for one of
 * this page's.
 */
export function pageRequests(post) {
  const token = Math.random().toString(36).slice(2)
  const pending = new Map()
  let diagnostics = new Map()
  let nextId = 0
  return {
    request(method, params) {
      const id = ++nextId
      return new Promise((resolve, reject) => {
        pending.set(id, { resolve, reject })
        post({ type: "request", id, token, method, params })
      })
    },
    receive(m) {
      const p = m.token === token ? pending.get(m.id) : undefined
      if (!p) return
      pending.delete(m.id)
      if (m.diagnostics) diagnostics = new Map(Object.entries(m.diagnostics))
      if (m.error) p.reject(new Error(m.error))
      else p.resolve(m.result)
    },
    diagnostics: (uri) => diagnostics.get(uri) ?? [],
  }
}
