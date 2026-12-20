import { Suspense, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { tell } from './ask'
import { ColActs, dragChat, OwnMenu, TitleBar } from './frame'
import { AgentLogo, B, Menu } from './kit/kit'
import { mine, sAny, useSignal, useTask, useWorld } from './store'
import { renames } from './tasks'
import { taskItems } from './task-menu'
import { keyOf, useSettings } from './theme'
import type { Task } from './types'
import { act, nextTask, togglePanel, useCol, useLayer, useUi, view, waitingTasks } from './ui'
import { Place } from './where'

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
      {others && !many && <B k="gho" icon="arrow-down" className="next" lab={`Next that needs you, ${keyOf('next')}`} keys={keyOf('next')} onClick={nextTask}><span>Next that needs you</span></B>}
      {inChat && <B k="gho" icon={mirrored ? 'panel-left' : 'panel-right'} lab={`${u.panel ? 'Hide' : 'Show'} the changes, ${keyOf('panel')}`} onClick={togglePanel} />}
      <span className="drop down"><B k="gho" icon="ellipsis" lab="More for this task" aria-haspopup="menu" aria-expanded={!!menu} data-opens={menu ? 'on' : undefined} onClick={() => setMenu(menu ? false : mine ? 'window' : 'task')} />{menu === 'window' && <Suspense fallback={null}><OwnMenu close={() => setMenu(false)} more={() => setMenu('task')} /></Suspense>}{menu === 'task' && <Menu className="end" label="This task" close={() => setMenu(false)} items={taskItems([t])} />}</span>{many && <Suspense fallback={null}><ColActs id={id} /></Suspense>}</>}>
      <AgentLogo a={t.agent} z={15} />
      {edit ? <Rename t={t} done={() => setEdit(false)} /> : <h1 title={t.title} dir="auto" data-tauri-drag-region={many ? undefined : true} onPointerDown={many ? (e) => dragChat(e, id) : undefined} onMouseDown={(e) => {
        // The second press would also maximise the window, because the title bar drags and does that too. So it stops here.
        if (e.button === 0 && e.detail === 2) { e.preventDefault(); e.stopPropagation(); setEdit(true) }
      }}>{t.title}</h1>}
      <Place task={t} />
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
