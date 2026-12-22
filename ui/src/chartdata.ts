/// The data of a chart in an answer:
///
/// ```chart
/// { "type": "bar", "title": "Visits a week", "unit": "visits", "labels": ["Mon", "Tue"],
///   "series": [{ "name": "This week", "values": [120, 90] }, { "name": "Last week", "values": [80, null] }] }
/// ```
/// `type` is line, bar, area or share (the parts of one whole). `title` and `unit` can stay out, and with one series
/// `"values": [...]` can stand next to `labels`. `null` is a value that isn't there.

export type Type = 'line' | 'bar' | 'area' | 'share'
export type Chart = { type: Type; title: string; unit: string; labels: string[]; series: { name: string; values: (number | null)[] }[] }
export type Why = { why: string }
/// More colours than this can't be told apart, and more points than this say nothing anymore.
export const COLOURS = 8, POINTS = 2000
const CODE = 'so here is its code.', NOT = (s: string): Why => ({ why: `This chart can’t be drawn: ${s}, ${CODE}` })

const words = (x: unknown, most: number) => (typeof x === 'string' || typeof x === 'number' ? String(x).replace(/\s+/g, ' ').trim().slice(0, most) : '')
const isList = (x: unknown): x is unknown[] => Array.isArray(x)
export function read(text: string): Chart | Why {
  if (text.length > 300_000) return NOT('it has too much data')
  let x: Record<string, unknown>
  try { x = JSON.parse(text) } catch { return NOT('its data isn’t complete or has a mistake in it') }
  if (!x || typeof x !== 'object' || isList(x)) return NOT('its data isn’t complete or has a mistake in it')
  const type = (typeof x.type === 'string' ? x.type.toLowerCase() : '') as Type
  if (!['line', 'bar', 'area', 'share'].includes(type)) return NOT('Savrion doesn’t know this kind of chart')
  const given = isList(x.series) ? x.series : isList(x.values) ? [{ values: x.values }] : []
  if (!isList(x.labels) || !x.labels.length || !given.length) return NOT('there are no numbers in it')
  if (x.labels.length > POINTS || given.length > 50) return NOT('it has too much data')
  const labels = x.labels.map((l) => words(l, 200)), series: Chart['series'] = []
  for (const [i, s] of (given as { name?: unknown; values?: unknown }[]).entries()) {
    if (!s || !isList(s.values) || s.values.length !== labels.length) return NOT('it doesn’t have a number for each name')
    if (!s.values.every((v) => v === null || (typeof v === 'number' && Math.abs(v) < 1e21))) return NOT('some of its values aren’t numbers')
    series.push({ name: words(s.name, 200) || (given.length > 1 ? `Series ${i + 1}` : ''), values: s.values as (number | null)[] })
  }
  if (!series.some((s) => s.values.some((v) => v !== null))) return NOT('there are no numbers in it')
  if (type === 'share' && (series.length > 1 || series[0].values.some((v) => (v ?? 0) < 0) || !series[0].values.some((v) => v))) return NOT('the parts don’t add up to a whole')
  return { type, title: words(x.title, 300), unit: words(x.unit, 24), labels, series }
}

const full = new Intl.NumberFormat(undefined, { maximumFractionDigits: 2 }), exact = new Intl.NumberFormat(undefined, { maximumSignificantDigits: 4 }), short = new Intl.NumberFormat(undefined, { notation: 'compact', maximumFractionDigits: 1 }), bare = new Intl.NumberFormat(undefined, { useGrouping: false, maximumFractionDigits: 12 })
const unitOn = (s: string, unit: string) => !unit ? s : /^[$€£¥₹]$/.test(unit) ? (/^[-−]/.test(s) ? s[0] + unit + s.slice(1) : unit + s) : unit === '%' ? s + '%' : `${s} ${unit}`
export const said = (v: number | null, unit = '') => (v === null ? 'No value' : unitOn(v && Math.abs(v) < 0.1 ? exact.format(v) : full.format(v), unit))
/// On the axis: short from 10,000, all in one style. A long unit would take the room of the chart.
export const onAxis = (v: number, most: number, unit: string) => unitOn(most >= 10_000 ? short.format(v) : most < 0.1 ? exact.format(v) : full.format(v), /^(\p{Sc}|%)$/u.test(unit) ? unit : '')

/// Round steps from below the lowest to above the highest. Bars and areas begin at 0, because their size is what you compare;
/// a line only when 0 is near.
export function steps(low: number, high: number, zero: boolean): number[] {
  if (zero || (low > 0 && low < (high - low) * 1.5)) low = Math.min(0, low)
  if (zero || (high < 0 && -high < (high - low) * 1.5)) high = Math.max(0, high)
  if (low === high) { const by = Math.abs(low) / 2 || 1; if (low >= 0) high += by; if (low < 0 || (low > 0 && !zero)) low -= by }
  // The smallest round step that takes at most five of them, so the highest value comes close to the top.
  const ten = 10 ** Math.floor(Math.log10((high - low) / 5)), from = (by: number) => Math.floor(low / by + 1e-9), to = (by: number) => Math.ceil(high / by - 1e-9)
  const by = ten * [1, 2, 2.5, 5, 10, 20].find((n) => to(n * ten) - from(n * ten) <= 5)!, a = from(by), b = to(by)
  return Array.from({ length: b - a + 1 }, (_, i) => +((a + i) * by).toPrecision(12))
}

/// The parts of a whole: at most this many with a colour of their own, the smallest together as Other.
export type Part = { name: string; v: number; share: number; other?: boolean }
export function parts(c: Chart): Part[] {
  const all = c.labels.map((name, i) => ({ name, v: c.series[0].values[i] ?? 0 })), sum = all.reduce((n, p) => n + p.v / 1e6, 0) * 1e6
  const kept = all.length > COLOURS ? new Set([...all].sort((a, b) => b.v - a.v).slice(0, COLOURS - 1)) : new Set(all), rest = all.filter((p) => !kept.has(p))
  return [...all.filter((p) => kept.has(p)), ...(rest.length ? [{ name: `Other (${rest.length})`, v: rest.reduce((n, p) => n + p.v, 0), other: true }] : [])].map((p) => ({ ...p, share: p.v / sum }))
}
export const percent = (x: number) => (x > 0 && x < 0.01 ? '<1%' : x < 1 && x > 0.99 ? '>99%' : `${Math.round(x * 100)}%`)

/// How much of it a table in an answer shows. More takes seconds to draw and nobody reads it there; Copy has all of it.
const WIDE = 20, LONG = 500, CELLS = 4000
export function fits(c: Chart): { c: Chart; left: string } {
  const k = Math.min(c.series.length, WIDE), n = Math.min(c.labels.length, LONG, Math.floor(CELLS / k)), num = (x: number) => x.toLocaleString('en')
  const rows = n < c.labels.length ? `${num(n)} of ${num(c.labels.length)} rows` : '', wide = k < c.series.length ? `${k} of ${c.series.length} series` : ''
  if (!rows && !wide) return { c, left: '' }
  return { c: { ...c, labels: c.labels.slice(0, n), series: c.series.slice(0, k).map((s) => ({ ...s, values: s.values.slice(0, n) })) }, left: `This shows the first ${[rows, wide].filter(Boolean).join(' and ')}. Copy the numbers to get all of them.` }
}
/// The same as rows, the first with the names. A unit that is a word stands above the table once, not in every cell.
export function rows(c: Chart, plain = false, whole = c): string[][] {
  const n = (v: number | null) => (plain ? (v === null ? '' : bare.format(v)) : v === null ? '–' : said(v, c.unit.length > 1 ? '' : c.unit))
  const sum = c.type === 'share' ? whole.series[0].values.reduce<number>((a, v) => a + (v ?? 0), 0) : 0
  return [['', ...c.series.map((s) => s.name || (c.unit.length > 1 ? c.unit : 'Value')), ...(sum ? ['Share'] : [])], ...c.labels.map((l, i) => [l, ...c.series.map((s) => n(s.values[i])), ...(sum ? [percent((c.series[0].values[i] ?? 0) / sum)] : [])])]
}
/// As a Markdown table: then Copy gives a real table in Word, Excel and mail, the way a copied answer does.
export const asMarkdown = (c: Chart) => { const cell = (s: string) => s.replace(/[\\`*_[\]<>|~$&]/g, '\\$&'), [head, ...all] = rows(c, true).map((r) => `| ${r.map(cell).join(' | ')} |`); return [head, `|${rows({ ...c, labels: [] })[0].map((_, i) => (i ? '--:' : '---')).join('|')}|`, ...all].join('\n') }

/// The chart in words, for who can't see it.
const kinds: Record<Type, string> = { line: 'Line chart', bar: 'Bar chart', area: 'Area chart', share: 'Shares of a whole' }
export function inWords(c: Chart): string {
  const first = `${kinds[c.type]}${c.title ? `: ${c.title}` : ''}.`
  if (c.type === 'share') return `${first} ${parts(c).map((p) => `${p.name} ${percent(p.share)}`).join(', ')}.`
  const span = c.labels.length > 1 ? ` From ${c.labels[0]} to ${c.labels.at(-1)}.` : ''
  return first + span + c.series.slice(0, COLOURS).map((s) => {
    let low = -1, high = -1
    s.values.forEach((v, i) => { if (v === null) return; if (low < 0 || v < s.values[low]!) low = i; if (high < 0 || v > s.values[high]!) high = i })
    const who = s.name ? `${s.name}: ` : ''
    return high < 0 ? ` ${who}no values.` : low === high || s.values[low] === s.values[high] ? ` ${who}${said(s.values[high], c.unit)}.` : ` ${who}highest ${said(s.values[high], c.unit)} at ${c.labels[high]}, lowest ${said(s.values[low], c.unit)} at ${c.labels[low]}.`
  }).join('')
}
