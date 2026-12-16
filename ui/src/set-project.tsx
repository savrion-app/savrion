import { useState } from 'react'
import { accountName, accountOf, eachAccount } from './accounts'
import { tell } from './ask'
import { useChecks } from './checks'
import { openChecks } from './checks-open'
import { inShort, useSetup } from './setup-list'
import { openSetup } from './setup-open'
import { B, count, Icon, Menu } from './kit/kit'
import { modes } from './mode'
import { shownName } from './shown'
import { countsIn, useRules } from './setdata'
import { Pic } from './colour'
import { Block, Line } from './setkit'
import { own, type Own } from './starts'
import { agentName, agentPrefs, ask, modelOf, settingName, shell, useSignal, useWorld, world } from './store'
import type { AgentInfo, Id, Problem } from './types'
import { say } from './ui'

/// Settings of one project. What isn't set here is the same as everywhere.

type MenuList = Parameters<typeof Menu>[0]['items']
function Choice({ label, value, same, items }: { label: string; value: string; same: () => void; items: MenuList }) {
  const [on, setOn] = useState(false), mine = value !== ''
  return <div className="own-c">{mine && <B k="gho" icon="undo-2" aria-label={`${label}: back to general`} onClick={same}>Back to general</B>}
    <span className="drop down"><B k="gho" aria-label={`${label}, ${value || 'same as your last task'}`} aria-haspopup="menu" aria-expanded={on} data-opens={on ? 'on' : undefined} className={mine ? 'mine' : undefined} after={<Icon n="chevron-down" z={12} className="dim" />} onClick={() => setOn(!on)}>{value || 'Same as your last task'}</B>
      {on && <Menu className="end" label={label} close={() => setOn(false)} items={[{ t: 'Same as your last task', radio: true, on: !mine, do: same }, null, ...items]} />}</span></div>
}
function Account({ a, project }: { a: AgentInfo; project: Id }) {
  const [on, setOn] = useState(false), cur = accountOf(a.kind, project), name = accountName(a.kind, cur)
  return <div className="own-c"><span className="drop down"><B k="gho" aria-label={`Account for ${agentName(a.kind)}, ${name}`} aria-haspopup="menu" aria-expanded={on} data-opens={on ? 'on' : undefined} className={cur ? 'mine' : undefined} after={<Icon n="chevron-down" z={12} className="dim" />} onClick={() => setOn(!on)}>{name}</B>
    {on && <Menu className="end" label={`Account for ${agentName(a.kind)}`} close={() => setOn(false)} items={eachAccount(a).map((x) => ({ t: accountName(a.kind, x.account), radio: true, on: (x.account ?? '') === cur, do: () => void tell({ cmd: 'account.use', args: { project, agent: a.kind, account: x.account ?? '' } }) }))} />}</span></div>
}
export function Project({ id, rules, leave }: { id: Id; rules: () => void; leave: () => void }) {
  const w = useWorld(), p = w.projects.get(id), all = useRules(), checks = useChecks(id), setup = useSetup(id)?.saved; useSignal(own.s)
  if (!p) return <div className="set-in"><div className="none-s"><b>This project isn’t in the list anymore</b><p>Its folder is still where it was. Open it again to bring it and its tasks back.</p><B onClick={leave}>All settings</B></div></div>
  const o = own.of(id), put = (c: Own) => own.set(id, { ...o, ...c }), less = (...k: (keyof Own)[]) => { const n = { ...o }; for (const x of k) delete n[x]; own.set(id, n) }
  const n = all?.filter((r) => countsIn(r, id)).length, cmds = checks?.saved?.checks ?? [], m = o.agent && (modelOf(o.agent, o.model ?? null) ?? modelOf(o.agent, null))
  const there = w.agents.filter((a) => a.version !== null && !agentPrefs.off.includes(a.kind))
  const remove = async () => {
    const tasks = [...world.tasks.values()].filter((t) => t.project === id && !t.deleted).length
    try { await ask({ cmd: 'project.remove', args: { project: id } }) } catch (e) { return say((e as Problem).text) }
    leave()
    say(`${p.name} is off the list${tasks ? `, with ${count(tasks, 'task')}` : ''}. The folder stays`, { undo: () => void ask({ cmd: 'project.add', args: { folder: p.folder } }).catch((e: Problem) => say(e.text)) })
  }
  return <div className="set-in">
    <div className="pro-h"><Pic n="folder" z={36} /><div><h2 title={p.name}>{shownName(p.name)}</h2><code title={p.folder}>{shownName(p.folder)}</code></div><B k="gho" onClick={() => void shell()?.showFolder({ project: id }).catch((e: Problem) => say(e?.text ?? 'Couldn’t open the folder'))}>Open folder</B><B k="gho" onClick={() => void import('./computer').then((m) => m.findFolder(p))}>Find the folder</B></div>
    <Block t="Every task">
      <Line r={{ t: 'Starts from and merges into', icon: 'branch', ui: <span className="val">{p.base ? <code>{shownName(p.base)}</code> : 'The folder as it is at that moment'}</span> }} />
      <Line r={{ t: 'Getting copies ready', note: 'what a task with its own copy needs first', icon: 'package', ui: <div className="cmds">{setup && <code title={[...setup.steps, ...setup.files].map(shownName).join('\n')}>{inShort(setup)}</code>}<B k={setup ? 'gho' : 'def'} onClick={() => openSetup(id)}>{setup ? 'Change' : 'Set up'}</B></div> }} />
      <Line r={{ t: 'Checks before merging', note: 'you can still merge without them', icon: 'checks', ui: <div className="cmds">{cmds.map((c, i) => <code key={i} title={c.command}>{shownName(c.command)}</code>)}<B k={cmds.length ? 'gho' : 'def'} onClick={() => openChecks(id)}>{cmds.length ? 'Change' : 'Set up'}</B></div> }} />
    </Block>
    <Block t="New tasks" note="Change one and it counts only here">
      <Line r={{ t: 'Start with', icon: 'chat', ui: <Choice label="Start with" value={o.agent && m ? `${agentName(o.agent)}, ${m.name}` : ''} same={() => less('agent', 'model', 'effort')}
        items={there.flatMap((a) => a.models.map((x) => ({ t: x.name, sub: agentName(a.kind), radio: true, on: o.agent === a.kind && m?.id === x.id, do: () => put({ agent: a.kind, model: x.id, effort: null }) })))} /> }} />
      {there.filter((a) => a.accounts?.length).map((a) => <Line key={a.kind} r={{ t: `Account for ${agentName(a.kind)}`, note: 'tasks that are there already keep theirs', icon: 'people', ui: <Account a={a} project={id} /> }} />)}
      <Line r={{ t: 'How much it may decide', icon: 'shield', ui: <Choice label="How much it may decide" value={o.setting ? settingName[o.setting] : ''} same={() => less('setting')}
        items={modes.map((s) => ({ t: settingName[s], radio: true, on: o.setting === s, do: () => put({ setting: s }) }))} /> }} />
    </Block>
    <Block t="This project">
      <Line r={{ t: 'Rules', note: n === undefined ? undefined : n ? `${count(n, 'rule')} ${n === 1 ? 'counts' : 'count'} here, next to CLAUDE.md and AGENTS.md` : 'none of your own yet', icon: 'note', ui: <B k="gho" className="end-b" onClick={rules}>Open</B> }} />
      <Line r={{ t: 'Remove from Savrion', note: 'your folder, branches and chats stay', icon: 'trash', ui: <B k="gho" className="end-b" onClick={() => void remove()}>Remove</B> }} />
    </Block>
  </div>
}
