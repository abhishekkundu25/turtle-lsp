// The webview side of the graph panel (src/graph.ts): mounts the shared view
// and carries its requests and reveals to the extension over postMessage.
// The filters and mode live in the webview's state, which outlasts hiding
// the panel. Bundled with the view and its styles into out/graph/ by "build".
import { createGraphView } from "../../../web/app/graph/view.js"
import "../../../web/app/graph/graph.css"
import "./graph-webview.css"
import { pageRequests } from "./graph-requests.js"

const vscode = acquireVsCodeApi()
const requests = pageRequests((m) => vscode.postMessage(m))

const container = document.getElementById("graph")
const view = createGraphView({
  container,
  request: requests.request,
  reveal: (uri, range) => vscode.postMessage({ type: "reveal", uri, range }),
  diagnostics: requests.diagnostics,
  store: {
    get: (key) => vscode.getState()?.[key],
    set: (key, value) => vscode.setState({ ...vscode.getState(), [key]: value }),
  },
})

// VS Code changes the body's theme class and the --vscode-… variables on the
// root element; the canvas colours are read again once both have landed.
let themeFrame = 0
function themeChanged() {
  if (!themeFrame) themeFrame = requestAnimationFrame(() => ((themeFrame = 0), view.setTheme()))
}
new MutationObserver(themeChanged).observe(document.body, { attributes: true, attributeFilter: ["class"] })
new MutationObserver(themeChanged).observe(document.documentElement, { attributes: true, attributeFilter: ["style"] })

// After each draw the view stamps data-draw-ms on its root: tell the extension
// the status line when it changes (the integration tests wait for it).
let lastStatus = null
new MutationObserver(() => {
  const status = container.querySelector(".graph-status")?.textContent ?? ""
  if (status === lastStatus) return
  lastStatus = status
  vscode.postMessage({ type: "drawn", status })
}).observe(container, { attributes: true, subtree: true, attributeFilter: ["data-draw-ms"] })

window.addEventListener("message", (event) => {
  const m = event.data
  if (m?.type === "response") {
    requests.receive(m)
  } else if (m?.type === "refresh") {
    view.refresh()
  } else if (m?.type === "theme") {
    themeChanged()
  }
})
