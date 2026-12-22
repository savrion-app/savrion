import { type ReactNode, useEffect, useState } from 'react'
import { accountName, accountOf, eachAccount } from './accounts'
import { tell } from './ask'
import { useChecks } from './checks'
import { openChecks } from './checks-open'
import { GhLogo } from './ghkit'
import { hubs, read as readHub, sHub } from './github'
import { inShort, useSetup } from './setup-list'
import { openSetup } from './setup-open'
import { AgentLogo, ago, B, count, cx, Icon, Menu } from './kit/kit'
import { copy } from './md'
import { modes } from './mode'
import { shownName } from './shown'
import { bytes, countsIn, useAsk, useRuleFiles, useRules } from './setdata'
import { Block, Line, Seg } from './setkit'
import { lastPick, nextAgent, said, startOf } from './start-of'
import { own, type Own } from './starts'
import { agentName, agentPrefs, ask, modelOf, settingName, shell, useSignal, useWorld, world } from './store'
import type { AgentInfo, Extras, Id, Problem, Project as P } from './types'
import { go, say } from './ui'
import { setUsual, usually } from './works'
import './set-project.css'

/// Settings of one project: what it is, where its work happens, what Git says, and what new tasks start with. What isn't set here
/// is the same as everywhere. Removing it stands apart, at the end.

type MenuList = Parameters<typeof Menu>[0]['items']
function Choice({ label, value, same, items, lead }: { label: string; value: string; same: () => void; items: MenuList; lead?: ReactNode }) {
  const [on, setOn] = useState(false), mine = value !== ''
  return <div className="own-c">{mine && <B k="gho" icon="undo-2" aria-label={`${label}: back to general`} onClick={same}>Back to general</B>}
    <span className="drop down"><B k="gho" aria-label={`${label}, ${value || 'same as your last task'}`} aria-haspopup="menu" aria-expanded={on} data-opens={on ? 'on' : undefined} className={mine ? 'mine' : undefined} after={<Icon n="chevron-down" z={12} className="dim" />} onClick={() => setOn(!on)}>{mine && lead}{value || 'Same as your last task'}</B>
      {on && <Menu className="end" label={label} close={() => setOn(false)} items={[{ t: 'Same as your last task', radio: true, on: !mine, do: same }, null, ...items]} />}</span></div>
}
function Account({ a, project }: { a: AgentInfo; project: Id }) {
  const [on, setOn] = useState(false), cur = accountOf(a.kind, project), name = accountName(a.kind, cur)
  return <div className="own-c"><span className="drop down"><B k="gho" aria-label={`Account for ${agentName(a.kind)}, ${name}`} aria-haspopup="menu" aria-expanded={on} data-opens={on ? 'on' : undefined} className={cur ? 'mine' : undefined} after={<Icon n="chevron-down" z={12} className="dim" />} onClick={() => setOn(!on)}>{name}</B>
    {on && <Menu className="end" label={`Account for ${agentName(a.kind)}`} close={() => setOn(false)} items={eachAccount(a).map((x) => ({ t: accountName(a.kind, x.account), radio: true, on: (x.account ?? '') === cur, do: () => void tell({ cmd: 'account.use', args: { project, agent: a.kind, account: x.account ?? '' } }) }))} />}</span></div>
}
const openFolder = (id: Id) => void shell()?.showFolder({ project: id }).catch((e: Problem) => say(e?.text ?? 'Couldn’t open the folder', { bad: true }))

/// Finding a folder that was moved is rare: it waits in a small menu beside Open folder.
function FolderMore({ find }: { find: () => void }) {
  const [on, setOn] = useState(false)
  return <span className="drop down"><B k="gho" icon="ellipsis" lab="More for the folder" aria-haspopup="menu" aria-expanded={on} onClick={() => setOn(!on)} />
    {on && <Menu className="end" label="More for the folder" close={() => setOn(false)} items={[{ t: 'Find the folder', icon: 'search', do: find }]} />}</span>
}
export function Project({ id, rules, leave }: { id: Id; rules: () => void; leave: () => void }) {
  const w = useWorld(), p = w.projects.get(id), all = useRules(), checks = useChecks(id), setup = useSetup(id)?.saved, files = useRuleFiles(p?.id); useSignal(own.s); useSignal(agentPrefs.s)
  if (!p) return <div className="set-in"><div className="none-s"><b>This project isn’t in the list anymore</b><p>Its folder is still where it was. Open it again to bring it and its tasks back.</p><B onClick={leave}>All settings</B></div></div>
  const o = own.of(id), put = (c: Own) => own.set(id, { ...o, ...c }), less = (...k: (keyof Own)[]) => { const n = { ...o }; for (const x of k) delete n[x]; own.set(id, n) }
  const n = all?.filter((r) => countsIn(r, id)).length, cmds = checks?.saved?.checks ?? [], m = o.agent && (modelOf(o.agent, o.model ?? null) ?? modelOf(o.agent, null))
  const there = w.agents.filter((a) => a.version !== null && !agentPrefs.off.includes(a.kind))
  const tasks = [...w.tasks.values()].filter((t) => t.project === id && !t.deleted), works = usually(id) ?? p.works ?? 'folder'
  // What is about copies only stands here when tasks work in one.
  const copies = works === 'copy' || tasks.some((t) => t.works === 'copy')
  const last = lastPick(), a = nextAgent(w.agents, last), g = a && startOf(a, last), general = a && g ? `${agentName(a.kind)}, ${said(g.m, g.effort)}` : ''
  const ruleNote = [n === undefined ? null : n ? `${count(n, 'rule')} of yours` : 'None of yours', files.files ? (files.files.length ? files.files.map(shownName).join(', ') : 'no CLAUDE.md or AGENTS.md') : null].filter(Boolean).join(' · ')
  return <div className="set-in pro-page">
    <header className="pro-hero" aria-label={shownName(p.name)}>
      <div className="pro-id">
        <button type="button" className="pro-path" title="Copy the path" onClick={() => { copy(p.folder); say('Path copied') }}><code>{shownName(p.folder)}</code><Icon n="copy" z={12} /></button>
        <p className="pro-facts">{p.base ? <span><Icon n="git-branch" z={12} />{shownName(p.base)}</span> : <span className="warn"><Icon n="git-branch" z={12} />No commit yet</span>}<span>{count(tasks.length, 'task')}</span>{p.used && <span>Used {ago(p.used)}</span>}<Hub id={id} small /></p></div>
      <div className="pro-acts"><B k="gho" icon="folder" onClick={() => openFolder(id)}>Open folder</B><FolderMore find={() => void import('./computer').then((x) => x.findFolder(p))} /></div>
    </header>
    <Block t="Where it works">
      <Line r={{ t: 'New tasks work', note: works === 'copy' ? 'Each in a copy of its own, so they don’t get in each other’s way' : works === 'alone' ? 'Without the folder' : 'Right in your folder, so you see each change at once', icon: 'route', ui: <Seg label="New tasks work" value={works === 'copy' ? 'copy' : 'folder'} of={[['copy', 'In a copy'], ['folder', 'In the folder']]} set={(x) => { setUsual(id, x); own.s.fire() }} /> }} />
      {copies && <Copies p={p} />}
      {copies && <Line r={{ t: 'Getting copies ready', hint: 'What a task with its own copy needs first', icon: 'package', ui: <div className="cmds">{setup && <code title={[...setup.steps, ...setup.files].map(shownName).join('\n')}>{inShort(setup)}</code>}<B k="gho" after={<Icon n="chevron-right" z={12} className="dim" />} onClick={() => openSetup(id)}>{setup ? 'Change' : 'Set up'}</B></div> }} />}
    </Block>
    <Block t="Git">
      {w.git && <Line r={{ t: 'Git isn’t ready', note: w.git.text, icon: 'ban' }} />}
      <Line r={{ t: 'Starts from and merges into', ...(p.base ? { hint: 'The branch every task begins at, and goes back to' } : { note: 'This folder has no commit yet, so tasks start from the folder as it is' }), icon: 'branch', ui: <span className="val">{p.base ? <code>{shownName(p.base)}</code> : 'The folder as it is'}</span> }} />
      <Hub id={id} />
      <More p={p} />
      <Line r={{ t: 'Checks before merging', hint: 'You can still merge without them', icon: 'checks', ui: <div className="cmds">{cmds.map((c, i) => <code key={i} title={c.command}>{shownName(c.command)}</code>)}<B k="gho" after={<Icon n="chevron-right" z={12} className="dim" />} onClick={() => openChecks(id)}>{cmds.length ? 'Change' : 'Set up'}</B></div> }} />
    </Block>
    <Block t="New tasks in this project">
      <Line r={{ t: 'Start with', tag: !o.agent && general ? `Now ${general}` : undefined, hint: o.agent ? 'The agent and model, only here' : 'The agent and model, as everywhere', icon: 'chat', ui: <Choice label="Start with" value={o.agent && m ? `${agentName(o.agent)}, ${m.name}` : ''} lead={o.agent && <AgentLogo a={o.agent} z={14} />} same={() => less('agent', 'model', 'effort')}
        items={there.flatMap((a) => a.models.map((x) => ({ t: x.name, sub: agentName(a.kind), radio: true, on: o.agent === a.kind && m?.id === x.id, do: () => put({ agent: a.kind, model: x.id, effort: null }) })))} /> }} />
      {there.filter((a) => a.accounts?.length).map((a) => <Line key={a.kind} r={{ t: `Account for ${agentName(a.kind)}`, hint: 'Tasks that are there already keep theirs', icon: 'people', ui: <Account a={a} project={id} /> }} />)}
      <Line r={{ t: 'How much it may decide', icon: 'shield', ui: <Choice label="How much it may decide" value={o.setting ? settingName[o.setting] : ''} same={() => less('setting')}
        items={modes.map((s) => ({ t: settingName[s], radio: true, on: o.setting === s, do: () => put({ setting: s }) }))} /> }} />
      <Line r={{ t: 'Rules', tag: ruleNote || undefined, icon: 'note', ui: <B k="gho" className="end-b" after={<Icon n="chevron-right" z={12} className="dim" />} onClick={rules}>Open</B> }} />
    </Block>
    <Remove p={p} tasks={tasks.length} leave={leave} />
  </div>
}

/// How many copies of this project there are now, how large, and where they are.
function Copies({ p }: { p: P }) {
  const { data, problem } = useAsk({ cmd: 'storage.read', args: {} }, 'storage'), d = data?.storage
  const mine = d ? d.copies.filter((c) => world.tasks.get(c.task)?.project === p.id) : [], size = mine.reduce((n, c) => n + c.size, 0)
  const copies = d ? `${d.folder}${d.folder.includes('\\') ? '\\' : '/'}copies` : ''
  return <Line r={{ t: 'Copies go to', icon: 'disk', tag: d && mine.length ? bytes(size) : undefined, hint: d ? `${mine.length ? `${count(mine.length, 'copy', 'copies')} of this project, ${bytes(size)}` : 'None of this project now'}. ${bytes(d.free)} free on that drive` : undefined, note: d ? <code className="pro-code" title={copies}>{shownName(copies)}</code> : problem ? `Can’t be read now. ${problem.text}` : 'Reading…',
    ui: <B k="gho" className="end-b" after={<Icon n="chevron-right" z={12} className="dim" />} onClick={() => go({ at: 'settings', page: 'resources' })}>Manage</B> }} />
}

/// Where pull requests go, from what Savrion already knows of GitHub. Nothing is asked of GitHub for this page.
function Hub({ id, small }: { id: Id; small?: boolean }) {
  useSignal(sHub); useEffect(() => { if (!hubs.has(id)) void readHub(id, 'pulls', 'kept') }, [id])
  const g = hubs.get(id), none = g?.problem?.kind === 'github_none' || (g && !g.repo)
  if (small) return g?.repo ? <span><GhLogo z={12} />{g.repo}</span> : null
  return <Line r={{ t: 'GitHub', icon: <span className="pro-gh"><GhLogo z={16} /></span>, tag: g && !none && !g.problem && g.me ? `As ${g.me}` : undefined, hint: g && !none && !g.problem && g.can_write ? 'You can push and merge' : undefined,
    note: !g ? 'Not looked at yet' : none ? 'This folder isn’t on GitHub' : g.problem ? g.problem.text : g.can_write ? undefined : 'You can read, not push',
    ui: g?.repo && g.url ? <B k="gho" className="end-b" icon="external-link" onClick={() => void shell()?.openUrl(g.url!)}>{g.repo}</B> : undefined }} />
}

/// Large files and other projects inside it that the clone didn't bring. Only there when something is missing.
function More({ p }: { p: P }) {
  const [x, setX] = useState<Extras | null>(null), [run, setRun] = useState(false)
  useEffect(() => { let on = true; void ask({ cmd: 'project.extras', args: { project: p.id } }).then((r) => { if (on && r.is === 'extras') setX(r.extras) }, () => {}); return () => { on = false } }, [p.id])
  if (!x || (!x.large && !x.inside)) return null
  const what = [x.large && count(x.large, 'large file') + ' only a placeholder', x.inside && count(x.inside, 'project') + ' inside it empty'].filter(Boolean).join(', ')
  const get = async () => { setRun(true); try { const r = await ask({ cmd: 'project.extras.get', args: { project: p.id, id: `extra-${Date.now().toString(36)}` } }); if (r.is === 'extras') setX(r.extras) } catch (e) { say((e as Problem).text, { bad: true }) } finally { setRun(false) } }
  return <Line r={{ t: 'Not all files are here', note: `${what}${x.large && !x.lfs ? '. Large files need Git LFS, which isn’t on this computer' : ''}`, icon: 'package',
    ui: x.large && !x.lfs && !x.inside ? <B k="gho" className="end-b" icon="external-link" onClick={() => void shell()?.openUrl('https://git-lfs.com')}>Get Git LFS</B> : <B off={run} onClick={() => void get()}>{run ? 'Getting them' : 'Get them'}</B> }} />
}

/// Apart from the rest: what removing does and doesn't do, and one more click before it happens.
function Remove({ p, tasks, leave }: { p: P; tasks: number; leave: () => void }) {
  const [sure, setSure] = useState(false), [busy, setBusy] = useState(false)
  const remove = async () => {
    setBusy(true)
    try { await ask({ cmd: 'project.remove', args: { project: p.id } }) } catch (e) { setBusy(false); return say((e as Problem).text, { bad: true }) }
    leave()
    say(`${p.name} is off the list${tasks ? `, with ${count(tasks, 'task')}` : ''}. The folder stays`, { undo: () => void ask({ cmd: 'project.add', args: { folder: p.folder } }).catch((e: Problem) => say(e.text, { bad: true })) })
  }
  return <section className={cx('pro-danger', sure && 'sure')} aria-label="Remove">
    <div><b>Remove from Savrion</b><p>{sure ? `${shownName(p.name)} and ${tasks ? count(tasks, 'task') : 'its tasks'} leave the list. Your folder, its branches and the chats in it stay, and Undo brings it back.` : 'Your folder, branches and chats stay where they are.'}</p></div>
    {sure ? <span className="pro-danger-b"><B k="gho" onClick={() => setSure(false)}>Cancel</B><B className="red" off={busy} onClick={() => void remove()}>{busy ? 'Removing' : `Remove ${shownName(p.name)}`}</B></span> : <B k="gho" onClick={() => setSure(true)}>Remove…</B>}
  </section>
}
