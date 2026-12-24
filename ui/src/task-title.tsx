import { Suspense, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { tell } from './ask'
import { ColActs, dragChat, OwnMenu, TitleBar } from './frame'
import { AgentLogo, B, count, Icon, Menu, type MenuItem } from './kit/kit'
import { base, fileIcon } from './kit/more'
import { ask, chatOf, keep, mine, sAny, shell, Signal, useSignal, useTask, useWorld, world } from './store'
import { shownName } from './shown'
import { renames } from './tasks'
import { taskItems } from './task-menu'
import { keyOf, useSettings } from './theme'
import type { FileChange, Problem, Task } from './types'
import { baseOf } from './works'
import { act, medium, nextTask, openTab, panels, say, togglePanel, useCol, useLayer, useUi, view, waitingTasks } from './ui'
import { Place } from './where-place'
import { branchLine } from './stands'
import { editAt } from './goto'
import { inFolders } from './system-words'

export function TaskTitle({ id }: { id: string }) {
  useWorld()
  const t = useTask(id), mirrored = useSettings().sidebar === 'right'; useUi(); useSignal(sAny); useSignal(panels.s)
  const [edit, setEdit] = useState(() => renames.id === id), [menu, setMenu] = useState<false | 'window' | 'task'>(false), { on, many } = useCol()
  useLayoutEffect(() => { if (!on) return; act.rename = () => setEdit(true); return () => { act.rename = undefined } }, [on])
  useEffect(() => { renames.id = null }, [])
  useLook(t)
  if (!t) return <TitleBar />
  const waiting = waitingTasks(), others = waiting.some((x) => x.id !== id), inChat = view().at === 'chat'
  // Only once there is a changed file to open. Until then it is in the three dots, and its key works.
  const editor = inChat && !many && t.lines.files > 0
  return <>
    <TitleBar right={<>
      {editor && <Editor t={t} button first={() => setMenu(false)} />}
      {others && !many && <NextB n={waiting.length} />}
      {inChat && <B k="gho" icon={mirrored ? 'panel-left' : 'panel-right'} lab={`${panels.n ? 'Hide' : 'Show'} the ${medium() || t.lines.files ? 'changes' : 'files'}, ${keyOf('panel')}`} data-shot="panel" onClick={togglePanel} />}
      <span className="drop down"><B k="gho" icon="ellipsis" lab="More for this task" aria-haspopup="menu" aria-expanded={!!menu} data-opens={menu ? 'on' : undefined} onClick={() => setMenu(menu ? false : mine ? 'window' : 'task')} />{menu === 'window' && <Suspense fallback={null}><OwnMenu close={() => setMenu(false)} more={() => setMenu('task')} /></Suspense>}{menu === 'task' && <Menu className="end" style={{ width: 'max-content' }} label="This task" close={() => setMenu(false)} items={taskItems([t], editor || !canEdit(t) ? undefined : () => act.editor?.())} />}{!editor && <Editor t={t} first={() => setMenu(false)} />}</span>{many && <Suspense fallback={null}><ColActs id={id} /></Suspense>}</>}>
      <AgentLogo a={t.agent} z={15} />
      {edit ? <Rename t={t} done={() => setEdit(false)} /> : <h1 title={t.title} dir="auto" data-tauri-drag-region={many ? undefined : true} onPointerDown={many ? (e) => dragChat(e, id) : undefined} onMouseDown={(e) => {
        // The second press would also maximise the window, because the title bar drags and does that too. So it stops here.
        if (e.button === 0 && e.detail === 2) { e.preventDefault(); e.stopPropagation(); setEdit(true) }
      }}>{t.title}</h1>}
      <Place task={t} />
      {!many && <Branch t={t} />}
    </TitleBar>
  </>
}
/// To the next task that needs you. How many there are is the same number as next to Overview, this one too when it waits.
function NextB({ n }: { n: number }) {
  const says = `${n.toLocaleString('en')} ${n === 1 ? 'needs' : 'need'} you`, does = `Next that needs you, ${keyOf('next')}`
  return <B k="gho" icon="arrow-down" className="next" lab={`${says}. ${does}`} title={does} onClick={nextTask}><span>{says}</span></B>
}
function Rename({ t, done }: { t: Task; done: () => void }) {
  const el = useRef<HTMLInputElement>(null), over = useRef(false)
  useLayer(done)
  useLayoutEffect(() => { el.current!.select() }, [])
  const save = () => { if (over.current) return; over.current = true; const v = el.current!.value.trim(); if (v && v !== t.title) void tell({ cmd: 'task.set', args: { task: t.id, title: v, setting: null, model: null, effort: null } }); done(); act.focus?.() }
  return <input ref={el} className="rename" dir="auto" aria-label="Name of the task" defaultValue={t.title} autoFocus onBlur={save} onKeyDown={(e) => { if (e.key === 'Enter') save() }} />
}

/// Next to the place: the branch. For your own folder what is open there now, as the engine says; for a copy the branch it comes
/// from and goes back into; once pushed, its branch on GitHub. Not known yet says so. See `stands.ts`.
const still = new Signal()
function Branch({ t }: { t: Task }) {
  // Only a task in your own folder reads its chat, for the hint of the last commit, and only again when events came.
  const chat = chatOf(t), ev = chat.events; useSignal(t.works === 'folder' ? chat.signal : still)
  const last = useMemo(() => { const c = t.works === 'folder' && !t.head ? ev.findLast((e) => e.type === 'commit.done') : undefined; return c?.type === 'commit.done' ? c.data.branch : null }, [t.works, t.head, ev, ev.length])
  const b = branchLine(t, baseOf(t), last)
  return b && <span className="branch" title={shownName(b.title)} data-branch={b.name ?? undefined} data-known={b.known ? undefined : 'no'}><Icon n={b.icon} z={14} />{b.lead && <span className={b.name ? 'branch-c' : 'branch-u'}>{b.lead}</span>}{b.name && <bdi>{shownName(b.name)}</bdi>}</span>
}
/// Asks the engine to look again where this task stands: when its chat opens, and when the window comes to the front. The answer
/// comes as a change of the task. An engine from before `git.look` says no, and then the title says "not known yet".
function useLook(t: Task | undefined) {
  const id = t?.id, on = !!t && t.works !== 'alone' && !t.deleted
  useEffect(() => {
    if (!id || !on) return
    const look = () => { if (!document.hidden) void ask({ cmd: 'git.look', args: { task: id } }).catch(() => {}) }
    look(); addEventListener('focus', look)
    return () => removeEventListener('focus', look)
  }, [id, on])
}

/// Which editor files open in: the one chosen in Settings, else the first one found.
const editorName = async () => {
  const all = await Promise.resolve(shell()?.editors?.() ?? []).catch(() => [] as [string, string][]), id = keep.get<string | null>('editor', null)
  return id === 'windows' ? null : (all.find((e) => e[0] === id) ?? all[0])?.[1] ?? null
}
const FEW = 8
/// The files this task changed, in your own editor, and its folder in Explorer. A whole folder isn't opened as a project: an editor
/// can run what stands in a folder an agent wrote (see `open_in_editor`). Without `button` it's only the menu, under the three dots.
const canEdit = (t: Task) => !!shell()?.openEditor && t.works !== 'alone' && world.projects.has(t.project)
function Editor({ t, button, first }: { t: Task; button?: boolean; first?: () => void }) {
  const [menu, setMenu] = useState<{ files: FileChange[]; name: string | null } | null>(null), going = useRef(false), can = canEdit(t), { on } = useCol()
  useLayoutEffect(() => { if (!on || !can) return; act.editor = open; return () => { act.editor = undefined } })
  if (!can) return null
  const fail = (or: string) => (e: Problem) => say(e?.text ?? or, { bad: true })
  // Opens once it knows what is in it, which is a moment: nothing in it jumps. A second press while it looks does nothing.
  function open() {
    if (menu) return setMenu(null)
    if (going.current) return
    going.current = true; first?.()
    void Promise.all([ask({ cmd: 'task.files', args: { task: t.id, from: null } }).then((a) => (a.is === 'files' ? a.files : []), () => []), editorName()])
      .then(([files, name]) => setMenu({ files: files.filter((f) => f.state !== 'removed' && !f.binary && !f.path.endsWith('/')), name })).finally(() => { going.current = false })
  }
  const files = menu?.files ?? [], items: MenuItem[] = [
    ...files.slice(0, FEW).map((f) => ({ t: <bdi className="mono">{shownName(base(f.path))}</bdi>, sub: f.path.includes('/') ? shownName(f.path.slice(0, f.path.length - base(f.path).length - 1)) : undefined, icon: fileIcon(f.path), do: () => void editAt(t.id, f.path, { changed: f.state !== 'added' }) })),
    ...(files.length > FEW ? [{ t: `All ${count(files.length, 'file')}`, sub: 'In Files, next to the chat', icon: 'file-code', do: () => openTab('files', false) } as const] : []),
    ...(files.length ? [null] : []),
    { t: `Show ${inFolders()}`, icon: 'folder', do: () => void shell()!.showFolder({ task: t.id }).catch(fail('Couldn’t open the folder')) },
  ]
  const list = menu && <Menu className="end editor-m" label="Open in editor" close={() => setMenu(null)} items={items}
      head={<div className="menu-h">{files.length ? `Changed files, in ${menu.name ?? 'your editor'}` : 'Nothing changed yet'}</div>}
      foot={files.length ? undefined : <p className="menu-f">Changed files show up here. Any other file opens from Files.</p>} />
  return button ? <span className="drop down"><B k="gho" icon="external-link" className="editor-b" lab={medium() ? 'Open in editor' : undefined} title={`Open in editor, ${keyOf('editor')}`} aria-haspopup="menu" aria-expanded={!!menu} data-opens={menu ? 'on' : undefined} onClick={open}>{medium() ? undefined : 'Open in editor'}</B>{list}</span> : list
}
