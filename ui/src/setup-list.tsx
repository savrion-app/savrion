import './setup.css'
import { type KeyboardEvent, type PointerEvent as Press, type ReactNode, useEffect, useRef, useState } from 'react'
import { tell } from './ask'
import { B, count, cx, Icon, Mark } from './kit/kit'
import { base, dir } from './kit/more'
import { shown, shownName } from './shown'
import { ask, Signal, useSignal } from './store'
import type { Id, Problem, ProjectSetup, SetupFile, SetupList, SetupScript } from './types'
import { say, speak } from './ui'

/// What gets new tasks of each project ready, as the engine last said. Read again each time a list of it is shown.
const all = new Map<Id, ProjectSetup>(), wrong = new Map<Id, string>(), sAll = new Signal()
export const keepSetup = (project: Id, s: ProjectSetup) => { wrong.delete(project); all.set(project, s); sAll.fire() }
export function useSetup(project: Id): ProjectSetup | undefined {
  useSignal(sAll)
  useEffect(() => { void ask({ cmd: 'project.setup', args: { project } }).then((r) => { if (r.is === 'setup') keepSetup(project, r.setup) }, (e: Problem) => { wrong.set(project, e.text); sAll.fire() }) }, [project])
  return all.get(project)
}
/// What Savrion would choose: what it's sure of, and only with a program that is there.
export const suggested = (s: ProjectSetup): SetupList => ({ files: s.files.filter((f) => f.suggest).map((f) => f.path), steps: s.found.filter((f) => f.suggest && !f.missing).map((f) => f.command) })
export const sameList = (a: SetupList, b: SetupList) => JSON.stringify([a.files, a.steps]) === JSON.stringify([b.files, b.steps])

/// "npm ci and .env", for one line in a menu or in the settings.
export function inShort(l: SetupList | null | undefined) {
  if (!l) return null
  const x = [...l.steps, ...l.files]
  return !x.length ? 'nothing' : x.length < 3 ? x.map(shownName).join(' and ') : `${shownName(x[0])} and ${x.length - 1} more`
}

const size = (n: number) => (n < 1000 ? `${n} bytes` : n < 1e6 ? `${Math.round(n / 1000)} KB` : `${(n / 1e6).toFixed(1)} MB`)
export const fileWords = (f: SetupFile) => [f.values !== null && count(f.values, 'value'), f.keys && 'can hold keys', f.values === null && !f.keys && size(f.size)].filter(Boolean).join(', ')

/// A script of the project, all of it, with the numbers of its lines.
export function Script({ s }: { s: SetupScript }) {
  const lines = s.text.replace(/\n$/, '').split('\n')
  return <figure className="script"><figcaption>{shownName(s.path)}{!s.text && ' isn’t there anymore'}</figcaption>
    {s.text && <ol tabIndex={0} aria-label={`The lines of ${shownName(s.path)}`}>{lines.map((l, i) => <li key={i}><code>{shown(l) || ' '}</code></li>)}</ol>}</figure>
}

const Grip = () => <svg aria-hidden className="i" width="14rem" height="14rem" viewBox="0 0 14 14" fill="currentColor">{[3.5, 7, 10.5].map((y) => [5, 9].map((x) => <circle key={x + ' ' + y} cx={x} cy={y} r="1" />))}</svg>
type Line = { key: number; command: string }
/// The list of one project, to look at and to change. Nothing of it counts before Save. For the window from the project's
/// menu, and for the page of the project in Settings.
export function SetupEditor({ project, name, done, close, intro }: { project: Id; name: string; done?: () => void; close?: () => void; intro?: ReactNode }) {
  const s = useSetup(project), [lines, setLines] = useState<Line[] | null>(null), [files, setFiles] = useState<string[]>([]), [saving, setSaving] = useState(false), [more, setMore] = useState(false), [open, setOpen] = useState<Set<string>>(new Set())
  const n = useRef(0), list = useRef<HTMLOListElement>(null), [lift, setLift] = useState<number | null>(null)
  useEffect(() => {
    if (!s || lines) return
    const from = s.saved ?? suggested(s)
    setLines(from.steps.map((command) => ({ key: n.current++, command }))); setFiles(from.files)
    setOpen(new Set(s.changed.map((c) => c.command)))
  }, [s])
  // The window opened before there was anything in it to stand on.
  const there = !!s && !!lines, el = useRef<HTMLDivElement>(null)
  useEffect(() => { if (there && document.activeElement?.contains(el.current)) el.current!.querySelector<HTMLElement>('[data-first]')?.focus({ preventScroll: true }) }, [there])
  if (!s || !lines) return wrong.has(project) ? <><p role="alert">{wrong.get(project)}</p>{close && <div className="acts"><B h={34} onClick={close}>Close</B></div>}</> : <p className="own-wait" role="status">Reading the project…</p>
  const steps = lines.map((l) => l.command.trim()).filter(Boolean), now: SetupList = { files, steps }
  const same = !!s.saved && sameList(s.saved, now) && !s.changed.length
  const rest = s.found.filter((f) => !steps.includes(f.command)), gone = files.filter((f) => !s.files.some((x) => x.path === f))
  const shownFiles = s.files.filter((f) => more || f.suggest || s.saved?.files.includes(f.path) || files.includes(f.path)), hidden = s.files.length - shownFiles.length
  const focus = (k: number) => requestAnimationFrame(() => list.current?.querySelector<HTMLInputElement>(`[data-line="${k}"] input`)?.focus())
  const add = (command: string) => { const k = n.current++; setLines((x) => [...x!, { key: k, command }]); if (!command) focus(k); else speak(`${command} added`) }
  const toggle = (p: string) => setFiles((x) => (x.includes(p) ? x.filter((y) => y !== p) : s.files.map((f) => f.path).concat(gone).filter((y) => y === p || x.includes(y))))
  const unfold = (k: string) => setOpen((x) => { const y = new Set(x); if (!y.delete(k)) y.add(k); return y })
  const save = async () => {
    if (saving || same) return
    setSaving(true)
    const r = await tell({ cmd: 'project.setup.set', args: { project, setup: now } })
    setSaving(false)
    if (r?.is !== 'setup') return
    keepSetup(project, r.setup)
    say(files.length + steps.length ? `New copies of ${shownName(name)} now get ready first` : `New copies of ${shownName(name)} stay as Git gives them`); done?.()
  }
  const put = (key: number, to: number) => setLines((x) => { const l = x!.find((y) => y.key === key)!, r = x!.filter((y) => y.key !== key); return r.toSpliced(Math.max(0, Math.min(r.length, to)), 0, l) })
  const drag = (key: number) => (e: Press) => {
    e.preventDefault(); setLift(key)
    const at = (m: PointerEvent) => put(key, [...list.current!.children].filter((r) => (r as HTMLElement).dataset.line !== String(key) && (({ top, height }) => top + height / 2 < m.clientY)(r.getBoundingClientRect())).length)
    const end = () => { removeEventListener('pointermove', at); removeEventListener('pointerup', end); removeEventListener('pointercancel', end); setLift(null) }
    addEventListener('pointermove', at); addEventListener('pointerup', end); addEventListener('pointercancel', end)
  }
  const keys = (key: number, i: number) => (e: KeyboardEvent) => {
    const d = e.key === 'ArrowUp' ? -1 : e.key === 'ArrowDown' ? 1 : 0
    if (!d) return
    e.preventDefault(); const to = Math.max(0, Math.min(lines.length - 1, i + d)); put(key, to); speak(`Now number ${to + 1} of ${lines.length}`)
  }
  const foot = (c: string) => { const f = s.found.find((x) => x.command === c), w = s.changed.find((x) => x.command === c); return { from: f, changed: w, scripts: w?.scripts ?? (f?.script ? [f.script] : []) } }
  return <div className="setup" ref={el}><div className="setup-b">{intro}
    {s.files.length + gone.length > 0 && <section aria-label="Files to bring along">
      <h3>Files to bring along <small>Git leaves these out, so a copy doesn’t have them</small></h3>
      <ul className="setup-f">{shownFiles.map((f) => { const on = files.includes(f.path); return <li key={f.path}>
        <button type="button" role="checkbox" aria-checked={on} className="check" title={shownName(f.path)} onClick={() => toggle(f.path)}><i>{on && <Icon n="check" z={12} />}</i><code><span>{shownName(dir(f.path))}</span><b>{shownName(base(f.path))}</b></code><small>{fileWords(f)}</small></button></li> })}
        {gone.map((f) => <li key={f}><button type="button" role="checkbox" aria-checked className="check" onClick={() => setFiles((x) => x.filter((y) => y !== f))}><i><Icon n="check" z={12} /></i><code><b>{shownName(f)}</b></code><small>isn’t in your folder now</small></button></li>)}</ul>
      {hidden > 0 && <button type="button" className="more" onClick={() => setMore(true)}>Show {count(hidden, 'other file')}</button>}
      {files.length > 0 && <p className="setup-n"><Icon n="eye" z={15} /><span><b>The agent can read everything in these files</b>, also passwords and keys. So only put values for development in them. They stay out of commits, merges and the chat.</span></p>}
    </section>}
    <section aria-label="Commands">
      <h3>Commands <small>one after the other, before the agent starts</small></h3>
      {lines.length > 0 && <ol className="setup-c" ref={list}>{lines.map((l, i) => { const x = foot(l.command.trim()), shows = open.has(l.command.trim()) && x.scripts.length > 0; return <li key={l.key} data-line={l.key} className={cx(lift === l.key && 'lift')}>
        <button type="button" className="b gho only grab" aria-label={`Move command ${i + 1}, with the arrow up and down`} title="Drag to move" disabled={lines.length < 2} onPointerDown={drag(l.key)} onKeyDown={keys(l.key, i)}><Grip /></button>
        <input aria-label={`Command ${i + 1}`} value={l.command} spellCheck={false} placeholder="npm ci" onChange={(e) => setLines((y) => y!.map((z) => (z.key === l.key ? { ...z, command: e.target.value.replace(/[\r\n]+/g, ' ') } : z)))} onKeyDown={(e) => { if (e.key === 'Enter' && !e.nativeEvent.isComposing) { e.preventDefault(); void save() } }} />
        <B k="gho" h={30} icon="x" lab={`Remove ${l.command.trim() || `command ${i + 1}`}`} onClick={() => setLines((y) => y!.filter((z) => z.key !== l.key))} />
        {(x.from || x.changed) && <p className={cx(x.changed && 'new')}>{x.changed ? <><Mark s="ask" z={13} /><b>What it runs changed since you said yes.</b></> : x.from!.missing ? <><Mark s="warn" z={13} />{x.from!.missing} isn’t on this computer</> : <>from {shownName(x.from!.from)}</>}
          {x.scripts.length > 0 && <button type="button" className="more" aria-expanded={shows} onClick={() => unfold(l.command.trim())}>{shows ? 'Hide' : 'Show'} what it runs</button>}</p>}
        {shows && x.scripts.map((c) => <Script key={c.path} s={c} />)}
      </li> })}</ol>}
      <B k="gho" icon="plus" onClick={() => add('')}>Add a command</B>
      {rest.length > 0 && <><h4>Also found in this project</h4><ul className="setup-o">{rest.map((f) => { const k = '+' + f.command, shows = open.has(k); return <li key={f.command}>
        <code title={shown(f.command)}>{shown(f.command)}</code><small>{f.missing ? `${f.missing} isn’t on this computer` : shownName(f.from)}</small>
        {f.script && <B k="gho" aria-expanded={shows} onClick={() => unfold(k)}>{shows ? 'Hide it' : 'Read it'}</B>}<B onClick={() => { if (f.script) setOpen((x) => new Set(x).add(f.command)); add(f.command) }}>Add</B>
        {shows && f.script && <Script s={f.script} />}</li> })}</ul></>}
      {!lines.length && !rest.length && <p className="own-from">Nothing in this project says how to install it. Add a command if a copy needs one.</p>}
      {steps.length > 0 && <p className="setup-n"><Icon n="square-terminal" z={15} /><span><b>They run on this computer with your rights</b>, in each new copy. Savrion asks you again when a script they run has changed.</span></p>}
    </section></div>
    <div className="acts">{close && <B data-first h={34} onClick={close}>Cancel</B>}<B k="pri" h={34} off={saving || same} onClick={() => void save()}>{saving ? 'Saving' : same ? 'Saved' : !files.length && !steps.length ? 'Save without steps' : s.saved ? 'Save and allow' : 'Allow for new copies'}</B></div>
  </div>
}
