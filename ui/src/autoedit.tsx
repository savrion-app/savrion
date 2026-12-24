import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { tell, useOnce } from './ask'
import { byUse, Details, itemsOf, line, runNow, runSign, setOn, StartsIcon, useRuns, useTick } from './autos'
import { Asks, newIssue, postItems, strangerWords, WhenGitHub } from './autogithub'
import { day, DAYS, every, far, fromHm, hm, hour, lateWords, leftWords, limitWords, listed, nameOf, OFTEN, readStarts, starts, used, whole } from './autowords'
import { TimeInput } from './timeinput'
import { type Choice, ModelMenu } from './composer'
import { afterPlan, firstMode } from './first'
import { TitleBar } from './frame'
import { AgentLogo, B, count, cx, Icon, Mark, Menu, type MenuItem, Pick, usePop } from './kit/kit'
import { Ring } from './kit/more'
import { SendButton } from './kit/planet'
import { icons, ModeMenu } from './mode'
import { type Picture, Pic } from './colour'
import { Seg, Switch } from './setkit'
import { Linked } from './linked'
import { shown, shownName } from './shown'
import { addProject } from './start'
import { agentName, agentPrefs, autos, keep, modelShort, modelOf, settingName, useWorld, world, startEffort } from './store'
import { offerStartup } from './startup'
import { own } from './starts'
import { readNumber } from './number'
import type { Automation, AutoMoment, AutoPlan, AutoRun, Every, Id, Reply, Setting, Starts } from './types'
import { go, openTask, say, useLayer } from './ui'

// ---------- the parts you click on

/// A part of the sentence that opens what you can choose.
function Part({ label, lead, text, up, children }: { label: string; lead?: ReactNode; text: string; up?: boolean; children: (close: () => void) => ReactNode }) {
  const [on, set] = useState(false)
  return <span className={cx('drop', !up && 'down')}><Pick lead={lead} aria-label={`${label}: ${text}`} aria-haspopup="dialog" aria-expanded={on} data-opens={on ? 'on' : undefined} onClick={() => set(!on)}>{text}</Pick>{on && children(() => set(false))}</span>
}
const Choose = ({ items, label, ...p }: { items: MenuItem[]; label: string; lead?: ReactNode; text: string; up?: boolean }) => <Part label={label} {...p}>{(close) => <Menu label={label} close={close} items={items} className={label === 'Project' ? 'projects' : undefined} />}</Part>
const Row = ({ t, children }: { t: string; children: ReactNode }) => <div className="au-o"><span>{t}</span>{children}</div>
/// A whole number, or nothing at all. What you are still typing stays as it is.
function Num({ value, set, min = 1, max, label, none }: { value: number | null; set: (n: number | null) => void; min?: number; max?: number; label: string; none?: string }) {
  const show = () => (value === null ? '' : String(value)), [text, put] = useState(show)
  const fits = (n: number) => n >= min && (!max || n <= max), read = (t: string) => readNumber(t, 'Type a whole number'), typed = text.trim() ? read(text) : null
  const why = !typed ? '' : 'why' in typed ? typed.why : fits(typed.n) ? '' : max ? `Type ${min} to ${max}` : `Type ${min} or more`
  const type = (t: string) => { put(t); if (!t.trim()) { if (none) set(null); return } const r = read(t); if ('n' in r && fits(r.n)) set(r.n) }
  // Up and down count, as in every field for a number.
  const step = (by: number) => { const n = (value ?? min - by) + by; if (fits(n)) type(String(n)) }
  return <><input type="text" inputMode="numeric" className="au-n" value={text} placeholder={none} aria-label={label} aria-invalid={!!why || undefined} autoComplete="off" onBlur={() => put(show())} onChange={(e) => type(e.target.value)}
    onKeyDown={(e) => { const by = e.key === 'ArrowUp' ? 1 : e.key === 'ArrowDown' ? -1 : 0; if (by) { e.preventDefault(); step(by) } }} />{why && <small role="alert" className="au-why">{why}</small>}</>
}

const often = (n: number) => (n < 60 ? `${n} min` : n === 60 ? '1 hour' : `${n / 60} hours`)
const zone = () => Intl.DateTimeFormat().resolvedOptions().timeZone.split('/').at(-1)!.replaceAll('_', ' ')
function When({ s, set, close, setting, maySkip }: { s: Starts; set: (s: Starts) => void; close: () => void; setting: Setting; maySkip: boolean }) {
  const box = usePop(close), e = s.on === 'time' ? s.every : null, at = e && 'at' in e ? e.at : 480
  const time = (x: Every) => set({ on: 'time', every: x })
  const is = (k: Every['is']) => time(k === 'week' ? { is: k, days: [(new Date().getDay() + 6) % 7], at } : k === 'month' ? { is: k, day: 1, at } : k === 'minutes' ? { is: k, minutes: 60, weekdays: false } : { is: k, at })
  const toggle = (d: number) => { if (e?.is !== 'week') return; const days = e.days.includes(d) ? e.days.filter((x) => x !== d) : [...e.days, d].sort(); if (days.length) time({ ...e, days }) }
  return <div ref={box} className="menu au-pop" role="dialog" aria-label="When it starts">
    <Seg label="What starts it" value={s.on} of={[['time', 'At a time'], ['files', 'Files change'], ['task', 'A task ends'], ['github', 'GitHub'], ['hand', 'By hand']]} set={(on) => set(on === 'github' ? newIssue : on === 'time' ? { on, every: { is: 'day', at: 480 } } : on === 'files' ? { on, only: null, quiet: 5 } : on === 'task' ? { on, merged: false } : { on })} />
    {e && <>
      <Seg label="How often" value={e.is} of={[['day', 'Daily'], ['weekdays', 'Weekdays'], ['week', 'Weekly'], ['month', 'Monthly'], ['minutes', 'Often']]} set={is} />
      {e.is === 'week' && <div className="au-days" role="group" aria-label="Days">{DAYS.map((d, i) => <button key={d} type="button" aria-pressed={e.days.includes(i)} aria-label={d} onClick={() => toggle(i)}>{d.slice(0, 3)}</button>)}</div>}
      {e.is === 'month' && <Row t="Day of the month"><Num label="Day of the month" value={e.day} max={31} set={(n) => n && time({ ...e, day: n })} /></Row>}
      {e.is === 'minutes' ? <><div className="au-days" role="group" aria-label="Every so often">{OFTEN.map((n) => <button key={n} type="button" aria-pressed={e.minutes === n} aria-label={`Every ${every(n)}`} onClick={() => time({ ...e, minutes: n })}>{often(n)}</button>)}</div>
        <Row t="Only on weekdays"><Switch label="Only on weekdays" on={e.weekdays} set={(weekdays) => time({ ...e, weekdays })} /></Row></>
        : <Row t="Time"><TimeInput aria-label="Time" required value={hm(e.at)} set={(x) => { const n = fromHm(x); if (n !== null) time({ ...e, at: n }) }} /></Row>}
      <p>{e.is === 'month' && e.day > 28 ? 'In a shorter month it starts on the last day. ' : ''}On this computer’s own clock, now {zone()}. It follows you when you travel, and summer time too.</p>
    </>}
    {s.on === 'files' && <>
      <Row t="Only these"><input type="text" aria-label="Only these files" spellCheck={false} placeholder="All files" value={s.only ?? ''} onChange={(x) => set({ ...s, only: x.target.value.trim() || null })} /></Row>
      <Row t="Quiet for"><span><Num label="Quiet for, in minutes" value={s.quiet} min={0} set={(n) => n !== null && set({ ...s, quiet: n })} /><i>min</i></span></Row>
      <p>A folder such as docs, or an ending such as *.md. It waits until nothing changes for a while, so saving five files is one run. What .gitignore leaves out doesn’t count.</p>
    </>}
    {s.on === 'task' && <><Seg label="Which moment" value={s.merged ? 'merged' : 'done'} of={[['done', 'When it’s done'], ['merged', 'When it’s merged']]} set={(v) => set({ ...s, merged: v === 'merged' })} />
      <p>Only tasks you started in this project. Tasks of automations don’t count, so they don’t start each other.</p></>}
    {s.on === 'github' && <WhenGitHub s={s} set={set} setting={setting} maySkip={maySkip} />}
    {s.on === 'hand' && <p>It only starts when you press Run now.</p>}
  </div>
}
function Limits({ p, set, close }: { p: AutoPlan; set: (p: Partial<AutoPlan>) => void; close: () => void }) {
  const box = usePop(close)
  return <div ref={box} className="menu au-pop" role="dialog" aria-label="Limit of one run">
    <Row t="Time of one run"><span><Num label="Minutes" value={p.limit.minutes} none="none" set={(minutes) => set({ limit: { ...p.limit, minutes } })} /><i>min</i></span></Row>
    <Row t="Share of your plan"><span><Num label="Percent of the plan" value={p.limit.percent} none="none" max={100} set={(percent) => set({ limit: { ...p.limit, percent } })} /><i>%</i></span></Row>
    <p>Then the run stops and you hear about it. The share is of the first limit of the plan, such as 5 hours. Your own work at that moment counts too. Empty is no limit.</p>
  </div>
}

// ---------- new: your own words, or one of these

const art = {
  shield: '<path d="M12 2.5l7.500 2.800v6c0 4.800-3.100 8.200-7.500 10.200-4.400-2-7.500-5.400-7.500-10.200v-6z" fill="#3FBF83"/><path d="M8.600 11.900l2.400 2.400 4.500-4.800" stroke="#fff" stroke-width="1.900"/>',
  link: '<path d="M10 13.500a4.500 4.500 0 0 0 6.600.4l3-3a4.500 4.500 0 0 0-6.400-6.400l-1.500 1.500" stroke="#7DB8FF" stroke-width="2.600"/><path d="M14 10.500a4.500 4.500 0 0 0-6.600-.4l-3 3a4.500 4.500 0 0 0 6.400 6.400l1.500-1.500" stroke="#3F7FE6" stroke-width="2.600"/>',
  broom: '<path d="M20 3.500l-7 7.500" stroke="#C98B4B" stroke-width="2.400"/><path d="M11.200 9.400l3.600 3.500c.5.500.5 1.100.1 1.600l-5.300 6.300c-2.700-.6-5.300-2.900-6.200-5.900l6.200-5.600c.5-.4 1.200-.4 1.600.1z" fill="#FFC24B"/><path d="M6 16.500l2.500-2M8 19l2.500-2.500" stroke="#B57F1C" stroke-width="1.300"/>',
  note: '<path d="M6 3h12a2.500 2.500 0 0 1 2.500 2.500V14l-6.500 7H6a2.500 2.500 0 0 1-2.500-2.500v-13A2.500 2.500 0 0 1 6 3z" fill="#FFCF5C"/><path d="M20.500 14H16a2 2 0 0 0-2 2v5z" fill="#E0A93A"/><path d="M7.500 8h9M7.500 12h5" stroke="#7A5310" stroke-width="1.600"/>',
  loupe: '<circle cx="10.500" cy="10.500" r="6.500" fill="#B49BFF" fill-opacity=".35" stroke="#9A7BFF" stroke-width="2.300"/><path d="M15.500 15.500l5 5" stroke="#7650F2" stroke-width="2.800"/>',
  book: '<rect x="4" y="3" width="16" height="18" rx="2.600" fill="#5CC4F2"/><path d="M4 18.400A2.600 2.600 0 0 1 6.600 16H20v2.400a2.600 2.600 0 0 1-2.600 2.600H6.600A2.600 2.600 0 0 1 4 18.400z" fill="#D9ECF7"/><path d="M8.500 7.500h7M8.500 11h4.500" stroke="#fff" stroke-width="1.600"/>',
}
const Art = ({ n }: { n: keyof typeof art }) => <svg aria-hidden width="24rem" height="24rem" viewBox="0 0 24 24" fill="none" strokeLinecap="round" strokeLinejoin="round" dangerouslySetInnerHTML={{ __html: art[n] }} />
const at = (every: Every): Starts => ({ on: 'time', every })
const ideas: { t: string; sub: string; art: keyof typeof art | Picture; starts: Starts; text: string }[] = [
  { t: 'Repair packages with a security problem', sub: 'Updates only those packages and runs the tests', art: 'shield', starts: at({ is: 'weekdays', at: 480 }), text: 'Look for packages with a known security problem, with the tool this project already uses for its packages.\n\nUpdate only those packages, to the smallest version that solves it, and run the tests. If there is nothing to repair, change nothing and say so.' },
  { t: 'Look over every task that is done', sub: 'A second pair of eyes before you merge', art: 'loupe', starts: { on: 'task', merged: false }, text: 'Read the changes of this task as a careful reviewer. Look for mistakes, missing cases and things that could break.\n\nOnly report what is really wrong, with the file and the line. Change nothing.' },
  { t: 'Look into every new issue', sub: 'Finds the cause, and writes an answer that waits for you', art: 'issue', starts: newIssue, text: 'Find out what this issue is about, and look in the code if it is right.\n\nFor a mistake: find the cause and repair it, with a test. For a question or a wish: change nothing.\n\nWrite a short, friendly answer for the issue, with what you found.' },
  { t: 'Repair a check that fails', sub: 'Finds out why, and repairs it in its own copy', art: 'checks', starts: { on: 'github', event: { is: 'check', branch: null }, anyone: false }, text: 'Find out why this check failed, and repeat it here if you can.\n\nRepair the cause, not the check itself. Run the same check again. If it failed by chance or because of something outside the code, change nothing and say so.' },
  { t: 'Keep the documentation true', sub: 'Corrects what no longer fits the code', art: 'book', starts: at({ is: 'week', days: [0], at: 540 }), text: 'Compare the README and the other documentation with the code as it is now. Correct what is no longer true, in the same style.\n\nDon’t add new chapters. If everything is right, change nothing and say so.' },
  { t: 'Find links that no longer work', sub: 'Repairs your own links and lists the others', art: 'link', starts: at({ is: 'week', days: [6], at: 600 }), text: 'Find links in the documentation of this project that no longer work.\n\nRepair links to our own files. List the links to other sites that are broken, with the page they are on.' },
  { t: 'Remove code that nobody uses', sub: 'Old files, functions and packages', art: 'broom', starts: at({ is: 'month', day: 1, at: 540 }), text: 'Find files, functions and packages that nothing uses anymore. Check that they are really unused before you remove them, also in scripts and settings.\n\nRemove them and run the tests. List what you weren’t sure about, and leave that in place.' },
  { t: 'Write down what changed this week', sub: 'One short page in plain words', art: 'note', starts: at({ is: 'week', days: [4], at: 960 }), text: 'Read what was committed in this project in the last 7 days.\n\nWrite one short page about it in plain words: what is new, what is repaired and what is still open. Change no files.' },
]

/// The agent and model you used last, and how much it may decide: what the project has, or else what you chose last.
function choice(): Choice {
  const there = (k: string) => world.agents.some((a) => a.kind === k && a.version !== null && !agentPrefs.off.includes(k)), c = keep.get<Choice | null>('choice', null), mine = c && there(c.agent) ? c : null
  const kind = mine?.agent ?? (world.agents.find((a) => there(a.kind) && a.signed_in !== false) ?? world.agents[0])?.kind ?? 'claude', m = modelOf(kind, mine ? mine.model : agentPrefs.model[kind] ?? null) ?? modelOf(kind, null)
  return { agent: kind, model: m?.id ?? null, effort: mine?.effort && m?.efforts.includes(mine.effort) ? mine.effort : startEffort(kind, m), setting: firstMode() }
}
const draftOf = (id: Id | null) => `auto-draft:${id ?? 'new'}`, morning = () => at({ is: 'weekdays', at: 480 })

/// `first`: nothing here yet, so this is what Automations itself opens with.
export function Fresh({ first }: { first?: boolean }) {
  const [d, setD] = useState<AutoPlan | null>(() => keep.get<AutoPlan | null>(draftOf(null), null)), [text, setText] = useState(''), [c, setC] = useState(choice)
  const [pid, setPid] = useState(() => keep.get('project', '')), p = world.projects.get(pid) ?? byUse()[0], el = useRef<HTMLTextAreaElement>(null), leave = () => go({ at: 'autos' }), begun = d && world.projects.has(d.project), writes = !first && begun
  useLayoutEffect(() => { if (!writes) el.current?.focus() }, [!writes])
  useLayer(leave, !writes && !first, true)
  const begin = (x: AutoPlan) => { if (first) { keep.set(draftOf(null), x); go({ at: 'auto' }) } else setD(x) }
  // An automation works on files, so here a folder is needed. Without one yet, Windows asks which.
  const make = async (o: Pick<AutoPlan, 'name' | 'text' | 'starts'>) => { const on = p ?? await addProject(); if (on) begin({ ...o, project: on.id, agent: c.agent, model: c.model, effort: c.effort, setting: own.of(on.id).setting ?? c.setting, works: 'copy', first: null, catch_up: true, limit: { minutes: null, percent: null }, pause_after: null, posts: false }) }
  const send = () => { const t = text.trim(); if (t) void make({ name: nameOf(t), text: t, starts: readStarts(t) ?? morning() }); else el.current?.focus() }
  if (writes) return <Edit a={null} from={d} back={() => { setD(null); if (!autos.size) leave() }} />
  return <><TitleBar right={!first && <B k="gho" keys="Esc" onClick={leave}>Cancel</B>}>{first ? <h1 title="Automations">Automations</h1> : <Crumb name="New automation" fresh />}</TitleBar>
    <div className="body"><div className="au au-new" data-part="autos"><div className="au-in">
      <h1>What should happen by itself?</h1>
      <div className="au-ask"><textarea ref={el} rows={1} dir="auto" aria-label="What should happen by itself?" placeholder="Every Friday at four, write down what we merged this week" value={text} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); send() } }} />
        <div><Agent c={c} set={(x) => setC({ ...c, ...x })} /><Projects id={p?.id ?? ''} set={setPid} /><span className="au-go"><SendButton run={false} full={!!text.trim()} onClick={send} /></span></div></div>
      <p className="au-hint">Next you see when it starts and what it may do. Nothing starts before you switch it on.</p>
      {first && begun && <B className="au-on" onClick={() => go({ at: 'auto' })}>Go on with the one you began</B>}
      <section className="au-ideas" aria-label="Or start from one of these"><h2>Or start from one of these</h2>
        {ideas.map((i) => <div key={i.t} className="au-i">{i.art in art ? <Art n={i.art as keyof typeof art} /> : <Pic n={i.art as Picture} z={24} />}<span><b>{i.t}</b><small>{i.sub}</small></span><span className="au-st"><StartsIcon s={i.starts} /><span title={whole(i.starts)}>{whole(i.starts)}</span></span><B aria-label={`Use this: ${i.t}`} onClick={() => make({ name: i.t, text: i.text, starts: i.starts })}>Use this</B></div>)}
        <p className="au-hint">You can change everything after you pick one.</p></section>
    </div></div></div></>
}
const Crumb = ({ name, fresh }: { name: string; fresh?: boolean }) => <div className="crumb"><B k="gho" h={26} title="Automations" onClick={() => go({ at: 'autos' })}>Automations</B><Icon n="chevron-right" z={13} className="dim" /><h1 title={name} dir="auto" className={cx(fresh && 'only-new')}>{name}</h1></div>
const Agent = ({ c, set }: { c: Choice; set: (c: Partial<Choice>) => void }) => <Part label="Model" lead={<AgentLogo a={c.agent} z={15} />} text={modelShort(c.agent, c.model, c.effort)}>{(close) => <ModelMenu value={c} fixed={false} set={set} close={close} />}</Part>
const Projects = ({ id, set }: { id: Id; set: (id: Id) => void }) => <Choose label="Project" lead={<Icon n="folder" z={15} />} text={shownName(world.projects.get(id)?.name ?? 'Choose a folder')} items={[...byUse().map((x) => ({ t: shownName(x.name), sub: shownName(x.folder), icon: 'folder' as const, radio: true, on: x.id === id, do: () => set(x.id) })), ...(byUse().length ? [null] : []), { t: 'Choose a folder', icon: 'folder' as const, do: () => void addProject().then((x) => x && set(x.id)) }]} />

// ---------- one automation

type Looked = Extract<Reply, { is: 'auto_look' }>
/// The command that looks first, with a real try of it. It runs in your own folder, the same as your checks.
function Command({ p, set }: { p: AutoPlan; set: (p: Partial<AutoPlan>) => void }) {
  const [got, setGot] = useState<Looked | null>(null), [runs, setRuns] = useState(false), n = useRef(0), on = useRef(false)
  const stop = () => { if (on.current) void tell({ cmd: 'auto.look.stop', args: {} }) }
  useEffect(() => () => { n.current++; stop() }, [])
  const run = async () => {
    if (on.current || !p.first?.trim()) return
    const me = ++n.current; on.current = true; setGot(null); setRuns(true)
    const r = await tell({ cmd: 'auto.look', args: { project: p.project, command: p.first.trim() } })
    on.current = false; if (me === n.current) { setRuns(false); if (r?.is === 'auto_look') setGot(r) }
  }
  const out = got?.output.trim()
  return <div className="au-c"><div className="au-x"><input aria-label="The command that looks first" spellCheck={false} autoComplete="off" autoFocus={!p.first} placeholder="npm outdated" value={p.first ?? ''} onChange={(e) => { setGot(null); set({ first: e.target.value }) }} onKeyDown={(e) => { if (e.key === 'Enter') void run() }} />
    {runs ? <B h={38} icon="x" onClick={stop}>Stop</B> : <B h={38} icon="play" off={!p.first?.trim()} onClick={() => void run()}>Try it</B>}</div>
    {runs && <div className="out-b" role="status"><b><Mark s="work" />Looking…</b></div>}
    {got && <div className="out-b" role="status"><b>{got.ok ? out ? <><Mark s="ready" />It found work. {agentName(p.agent)} would start with this</> : <><Mark s="ready" />It printed nothing, so no agent would start</> : <><Mark s="fail" />It failed, so you would get a message</>}</b>{out && <pre tabIndex={0}><Linked text={shown(got.output.trimEnd())} /></pre>}</div>}
    <p>If it prints nothing, no agent starts and it costs nothing. If it fails, you get a message. It runs in your own project folder, with your rights. $LAST_RUN becomes the time of the run before.</p></div>
}

/// What would have started it last week, read again when you change when it starts.
type Week = { next: string | null; week: AutoMoment[]; note: string | null }
function useWeek(project: Id, s: Starts, on: boolean) {
  const [w, set] = useState<Week | null>(null), key = JSON.stringify([project, s])
  useEffect(() => {
    if (!on) return
    let old = false
    const i = setTimeout(() => void tell({ cmd: 'auto.week', args: { project, starts: s } }).then((r) => { if (!old && r?.is === 'auto_week') set(r) }), 200)
    return () => { old = true; clearTimeout(i) }
  }, [key, on])
  return on ? w : null
}
const is = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b)
/// The same keys in the same order, so that a plan from here and one from the engine can be compared.
const tidy = (p: AutoPlan): AutoPlan => ({ name: p.name, project: p.project, text: p.text, agent: p.agent, model: p.model, effort: p.effort, setting: p.setting, starts: p.starts, works: p.works === 'folder' ? 'folder' : 'copy', first: p.first, catch_up: p.catch_up, limit: { minutes: p.limit.minutes, percent: p.limit.percent }, pause_after: p.pause_after, posts: p.posts })

export function Edit({ a, from, back }: { a: Automation | null; from?: AutoPlan; back?: () => void }) {
  useTick()
  const k = draftOf(a?.id ?? null), [d, setD] = useState<AutoPlan>(() => tidy(a ? keep.get<AutoPlan | null>(k, null) ?? a.plan : from!)), [busy, once] = useOnce(), [menu, setMenu] = useState(false)
  const same = !!a && is(d, tidy(a.plan)), p = world.projects.get(d.project), old = useRef(a && tidy(a.plan))
  const maySkip = useWorld().all.some((x) => x.kind === d.agent && x.acp?.asks_first === false)
  // Changed in another window, and not here: follow it.
  useEffect(() => { if (a && !is(tidy(a.plan), old.current)) { if (is(d, old.current)) setD(tidy(a.plan)); old.current = tidy(a.plan) } }, [a?.plan])
  // What you typed stays, also when you look at something else first.
  const now = useRef({ d, same, done: false }); Object.assign(now.current, { d, same })
  const store = () => keep.set(k, now.current.done || now.current.same ? null : now.current.d)
  useEffect(() => { const i = setTimeout(store, 300); return () => clearTimeout(i) }, [d, same])
  useEffect(() => { addEventListener('pagehide', store); return () => { removeEventListener('pagehide', store); store() } }, [])
  const set = (c: Partial<AutoPlan>) => { now.current.done = false; setD((x) => ({ ...x, ...c })) }
  const cancel = () => { now.current.done = true; keep.set(k, null); if (back) back(); else setD(tidy(a!.plan)) }
  useLayer(() => { if (a) go({ at: 'autos' }); else cancel() }, true, true)

  const missing = !d.text.trim() ? 'Write what the agent should do' : !p ? 'Choose a project' : d.first !== null && !d.first.trim() ? 'Write the command that looks first' : null
  const save = (on: boolean, then?: (a: Automation) => void) => {
    if (missing) return say(missing, { bad: true })
    once(async () => {
      const r = await tell({ cmd: 'auto.set', args: { id: a?.id ?? null, plan: { ...d, first: d.first?.trim() || null, name: d.name.trim() || nameOf(d.text), after_plan: d.setting === 'plan_first' ? a?.plan.after_plan ?? afterPlan(own.of(d.project).setting) : null }, on } })
      if (r?.is !== 'auto') return
      now.current.done = true; keep.set(k, null); autos.set(r.auto.id, r.auto); old.current = tidy(r.auto.plan); setD(tidy(r.auto.plan)); then?.(r.auto)
      if (on) void offerStartup(r.auto.plan.starts)
      if (a) say('Saved'); else { say(on ? `“${r.auto.plan.name}” is on` : 'Saved, and it’s off'); go({ at: 'auto', id: r.auto.id }) }
    })
  }
  const changed = !a || !is(d.starts, a.plan.starts) || d.project !== a.plan.project, week = useWeek(d.project, d.starts, changed || !a?.runs.length), next = changed || !a.on ? week?.next : a.next, [lead, when] = starts(d.starts), name = a?.plan.name ?? 'New automation', timed = d.starts.on === 'time' || d.starts.on === 'files', hub = d.starts.on === 'github'
  const says = missing && !same ? missing : a?.running && same ? (a.running.state === 'waiting' ? 'It waits for your answer' : 'It runs now') : a && !a.on ? 'It’s off' : next ? `${d.first !== null ? 'Looks' : 'Starts'} ${day(next)} at ${hour(next)}` : ''
  return <>
    <TitleBar right={a ? <><span className="au-on"><span aria-hidden>{a.on ? 'On' : 'Off'}</span><Switch label={`${name}: on`} on={a.on} set={(on) => setOn(a, on)} /></span>
      <span className="drop down"><B k="gho" icon="ellipsis" lab="More for this automation" aria-haspopup="menu" aria-expanded={menu} data-opens={menu ? 'on' : undefined} onClick={() => setMenu(!menu)} />{menu && <Menu className="end" label={name} close={() => setMenu(false)} items={itemsOf(a, true)} />}</span></> : <B k="gho" keys="Esc" onClick={cancel}>Cancel</B>}><Crumb name={shownName(name)} fresh={!a} /></TitleBar>
    <div className="body"><div className="au-e" data-part="auto"><div className="au-m">
      <div className="au-w">
        <input className="au-nm" aria-label="Name" dir="auto" placeholder="Give it a name" value={d.name} title={d.name} onChange={(e) => set({ name: e.target.value })} />
        <div className="au-s"><span>{lead}</span><Part label="When it starts" lead={<StartsIcon s={d.starts} z={17} />} text={when}>{(close) => <When s={d.starts} setting={d.setting} maySkip={maySkip} set={(s) => set({ starts: s })} close={close} />}</Part>
          <span>in</span><Projects id={d.project} set={(project) => set({ project })} />
          {d.first !== null && <><span>if</span><Choose label="Look first" lead={<Icon n="square-terminal" z={17} />} text="this command finds work" items={firsts(d, set)} /><span>then</span></>}
          <Agent c={d} set={({ agent = d.agent, model = d.model, effort = d.effort }) => set({ agent, model, effort })} /><span>does this:</span></div>
        {d.first !== null && <Command p={d} set={set} />}
        <div className="au-text"><textarea aria-label="What the agent does" dir="auto" placeholder="Write it as you would to someone who can’t ask you anything." value={d.text} onChange={(e) => set({ text: e.target.value })} /></div>
        <div className="au-l"><span>It works with</span><Part up label="Setting" lead={<Icon n={icons[d.setting]} z={14} />} text={settingName[d.setting]}>{(close) => <ModeMenu value={d.setting} agent={agentName(d.agent)} set={(setting) => set({ setting })} close={close} />}</Part>
          <span>in</span>{hub ? <span title="Work that comes from GitHub always gets a copy of its own">its own copy</span> : <Choose up label="Where it works" text={d.works === 'folder' ? 'the project folder' : 'its own copy'} items={[{ t: 'Its own copy', sub: 'You look at the changes and merge them', radio: true, on: d.works !== 'folder', do: () => set({ works: 'copy' }) }, { t: 'The project folder', sub: 'Its changes are there at once, also between your own work', radio: true, on: d.works === 'folder', do: () => set({ works: 'folder' }) }]} />}
          <span>and</span><Part up label="Limit" text={limitWords(d)}>{(close) => <Limits p={d} set={set} close={close} />}</Part>
          {d.first === null && <><span>and starts</span><Choose up label="Look first" text="every time" items={firsts(d, set)} /></>}</div>
        <div className="au-l">{timed && <><span>If this computer was off, it</span><Choose up label="Missed while the computer was off" text={d.catch_up ? 'runs once when it’s back' : 'waits for the next time'} items={[{ t: 'Runs once when it’s back', sub: 'However often it was missed', radio: true, on: d.catch_up, do: () => set({ catch_up: true }) }, { t: 'Waits for the next time', radio: true, on: !d.catch_up, do: () => set({ catch_up: false }) }]} /></>}
          <span>When it fails, it</span><Choose up label="When it fails" text={d.pause_after ? `switches off after ${d.pause_after === 1 ? 'one' : `${d.pause_after} in a row`}` : 'keeps trying'} items={[{ t: 'Keeps trying', sub: 'And says so each time', radio: true, on: !d.pause_after, do: () => set({ pause_after: null }) }, ...[1, 3, 5].map((n) => ({ t: n === 1 ? 'Switches off after one' : `Switches off after ${n} in a row`, radio: true, on: d.pause_after === n, do: () => set({ pause_after: n }) }))]} />
          <span>What it says on GitHub</span><Choose up label="What it says on GitHub" text={d.posts ? 'goes there at once' : 'waits for me'} items={postItems(d, set)} /></div>
        {d.starts.on === 'github' && d.starts.anyone ? <p className="au-risk">{strangerWords(d.setting, maySkip)}</p>
          : maySkip && <p className="au-risk">This agent can change files and run commands without asking. Even in its own copy, it can reach files outside the project.</p>}
      </div>
      <div className="au-f">
        {!a ? <><B k="pri" h={32} off={busy} onClick={() => save(true)}>Switch on</B><B k="gho" h={32} off={busy} onClick={() => save(false)}>Save, but keep it off</B></>
          : !same ? <><B k="pri" h={32} off={busy} onClick={() => save(a.on)}>Save</B>{!a.running && <B k="gho" h={32} icon="play" off={busy} onClick={() => save(a.on, (x) => void runNow(x))}>Save and run it</B>}<B k="gho" h={32} icon="undo-2" onClick={cancel}>Undo changes</B></>
          : a.running ? <B h={32} icon="x" off={busy} onClick={() => once(() => tell({ cmd: 'auto.stop', args: { id: a.id } }))}>Stop this run</B> : <B h={32} icon="play" off={busy} onClick={() => once(() => runNow(a))}>Run it now</B>}
        <span role="status">{says}</span>
      </div></div>
      <aside className="au-p" aria-label="When it starts, and its runs"><Side a={a} d={d} week={week} next={next ?? null} changed={changed} /></aside>
    </div></div>
  </>
}
const firsts = (d: AutoPlan, set: (p: Partial<AutoPlan>) => void): MenuItem[] => [
  { t: 'Every time', sub: 'The agent starts each time', radio: true, on: d.first === null, do: () => set({ first: null }) },
  { t: 'Only if a command finds work', sub: 'Your command looks first, without an agent', radio: true, on: d.first !== null, do: () => set({ first: d.first ?? '' }) }]

/// Runs of one day after each other that found nothing are one line.
const together = (l: AutoRun[]) => l.reduce<AutoRun[][]>((all, r) => { const was = all.at(-1); if (was && r.state === 'nothing' && was[0].state === 'nothing' && !r.late && !was.at(-1)!.late && new Date(r.began).toDateString() === new Date(was[0].began).toDateString()) was.push(r); else all.push([r]); return all }, [])
/// Next to it: when it starts, what would have started it last week, and everything it did.
function Side({ a, d, week, next, changed }: { a: Automation | null; d: AutoPlan; week: Week | null; next: string | null; changed: boolean }) {
  const { runs, more, next: older } = useRuns(a?.id ?? '', 25), [open, setOpen] = useState<Id | null>(null), r = a?.running, t = r?.task ? world.tasks.get(r.task) : undefined
  const free = runs?.filter((x) => x.state === 'nothing').length ?? 0, days = next && day(next), n = week?.week.length ?? 0, of = runs?.find((x) => x.used_of)?.used_of
  const head = a && !a.on && !changed ? [a.paused ? 'Savrion switched it off' : 'It’s off', a.paused ?? 'It only starts when you press Run it now'] : next ? [`Next ${/^to/.test(days!) ? days : `on ${days}`}`, `${far(next)}, at ${hour(next)}`] : [whole(d.starts), d.starts.on === 'files' ? `After ${d.starts.quiet} quiet ${d.starts.quiet === 1 ? 'minute' : 'minutes'}` : d.starts.on === 'task' ? 'Only tasks you started yourself' : d.starts.on === 'github' ? 'What happens while this computer is off or asleep starts when it’s back' : '']
  return <>
    <h2>{head[0]}</h2><p>{head[1]}</p>
    {a && !changed && a.plan.starts.on === 'github' && <Asks a={a} />}
    {a && !r && a.waiting > 0 && <p>{a.waiting === 1 ? 'One run waits' : `${a.waiting} runs wait`}</p>}
    {r && <><h3>Now</h3><button type="button" className="au-h" aria-disabled={!t || undefined} onClick={() => t && openTask(t)}><Mark s={r.state === 'waiting' ? 'ask' : 'work'} /><span><b title={r.text}>{r.state === 'waiting' ? line(r.text) || 'Waits for your answer' : r.state === 'looking' ? 'Looking for work' : 'Working now'}</b><small>since {listed(r.began)}{t ? ', open its task' : ''}{a!.waiting > 0 ? `. ${a!.waiting === 1 ? 'One more run waits' : `${a!.waiting} more runs wait`}` : ''}</small></span></button></>}
    {free > 0 && runs && <div className="au-cost"><Ring p={(free / runs.length) * 100} z={40} w={4}>{free}</Ring><span><b>{free} of {count(runs.length, 'run')} cost nothing</b><small>The command found nothing to do</small></span></div>}
    {week && d.starts.on !== 'hand' && <><h3>{n ? `Last week it would have started ${n === 1 ? 'once' : `${n} times`}` : 'Last week it wouldn’t have started'}</h3>
      {week.note && n > 0 && <p className="dim">{week.note}</p>}
      <ul className="au-wk">{week.week.slice(-7).reverse().map((m, i) => <li key={m.at + i}><span>{listed(m.at)}</span>{m.what && <span title={m.what}>{shownName(m.what)}</span>}</li>)}</ul>{n > 7 && <p className="dim">and {n - 7} earlier</p>}</>}
    {runs && runs.length > 0 && <><h3>Runs</h3>{together(runs).map(([x, ...rest]) => { const same = [x, ...rest]; return <div key={x.id}><button type="button" className={cx('au-h', x.state === 'nothing' && 'calm')} aria-expanded={open === x.id} onClick={() => setOpen(open === x.id ? null : x.id)}>{runSign(x)}<span><b title={x.text}>{line(x.text)}{same.length > 1 ? `, ${same.length} runs` : ''}</b><small>{same.length > 1 ? `${listed(same.at(-1)!.began)} to ${hour(x.began)}` : listed(x.began)}{x.late ? `, ${lateWords(x)}` : ''}{leftWords(x) && <>, <b className="au-left">{leftWords(x)}</b></>}</small></span><em>{used(x)}</em></button>{open === x.id && <Details r={x} />}</div> })}
      {of && <p className="au-of">share of {agentName(d.agent)}’s {of.toLowerCase()}</p>}
      {more && <B k="gho" onClick={older}>Show older</B>}</>}
  </>
}
