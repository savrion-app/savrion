import { type ReactNode, useMemo } from 'react'
import { partOf } from './ask'
import { planOf } from './ask-more'
import { B, count, Icon } from './kit/kit'
import { base } from './kit/more'
import type { IconName } from './kit/icons'
import { isTerm, stepsOf, wished } from './plain'
import { shown, shownName } from './shown'
import { runs } from './shown-more'
import { changes, whereOf } from './wants'
import { agentName, modelLabel, settingName } from './store'
import { spotName } from './spots'
import type { Question, Step, Task } from './types'
import { useLayer } from './ui'
import { direct, landsIn } from './works'
import { shortcutLabel } from './command'

/// What an agent wants to do, in plain words: what it does, what it can reach, and what happens when you say no.
/// The change itself is on the card already, so it isn't here again.
export default function Details(p: { task: Task; q: Question; close: () => void }) { return stepsOf(p.q).length > 1 ? <FilesDetails {...p} /> : p.q.step ? <StepDetails {...p} /> : <AskDetails {...p} /> }
const Head = ({ t, close }: { t: string; close: () => void }) => <header className="sheet-h"><h2>{t}</h2><span className="gap" /><small className="esc">Esc</small><B k="gho" h={26} icon="x" lab="Close, Esc" onClick={close} /></header>
type Row = [IconName, string, ReactNode]
const rowList = (rows: Row[]) => <dl>{rows.map(([i, a, b], n) => <div key={n}><dt><Icon n={i} z={14} />{a}</dt><dd>{b}</dd></div>)}</dl>
/// A choice or a plan: what each answer does, and where the words come from.
function AskDetails({ task, q, close }: { task: Task; q: Question; close: () => void }) {
  useLayer(close)
  const who = agentName(task.agent), p = q.parts[partOf(q)], plan = q.kind === 'plan' ? planOf(p.line ?? '') : null
  const files = plan ? (q.plan?.will_change.length ? q.plan.will_change : [...new Set(plan.steps.flatMap((x) => (x.file ? [x.file] : [])))]) : []
  return <>
    <Head t={plan ? `What ${who} plans to do` : `What ${who} asks`} close={close} />
    <div className="sheet-b scroll det" tabIndex={-1}>
      {plan ? <><h3>The plan</h3>{rowList([['list-checks', 'Steps', count(plan.steps.length, 'step')], ...(files.length ? [['file-diff', 'Files', <code key="f">{files.map(shown).join(', ')}</code>] as Row] : []), ['folder', 'Where', `In ${landsIn(task)}`]])}
        <h3>If you start</h3><p>{who} works through the steps and asks again before anything outside {direct(task) ? 'the folder' : 'the task’s copy'}.</p>
        <h3>Not yet</h3><p>The plan waits here, and nothing changes. You go on with the next task that needs you.</p></>
        : <><h3>The answers</h3>{rowList(p.answers.map((a, i): Row => ['circle-dot', shortcutLabel(`Alt ${i + 1}`), <><b>{shown(a.label)}</b>{` ${[a.main && `${who} suggests this`, a.line && shown(a.line)].filter(Boolean).join('. ')}`}</>]))}
          {p.free && <><h3>Your own answer</h3><p>Type it in the box below. {who} reads it as your answer.</p></>}</>}
      <h3>Who says this</h3><p>The {plan ? 'plan comes' : 'question and its answers come'} from {who}, word for word.</p>
      <p className="det-by">Asked by {who}, {modelLabel(task.agent, task.model, task.effort)}, in {settingName[task.setting]}</p>
    </div>
  </>
}
/// What one file of an edit becomes, in words.
const becomes = (s: Step) => {
  const all = s.diff ? changes(s.diff, s.file ?? s.title) : [], n = (sign: string) => all.filter((c) => c.sign === sign).length, added = n('+'), removed = n('-')
  if (s.diff && /^--- \/dev\/null$/m.test(s.diff)) return ['New file', count(added, 'line')]
  return ['Changes', all.length ? [added && `adds ${count(added, 'line')}`, removed && `takes away ${count(removed, 'line')}`].filter(Boolean).join(', ') || 'only moves lines' : 'Savrion can’t show what changes in it']
}
function FilesDetails({ task, q, close }: { task: Task; q: Question; close: () => void }) {
  const all = stepsOf(q), who = agentName(task.agent), far = all.filter((s) => whereOf(s)), why = [...new Set(all.flatMap((s) => (s.why ? [s.why] : [])))]
  useLayer(close)
  const does = all.flatMap((s): Row[] => [['file-diff', becomes(s)[0], <>{shownName(s.file ?? s.title)}<small>{becomes(s)[1]}</small></>], ...s.more.map((m): Row => ['zap', 'Also', shownName(m)])])
  return <>
    <Head t={`What ${who} wants to change`} close={close} />
    <div className="sheet-b scroll det" tabIndex={-1}>
      <h3>{count(all.length, 'file')} in one edit</h3>{rowList(does)}
      {why.map((w) => <p key={w} className="det-why"><i>{who} says</i>{w}</p>)}
      <h3>What it can reach</h3>{rowList([...far.map((s): Row => ['folder', whereOf(s)!, <code key="f">{shown(s.file ?? s.title)}</code>]), ...(far.length < all.length ? [['folder', 'Files', `${far.length ? 'The other files are' : 'Only these files,'} in ${landsIn(task)}`] as Row] : [])])}
      <h3>If you decline</h3><p>None of these files change. {who} hears that you said no, and can try another way or ask you something else.</p>
      <h3>Who says this</h3><p>The files come from {who}. Where they are, Savrion checked itself.</p>
      <p className="det-by">Asked by {who}, {modelLabel(task.agent, task.model, task.effort)}, in {settingName[task.setting]}</p>
    </div>
  </>
}
function StepDetails({ task, q, close }: { task: Task; q: Question; close: () => void }) {
  const s = q.step!, term = isTerm(s), who = agentName(task.agent), file = s.file, name = file ? shownName(base(file)) : '', where = whereOf(s)
  const all = useMemo(() => (s.diff ? changes(s.diff, file ?? s.title) : []), [s.diff]), added = all.filter((c) => c.sign === '+').length, removed = all.filter((c) => c.sign === '-').length
  const fresh = !!s.diff && /^--- \/dev\/null$/m.test(s.diff)
  useLayer(close)
  const verb = { command: 'run', edit: 'change', web: 'open', read: 'read', tool: 'use', plan: 'do', picture: 'look at', page: term ? 'read' : 'do in the browser tab', make: 'make' }[s.kind]
  const host = s.kind === 'web' ? (() => { try { return new URL(s.title).host } catch { return '' } })() : ''
  const does: Row[] = [
    s.kind === 'command' ? ['square-terminal', 'Runs', <code key="c">{runs(shown(s.title))}</code>]
      : s.kind === 'edit' ? ['file-diff', fresh ? 'Makes' : 'Changes', fresh ? `A new file, ${name}, with ${count(added, 'line')}` : all.length ? `${name}: ${[added && `adds ${count(added, 'line')}`, removed && `takes away ${count(removed, 'line')}`].filter(Boolean).join(', ') || 'only moves lines'}` : name]
      : s.kind === 'web' ? ['globe', 'Opens', <code key="c">{shown(s.title)}</code>]
      : s.kind === 'read' ? ['eye', 'Reads', name || shown(s.title)]
      : term ? ['square-terminal', 'Reads', 'The last lines of the terminals that you opened in this chat']
      : s.kind === 'page' ? ['globe', 'Does', shown(wished(s))]
      : s.kind === 'make' ? ['image', 'Does', shown(wished(s))]
      : ['component', 'Uses', shown(s.title)],
    ...s.more.map((m): Row => ['zap', 'Also', shownName(m)]),
  ]
  const reach: Row[] = term ? [['eye', 'Sees', `${who} and its company see those lines, with what you typed there. They come in the chat too, so you can read what it got.`], ['shield-check', 'Not', 'Savrion takes out the values of the .env files of your project. It can miss other keys and passwords. It can’t type in your terminal with this.']]
    : s.kind === 'page' ? [['monitor', 'Where', 'Only the page in the browser tab of this task, with addresses of this computer and html files of the project.'], ['shield-check', 'Not', 'It can’t read cookies or passwords, and what a page asks you, such as the camera or a download, stays for you to answer.']]
    : s.kind === 'make' ? [['globe', 'Internet', 'Your words go to this service, and also the picture when one is changed.'], ['folder', 'Files', 'The result is saved with this chat.']]
    : file !== null && file !== undefined
    ? [['folder', 'Files', where ? <>{`Your real file, outside the project: `}<code>{shown(file)}</code>{direct(task) ? '.' : '. Not a copy.'}</> : `Only ${name}, in ${landsIn(task)}`]]
    : (s.kind === 'edit' || s.kind === 'read') && task.spot ? [['monitor', 'Files', `On ${spotName(task.spot)}. Savrion can’t undo it there.`]]
    : s.kind === 'edit' || s.kind === 'read' ? [['folder', 'Files', 'Savrion can’t tell where this file really is, for example a network path. So it asks.']]
    : s.kind === 'web' ? [['globe', 'Internet', host ? `This address on ${host}` : 'This address']]
    : task.spot ? [['monitor', 'Runs on', spotName(task.spot)], ['folder', 'Starts in', shownName(task.spot.folder)], ['shield-check', 'Reach', 'It runs with your rights on that computer, so it can reach all your files there and the internet.']]
    : [['folder', 'Starts in', direct(task) ? task.folder ?? 'The folder of this chat' : 'The task’s own copy of the project'], ['shield-check', 'Reach', q.parts[0]?.line?.split('\n')[0] ?? 'Savrion can’t see ahead what a command touches.']]
  if (file && s.kind !== 'page' && !where && q.parts[0]?.line && s.kind !== 'edit') reach.push(['shield-check', 'Good to know', q.parts[0].line])
  const no = { command: 'The command doesn’t run.', edit: `${name || 'The file'} stays as it is.`, web: 'The page isn’t opened.', read: `${who} doesn’t read it.`, tool: 'The tool isn’t used.', make: 'Nothing is made, and it costs nothing.', plan: 'Nothing happens.', picture: 'Nothing happens.', page: term ? `${who} doesn’t see your terminal.` : 'The page stays as it is.' }[s.kind]
  const list = rowList, mid = q.parts[0]?.answers.slice(1, -1) ?? [], said = q.parts[0]?.line?.split('\n').slice(1) ?? []
  // Whether it can also be allowed for later, and what that covers. Savrion says this, never the agent.
  const later = (mid.length > 0 || said.length > 0) && <>{said.map((l) => <p key={l}>{shown(l)}</p>)}{mid.length > 0 && rowList(mid.map((a): Row => ['shield-check', shownName(a.label), a.line]))}{mid.length > 0 && s.kind === 'command' && <p>It asks again when a file that says what it does has changed, such as package.json. You find it in Settings, Permissions, and can remove it there.</p>}</>
  return <>
    <Head t={`What ${who} wants to ${verb}`} close={close} />
    <div className="sheet-b scroll det" tabIndex={-1}>
      <h3>What it does</h3>{list(does)}
      {s.why && <p className="det-why"><i>{who} says</i>{s.why}</p>}
      <h3>What it can reach</h3>{list(reach)}
      {later && <><h3>From now on</h3>{later}</>}
      <h3>If you decline</h3><p>{no} {who} hears that you said no, and can try another way or ask you something else.</p>
      <h3>Who says this</h3><p>{s.kind === 'command' ? `The command is exactly what ${who} would run` : term ? `${who} asks for this. What it reads and what is taken out, Savrion does itself` : s.kind === 'page' ? `What it would do comes from ${who}` : `The ${s.kind === 'web' ? 'address' : s.kind === 'tool' ? 'tool and what goes in it come' : 'file comes'}${s.kind === 'web' ? ' comes' : ''} from ${who}`}{s.why ? ', and so does the reason' : ''}. {file !== null && s.kind !== 'page' ? 'Where the file is, Savrion checked itself.' : ''}{s.more.length ? ' “Also” is in Savrion’s own words.' : ''}</p>
      <p className="det-by">Asked by {who}, {modelLabel(task.agent, task.model, task.effort)}, in {settingName[task.setting]}</p>
    </div>
  </>
}
