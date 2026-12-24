import { memo, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { B, count, cx, Dialog, Icon } from './kit/kit'
import { fileIcon } from './kit/more'
import { when } from './set-allowed'
import { bytes, useAsk } from './setdata'
import { Seg } from './setkit'
import { shownName } from './shown'
import { ask, useWorld } from './store'
import type { Held, Id, Problem } from './types'
import { openTask, say } from './ui'

/// The top of Settings, Storage and memory: what a command was going to delete and Savrion moved aside. It goes back, or away for good, when you say so.

const FEW = 6
const cut = (p: string) => { const i = Math.max(p.lastIndexOf('/'), p.lastIndexOf('\\')); return [p.slice(0, i < 1 ? 0 : i), p.slice(i + 1)] as const }
/// "day.mov" becomes "day (2).mov", and that one "day (3).mov". A folder keeps its dots.
export function nextName(name: string, folder: boolean) {
  const i = folder ? -1 : name.lastIndexOf('.'), [stem, end] = i > 0 ? [name.slice(0, i), name.slice(i)] : [name, ''], m = /^(.*) \((\d{1,6})\)$/.exec(stem)
  return m ? `${m[1]} (${Number(m[2]) + 1})${end}` : `${stem} (2)${end}`
}
/// In a sentence a very long name keeps its begin and its end.
const brief = (s: string) => { const l = [...s]; return l.length > 64 ? `${l.slice(0, 40).join('')}…${l.slice(-20).join('')}` : s }
/// Most of it is no code, or Git would have had it.
const iconOf = (h: Held) => { const i = fileIcon(h.path); return h.folder ? 'folder' : /\.(sqlite3?|db|mdb|accdb)$/i.test(h.path) ? 'database' : i === 'file-code' && !/\.([cm]?[jt]s|py|rs|go|java|cs?|cpp|h|rb|php|sh|ps1|html|css|json|ya?ml|toml|xml)$/i.test(h.path) ? 'file-text' : i }
const year = (at: string) => (new Date(at).getFullYear() === new Date().getFullYear() ? when(at) : `${when(at)} ${new Date(at).getFullYear()}`)

/// Nothing is replaced, so it goes next to what is there now.
function Other({ h, busy, why, go, stop }: { h: Held; busy: boolean; why: string | null; go: (name: string) => void; stop: () => void }) {
  const [, was] = cut(h.path), [name, setName] = useState(() => nextName(was, h.folder)), box = useRef<HTMLInputElement>(null), id = `held-${h.id}`
  const put = () => { if (name.trim() && !busy) go(name.trim()) }
  useEffect(() => { const el = box.current!, dot = h.folder ? -1 : el.value.lastIndexOf('.'); el.focus(); el.setSelectionRange(0, dot > 0 ? dot : el.value.length) }, [])
  useEffect(() => { if (why) box.current?.focus() }, [why])
  return <form className="held-n" onSubmit={(e) => { e.preventDefault(); put() }}>
    <label htmlFor={id}>Something else is called “{brief(shownName(was))}” there now, and that stays as it is. Put this one next to it as</label>
    <input id={id} ref={box} value={name} spellCheck={false} autoComplete="off" aria-invalid={!!why} aria-describedby={why ? `${id}-w` : undefined} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); stop() } }} />
    <B k="pri" off={busy || !name.trim()} onClick={put}>Put it there</B><B k="gho" onClick={stop}>Leave it here</B>
    {why && <p id={`${id}-w`} role="alert">{why}</p>}
  </form>
}

const Row = memo(function Row({ h, task, busy, other, back, gone, stop }: { h: Held; task: string | null; busy: boolean; other: { why: string | null } | null; back: (h: Held, name?: string) => void; gone: (h: Held) => void; stop: (h: Held) => void }) {
  const [folder, name] = cut(h.path), w = useWorld(), from = shownName(task ?? h.title)
  return <li className={cx('held', busy && 'busy')} data-held={h.id} aria-busy={busy || undefined}>
    <Icon n={iconOf(h)} z={16} className="dim" />
    <div className="held-w"><p><b title={shownName(name)}>{shownName(name)}</b> <small title={shownName(h.path)}>{shownName(folder)}</small></p>
      <small className="held-f">{from && <><i>from</i>{task !== null ? <button type="button" className="a" title={`Open ${from}`} onClick={() => { const t = w.tasks.get(h.task); if (t) openTask(t) }}>{from}</button> : <span title="This task is deleted">{from}</span>}</>}<i>{year(h.at)}</i></small></div>
    <span className="held-z">{bytes(h.bytes)}</span>
    <span className="held-b"><B k="gho" icon="undo-2" off={busy} aria-label={`Put back ${shownName(name)}`} onClick={() => back(h)}>Put back</B><B k="gho" icon="trash" lab={`Delete ${shownName(name)} for good`} off={busy} onClick={() => gone(h)} /></span>
    {other && <Other h={h} busy={busy} why={other.why} go={(n) => back(h, n)} stop={() => stop(h)} />}
  </li>
})

/// `sum` hears how much there is, for the line about a disk that is nearly full. `changed`: the disk has other numbers now.
export const KeptAfter = memo(function KeptAfter({ sum, changed }: { sum: (bytes: number) => void; changed: () => void }) {
  const w = useWorld(), { data, problem, again } = useAsk({ cmd: 'held.read', args: {} }, 'held'), [order, setOrder] = useState<'new' | 'large'>('new'), [more, setMore] = useState(false)
  const [busy, setBusy] = useState<ReadonlySet<Id>>(new Set()), [other, setOther] = useState<ReadonlyMap<Id, { why: string | null }>>(new Map()), [sure, setSure] = useState<Held | null>(null)
  const doing = useRef(new Set<Id>()), list = data?.held ?? [], total = list.reduce((n, h) => n + h.bytes, 0), box = useRef<HTMLElement>(null), next = useRef<Id | null | undefined>(undefined)
  const sorted = order === 'large' ? [...list].sort((a, b) => b.bytes - a.bytes) : list, seen = more ? sorted : sorted.slice(0, FEW)
  useEffect(() => { if (data) sum(total) }, [data, total])
  // The row with the focus went away: the one that took its place gets it, or the heading.
  useLayoutEffect(() => {
    if (next.current === undefined) return
    const id = next.current; next.current = undefined
    if (document.activeElement && document.activeElement !== document.body) return
    const row = id && [...(box.current?.querySelectorAll<HTMLElement>('[data-held]') ?? [])].find((x) => x.dataset.held === id)
    ;(row ? row.querySelector<HTMLElement>('.held-b button') : box.current?.querySelector<HTMLElement>('h2'))?.focus({ preventScroll: !row })
  }, [data])
  const name = (h: Held) => shownName(cut(h.path)[1])
  const open = (h: Held, o: { why: string | null } | null) => setOther((m) => { const n = new Map(m); if (o) n.set(h.id, o); else n.delete(h.id); return n })
  /// One thing at a time for each row, also with a fast second click.
  async function act(h: Held, call: () => Promise<unknown>, done: string, failed: (p: Problem) => void) {
    if (doing.current.has(h.id)) return
    doing.current.add(h.id); setBusy(new Set(doing.current))
    const i = seen.findIndex((x) => x.id === h.id), after = seen[i + 1]?.id ?? seen[i - 1]?.id ?? null
    let bad: Problem | null = null
    try { await call() } catch (p) { bad = p as Problem }
    const still = bad && await ask({ cmd: 'held.read', args: {} }).then((r) => r.is !== 'held' || r.held.some((x) => x.id === h.id), () => true)
    doing.current.delete(h.id)
    if (bad && still) failed(bad)
    else { next.current = after; open(h, null); say(bad ? `“${name(h)}” isn’t kept here anymore. It was put back or deleted in the meantime` : done, { bad: !!bad }); await again(); changed() }
    setBusy(new Set(doing.current))
  }
  const back = (h: Held, as?: string) => void act(h, () => ask({ cmd: 'held.back', args: { id: h.id, name: as ?? null } }), as ? `It’s back, as “${shownName(as)}”` : `“${name(h)}” is back where it was`, (p) => {
    if (p.kind === 'taken') open(h, { why: as ? `“${shownName(as)}” is there too. Choose another name.` : null })
    else if (as) open(h, { why: p.text })
    else say(p.text, { bad: true })
  })
  const remove = (h: Held) => void act(h, () => ask({ cmd: 'held.delete', args: { id: h.id } }), `“${name(h)}” is deleted for good`, (p) => say(p.text, { bad: true }))
  // The rows keep their own drawing, so five hundred of them don't all follow one click.
  const now = useRef({ back, open }); now.current = { back, open }
  const f = useRef({ back: (h: Held, n?: string) => now.current.back(h, n), gone: (h: Held) => setSure(h), stop: (h: Held) => { now.current.open(h, null); requestAnimationFrame(() => [...(box.current?.querySelectorAll<HTMLElement>('[data-held]') ?? [])].find((x) => x.dataset.held === h.id)?.querySelector<HTMLElement>('.held-b button')?.focus()) } }).current
  return <section ref={box} className="helds" aria-label="Rescued files">
    <div className="use-h"><h2 tabIndex={-1}>Rescued files</h2>{list.length > 0 && <span>{count(list.length, 'thing')}, {bytes(total)}</span>}{list.length > FEW && <Seg label="Order" value={order} of={[['new', 'Newest'], ['large', 'Largest']]} set={setOrder} />}</div>
    {!data ? (problem ? <p className="nothing-s" role="alert">{problem.text} <B k="gho" h={26} onClick={() => void again()}>Try again</B></p> : <div className="wait-s" aria-label="Looking what is kept" />)
      : !list.length ? <p className="helds-p">Nothing now. When an agent is about to delete something that nobody could bring back, Savrion moves it here first.</p>
        : <><p className="helds-p">Agents were about to delete these for good. Savrion moved them aside until you decide.</p>
          <ul>{seen.map((h) => { const t = w.tasks.get(h.task); return <Row key={h.id} h={h} task={t && !t.deleted ? t.title : null} busy={busy.has(h.id)} other={other.get(h.id) ?? null} {...f} /> })}</ul>
          {list.length > FEW && <B k="gho" className="more-b" aria-expanded={more} onClick={() => setMore(!more)}>{more ? 'Show less' : `${(list.length - FEW).toLocaleString('en')} more`}</B>}</>}
    {sure && <Dialog label={`Delete ${name(sure)} for good?`} close={() => setSure(null)} className="ask"><h2 className="held-q" title={name(sure)}>Delete “{brief(name(sure))}” for good?</h2>
      <p>{sure.folder ? 'This folder and everything in it' : 'This file'}, <b>{bytes(sure.bytes)}</b>, was in <span className="addr">{shownName(cut(sure.path)[0])}</span></p><p>You can’t undo this, and Savrion has no other copy.</p>
      <div className="acts"><B h={34} onClick={() => { const h = sure; setSure(null); remove(h) }}>Delete for good</B><B data-first h={34} k="pri" keys="Esc" onClick={() => setSure(null)}>Keep it</B></div></Dialog>}
  </section>
})
