import { useEffect, useState } from 'react'
import { GhIcon } from './ghkit'
import { hubs, read, sHub } from './github'
import { List, type Line, type Part } from './prompt'
import { shownText } from './shown'
import { ask, useSignal } from './store'
import { listTime } from './theme'
import type { GitHubPart, Problem } from './types'
import { say } from './ui'

/// `#` in the message box: the issues and pull requests of this project. Choosing one puts its number in the message, and what stands
/// in it goes along as a file, as the words of others.
export function Numbers({ at, host, keys, shut }: Part) {
  useSignal(sHub); const [, again] = useState(0), id = host.project, g = id ? hubs.get(id) : undefined
  useEffect(() => { if (id) void (async () => { await read(id, 'pulls', 'kept'); again((n) => n + 1); if (hubs.get(id)?.problem?.kind !== 'github_none') { await read(id, 'issues', 'looked'); await read(id, 'pulls', 'looked') } })() }, [id])
  const q = at.q.trim().toLowerCase(), end = host.el.current?.selectionStart ?? 0, rest = host.text.slice(end)
  const all = [...(g?.issues ?? []).map((i) => ({ n: i.number, t: i.title, at: i.updated, kind: 'issue' as const, r: listTime(i.updated) })), ...(g?.pulls ?? []).map((p) => ({ n: p.number, t: p.title, at: p.updated, kind: 'pull' as const, r: p.state === 'draft' ? 'draft' : listTime(p.updated) })), ...(g?.merged ?? []).map((p) => ({ n: p.number, t: p.title, at: p.merged ?? p.updated, kind: 'merged' as const, r: `merged ${listTime(p.merged ?? p.updated)}` }))]
  const hits = all.filter((x) => `${x.n}`.startsWith(q) || x.t.toLowerCase().includes(q)).sort((a, b) => +(b.n === +q) - +(a.n === +q) || +(a.kind === 'merged') - +(b.kind === 'merged') || b.at.localeCompare(a.at)).slice(0, 60)
  const lines = hits.map((x): Line => {
    const t = shownText(x.t), part: GitHubPart = x.kind === 'issue' ? { is: 'issue', number: x.n, picked: [] } : { is: 'pull', number: x.n }
    return { key: `n${x.n}`, icon: 'circle-dot', lead: <GhIcon n={x.kind === 'issue' ? 'issue' : 'pull'} className={x.kind === 'merged' ? 'vio' : 'grn'} />, r: x.r, title: t, says: `#${x.n}, ${t}`, body: <span className="pmt-p gh-num"><span>#{x.n}</span><bdi>{t}</bdi></span>,
      take: () => { host.swap(at.from, end, `#${x.n}` + (/^\s/.test(rest) ? '' : ' ')); host.later(ask({ cmd: 'github.quote', args: { project: id!, part } }).then((r) => (r.is === 'quote' ? r.path : null), (p: Problem) => { say(`#${x.n} couldn’t come along. ${p.text}`, { bad: true }); return null })) } }
  })
  // Without anything to choose, `#` is just a sign.
  if (!lines.length) return <Gone keys={keys} />
  return <List lines={lines} label="Issues and pull requests" keys={keys} shut={shut} host={host} />
}
/// Draws nothing and leaves every key alone.
function Gone({ keys }: Pick<Part, 'keys'>) { useEffect(() => { keys.current = null }); return null }
