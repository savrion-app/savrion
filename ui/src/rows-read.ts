import { called } from './plain'
import type { Item, Row } from './rows'

/// What reads the rows of a chat. Only a chat that is drawn needs it, so it isn't in the first script with rows.ts.

/// Three or more files read one after the other are one line until you open it. Gives where that run starts, or -1.
/// Every step keeps its own place among the children, so Find and the right click still know which is which.
export function readRun(list: Item[], i: number): number {
  const read = (x?: Item) => x?.k === 'step' && x.step.kind === 'read' && x.state === 'ok' && !x.output && !x.pics
  if (!read(list[i])) return -1
  let a = i, b = i
  while (read(list[a - 1])) a--
  while (read(list[b + 1])) b++
  return b - a >= 2 ? a : -1
}
/// The newest note of the agent on what it found and does next. Claude 5 sends these as thinking, right before a step, and
/// Claude Code mixes them with its real thinking. So it is the last thinking before a step, and only when it is short: a note
/// has a sentence or two. Null when the agent isn't in the middle of its work.
const NOTE = 300
export function noteOf(list: Row[]): string | null {
  const l = list.at(-1)
  if (l?.k !== 'work' || !l.run || l.own) return null
  for (let i = l.items.length - 2; i >= 0; i--) {
    const it = l.items[i], next = l.items[i + 1]
    if (it.k !== 'think' || (next.k !== 'step' && next.k !== 'helper')) continue
    const t = it.text.replace(/\*\*/g, '').replace(/\s+/g, ' ').trim()
    if (t && t.length <= NOTE) return t
  }
  return null
}
/// The whole chat as text, for copying.
export const asText = (list: Row[], agent: string) => list.map((r) => {
  switch (r.k) {
    case 'me': return `You:\n${[r.text, ...r.files].filter(Boolean).join('\n')}`
    case 'say': return `${agent}:\n${r.text}`
    case 'plan': return `${agent}:\n${r.title}\n\n${r.text}`
    case 'line': return `${r.soft} ${r.text}`.trim() + (r.icon === 'note' && r.raw ? `\n\n${r.raw}` : '')
    case 'work': return r.items.flatMap((x) => (x.k === 'note' ? [x.text] : x.k === 'step' ? [`- ${x.step.why ? `${x.step.why}: ` : ''}${called(x.step)}${x.state === 'fail' ? ' (failed)' : x.state === 'not' ? ' (not done)' : ''}`] : x.k === 'helper' ? [`- Subagent: ${x.title}`] : [])).join('\n')
    case 'foot': return ''
    case 'ready': return r.items.map((x) => `- ${x.title}${x.state === 'done' ? '' : ` (${x.state})`}`).join('\n')
  }
}).filter(Boolean).join('\n\n')
