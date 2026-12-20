import { Suspense, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { tell } from './ask'
import { ColActs, dragChat, OwnMenu, TitleBar } from './frame'
import { AgentLogo, B, base, count, fileIcon, Icon, Menu, type MenuItem } from './kit/kit'
import { ask, chatOf, keep, mine, sAny, shell, Signal, useSignal, useTask, useWorld, world } from './store'
import { shownName } from './shown'
import { renames } from './tasks'
import { taskItems } from './task-menu'
import { keyOf, useSettings } from './theme'
import type { FileChange, Problem, Task } from './types'
import { act, medium, nextTask, openTab, say, togglePanel, useCol, useLayer, useUi, view, waitingTasks } from './ui'
import { Place } from './where'
import { editAt } from './goto'

export function TaskTitle({ id }: { id: string }) {
  useWorld()
  const t = useTask(id), u = useUi(), mirrored = useSettings().sidebar === 'right'; useSignal(sAny)
  const [edit, setEdit] = useState(() => renames.id === id), [menu, setMenu] = useState<false | 'window' | 'task'>(false), { on, many } = useCol()
  useLayoutEffect(() => { if (!on) return; act.rename = () => setEdit(true); return () => { act.rename = undefined } }, [on])
  useEffect(() => { renames.id = null }, [])
  if (!t) return <TitleBar />
  const others = waitingTasks().some((x) => x.id !== id), inChat = view().at === 'chat'
  return <>
    <TitleBar right={<>
      {inChat && !many && <Editor t={t} />}
      {others && !many && <B k="gho" icon="arrow-down" className="next" lab={`Next that needs you, ${keyOf('next')}`} keys={keyOf('next')} onClick={nextTask}><span>Next that needs you</span></B>}
      {inChat && <B k="gho" icon={mirrored ? 'panel-left' : 'panel-right'} lab={`${u.panel ? 'Hide' : 'Show'} the changes, ${keyOf('panel')}`} data-shot="panel" onClick={togglePanel} />}
      <span className="drop down"><B k="gho" icon="ellipsis" lab="More for this task" aria-haspopup="menu" aria-expanded={!!menu} data-opens={menu ? 'on' : undefined} onClick={() => setMenu(menu ? false : mine ? 'window' : 'task')} />{menu === 'window' && <Suspense fallback={null}><OwnMenu close={() => setMenu(false)} more={() => setMenu('task')} /></Suspense>}{menu === 'task' && <Menu className="end" label="This task" close={() => setMenu(false)} items={taskItems([t])} />}</span>{many && <Suspense fallback={null}><ColActs id={id} /></Suspense>}</>}>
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
function Rename({ t, done }: { t: Task; done: () => void }) {
  const el = useRef<HTMLInputElement>(null), over = useRef(false)
  useLayer(done)
  useLayoutEffect(() => { el.current!.select() }, [])
  const save = () => { if (over.current) return; over.current = true; const v = el.current!.value.trim(); if (v && v !== t.title) void tell({ cmd: 'task.set', args: { task: t.id, title: v, setting: null, model: null, effort: null } }); done(); act.focus?.() }
  return <input ref={el} className="rename" dir="auto" aria-label="Name of the task" defaultValue={t.title} autoFocus onBlur={save} onKeyDown={(e) => { if (e.key === 'Enter') save() }} />
}

/// Next to the place: the branch, only where it is known. Pushed to GitHub, the branch of your folder at its last commit, or
/// for a copy the branch it comes from and goes back into. The engine doesn't say yet which branch is open in your folder now.
export function branchOf(t: Task): { name: string; copy?: boolean; title: string } | null {
  const g = t.github, p = world.projects.get(t.project)
  if (g?.branch && !g.merged) return { name: g.branch, title: `Its branch on GitHub, in ${g.branch_repo ?? g.repo}` }
  if (t.works === 'folder') {
    const c = chatOf(t).events.findLast((e) => e.type === 'commit.done')
    return c?.type === 'commit.done' ? { name: c.data.branch, title: 'Your folder was on this branch at the last commit' } : null
  }
  return t.works === 'copy' && p?.base ? { name: p.base, copy: true, title: `Works in its own copy of ${p.base}. Merging brings it back there` } : null
}
const still = new Signal()
function Branch({ t }: { t: Task }) {
  // Only a task in your own folder reads its chat for this, and only again when events came.
  const chat = chatOf(t), ev = chat.events; useSignal(t.works === 'folder' ? chat.signal : still)
  const b = useMemo(() => branchOf(t), [t, ev, ev.length])
  return b && <span className="branch" title={shownName(b.title)} data-branch={b.name}><Icon n={b.copy ? 'layers' : 'git-branch'} z={12} />{b.copy && <span className="branch-c">copy of</span>}<bdi>{shownName(b.name)}</bdi></span>
}

/// Which editor files open in: the one chosen in Settings, else the first one found.
const editorName = async () => {
  const all = await Promise.resolve(shell()?.editors?.() ?? []).catch(() => [] as [string, string][]), id = keep.get<string | null>('editor', null)
  return id === 'windows' ? null : (all.find((e) => e[0] === id) ?? all[0])?.[1] ?? null
}
const FEW = 8
/// The files this task changed, in your own editor, and its folder in Explorer. A whole folder isn't opened as a project: an editor
/// can run what stands in a folder an agent wrote (see `open_in_editor`).
function Editor({ t }: { t: Task }) {
  const [menu, setMenu] = useState<{ files: FileChange[]; name: string | null } | null>(null), going = useRef(false)
  if (!shell()?.openEditor || t.works === 'alone' || !world.projects.has(t.project)) return null
  const fail = (or: string) => (e: Problem) => say(e?.text ?? or)
  // Opens once it knows what is in it, which is a moment: nothing in it jumps. A second press while it looks does nothing.
  const open = () => {
    if (menu) return setMenu(null)
    if (going.current) return
    going.current = true
    void Promise.all([ask({ cmd: 'task.files', args: { task: t.id, from: null } }).then((a) => (a.is === 'files' ? a.files : []), () => []), editorName()])
      .then(([files, name]) => setMenu({ files: files.filter((f) => f.state !== 'removed' && !f.binary && !f.path.endsWith('/')), name })).finally(() => { going.current = false })
  }
  const files = menu?.files ?? [], items: MenuItem[] = [
    ...files.slice(0, FEW).map((f) => ({ t: <bdi className="mono">{shownName(base(f.path))}</bdi>, sub: f.path.includes('/') ? shownName(f.path.slice(0, f.path.length - base(f.path).length - 1)) : undefined, icon: fileIcon(f.path), do: () => void editAt(t.id, f.path, { changed: f.state !== 'added' }) })),
    ...(files.length > FEW ? [{ t: `All ${count(files.length, 'file')}`, sub: 'In Files, next to the chat', icon: 'file-code', do: () => openTab('files', false) } as const] : []),
    ...(files.length ? [null] : []),
    { t: 'Show in Explorer', icon: 'folder', do: () => void shell()!.showFolder({ task: t.id }).catch(fail('Couldn’t open the folder')) },
  ]
  return <span className="drop down"><B k="gho" icon="external-link" className="editor-b" lab={medium() ? 'Open in editor' : undefined} aria-haspopup="menu" aria-expanded={!!menu} data-opens={menu ? 'on' : undefined} onClick={open}>{medium() ? undefined : 'Open in editor'}</B>
    {menu && <Menu className="end editor-m" label="Open in editor" close={() => setMenu(null)} items={items}
      head={<div className="menu-h">{files.length ? `Changed files, in ${menu.name ?? 'your editor'}` : 'Nothing changed yet'}</div>}
      foot={files.length ? undefined : <p className="menu-f">Changed files show up here. Any other file opens from Files.</p>} />}</span>
}
