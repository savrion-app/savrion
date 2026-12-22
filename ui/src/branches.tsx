import { type KeyboardEvent, type ReactNode, useEffect, useId, useLayoutEffect, useRef, useState } from 'react'
import './branches.css'
import { B, count, cx, Icon, Pick, usePop } from './kit/kit'
import { shownName, shownText } from './shown'
import { ask, sAny, Signal, useSignal, world } from './store'
import type { BranchInfo, BranchRef, Branches, Head, Id, Problem, Project, Task } from './types'
import { act, go, say } from './ui'
import { beginsAt, setBegins, setUsual } from './works'

/// The branches of a project, on the line under the box: which one is open in your folder, another one, a new one, and for a task
/// in its own copy the one it begins at. Only for a folder that has branches. What can't be done is said by the engine, in the
/// menu itself, with what to do about it. Names are of other people, so each is shown as text of its own (`shownName`, `bdi`).

const known = new Map<Id, Branches>(), sKnown = new Signal()
async function look(project: Id): Promise<Problem | null> {
  try { const r = await ask({ cmd: 'project.branches', args: { project } }); if (r.is === 'branches') { known.set(project, r.branches); sKnown.fire() } return null } catch (p) { return p as Problem }
}

/// So many are drawn. The rest is found by its name.
const DRAWN = 60
const same = (a: BranchRef, b: BranchRef) => a.name === b.name && (a.remote ?? null) === (b.remote ?? null)
/// What you type becomes a name that Git takes: it has no spaces.
const asName = (text: string) => text.trim().replace(/\s+/g, '-')

function Row({ b, on, near, id, sub, off, take }: { b: BranchInfo; on: boolean; near: boolean; id: string; sub?: ReactNode; off?: boolean; take: () => void }) {
  return <button type="button" role="option" id={id} aria-selected={on} aria-disabled={off || undefined} className={cx('mi', !!sub && 'two', on && 'on', near && 'near')} title={shownName(b.remote ? `${b.name} (${b.remote})` : b.name)} onClick={() => { if (!off) take() }}>
    <Icon n="git-branch" z={15} /><span className="mi-t"><b>{shownName(b.name)}</b>{sub && <small>{sub}</small>}</span><span className="mi-c">{on && <Icon n="check" z={15} />}</span></button>
}

function BranchMenu({ p, begin, head, shut, own }: { p: Project; /** Only where a task begins. Nothing opens in your folder. */ begin: boolean; head?: Head | null; shut: () => void; own: (b: BranchRef) => void }) {
  useSignal(sKnown)
  const box = usePop(shut), field = useRef<HTMLInputElement>(null), uid = useId()
  const [q, setQ] = useState(''), [naming, setNaming] = useState(false), [busy, setBusy] = useState(''), [bad, setBad] = useState<{ p: Problem; b?: BranchRef } | null>(null)
  const all = known.get(p.id), open = (all?.open === undefined ? head : all.open) ?? null
  useEffect(() => { let on = true; void look(p.id).then((x) => { if (on && x) setBad({ p: x }) }); return () => { on = false } }, [p.id])
  useLayoutEffect(() => field.current?.focus({ preventScroll: true }), [naming])
  const now: BranchRef | null = begin ? beginsAt(p.id, 'copy') ?? (p.base ? { name: p.base } : null) : open?.branch ? { name: open.branch } : null
  const f = naming ? '' : q.trim().toLowerCase(), first = (b: BranchInfo) => (now && same(b, now) ? 0 : !b.remote && b.name === p.base ? 1 : 2)
  const how = (b: BranchInfo) => { const n = b.name.toLowerCase(); return n === f ? 0 : n.startsWith(f) ? 1 : 2 }
  const list = (all?.list ?? []).filter((b) => !f || `${b.remote ?? ''}/${b.name}`.toLowerCase().includes(f)).sort((a, b) => (f ? how(a) - how(b) : 0) || first(a) - first(b))
  const here = list.filter((b) => !b.remote).slice(0, DRAWN), there = list.filter((b) => b.remote).slice(0, Math.max(5, DRAWN - here.length)), drawn = [...here, ...there], more = list.length - drawn.length
  const name = asName(q), isNew = !begin && !!name && !!all && !all.list.some((b) => !b.remote && b.name === name)

  const go_ = async (label: string, run: () => ReturnType<typeof ask>, b?: BranchRef) => {
    if (busy) return
    setBusy(label); setBad(null)
    try {
      const r = await run()
      if (r.is !== 'branch_opened') return
      const { branch, along, stuck } = r.opened
      say(`${shownName(branch)} is open in ${shownName(p.name)}${along ? `. ${count(along, 'file')} you didn’t commit came along` : ''}`, { as: `branch:${p.id}` })
      if (stuck.length) say(`Another program holds ${stuck.slice(0, 3).map(shownName).join(', ')}${stuck.length > 3 ? ` and ${stuck.length - 3} more` : ''}, so there the text of the branch before still stands. Close that program, then undo the change in Git.`, { bad: true })
      shut()
    } catch (e) { setBad({ p: e as Problem, b }) } finally { void look(p.id); setBusy('') }
  }
  const take = (b: BranchInfo) => {
    const to: BranchRef = { name: b.name, ...(b.remote && { remote: b.remote }) }
    if (begin) { setBegins(p.id, !b.remote && b.name === p.base ? null : to); shut(); return }
    if (now && same(now, to)) return shut()
    void go_(`Opening ${shownName(b.name)}`, () => ask({ cmd: 'project.branch.open', args: { project: p.id, branch: to } }), to)
  }
  const make = () => { if (name) void go_(`Making ${shownName(name)}`, () => ask({ cmd: 'project.branch.new', args: { project: p.id, name } })) }
  const key = (e: KeyboardEvent) => {
    if (e.key !== 'Enter' || e.nativeEvent.isComposing) return
    e.preventDefault(); e.stopPropagation()
    if (naming) return make()
    const near = f ? drawn.find((b) => begin || !b.elsewhere) : undefined
    if (near) take(near); else if (isNew) make()
  }
  // Letters go to the field from anywhere in the list.
  const letters = (e: KeyboardEvent) => { if (e.key.length === 1 && e.key !== ' ' && !e.ctrlKey && !e.altKey && !e.metaKey && !(e.target as HTMLElement).matches('input')) field.current?.focus() }
  const row = (b: BranchInfo, i: number) => {
    const off = !begin && !!b.elsewhere
    return <Row key={`${b.remote ?? ''}\n${b.name}`} b={b} id={`${uid}${i}`} on={!!now && same(b, now)} near={!!f && i === 0} off={off || !!busy} take={() => take(b)}
      sub={off ? 'Open in another folder' : begin && !b.remote && b.name === p.base ? 'The usual one' : undefined} />
  }
  const from = open?.branch ? shownName(open.branch) : 'where your folder is now'
  const label = begin ? 'The branch this task begins at' : naming ? 'Name of the new branch' : 'Branches'
  return (
    <div ref={box} className="menu br" role="dialog" aria-label={label} aria-busy={!!busy} onKeyDown={letters}>
      <label className="model-f br-f"><Icon n={naming ? 'git-branch' : 'search'} z={14} /><input ref={field} type="text" dir="auto" value={q} readOnly={!!busy} autoComplete="off" spellCheck={false} aria-label={naming ? label : 'Find a branch'} aria-controls={naming ? undefined : `${uid}l`} aria-activedescendant={f && drawn.length ? `${uid}0` : undefined}
        placeholder={naming ? 'Name of the new branch' : 'Find a branch'} onChange={(e) => { setQ(e.target.value); setBad(null) }} onKeyDown={key} /></label>
      {bad && <div className="br-p" role="alert"><Icon n="triangle-alert" z={14} /><div>{shownText(bad.p.text)}
        {bad.b && bad.p.kind === 'folder_busy' && <B k="gho" h={26} icon="layers" onClick={() => { shut(); own(bad.b!) }}><span>New task from {shownName(bad.b.name)}</span></B>}</div></div>}
      {busy ? <p className="br-n" role="status">{busy}…</p>
        : naming ? <><p className="br-n">Starts from <bdi>{from}</bdi>. Your files stay as they are.</p><button type="button" className="mi" aria-disabled={!name || undefined} onClick={make}><Icon n="plus" z={15} /><span className="mi-t"><b>{name ? <>Make <bdi>{shownName(name)}</bdi></> : 'Type a name first'}</b></span></button></>
          : <>
            <div className="br-l" role="listbox" id={`${uid}l`} aria-label={label}>
              {here.map(row)}
              {there.length > 0 && <div role="group" aria-label="Not on this computer yet"><p className="br-h" aria-hidden>Not on this computer yet</p>{there.map((b, i) => row(b, here.length + i))}</div>}
            </div>
            {all && !list.length && <p className="br-n" role="status">No branch has this in its name.</p>}
            {!all && !bad && <p className="br-n" role="status">Reading the branches…</p>}
            {more > 0 && <p className="br-n">{count(more, 'more branch', 'more branches')}. Type a part of the name.</p>}
            {!begin && all && <><hr role="separator" /><button type="button" className={cx('mi', isNew && 'two')} onClick={() => (isNew ? make() : setNaming(true))}><Icon n="plus" z={15} /><span className="mi-t"><b>{isNew ? <>New branch <bdi>{shownName(name)}</bdi></> : 'New branch'}</b>{isNew && <small>Starts from <bdi>{from}</bdi>. Your files stay as they are</small>}</span></button></>}
          </>}
    </div>
  )
}

/// `begin`: for a task that isn't there yet and gets its own copy. `task`: one that works in the folder, and knows which is open.
export function BranchPick({ project, begin = false, task, copy }: { project: Id; begin?: boolean; task?: Task; /** From here on it's its own copy. */ copy?: () => void }) {
  useSignal(sKnown); useSignal(sAny)
  const [on, setOn] = useState(false), p = world.projects.get(project), git = !!p?.base, asks = git && !begin && !task
  // Without a task nothing tells the window which branch is open, so it's looked at again when you come back to it.
  useEffect(() => {
    if (!asks) return
    const again = () => { if (!document.hidden) void look(project) }
    again(); addEventListener('focus', again); return () => removeEventListener('focus', again)
  }, [project, asks])
  if (!p || !git) return null
  const head = task ? task.head : known.get(project)?.open, at = begin ? beginsAt(project, 'copy') : null
  // Not known yet, or this folder has no branches of its own after all.
  if (!begin && !head) return null
  const name = begin ? at?.name ?? p.base! : head!.branch, words = name ? shownName(name) : 'No branch'
  const shut = () => { setOn(false); setTimeout(() => act.focus?.()) }
  const own = (b: BranchRef) => { setBegins(project, !b.remote && b.name === p.base ? null : b); if (copy) copy(); else { setUsual(project, 'copy'); go({ at: 'new', project }) } }
  const says = begin ? `Begins at ${words}` : name ? `Branch: ${words}` : `No branch is open${head!.commit ? `, only commit ${head!.commit}` : ''}`
  return <span className={cx('drop br-k', !task && 'down')}><Pick data-pick-branch lead={<Icon n={name ? 'git-branch' : 'git-commit'} z={14} />} aria-label={says} title={begin ? `${says}, and merges back into it` : `${says}. Open in your folder now`} aria-haspopup="dialog" aria-expanded={on} data-opens={on ? 'on' : undefined} onClick={() => setOn(!on)}>{begin && 'from '}<bdi>{words}</bdi></Pick>
    {on && <BranchMenu p={p} begin={begin} head={head} shut={shut} own={own} />}</span>
}
