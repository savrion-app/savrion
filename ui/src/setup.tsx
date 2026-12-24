import './setup.css'
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { tell } from './ask'
import { B, Dialog, Mark } from './kit/kit'
import { Card } from './kit/more'
import { openSetup } from './setup-open'
import { fileWords, Script, SetupEditor, useSetup } from './setup-list'
import { shown, shownName } from './shown'
import { agentName, world } from './store'
import type { Id, SetupAsk, Task } from './types'
import { act, DUR, move, speak, useCol } from './ui'

export function SetupDialog({ project, close }: { project: Id; close: () => void }) {
  const name = world.projects.get(project)?.name ?? 'this project'
  return <Dialog label={`Getting copies of ${shownName(name)} ready`} close={close} className="own-set setup-d">
    <h2>Getting copies of {shownName(name)} ready</h2>
    <SetupEditor project={project} name={name} done={close} close={close} intro={<p>A task with its own copy begins with only what is in Git. This is what else it needs, so that the agent can run and test your project. Savrion read it from your files, and nothing runs until you allow it.</p>} />
  </Dialog>
}

/// The first task of a project waits for this answer. It stands where questions of an agent stand, with the same keys.
const GUARD = 600
export function SetupCard({ task, ask }: { task: Task; ask: SetupAsk }) {
  const p = world.projects.get(task.project), name = shownName(p?.name ?? 'this project'), s = useSetup(task.project), who = agentName(task.agent), { list, changed } = ask
  const [sent, setSent] = useState(false), lock = useRef(false), since = useRef(performance.now()), el = useRef<HTMLDivElement>(null), [pick, setPick] = useState(-1)
  const title = ask.pull !== null ? `This code is from ${ask.pull ? `pull request #${ask.pull} of ` : ''}someone else. Get it ready to run?` : changed.length ? `What ${name} runs in a new copy has changed. Run it?` : `May Savrion get this copy of ${name} ready to run?`
  // Only what is new has to be looked at again.
  const again = ask.pull === null && changed.length > 0
  const answers = [
    ...(ask.pull === null ? [{ id: 'run', t: 'Yes, for every new copy', s: 'You’re asked again when a script it runs changes.' }] : []),
    { id: 'once', t: 'Only for this task', s: ask.pull === null ? '' : 'Read the code first if you don’t know who wrote it.' },
    { id: 'skip', t: 'Start without it', s: '' },
  ]
  const give = async (id: string) => {
    if (lock.current || performance.now() - since.current < GUARD) return
    lock.current = true; setSent(true)
    const r = await tell({ cmd: 'task.answer', args: { task: task.id, question: ask.question, given: [{ answers: [id], text: null }] } })
    if (!r) { lock.current = false; setSent(false) }
  }
  useLayoutEffect(() => { move(el.current, [{ opacity: 0, transform: 'translateY(10px)' }, {}], DUR.base) }, [])
  const { on: here } = useCol()
  useLayoutEffect(() => { if (!here) return; act.answer = (i) => { const a = answers[i]; if (a) void give(a.id) }; return () => { act.answer = undefined } })
  useEffect(() => speak(title), [])
  const of = (f: string) => { const x = s?.files.find((y) => y.path === f); return x ? fileWords(x) : 'from your folder' }
  return <div ref={el} className={sent ? 'setup-q sent' : 'setup-q'}>
    <Card mark={<Mark s="ask" z={15} />} title={title} acts={<>
      {ask.pull === null && <><B k="gho" icon="pencil" onClick={() => openSetup(task.project)}>Change the list</B><span className="gap" /><B k="gho" onClick={() => void give('never')}>Never for this project</B></>}</>}>
      {again ? <p>{changed.length === 1 ? <><code>{shown(changed[0].command)}</code> now runs</> : 'These commands now run'} other code than when you said yes. Like before, {changed.length === 1 ? 'it runs' : 'they run'} in the task’s copy, with your rights.</p> : <dl className="setup-w">
        {list.steps.length > 0 && <><dt>Runs</dt><dd>{list.steps.map((c) => { const f = s?.found.find((x) => x.command === c); return <p key={c}><code>{shown(c)}</code>{f && <small>from {shownName(f.from)}</small>}</p> })}</dd></>}
        {list.files.length > 0 && <><dt>Copies</dt><dd>{list.files.map((f) => <p key={f}><code>{shownName(f)}</code><small>{of(f)}</small></p>)}</dd></>}
      </dl>}
      {changed.flatMap((c) => c.scripts).map((c) => <Script key={c.path} s={c} />)}
      {!again && <p>{list.files.length > 0 && <><b>{who} can read what is in {list.files.length === 1 ? shownName(list.files[0]) : 'these files'}</b>, also passwords and keys. They stay out of commits, merges and the chat. </>}{list.steps.length > 0 && <>{list.steps.length === 1 ? 'The command runs' : 'The commands run'} in the task’s copy, with your rights.</>}</p>}
      <div className="answers" role="group" aria-label={title}>{answers.map((a, i) => <button key={a.id} type="button" className={i === pick ? 'answer on' : 'answer'} onPointerEnter={() => setPick(i)} onPointerLeave={() => setPick(-1)} onFocus={() => setPick(i)} onClick={() => void give(a.id)}><span><b>{a.t}</b>{a.s && <small>{a.s}</small>}</span><kbd>Alt {i + 1}</kbd></button>)}</div>
    </Card>
  </div>
}
