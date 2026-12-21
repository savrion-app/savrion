import { useEffect, useState } from 'react'
import { tell } from './ask'
import { choseMode, firstMode } from './first'
import { B, count, Icon } from './kit/kit'
import { icons, modes } from './mode'
import { modeWords } from './modemenu'
import { Block, Line, More, roam, Switch } from './setkit'
import { shown, shownName } from './shown'
import { allowed, sAllowed, settingName, useSignal, useWorld } from './store'
import type { AllowRule, Id } from './types'
import { go, say } from './ui'
import './permissions.css'

/// Settings, Permissions: what new tasks begin with, and everything that runs without a question because you said so once.

const day = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'long' }), time = new Intl.DateTimeFormat('en-GB', { hour: '2-digit', minute: '2-digit' })
/// "today at 14:16", "yesterday at 09:02", "12 December".
export function when(at: string, now = new Date()) {
  const d = new Date(at), far = Math.round((new Date(now).setHours(0, 0, 0, 0) - new Date(at).setHours(0, 0, 0, 0)) / 86_400_000)
  return far <= 0 ? `today at ${time.format(d)}` : far === 1 ? `yesterday at ${time.format(d)}` : day.format(d)
}
const kinds = { edits: 'All edits', search: 'Searching the web', page: 'Using the page in the browser tab', site: '', command: '' }
const name = (r: AllowRule) => kinds[r.kind] || shown(r.text)
const sub = (r: AllowRule) => [r.kind === 'edits' ? 'Only where the task works, and not files that run by themselves later.' : r.kind === 'site' ? 'Every page of this site.' : r.kind === 'page' ? 'Opens addresses of this computer and html files of the project, reads, clicks and types there.' : shown(r.line ?? '')].filter(Boolean).join(' ')

async function remove(r: AllowRule) {
  if (await tell({ cmd: 'allow.remove', args: { rule: r.id } })) say(r.kind === 'command' ? 'Agents ask before this command again' : 'Agents ask about this again', { undo: () => void tell({ cmd: 'allow.bring_back', args: { rule: r.id } }) })
}
const Rule = ({ r }: { r: AllowRule }) => (
  <div className="allow" data-kind={r.kind}>
    <span>{r.kind === 'command' || r.kind === 'site' ? <code title={name(r)}>{name(r)}</code> : <b>{name(r)}</b>}{sub(r) && <small>{sub(r)}</small>}</span>
    <small className="allow-u" title={r.used ? `${count(r.uses, 'time')} in all. Allowed ${when(r.made)}` : `Allowed ${when(r.made)}`}>{r.used ? `used ${when(r.used)}` : 'not used yet'}</small>
    <B k="gho" h={26} icon="x" onClick={() => void remove(r)} lab={`Remove ${name(r)}`} />
  </div>
)

/// Full access goes on without you. Someone who wants to answer everything can turn that off.
function Waits() {
  const [waits, setWaits] = useState<boolean | null>(null)
  useEffect(() => { void tell({ cmd: 'away.read', args: {} }).then((r) => { if (r?.is === 'away') setWaits(r.waits) }) }, [])
  if (waits === null) return null
  const set = (on: boolean) => { setWaits(!on); void tell({ cmd: 'away.set', args: { waits: !on } }).then((r) => { if (!r) setWaits(on) }) }
  return <Block t="If you don’t answer"><Line r={{ t: 'Go on when you’re away', note: 'In Full access a question waits a minute. Then the agent decides, and says what it chose', ui: <Switch label="Go on when you’re away" on={!waits} set={set} /> }} /></Block>
}

export function Allowed() {
  useSignal(sAllowed)
  const w = useWorld(), [mode, setMode] = useState(firstMode), all = allowed.list
  const groups = new Map<string, { project: Id; task: Id | null; rules: AllowRule[] }>()
  // The ones of a whole project first, then each task by itself. The newest use on top.
  for (const r of [...all].sort((a, b) => Number(!!a.task) - Number(!!b.task) || (b.used ?? b.made).localeCompare(a.used ?? a.made))) {
    const key = `${r.project} ${r.task ?? ''}`
    if (!groups.has(key)) groups.set(key, { project: r.project, task: r.task, rules: [] })
    groups.get(key)!.rules.push(r)
  }
  return <div className="set-in permissions">
    <Block t="New tasks start on">
      <div className="seg big" role="radiogroup" title="A project can have its own, on its page. You can change it at each task" aria-label="How much an agent may decide" aria-describedby="permission-explainer" onKeyDown={roam}>
        {[...modes].reverse().map((m) => <button key={m} type="button" role="radio" aria-checked={m === mode} tabIndex={m === mode ? 0 : -1} onClick={() => { choseMode(m); setMode(m) }}>
          <Icon n={icons[m]} z={14} />{settingName[m]}
        </button>)}
      </div>
      <p id="permission-explainer" aria-live="polite" aria-atomic="true">
        {mode === 'on_its_own' ? <>
          <Icon n="triangle-alert" z={14} />
          <span><strong>{modeWords[mode]}</strong> The agent can read private files, delete work outside this project or send data online. Undo can’t reverse every action.</span>
        </> : modeWords[mode]}
      </p>
    </Block>
    <Block t="Runs without asking">
      {!all.length && <div className="none-s"><b>Nothing yet</b><p>Allow once has an arrow: from there a step can run from now on, in that task or the whole project.</p></div>}
      {[...groups.values()].map((g) => {
        const t = g.task ? w.tasks.get(g.task) : null, p = shownName(w.projects.get(g.project)?.name ?? 'A project')
        return <section key={`${g.project} ${g.task}`} className="allow-g" aria-label={t ? t.title : p}>
          <h3>{g.task ? <><span>Only in {t && !t.deleted ? <button type="button" className="a" onClick={() => go({ at: 'chat', task: t.id })}>{shownName(t.title)}</button> : <b>{shownName(t?.title ?? 'a deleted task')}</b>}</span><small>{p}</small></> : <span>Every task of <b>{p}</b></span>}</h3>
          {g.rules.map((r) => <Rule key={r.id} r={r} />)}</section>
      })}
      <More t="How this list works">
        {all.length > 0 && <p>Only exactly these. A command asks again when the file that says what it does has changed, such as package.json.</p>}
        <p>Only you can add one, with the answer to a question. An agent can’t write in this list or ask for a place in it. Deleting a project, pushing, installing something new and commands that Savrion can’t fully read ask each time, except with Full access.</p>
      </More>
    </Block>
    <Waits />
  </div>
}
