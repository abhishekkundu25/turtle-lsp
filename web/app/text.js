// Positions in text. LSP counts lines from 0 and characters in UTF-16 units,
// as JavaScript strings do; Monaco counts both from 1.

/**
 * What the line-start helpers did since a test last set it to zero: the
 * characters `scanned` for line breaks, and the line starts `moved` by an edit.
 */
export const work = { scanned: 0, moved: 0 }

/**
 * Whether a line of `text` starts at offset `x`: after a \n, or after a \r
 * that no \n follows, as the engine counts lines (`starts_line` in
 * src/analysis.rs).
 */
function startsLine(text, x) {
  const c = text.charCodeAt(x - 1)
  return c === 10 || (c === 13 && text.charCodeAt(x) !== 10)
}

/** The offset where each line of `text` starts (line 0 starts at 0). */
export function lineStarts(text) {
  const starts = [0]
  // The breaks are found natively: a line starts after each \n, and after
  // each \r that starts one.
  let lf = text.indexOf("\n")
  let cr = text.indexOf("\r")
  while (lf !== -1 || cr !== -1) {
    if (cr !== -1 && (lf === -1 || cr < lf)) {
      if (startsLine(text, cr + 1)) starts.push(cr + 1)
      cr = text.indexOf("\r", cr + 1)
    } else {
      starts.push(lf + 1)
      lf = text.indexOf("\n", lf + 1)
    }
  }
  work.scanned += text.length
  return starts
}

/**
 * `text` with `spans` replaced: [from, to, insert] each, offsets in `text`, in
 * ascending order and apart (a span ends at or before the next one starts; at
 * one offset, the earlier span's insert comes first). `starts`, the line
 * starts of `text`, become those of the result, in one pass however many
 * spans there are, as `LineStarts::replace` (src/analysis.rs) keeps them: the
 * starts before the first span stay, those a span touches are found again in
 * the result, and the others move by the length the spans before them added.
 */
export function replaceSpans(text, starts, spans) {
  const parts = [text.slice(0, spans[0][0])]
  spans.forEach(([, to, insert], i) => parts.push(insert, text.slice(to, spans[i + 1]?.[0] ?? text.length)))
  const out = parts.join("")
  // A start depends on the characters on either side of it: those from a
  // span's start to its end, both included, are found again.
  const head = firstAtOrAfter(starts, Math.max(spans[0][0], 1))
  const tail = []
  const keep = (x) => x > (tail.at(-1) ?? starts[head - 1]) && tail.push(x)
  let j = head
  let grown = 0
  for (const [from, to, insert] of spans) {
    while (j < starts.length && starts[j] < Math.max(from, 1)) keep(starts[j++] + grown)
    while (j < starts.length && starts[j] <= to) j++
    const at = from + grown
    for (let x = Math.max(at, 1); x <= at + insert.length; x++) if (startsLine(out, x)) keep(x)
    work.scanned += insert.length + 1
    grown += insert.length - (to - from)
  }
  while (j < starts.length) keep(starts[j++] + grown)
  work.moved += starts.length - head
  starts.length = head
  for (const x of tail) starts.push(x)
  return out
}

/** The first index of sorted `xs` whose value is at least `v` (its length when none is). */
function firstAtOrAfter(xs, v) {
  let lo = 0
  let hi = xs.length
  while (lo < hi) {
    const mid = (lo + hi) >> 1
    if (xs[mid] < v) lo = mid + 1
    else hi = mid
  }
  return lo
}

/**
 * The offset of LSP position `p` in `text`, where the engine puts it
 * (`clamped` in src/analysis.rs): a line past the last is the end of the
 * text, a column past the end of its line is the end of the line's content
 * (before its \r\n, \n or \r), and a column inside a surrogate pair is the
 * pair's start.
 */
export function offsetOf(starts, text, p) {
  const start = starts[p.line]
  if (start === undefined) return text.length
  let end = p.line + 1 < starts.length ? starts[p.line + 1] : text.length
  if (end > start && text.charCodeAt(end - 1) === 10) end--
  if (end > start && text.charCodeAt(end - 1) === 13) end--
  const at = Math.min(end, start + p.character)
  const pair = at > start && (text.charCodeAt(at) & 0xfc00) === 0xdc00 && (text.charCodeAt(at - 1) & 0xfc00) === 0xd800
  return pair ? at - 1 : at
}

/** The LSP position of `offset` (binary search over `starts`). */
export function positionAt(starts, offset) {
  let lo = 0
  let hi = starts.length - 1
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1
    if (starts[mid] <= offset) lo = mid
    else hi = mid - 1
  }
  return { line: lo, character: offset - starts[lo] }
}

/** Line `line` of `text` without its line break (`starts`: its `lineStarts`). */
export function lineAt(text, starts, line) {
  if (line < 0 || line >= starts.length) return ""
  const end = line + 1 < starts.length ? starts[line + 1] - 1 : text.length
  const s = text.slice(starts[line], end)
  return s.endsWith("\r") ? s.slice(0, -1) : s
}

/**
 * `text` with LSP text edits applied (all positions refer to the original).
 * Edits that start at one position apply in the order of the array, as LSP
 * says: the result is built from the front, in (start, array index) order.
 */
export function applyEdits(text, edits) {
  const starts = lineStarts(text)
  const spans = edits.map((e, i) => [offsetOf(starts, text, e.range.start), offsetOf(starts, text, e.range.end), e.newText, i])
  spans.sort((a, b) => a[0] - b[0] || a[3] - b[3])
  let out = ""
  let from = 0
  for (const [s, e, t] of spans) {
    out += text.slice(from, s) + t
    from = Math.max(from, e)
  }
  return out + text.slice(from)
}

/** An LSP range as a Monaco range. */
export const toMonacoRange = (monaco, r) => new monaco.Range(r.start.line + 1, r.start.character + 1, r.end.line + 1, r.end.character + 1)

/** A Monaco range as an LSP range. */
export const fromMonacoRange = (r) => ({
  start: { line: r.startLineNumber - 1, character: r.startColumn - 1 },
  end: { line: r.endLineNumber - 1, character: r.endColumn - 1 },
})
