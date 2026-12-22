import './setup.css'
import { useState } from 'react'
import { tell } from './ask'
import { B, cx, Icon, Mark, took } from './kit/kit'
import type { Ready, ReadyItem } from './rows'
import { Timer } from './row-tools'
import { openSetup } from './setup-open'
import { Linked } from './linked'
import { shown, shownName } from './shown'
import { agentName, ask, busy, type Chat, useTask } from './store'
import type { SetupEnd, SetupWhat } from './types'
import { ui } from './ui'

/// What a step did, in a few words.
const didWhat = (what: SetupWhat, title: string, state: 'run' | 'cut' | SetupEnd): string => {
  const names = title.split(', '), one = names.length === 1 ? shownName(names[0]) : `${names.length} files`
  const ok = state === 'done', run = state === 'run'
  switch (what) {
    case 'code': return 'Copied the code'
    case 'files': return run ? `Copying ${one}` : ok ? `Copied ${one}` : state === 'failed' ? (names.length === 1 ? `Couldn’t copy ${one}` : 'Couldn’t copy every file') : `Didn’t copy ${one}`
    case 'packages': return run ? 'Installing packages' : ok ? 'Installed packages' : state === 'failed' ? 'Couldn’t install the packages' : state === 'changed' ? 'Didn’t install the packages' : 'Stopped installing packages'
    case 'own': return run ? 'Running' : ok ? 'Ran' : state === 'failed' ? 'Failed' : state === 'changed' ? 'Didn’t run' : 'Stopped'
  }
}
const tookShort = (ms: number) => (ms < 950 ? '0s' : took(ms))

type OpenAt = (f: () => void) => void
/// Getting the copy of a task ready, step by step, in the chat right under your first message.
export function ReadyRow({ r, chat, openAt }: { r: Ready; chat: Chat; openAt: OpenAt }) {
  const task = useTask(chat.task), s = task?.setup, newest = chat.rows.list.findLast((x) => x.k === 'ready') === r, run = !!s?.running && newest
  const state = (x: ReadyItem) => (x.state === 'run' && !run ? 'cut' as const : x.state)
  const bad = r.items.filter((x) => x.state === 'failed' || x.state === 'changed' || state(x) === 'cut' || x.state === 'stopped')
  const left = newest && s ? [...s.list.files, ...s.list.steps].filter((x) => !s.done.includes(x)) : [], waits = !!s?.waits && newest
  const begun = chat.rows.list.at(-1) !== r || (!!s?.over && !run), first = !chat.rows.list.some((x) => x.k === 'foot' || x.k === 'work' || x.k === 'say')
  const open = chat.open.get(r.key) ?? (!begun || run || bad.length > 0 || ui.detail === 'all'), ms = r.items.reduce((n, x) => n + x.ms, 0), who = task ? agentName(task.agent) : ''
  const again = left.length > 0 && !run && !s?.ask && (s?.over || (task && !busy(task))), changed = r.items.some((x) => x.state === 'changed' && left.includes(x.title))
  const [wait, setWait] = useState(false), send = (cmd: 'task.setup.run' | 'task.setup.stop') => { if (wait) return; setWait(true); void tell(cmd === 'task.setup.run' ? { cmd, args: { task: task!.id } } : { cmd, args: { task: task!.id, step: null } }).finally(() => setWait(false)) }
  const t = run || (s?.ask && newest) ? 'Getting the task ready' : !bad.length ? 'Got the task ready' : 'Didn’t get all of it ready'
  return <div className={cx('ready', run && 'run')}>
    <button type="button" className="sum" aria-expanded={open} onClick={() => openAt(() => chat.open.set(r.key, !open))}><span><Icon n="chevron-right" z={14} className="tw" /><b>{t}</b></span><span className="ready-t">{run ? <Timer from={r.at} /> : tookShort(ms)}</span></button>
    {open && <div className="ready-l" role="list">
      {r.items.map((x) => <Line key={x.id} x={x} state={state(x)} task={chat.task} chat={chat} openAt={openAt} />)}
      {run && first && task && <div className="ready-i later" role="listitem"><div className="line"><i className="own-dot" /><span className="line-t" title={`${who} starts on your message`}>{who} starts on your message</span><span className="line-r">not started, nothing used yet</span></div></div>}
    </div>}
    {(again || waits) && task && <div className="ready-a">
      {waits ? <><p role="status">Tries again when {who} is done</p><B k="gho" off={wait} onClick={() => send('task.setup.stop')}>Don’t</B></>
        : <><p>{changed ? 'It waits for your yes, because a script it runs is new. The task goes on without it.' : `The task goes on without it, and ${who} knows.`}</p><B icon={changed ? 'play' : 'retry'} off={wait} onClick={() => send('task.setup.run')}>{changed ? 'Run it' : 'Try again'}</B><B k="gho" onClick={() => openSetup(task.project)}>Change the list</B></>}
    </div>}
  </div>
}
function Line({ x, state, task, chat, openAt }: { x: ReadyItem; state: ReadyItem['state'] | 'cut'; task: string; chat: Chat; openAt: OpenAt }) {
  const run = state === 'run', key = 'x' + x.id, has = !!x.output || x.title.length > 60, open = has && (chat.open.get(key) ?? (run || state === 'failed' || state === 'changed'))
  const [full, setFull] = useState<string | null>(null), [busy, setBusy] = useState(false), [stopping, setStopping] = useState(false)
  const files = x.what === 'files', names = x.title.split(', ')
  const note = x.what === 'code' ? (x.title ? <>from <code>{shownName(x.title)}</code></> : 'with your changes') : files ? <>{names.length > 1 && <code>{names.map(shownName).join(', ')}</code>} {x.note}</>
    : x.what === 'packages' && x.note ? <>{shown(x.note)} {state !== 'done' && <code>{shown(x.title)}</code>}</> : <code>{shown(x.title)}</code>
  const right = run ? <Timer from={x.from} /> : state === 'changed' ? 'changed since your yes' : state === 'stopped' ? 'you stopped it' : state === 'cut' ? 'cut off here' : tookShort(x.ms)
  const all = async () => { setBusy(true); const r = await ask({ cmd: 'chat.output', args: { chat: chat.id, full: x.full! } }).catch(() => null); setBusy(false); if (r?.is === 'text') openAt(() => setFull(r.text)) }
  const stop = () => { if (stopping) return; setStopping(true); void tell({ cmd: 'task.setup.stop', args: { task, step: x.id } }).then((r) => { if (!r) setStopping(false) }) }
  return <div className={cx('ready-i', run && 'run')} role="listitem">
    <div className="ready-r"><button type="button" className="line" aria-expanded={has ? open : undefined} aria-disabled={!has || undefined} title={shown(x.title)} onClick={() => { if (has) openAt(() => chat.open.set(key, !open)) }}>
      <Mark s={run ? 'work' : state === 'done' ? 'ready' : state === 'failed' ? 'fail' : state === 'changed' ? 'ask' : 'pause'} /><span className="line-t"><b>{didWhat(x.what, x.title, state)}</b><small>{note}</small></span><span className="line-r">{right}</span></button>
      {run && !files && <B k="gho" h={24} off={stopping} title="Only this step. The task goes on" onClick={stop}>Stop</B>}</div>
    {open && <div className={cx('out', run && 'live')}>{x.title.length > 60 && !files && <div className="out-c"><i>$ </i>{shown(x.title)}</div>}{(full ?? x.output) && <pre><Linked text={shown(full ?? x.output)} />{run && <i className="cursor" />}</pre>}
      {x.full && !full && <button type="button" className="more" disabled={busy} onClick={() => void all()}>Show all of it</button>}</div>}
  </div>
}
