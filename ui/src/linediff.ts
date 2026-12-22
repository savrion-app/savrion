/// What is different between two texts, line by line, written the way Git does. For two versions of one file, side by side
/// in the window only: the engine never sees it.

/// Pairs of lines that are the same in both, in order. Myers' way: the fewest changes, and quick when little changed.
/// Null: they are so different that it would take too long.
function same(a: string[], b: string[], most: number): [number, number][] | null {
  const n = a.length, m = b.length, max = Math.min(n + m, most), v = new Int32Array(2 * max + 2), trail: Int32Array[] = []
  for (let d = 0; d <= max; d++) {
    trail.push(v.slice(max - d, max + d + 2))
    for (let k = -d; k <= d; k += 2) {
      let x = k === -d || (k !== d && v[max + k - 1] < v[max + k + 1]) ? v[max + k + 1] : v[max + k - 1] + 1
      while (x < n && x - k < m && a[x] === b[x - k]) x++
      v[max + k] = x
      if (x < n || x - k < m) continue
      // Back along the way that it came.
      const out: [number, number][] = []; let at = x, up = x - k
      for (let e = d; e > 0; e--) {
        const w = trail[e], o = e, q = at - up, prev = q === -e || (q !== e && w[o + q - 1] < w[o + q + 1]) ? q + 1 : q - 1, px = w[o + prev], py = px - prev
        while (at > px && up > py && at > 0 && up > 0 && a[at - 1] === b[up - 1]) out.push([--at, --up])
        at = px; up = py
      }
      while (at > 0 && up > 0) out.push([--at, --up])
      return out.reverse()
    }
  }
  return null
}
/// As `git diff -U3` writes it. '' when nothing is different.
export function lineDiff(was: string, now: string, most = 2000): string {
  const a = was.split('\n'), b = now.split('\n'); let f = 0, e = 0
  while (f < a.length && f < b.length && a[f] === b[f]) f++
  if (f === a.length && f === b.length) return ''
  while (e < a.length - f && e < b.length - f && a[a.length - 1 - e] === b[b.length - 1 - e]) e++
  const pairs = (same(a.slice(f, a.length - e), b.slice(f, b.length - e), most) ?? []).map(([x, y]) => [x + f, y + f])
  // Every place where they differ: from and to in both.
  const parts: [number, number, number, number][] = []; let x = f, y = f
  for (const [p, q] of [...pairs, [a.length - e, b.length - e]]) { if (p > x || q > y) parts.push([x, p, y, q]); x = p + 1; y = q + 1 }
  const out: string[] = []
  for (let i = 0; i < parts.length;) {
    let k = i
    while (parts[k + 1] && parts[k + 1][0] - parts[k][1] <= 6) k++
    const from = Math.max(0, parts[i][0] - 3), to = Math.min(a.length, parts[k][1] + 3), lines: string[] = []; let at = from
    for (const [p, q, r, s] of parts.slice(i, k + 1)) { while (at < p) lines.push(' ' + a[at++]); while (at < q) lines.push('-' + a[at++]); for (let z = r; z < s; z++) lines.push('+' + b[z]) }
    while (at < to) lines.push(' ' + a[at++])
    const first = parts[i][2] - (parts[i][0] - from)
    out.push(`@@ -${from + 1},${to - from} +${first + 1},${lines.filter((l) => l[0] !== '-').length} @@`, ...lines)
    i = k + 1
  }
  return out.join('\n')
}

/// How the file itself makes room in front of a line: a tab, or so many spaces.
export function roomOf(text: string): string {
  const seen = new Map<string, number>(); let before = 0
  for (const l of text.split('\n', 2000)) {
    const m = /^(\t+| +)\S/.exec(l)
    if (m?.[1][0] === '\t') { seen.set('\t', (seen.get('\t') ?? 0) + 1); before = 0; continue }
    const n = m ? m[1].length : /^\S/.test(l) ? 0 : before, by = Math.abs(n - before); before = n
    if (by >= 2 && by <= 8) seen.set(' '.repeat(by), (seen.get(' '.repeat(by)) ?? 0) + 1)
  }
  return [...seen].sort((a, b) => b[1] - a[1])[0]?.[0] ?? '  '
}
