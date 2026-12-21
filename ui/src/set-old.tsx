import { type ReactNode, useEffect, useReducer, useRef, useState } from 'react'
import './set-old.css'
import { tell, useOnce } from './ask'
import { firstMode } from './first'
import { FirstMode } from './firstmode'
import { AgentLogo, Savrion, B, count, Icon, Mark } from './kit/kit'
import { Planet } from './kit/planet'
import { dayOf } from './later'
import { Block, More } from './setkit'
import { shownName } from './shown'
import { ask, hears, world } from './store'
import type { Change, Id, OldChats, OldProject, Problem, Setting } from './types'
import { isLight, say, useUi } from './ui'

/// Projects and chats of Claude Code and Codex: what is on this computer, and bringing it over. At the first start, and later in Settings.

const FEW = 6
const chatsOf = (o: OldProject) => o.claude + o.codex, newOf = (o: OldProject) => Math.max(0, chatsOf(o) - o.here)
const sum = (l: OldProject[], f: (o: OldProject) => number) => l.reduce((n, o) => n + f(o), 0)
/// What is there, read again after something was brought over. `left`: the chats that still have to be copied.
function useOld() {
  const [old, setOld] = useState<OldChats | null>(null), [problem, setProblem] = useState<Problem | null>(null), [left, setLeft] = useState(0), on = useRef(true)
  const look = () => ask({ cmd: 'old.look', args: {} }).then((r) => { if (on.current && r.is === 'old') { setOld(r.old); setLeft(r.old.left); setProblem(null) } }, (p) => { if (on.current) setProblem(p as Problem) })
  useEffect(() => {
    on.current = true; void look()
    const f = (c: Change | null) => { if (c?.is === 'old_left') setLeft(c.left) }
    hears.add(f); return () => { on.current = false; hears.delete(f) }
  }, [])
  return { old, problem, left, look }
}
/// The ones you took the tick off. Everything that isn't here yet comes along, unless you say no.
function usePicks(old: OldChats | null) {
  const [off, setOff] = useState<ReadonlySet<string>>(new Set()), open = old?.projects.filter(newOf) ?? [], on = open.filter((o) => !off.has(o.key))
  const turn = (keys: string[], x: boolean) => setOff((s) => { const n = new Set(s); for (const k of keys) if (x) n.delete(k); else n.add(k); return n })
  return { open, on, has: (o: OldProject) => !off.has(o.key), turn }
}
async function bring(list: OldProject[], setting: Setting): Promise<boolean> {
  const r = await tell({ cmd: 'old.bring', args: { keys: list.map((o) => o.key), setting } })
  if (r?.is !== 'brought') return false
  say(r.chats ? `${count(r.chats, 'chat')} ${r.chats === 1 ? 'is' : 'are'} here${r.projects ? `, in ${count(r.projects, 'new project')}` : ''}` : 'Everything was here already')
  return true
}

function List({ old, picks }: { old: OldChats; picks: ReturnType<typeof usePicks> }) {
  const [all, setAll] = useState(false), list = all ? old.projects : old.projects.slice(0, FEW), { open, on } = picks, rest = old.projects.length - list.length
  return <div className="old-l" role="group" aria-label="Projects to bring over">
    {open.length > 1 && <button type="button" className="old-all" role="checkbox" aria-checked={on.length === open.length ? true : on.length ? 'mixed' : false} onClick={() => picks.turn(open.map((o) => o.key), on.length < open.length)}><i>{on.length === open.length ? <Icon n="check" z={12} /> : on.length > 0 && <svg aria-hidden width="9rem" height="2rem" viewBox="0 0 9 2"><rect width="9" height="2" rx="1" fill="currentColor" /></svg>}</i><span>{on.length} of {open.length} chosen</span></button>}
    {list.map((o) => {
      const n = newOf(o), name = shownName(o.name), why = !n ? 'already here' : o.gone ? 'its folder is gone, so only the chats' : !o.folder ? 'not in a project, goes under Chats' : o.here ? `${n.toLocaleString('en')} new or longer` : ''
      return <button key={o.key} type="button" className="old-p" role="checkbox" aria-checked={n ? picks.has(o) : true} aria-disabled={!n || undefined} title={o.folder ? shownName(o.folder) : [name, why].filter(Boolean).join(', ')} onClick={() => { if (n) picks.turn([o.key], !picks.has(o)) }}>
        <i>{(!n || picks.has(o)) && <Icon n="check" z={12} />}</i><span className="old-n"><b>{name}</b>{why && <span>{why}</span>}</span>
        <span className="old-c" title={[o.claude > 0 && `Claude Code ${o.claude.toLocaleString('en')}`, o.codex > 0 && `Codex ${o.codex.toLocaleString('en')}`].filter(Boolean).join(', ')}>{count(chatsOf(o), 'chat')}</span><span className="old-d">{dayOf(new Date(o.last))}</span></button>
    })}
    {rest > 0 && <B k="gho" h={30} icon="chevron-down" onClick={() => setAll(true)}>{rest} more</B>}
  </div>
}
const names = { claude: 'Claude Code', codex: 'Codex' } as Record<string, string>
/// Where the chats are: the agents that have any.
const from = (old: OldChats) => (['claude', 'codex'] as const).filter((k) => sum(old.projects, (o) => o[k]) > 0).map((k) => names[k]).join(' and ') || 'Claude Code and Codex'
const bringWords = (on: OldProject[]) => (on.length ? `Bring ${count(on.length, 'project')} over` : 'Nothing chosen')
/// Files that don't come along, and why.
function leftOut(old: OldChats) {
  const s = old.skipped, l = [s.empty > 0 && `${count(s.empty, 'chat')} where nothing was said`, s.helpers > 0 && `${count(s.helpers, 'file')} of subagents`, s.doubles > 0 && `${count(s.doubles, 'copy', 'copies')} of the same chat`, s.broken > 0 && `${count(s.broken, 'file')} that can’t be read`].filter(Boolean) as string[]
  return l.length ? `Left out: ${l.length > 1 ? `${l.slice(0, -1).join(', ')} and ${l.at(-1)}` : l[0]}.` : ''
}

export function OldPage() {
  const [setting, set] = useState(firstMode)
  const { old, problem, left, look } = useOld(), picks = usePicks(old), [busy, once] = useOnce(), total = old ? sum(old.projects, chatsOf) : 0, here = old ? sum(old.projects, (o) => o.here) : 0
  if (!old) return <div className="set-in">{problem ? <Block t="Claude Code and Codex"><p className="old-s" role="alert">{problem.text}</p><div className="old-a"><B onClick={() => void look()}>Try again</B></div></Block> : <p className="old-w" role="status"><Mark s="work" />Looking for chats of Claude Code and Codex</p>}</div>
  return <div className="set-in">
    {old.projects.length ? <Block t="Projects" note={`${count(total, 'chat')} in ${from(old)}${here ? `, ${here.toLocaleString('en')} already here` : ''}`}>
      <List old={old} picks={picks} />
      {picks.open.length > 0 && <><div className="ln old-mode"><span className="ln-t"><b>Their tasks start on</b></span><FirstMode value={setting} set={set} /></div><div className="old-a"><B k="pri" h={34} off={busy || !picks.on.length} onClick={() => once(async () => { if (await bring(picks.on, setting)) await look() })}>{busy ? 'Bringing them over' : bringWords(picks.on)}</B></div></>}
      {left > 0 && <p className="old-s old-left" role="status"><Mark s="work" />{`${count(left, 'chat')} still to copy. You can open them all already.`}</p>}
    </Block> : <Block t="Projects"><p className="old-w">No chats of Claude Code or Codex on this computer.</p></Block>}
    <p className="old-s old-note">Savrion only copies. Your chats over there stay as they are.</p>
    <More t="More about copying">
      {leftOut(old) && <p>{leftOut(old)}</p>}
      <p>Sign-ins and settings don’t come along. You can go on with a chat here, with the same agent. Claude Code normally deletes a chat after 30 days. A copy here stays.</p>
      <p>Other apps that run these agents keep their own lists, which aren’t read. Chats you had there with Claude Code or Codex are in here, because those programs keep them.</p>
    </More>
  </div>
}

/// The very first start, when there is something to bring over. `done` goes on to the first task, in this project.
export function Welcome({ mode, setting, done }: { mode: ReactNode; setting: Setting; done: (project?: Id) => void }) {
  useUi()
  const { old, problem } = useOld(), picks = usePicks(old), [choose, setChoose] = useState(false), [busy, once] = useOnce(), [late, show] = useReducer(() => true, false), list = old?.projects ?? [], main = useRef<HTMLButtonElement>(null)
  // Nothing there, or it can't be read: then this screen has nothing to say. The settings have the whole story.
  const none = !!problem || (!!old && !list.length)
  useEffect(() => { if (none) done() }, [none])
  // Nearly always it's there at once, and then no other words come first.
  useEffect(() => { const i = setTimeout(show, 400); return () => clearTimeout(i) }, [])
  useEffect(() => { if (old) main.current?.focus({ preventScroll: true }) }, [!!old, choose])
  const take = (l: OldProject[]) => once(async () => { if (await bring(l, setting)) done([...world.projects.values()].find((p) => p.folder === l.find((o) => o.folder && !o.gone)?.folder)?.id) })
  const few = list.filter((o) => !o.gone).slice(0, 3).map((o) => shownName(o.name)), more = list.length - few.length, names3 = more > 0 ? `${few.join(', ')} and ${more} more` : few.length > 1 ? `${few.slice(0, -1).join(', ')} and ${few.at(-1)}` : few[0] ?? ''
  if (none || (!old && !late)) return <div className="hello" data-part="chat" />
  return <div className="hello" data-part="chat">
    <div className="sky low" aria-hidden><div><Planet id="hello" w={3600} h={420} top={choose ? 330 : 240} R={1500} k={2} light={isLight()} /></div></div>
    {choose && old ? <div className="hello-in pick"><h1>Choose what to bring</h1><p>Chats are copied. Over there everything stays as it is.</p>{mode}<List old={old} picks={picks} />
      <div className="old-a"><button ref={main} type="button" className="b pri" style={{ height: '34rem' }} aria-disabled={busy || !picks.on.length || undefined} onClick={() => { if (!busy && picks.on.length) take(picks.on) }}>{busy ? 'Bringing them over' : bringWords(picks.on)}</button><B k="gho" h={34} off={busy} onClick={() => setChoose(false)}>Back</B></div></div>
      : <div className="hello-in"><Savrion z={46} />
        {!old ? <><h1>Looking for your projects</h1><p className="old-w" role="status"><Mark s="work" />Chats of Claude Code and Codex on this computer</p></> : <>
          <h1>We found {list.length === 1 && few.length ? few[0] : count(list.length, 'project')}</h1><p>{list.length > 1 ? `${names3}, with ` : 'with '}{count(sum(list, chatsOf), 'chat')}</p>
          <div className="hello-f">{old.programs.filter((a) => list.some((o) => o[a as 'claude' | 'codex'])).map((a) => <span key={a}><AgentLogo a={a} z={16} />{names[a]}</span>)}</div>
          {mode}
          <div className="old-a"><button ref={main} type="button" className="b pri" style={{ height: '36rem' }} aria-disabled={busy || undefined} onClick={() => { if (!busy) take(list) }}>{busy ? 'Bringing them over' : list.length === 1 ? 'Bring it over' : 'Bring them over'}</button><B h={36} off={busy} onClick={() => setChoose(true)}>Choose what</B></div>
          <small>Savrion only copies. Nothing is sent, and your other apps stay as they are.</small></>}
        <div className="hello-e"><B k="gho" h={32} off={busy} onClick={() => done()}>Start empty</B></div></div>}
  </div>
}
