import { type ReactNode, Suspense, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { startupLabel } from './startup-label'
import { appShortcut, shortcutLabel } from './command'
import { openFeedback, repo } from './feedback-open'
import { tell } from './ask'
import { howToSetUp, notThere } from './composer'
import { Accents, BackPick, Glass, HERE, hints, IconPick, LogoPick, Look, PlanetPick, skinNames } from './look'
import { SideTop, TitleBar } from './frame'
import { AgentLogo, B, count, cx, Icon, lineOf, Mark, Menu } from './kit/kit'
import { Empty } from './kit/empty'
import { Planet } from './kit/planet'
import { copy } from './md'
import { part, piece } from './part'
import './setpages.css'
import { useRules } from './setdata'
import { type Picture } from './colour'
import { addProject } from './start'
import { Block, Found, Into, Line, PaletteIcon, Reset, Seg, Select, Switch } from './setkit'
import { OwnStarts, StartsWith, useNext } from './set-start'
import { GetClaude, GetCodex, SignB, SignHow, SignMore } from './signs'
import { agentName, agentPrefs, shell, useSignal, useWorld } from './store'
import { bindingOf, change, pressedKeys, type Settings as Chosen, settings, sizes, standard, useSettings } from './theme'
import { timeAt } from './times'
import { asKeys, fonts, keyList, refused, sameKeys, type Shortcut as Short, shortcuts } from './themeset'
import { shownName } from './shown'
import type { AgentInfo, Id } from './types'
import { planNow, usageTitle, useUsageNow } from './usage'
import { go as goTo, isLight, narrow, say, type SetPage as Page, set, themes, useLayer, useUi, view } from './ui'

// The other pages come in files of their own, read as soon as the settings open.
const Models = part(() => import('./set-models').then((m) => m.Models)), Rules = part(() => import('./set-rules').then((m) => m.Rules)), Usage = part(() => import('./set-usage').then((m) => m.Usage))
const Resources = part(() => import('./set-resources').then((m) => m.Resources)), Privacy = part(() => import('./set-privacy').then((m) => m.Privacy)), Project = part(() => import('./set-project').then((m) => m.Project))
const General = part(() => import('./set-general').then((m) => m.General))
const Support = part(() => import('./set-support').then((m) => m.Support))
const OldPage = part(() => import('./set-old').then((m) => m.OldPage))
const Allowed = part(() => import('./set-allowed').then((m) => m.Allowed))
const Computers = part(() => import('./set-computers').then((m) => m.Computers))
const Accounts = part(() => import('./set-accounts').then((m) => m.Accounts))
const PayRow = part(() => import('./pays').then((m) => m.PayRow))
const More = part(() => import('./set-agents').then((m) => m.More))
const AgentsNewRow = part(() => import('./agents-new').then((m) => m.AgentsNewRow))
// A screen of its own beside your work, and here a page of the settings.
const Plugins = part(() => import('./plugins').then((m) => m.Plugins))
const CheckB = part(() => import('./set-agents').then((m) => m.CheckB))
const RuleRow = part(() => import('./set-rules').then((m) => m.RuleRow))

// ---------- what can be set

/// `words`: other names that people search for.
type Row = { page: 'look' | 'layout'; group: string; t: string; tag?: string; hint?: string; icon: Picture; words: string; ui: ReactNode }
const faces = (kind: 'chat' | 'code', own: string) => (): [string, ReactNode][] => [[own, own], ...fonts(kind).map((f): [string, ReactNode] => [f, <span style={{ fontFamily: `'${f}'` }}>{f}</span>])]
const rows = (s: Chosen): Row[] => [
  { page: 'look', group: 'Look', t: 'Theme', icon: 'palette', words: `${skinNames.system} system dark light night day black white paper oled warm cream nebula fjord moss purple blue green`, ui: <Select label="Theme" value={skinNames[s.theme]} of={() => themes.map((k) => [skinNames[k], skinNames[k]])} set={(t) => change({ theme: themes.find((k) => skinNames[k] === t)! })} /> },
  { page: 'look', group: 'Look', t: 'Colour', hint: hints.colour, icon: 'palette', words: 'accent color custom hue your own colour logo violet ocean aurora gold ember rose moon purple blue green pink grey', ui: <Accents /> },
  { page: 'look', group: 'Look', t: 'Planet', hint: hints.planet, icon: 'moon', words: 'sidebar background sun horizon decoration', ui: <PlanetPick /> },
  { page: 'look', group: 'Look', t: 'Logo', tag: HERE, hint: hints.logo, icon: 'photo', words: 'icon picture brand mark own image', ui: <LogoPick /> },
  { page: 'look', group: 'Look', t: 'App icon', hint: hints.icon, icon: 'app', words: 'taskbar tray icon background white dark automatic none alt tab windows', ui: <IconPick /> },
  { page: 'look', group: 'Look', t: 'Background', tag: HERE, hint: hints.back, icon: 'photo', words: 'wallpaper picture image photo own planet aurora dawn', ui: <BackPick /> },
  { page: 'look', group: 'Look', t: 'Glass', hint: hints.glass, icon: 'glass', words: 'transparent transparency translucent blur opacity see through', ui: <Glass /> },
  { page: 'look', group: 'Look', t: 'Turn glass off on battery', icon: 'glass', words: 'power laptop energy', ui: <Switch label="Turn glass off on battery" on={s.battery} set={(battery) => change({ battery })} /> },
  { page: 'layout', group: 'Text', t: 'Text size', icon: 'font', words: 'font larger smaller big small zoom', ui: <Select label="Text size" value={s.text} of={() => sizes.map((n) => [n, n === standard.text ? `${n}, normal` : n])} set={(text) => change({ text })} /> },
  { page: 'layout', group: 'Text', t: 'Chat font', hint: 'For messages and the box you type in', icon: 'chat', words: 'font family typeface letters', ui: <Select label="Font of the chat" value={s.chat || 'Geist'} of={faces('chat', 'Geist')} set={(f) => change({ chat: f === 'Geist' ? '' : f })} /> },
  { page: 'layout', group: 'Text', t: 'Code font', icon: 'code', words: 'font family typeface letters mono', ui: <Select label="Font of code" value={s.code || 'Geist Mono'} of={faces('code', 'Geist Mono')} set={(f) => change({ code: f === 'Geist Mono' ? '' : f })} /> },
  { page: 'layout', group: 'Text', t: 'Code colours', icon: 'palette', words: 'syntax highlighting colors code', ui: <Select label="Code colours" value={syntaxNames[s.syntax]} of={() => Object.values(syntaxNames).map((x) => [x, x])} set={(x) => change({ syntax: (Object.keys(syntaxNames) as Chosen['syntax'][]).find((k) => syntaxNames[k] === x)! })} /> },
  { page: 'layout', group: 'Text', t: 'Contrast', hint: 'High makes the grey text brighter', icon: 'contrast', words: 'readable brighter grey gray soft high accessibility', ui: <Seg label="Contrast" value={s.contrast} of={[['soft', 'Soft'], ['normal', 'Normal'], ['high', 'High']]} set={(contrast) => change({ contrast })} /> },
  { page: 'layout', group: 'Layout', t: 'Sidebar', icon: 'sidebar', words: 'left right side mirror swap other side window layout', ui: <Seg label="Sidebar" value={s.sidebar} of={[['left', 'Left'], ['right', 'Right']]} set={(sidebar) => change({ sidebar })} /> },
  { page: 'layout', group: 'Layout', t: 'Rows', icon: 'rows', words: 'density compact roomy spacing height', ui: <Seg label="Rows" value={s.rows} of={[['compact', 'Compact'], ['normal', 'Normal'], ['roomy', 'Roomy']]} set={(rows) => change({ rows })} /> },
  { page: 'layout', group: 'Layout', t: 'Chat width', hint: 'Full suits wide tables and code', icon: 'width', words: 'narrow wide window', ui: <Seg label="Chat width" value={s.width} of={[['narrow', 'Narrow'], ['normal', 'Normal'], ['full', 'Full']]} set={(width) => change({ width })} /> },
  { page: 'layout', group: 'Layout', t: 'Corners', icon: 'corner', words: 'round sharp square radius edges', ui: <Seg label="Corners" value={s.corners} of={[['sharp', 'Sharp'], ['normal', 'Normal'], ['round', 'Round']]} set={(corners) => change({ corners })} /> },
  { page: 'layout', group: 'Time', t: 'Clock', hint: 'Automatic follows this computer', icon: 'clock', words: 'time 12 24 hour am pm format region', ui: <Seg label="Clock" value={s.hours} of={[['auto', 'Automatic'], ['12', '12-hour'], ['24', '24-hour']]} set={(hours) => change({ hours })} /> },
  { page: 'layout', group: 'Time', t: 'Clock in the title bar', hint: 'In full screen the system clock is hidden', icon: 'clock', words: 'time clock hour full screen title bar', ui: <Seg label="Clock in the title bar" value={s.clock} of={[['full', 'In full screen'], ['always', 'Always'], ['off', 'Off']]} set={(clock) => change({ clock })} /> },
  { page: 'layout', group: 'Time', t: 'Times in lists', hint: 'In the sidebar and the overview', icon: 'clock', words: 'time clock ago minutes hours date', ui: <Seg label="Times in lists" value={s.times} of={[['ago', '12m'], ['clock', timeAt(14 * 60 + 8)]]} set={(times) => change({ times })} /> },
  { page: 'layout', group: 'Motion', t: 'Motion', hint: 'Less keeps only the soft fades', icon: 'motion', words: 'animation movement reduce off calm', ui: <Seg label="Motion" value={s.motion} of={[['full', 'Full'], ['less', 'Less'], ['off', 'Off']]} set={(motion) => change({ motion })} /> },
  { page: 'layout', group: 'Motion', t: 'Answers appear', icon: 'chat', words: 'stream streaming word typing live writing at once', ui: <Seg label="Answers appear" value={s.answers} of={[['words', 'Word by word'], ['once', 'All at once']]} set={(answers) => change({ answers })} /> },
]
const syntaxNames: Record<Chosen['syntax'], string> = { theme: 'Same as the theme', few: 'Only comments and text', off: 'None' }
const usual = (page: Page): Partial<Chosen> => { const { theme, accent, planet, glass, back, battery, logo, logoName, icon, text, chat, code, rows, width, motion } = standard; return page === 'look' ? { theme, accent, planet, glass, back, battery, logo, logoName, icon } : { text, chat, code, rows, width, motion, contrast: standard.contrast, corners: standard.corners, times: standard.times, syntax: standard.syntax, answers: standard.answers, clock: standard.clock, hours: standard.hours, sidebar: standard.sidebar } }

const Layout = () => {
  const all = rows(useSettings()).filter((r) => r.page === 'layout')
  return <div className="set-in">{[...new Set(all.map((r) => r.group))].map((g) => <Block key={g} t={g}>{all.filter((r) => r.group === g).map((r) => <Line key={r.t} r={r} />)}</Block>)}</div>
}

// ---------- Shortcuts

const Caps = ({ k }: { k: string }) => <span className="keys">{shortcutLabel(k).split(' ').map((x, i) => (x === 'or' || x === 'to' ? <i key={i}>{x}</i> : <kbd key={i}>{x}</kbd>))}</span>
const put = (s: Short, k: string) => { const keys = { ...settings.keys }; if (k === s.k) delete keys[s.id]; else keys[s.id] = k; change({ keys }) }
/// One shortcut. A click asks for new keys, in place.
function Shortcut({ s, q }: { s: Short; q?: string }) {
  useSettings()
  const [on, setOn] = useState(false), [why, setWhy] = useState<string | null>(null), k = bindingOf(s.id), twice = sameKeys(s)
  const row = useRef<HTMLDivElement>(null), button = useRef<HTMLButtonElement>(null), asked = useRef(false)
  const close = () => { setOn(false); setWhy(null) }
  useLayoutEffect(() => { if (on) row.current!.focus(); else if (asked.current && (!document.activeElement || document.activeElement === document.body)) button.current?.focus(); asked.current = on }, [on])
  useEffect(() => {
    if (!on) return
    const key = (e: KeyboardEvent) => {
      if (!appShortcut(e) || (e.key === 'Tab' && !e.ctrlKey && !e.altKey)) return
      e.stopImmediatePropagation()
      // The buttons in this row still work with the keyboard.
      if ((e.target as Element).closest?.('button') && (e.key === 'Enter' || e.key === ' ')) return
      e.preventDefault()
      const now = pressedKeys(e)
      if (!now) return
      if (now === 'Esc') return close()
      if (now === 'Backspace' || now === 'Delete') { put(s, ''); return close() }
      const keys = asKeys(s, now)
      if (!keys) return setWhy(`Press them with a number, such as ${/^Mac/i.test(navigator.platform) ? 'Cmd Shift 1' : 'Alt Shift 1'}`)
      const no = keys === s.k ? null : refused(s, now)
      if (no) return setWhy(no)
      put(s, keys); close()
    }
    const out = (e: PointerEvent) => { if (!row.current?.contains(e.target as Node)) close() }
    addEventListener('keydown', key, true); addEventListener('pointerdown', out, true)
    return () => { removeEventListener('keydown', key, true); removeEventListener('pointerdown', out, true) }
  }, [on])
  const note = twice.length ? <small><Mark s="warn" z={12} />{`Same as ${twice.map((o) => o.t).join(' and ')}`}</small> : k !== s.k ? <small>{`It was ${shortcutLabel(s.k)}`}</small> : null
  const name = <span><Found t={s.t} q={q} />{note}</span>, now = k ? <Caps k={k} /> : <span className="unset">Not set</span>
  if (s.fixed) return <div className="sc" title="These keys are fixed">{name}{now}</div>
  if (!on) return <button ref={button} type="button" className="sc" title="Change these keys" onClick={() => setOn(true)}>{name}{now}</button>
  return <div ref={row} className="sc ask-k" data-keys tabIndex={-1} role="group" aria-label={`New keys for ${s.t}`}>
    <span>{s.t}<small role="status">{why ? <><Mark s="warn" z={12} />{why}</> : 'Press the new keys'}</small></span>
    {k !== s.k && <B h={26} onClick={() => { put(s, s.k); close() }}>{`Back to ${shortcutLabel(s.k)}`}</B>}{k && <B k="gho" h={26} onClick={() => { put(s, ''); close() }}>No keys</B>}<B k="gho" h={26} icon="x" lab="Keep them as they are, Esc" onClick={close} /></div>
}
function Find({ label, hint, q, set, keys, done }: { label: string; hint: string; q: string; set: (q: string) => void; keys?: boolean; done?: () => void }) {
  const el = useRef<HTMLInputElement>(null)
  return <label className={cx('set-find', q && 'full')} data-keys={keys ? '' : undefined}><Icon n="search" /><input ref={el} aria-label={label} placeholder={hint} title={hint} value={q} spellCheck={false} onChange={(e) => set(e.target.value)}
    onKeyDown={(e) => {
      if (!appShortcut(e.nativeEvent)) return
      if (e.key === 'Enter') return done?.()
      // Pressing the keys themselves also finds them.
      const k = keys ? pressedKeys(e.nativeEvent) : ''
      if (/^(Ctrl|Alt) |^(Shift )?F\d/.test(k) && !/^Ctrl [ACVX]$/.test(k)) { e.preventDefault(); e.stopPropagation(); set(shortcutLabel(k)) }
    }} />{q && <B k="gho" h={24} icon="x" lab="Clear" onClick={() => { set(''); el.current!.focus() }} />}</label>
}
function fits(s: Short, f: string) {
  // Keep the final plus in Ctrl++, and compare against what is printed on the keycaps.
  const chord = f.replace(/\b(ctrl|cmd|shift|alt|option)\s*\+\s*(?=\S)/g, '$1 ').replace(/ -$/, ' −')
  return s.t.toLowerCase().includes(f) || shortcutLabel(bindingOf(s.id)).toLowerCase().startsWith(chord)
}
function Keys() {
  const [q, setQ] = useState(''), f = q.trim().toLowerCase()
  useSettings(); useLayer(() => setQ(''), q !== '')
  const cols = keyList.map((c) => c.map((p) => ({ ...p, list: p.list.filter((s) => !f || fits(s, f)) })).filter((p) => p.list.length)).filter((c) => c.length)
  return <div className="set-in">
    <div className="keys-t"><Find label="Search shortcuts" hint="Search, or press a key combination" q={q} set={setQ} keys /><Reset to={{ keys: {} }}>Reset all</Reset></div>
    <div className="keys-c">{cols.flat().map((p) => <section key={p.name} aria-label={p.name}><h2>{p.name}</h2>{p.list.map((s) => <Shortcut key={s.id} s={s} />)}</section>)}</div>
    {!cols.length && <Empty k="low" live t={`Nothing found for “${q.trim()}”`} help="No shortcut has that name or those keys." act={<B h={30} icon="x" onClick={() => setQ('')}>Clear the search</B>} />}
    <p className="set-foot"><span>Click a row to change its keys. Single letters only work while you aren’t typing</span></p>
  </div>
}

// ---------- Agents and models

const fullName = (a: AgentInfo) => (a.kind === 'claude' ? 'Claude Code' : agentName(a.kind))
const ready = (a: AgentInfo) => a.version !== null && a.signed_in !== false
/// An agent that is ready: how much of its plan is used, the model and effort new tasks start with, and whether new tasks use it at all.
function Ready({ a, q, check, account }: { a: AgentInfo; q?: string; check: () => void; account?: () => void }) {
  useSignal(agentPrefs.s); useUsageNow()
  const [menu, setMenu] = useState(false), all = useWorld().agents, name = fullName(a)
  const u = planNow(a), off = agentPrefs.off.includes(a.kind)
  const turn = (on: boolean) => {
    if (!on && !all.some((x) => x.kind !== a.kind && ready(x) && !agentPrefs.off.includes(x.kind))) { say('One agent stays on for new tasks'); return }
    agentPrefs.set({ off: on ? agentPrefs.off.filter((k) => k !== a.kind) : [...agentPrefs.off, a.kind] })
  }
  return <div className={cx('agent ag', off && 'off')}><AgentLogo a={a.kind} z={20} /><span><b><Found t={name} q={q} /></b>{a.version && <i>{a.version}</i>}</span>
    <span className="use" title={u ? usageTitle(a) : undefined}>{u ? <span className={u.tone ? `use-${u.tone}` : undefined}>{u.line}</span> : a.signed_in ? 'Signed in' : 'Sign-in shows with the first task'}</span>
    <StartsWith a={a} own={!!account} />
    <span className="drop down"><B k="gho" icon="ellipsis" lab={`More for ${name}`} aria-haspopup="menu" aria-expanded={menu} onClick={() => setMenu(!menu)} />
      {menu && <Menu className="end" label={`More for ${name}`} close={() => setMenu(false)} items={[...(account && !a.accounts?.length ? [{ t: 'Add an account', icon: 'plus' as const, do: account }] : []), { t: 'Check again', icon: 'refresh-cw', do: check }, { t: 'Copy the version', icon: 'copy', do: () => copy(`${name} ${a.version ?? ''}`.trim()) }]} />}</span>
    <span className="ag-sw" title="Off: not offered for new tasks. Stop ends work in progress"><Switch label={`Use ${name} for new tasks`} on={!off} set={turn} /></span></div>
}
const Agent = ({ a, q, check }: { a: AgentInfo; q?: string; check?: () => Promise<void> }) => {
  const m = a.models.map((x) => x.name)
  return <div className="agent"><AgentLogo a={a.kind} z={20} /><span><b><Found t={fullName(a)} q={q} /></b>{a.version && <i>{a.version}</i>}</span>
    {ready(a) ? <span>{a.signed_in ? 'Signed in' : 'Sign-in shows with the first task'}</span> : <span className="not"><Mark s="warn" z={12} />{notThere(a)}</span>}
    {ready(a) ? <span title={m.join(', ')}>{m.length > 3 ? `${m.slice(0, 2).join(', ')} and ${m.length - 2} more` : m.join(', ')}</span>
      : <span>{a.version === null ? a.kind === 'codex' && !a.found ? <>Install Codex CLI, then check again. <GetCodex /></> : a.kind === 'claude' && !a.found ? <>{a.old ? 'Install or update' : 'Install'} Claude Code, then check again. <GetClaude /></> : <>{howToSetUp(a)} {check && a.found && <CheckB check={check} />}</> : <><SignHow a={a} /><SignB a={a} h={28} /><SignMore a={a} /></>}</span>}</div>
}
/// Claude Code or Codex: its row, what it costs when a key pays, and its accounts. Add an account is in its menu.
function Mine({ a, check }: { a: AgentInfo; check: () => void }) {
  const [adding, setAdding] = useState(false), many = a.kind === 'claude' || a.kind === 'codex'
  return <><Ready a={a} check={check} account={many ? () => setAdding(true) : undefined} />{(a.key || a.old) && <PayRow a={a} />}{many && <Accounts a={a} adding={adding} done={() => setAdding(false)} />}</>
}
/// What each agent asks of you, side by side. The same window as at the first start.
const Compare = piece(() => import('./firstrun').then((m) => m.Compare))
// Show the switches and account rows together so loading a row cannot move a switch under the pointer.
function Agents() {
  const w = useWorld(), [wait, setWait] = useState(false), [done, setDone] = useState(false), mine = w.agents.filter((a) => !a.acp), good = mine.filter(ready), bad = mine.filter((a) => !ready(a))
  const check = async () => { setWait(true); setDone(false); const r = await tell({ cmd: 'agents.check', args: {} }); setWait(false); setDone(!!r) }
  useEffect(() => { if (!done) return; const t = setTimeout(() => setDone(false), 4000); return () => clearTimeout(t) }, [done])
  // Looking again is one quiet text button; what each agent needs is a row at the end of the page.
  const [compare, setCompare] = useState(false), next = useNext()
  const act = <span className="set-acts"><span role="status" className="set-st">{wait ? 'Checking' : done ? 'Checked just now' : ''}</span>
    <B k="gho" off={wait} onClick={() => void check()}>Check again</B></span>
  return <div className="set-in">
    {good.length > 0 && <Block t="Ready to work" note={next} act={act}>
      {good.map((a) => <Mine key={a.kind} a={a} check={() => void check()} />)}
      <OwnStarts />
      <AgentsNewRow />
      <Into page="models" t="How each model did in your projects" />
    </Block>}
    {(bad.length > 0 || !good.length) && <Block t="Not ready yet" act={!good.length && act}>{bad.length ? bad.map((a) => <Agent key={a.kind} a={a} check={check} />) : <p className="nothing-s">No agent was found on this computer. Install Claude Code or Codex, then check again.</p>}</Block>}
    <More check={check} />
    <div className="block-b agent-needs"><button type="button" className="ln to" onClick={() => setCompare(true)}><span className="ln-t" title="How to install it, how you sign in and what you pay through"><b>What each agent needs</b></span><Icon n="chevron-right" z={12} className="dim" /></button>
      <Into page="computers" t="Other computers" note="Where a task can run too, over ssh" /></div>
    {compare && <Compare close={() => setCompare(false)} />}
  </div>
}

// ---------- the whole

// Local line icons for the settings sidebar, from Lucide.
const lines = { usage: '<path d="M5 21v-6M12 21V3M19 21V9"/>', resources: '<rect width="16" height="16" x="4" y="4" rx="4"/><rect width="6" height="6" x="9" y="9" rx="2"/><path d="M9 1.500V4M15 1.500V4M9 20v2.500M15 20v2.500M1.500 9H4M1.500 15H4M20 9h2.500M20 15h2.500"/>' }
const Line18 = ({ n }: { n: keyof typeof lines }) => <svg aria-hidden className="i" width="18rem" height="18rem" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={lineOf(18)} strokeLinecap="round" strokeLinejoin="round" dangerouslySetInnerHTML={{ __html: lines[n] }} />
/// A line between groups, as in the design. `finds`: what a page has, for the search, with other names for it, and which of the plugins it is.
/// `in`: it opens from a line on that page, so it isn't in the list itself. `find`: only for the search, it has its own place in the app.
type Nav = { page: Page; t: string; icon?: ReactNode; gap?: boolean; in?: Page; find?: boolean; finds?: [string, string, string?][] }
const nav: Nav[] = [
  { page: 'general', t: 'General', icon: <Icon n="settings" z={18} />, finds: [[startupLabel(), 'autostart startup boot sign in login tray background automations restart'], ['Notification sounds', 'mute quiet alerts silent'], ['Go on with work after a restart', 'continue resume crash update restart by itself again'], ['Look for new versions', 'update upgrade newer version check release automatic'], ['Open files in', 'editor vs code cursor visual studio webstorm jetbrains sublime zed notepad program'], ['Enter while an agent works', 'send message queue steer line up wait after step until done default'], ['Copies of the code', 'worktree disk space drive free storage folder size']] },
  { page: 'look', t: 'Appearance', icon: <PaletteIcon /> }, { page: 'keys', t: 'Shortcuts', icon: <Icon n="keyboard" z={18} /> },
  { page: 'agents', t: 'Agents and models', icon: <Icon n="bot" z={18} />, gap: true, finds: [['Model and effort of new tasks', 'models default what new tasks start with opus gpt sonnet low medium high max subagent'], ['What each agent needs', 'agents install sign in pay plan key subscription compare'], ['Keep Claude Code and Codex up to date', 'automatic update upgrade newest version by itself']] },
  { page: 'allowed', t: 'Permissions', icon: <Icon n="shield-check" z={18} />, finds: [['How much an agent may decide', 'full access automatic ask me plan first mode setting approvals yolo default new tasks'], ['What runs without asking', 'always allow allowed commands permission remove sites edits']] },
  { page: 'rules', t: 'Rules', icon: <Icon n="list-checks" z={18} />, finds: [['Rules for every agent', 'instructions custom prompt always never language memory'], ['CLAUDE.md and AGENTS.md of your projects', 'claude.md agents.md project files instructions read']] },
  { page: 'usage', t: 'Usage', icon: <Line18 n="usage" />, gap: true, finds: [['How full your plans are', 'limits 5 hours week percent left runs out reset subscription plan'], ['What used your plans', 'tokens tasks cost per day chart history answers']] },
  { page: 'resources', t: 'Storage and memory', icon: <Line18 n="resources" />, finds: [['Rescued files', 'kept after a delete deleted files put back restore recover bin trash kept rescued full'], ['Space on the drive', 'resources disk space free storage full copies of the code worktree'], ['What each task takes of this computer', 'resources memory ram cpu processor disk space slow sleep performance']] },
  { page: 'privacy', t: 'Privacy', icon: <Icon n="lock" z={18} />, finds: [['What leaves this computer', 'privacy data sent tracking telemetry anthropic openai crash'], ['What is kept here', 'chats storage size folder delete history files export'], ['What is kept out of chats', 'env secrets passwords keys tokens hidden']] },
  { page: 'models', t: 'How each model did', in: 'agents', finds: [['How each model did in your projects', 'models compare best winner opus gpt sonnet merged checks quality score']] },
  { page: 'computers', t: 'Other computers', in: 'agents', finds: [['Other computers where tasks can run', 'ssh remote server machine host wsl linux ubuntu mac cloud add a computer key']] },
  { page: 'old', t: 'Bring chats over', in: 'general', finds: [['Projects and chats of Claude Code and Codex', 'import old chats sessions history migrate t3 code move other app']] },
  { page: 'support', t: 'Help and support', in: 'general',
    finds: [['Report a problem', 'bug issue crash feedback broken'], ['Ask a question', 'discussions community forum help'],
      ['Star Savrion on GitHub', 'support help contribute open source'],
      ['Read the guide', 'docs documentation faq manual how'], ['Copy the versions', 'version about system info diagnostics build']] },
  { page: 'plugins', t: 'Plugins', find: true, finds: [['Apps, skills and plugins of your agents', 'mcp servers server skill plugin extension connector connections tools slash command add install switch off'],
    ['Pictures with OpenAI', 'connections image generation make images openai api key service add limit', 'service:openai'], ['Pictures and models of OpenRouter', 'connections image generation make images openrouter api key models service add limit', 'service:openrouter'], ['Reading aloud with ElevenLabs', 'connections voice elevenlabs api key speech text to speech tts service add limit', 'service:elevenlabs']] },
]
const listed = nav.filter((x) => !x.in && !x.find), nameOf = (p: Page) => nav.find((x) => x.page === p)!.t
/// For Search: every page and what it has, with other words for it.
export const settingsIndex = (): { page: Page; t: string; where: string; words: string; plug?: string }[] => [
  ...nav.map((x) => ({ page: x.page, t: x.t, where: nameOf(x.in ?? x.page), words: (x.finds ?? []).map((y) => y.slice(0, 2).join(' ')).join(' ') })),
  ...nav.flatMap((x) => (x.finds ?? []).map(([t, words, plug]) => ({ page: x.page, t, where: nameOf(x.in ?? x.page), words, plug }))),
  ...rows(settings).map((r) => ({ page: r.page, t: r.t, where: r.page === 'look' ? 'Appearance' : 'Text and layout', words: `${r.group} ${r.hint ?? ''} ${r.words}` })),
]
type Open = (p: Page, project?: Id) => void
const Tabs = ({ page, open }: { page: Page; open: Open }) => <Seg tabs label="Appearance" value={page as 'look' | 'layout'} of={[['look', 'Look'], ['layout', 'Text and layout']]} set={open} />

/// Takes the place of the sidebar and the chat. `open` goes to another page, `leave` goes back to the work.
export function Settings({ page, project, open, leave }: { page: Page; project?: Id; open: Open; leave: () => void }) {
  const s = useSettings(), u = useUi(), w = useWorld(), over = narrow(), [q, setQ] = useState(''), f = q.trim().toLowerCase(), look = page === 'look' || page === 'layout', light = isLight()
  const box = useRef<HTMLElement>(null), rules = useRules(), [every, setEvery] = useState(false), p = project ? w.projects.get(project) : undefined
  useEffect(() => { for (const x of [General, Models, Allowed, Rules, RuleRow, Usage, Resources, Privacy, Project, OldPage]) void x.read().catch(() => {}) }, [])
  useLayer(leave); useLayer(() => setQ(''), q !== ''); useLayer(() => set('over', null), over && u.over === 'side')
  useLayoutEffect(() => { box.current?.scrollTo(0, 0) }, [page, project, !f])
  const to: Open = (p, id) => { setQ(''); set('over', null); open(p, id) }
  const hit = f ? {
    look: rows(s).filter((r) => [r.t, r.hint ?? '', r.words].some((x) => x.toLowerCase().includes(f))), keys: shortcuts.filter((x) => fits(x, f)),
    agents: w.all.filter((a) => [fullName(a), 'sign in account version models add an agent acp', ...a.models.map((m) => m.name)].some((x) => x.toLowerCase().includes(f))),
    rules: (rules ?? []).filter((r) => r.text.toLowerCase().includes(f)), projects: [...w.projects.values()].filter((x) => x.name.toLowerCase().includes(f) || x.folder.toLowerCase().includes(f)),
  } : null
  // The desktop returns null where General has no sound switch. Check once per search, not per keystroke.
  const [hasSounds, setHasSounds] = useState(false), searching = !!f
  useEffect(() => {
    if (!searching) return
    let active = true
    void shell()?.notificationSounds?.().then(v => { if (active) setHasSounds(v !== null) },
      () => { if (active) setHasSounds(false) })
    return () => { active = false }
  }, [searching])
  const finds = (x: Nav) => (x.finds ?? []).filter((y) => (hasSounds || y[0] !== 'Notification sounds') && [x.t, y[0], y[1]].some((z) => z.toLowerCase().includes(f)))
  const hits = (x: Nav) => (!hit ? 0 : x.page === 'look' ? hit.look.length : x.page === 'keys' ? hit.keys.length : finds(x).length + (x.page === 'agents' ? hit.agents.length : 0) + (x.page === 'rules' ? hit.rules.length : 0))
  /// A page and what opens from it: one group in the search, one number in the list.
  const family = (x: Nav) => [x, ...nav.filter((y) => y.in === x.page)], found = (x: Nav) => family(x).flatMap((y) => finds(y).map((z) => ({ page: y.page, t: z[0], plug: z[2] })))
  const sum = hit ? nav.reduce((n, x) => n + hits(x), hit.projects.length) : 0
  const title = hit ? (sum ? `${count(sum, 'setting')} with “${q.trim()}”` : 'Settings') : page === 'layout' ? 'Appearance' : page === 'project' ? (p ? shownName(p.name) : 'Project') : `${nav.find((x) => x.page === page)!.t}${page === 'rules' && p ? ` for ${shownName(p.name)}` : ''}`
  const work = [...w.projects.values()].sort((a, b) => b.used.localeCompare(a.used)), few = every || work.length <= 6 ? work : work.filter((x, i) => i < 5 || (page === 'project' && x.id === project))
  // A page that opens from a line of another: the way back stands above its title. It has the focus when you come in, and the line has it when you go back.
  const up = nav.find((x) => x.page === page)?.in, was = useRef(page)
  useEffect(() => {
    const from = was.current; was.current = page
    if (from === page) return
    const el = up === from ? '.set-up' : nav.find((x) => x.page === from)?.in === page ? `[data-into=${from}]` : null
    if (el) box.current?.querySelector<HTMLElement>(el)?.focus()
  }, [page])
  // It has its own title and buttons in the bar of the window. A search shows what it found instead.
  const now = view(), plugins = !hit && page === 'plugins'
  // The title stands on the page, in the column, with what belongs to the whole page on its right.
  const tabs = !hit && look && <Tabs page={page} open={open} />, back = !hit && look && <Reset icon="undo-2" to={usual(page)}>Back to default</Reset>
  const go = (p: Page) => <B k="gho" h={26} after={<Icon n="chevron-right" z={12} className="dim" />} onClick={() => to(p)}>Open page</B>
  // On the right the sidebar also comes last in the page, so that Tab goes the way you see.
  const side = (over ? u.over === 'side' : u.side) && <>{over && <div className="scrim side" onPointerDown={() => set('over', null)} />}
      <aside className={cx('side', over && 'over')} aria-label="Settings" data-part="side">
        <SideTop />
        <button type="button" className="nav" onClick={leave}><Icon n="arrow-left" z={18} /><span>Back</span><small>Esc</small></button>
        <Find label="Search settings" hint="Search settings" q={q} set={setQ} done={() => { if (f) set('over', null) }} />
        <nav className="side-l" aria-label="Pages">{listed.map((x) => {
          const on = !hit && (x.page === page || x.page === up || (x.page === 'look' && look)), n = family(x).reduce((k, y) => k + hits(y), 0)
          return <button key={x.page} type="button" title={x.t} className={cx('nav', x.gap && 'gap-t', on && 'on', hit && (n ? 'hits' : 'none-of'))} aria-current={on ? (x.page === up ? 'true' : 'page') : undefined} onClick={() => to(x.page)}>{x.icon}<span>{x.t}</span>{n > 0 && <small>{n}</small>}</button>
        })}
          <div className="nav-h">Projects</div>
          {!work.length && <button type="button" className="nav quiet" title="A folder with files you want to work on" onClick={() => void addProject().then((x) => x && to('project', x.id))}><Icon n="folder" z={18} /><span>Open a folder</span></button>}
          {few.map((x) => { const on = !hit && page === 'project' && project === x.id; return <button key={x.id} type="button" title={x.folder} className={cx('nav', on && 'on', hit && (hit.projects.includes(x) ? 'hits' : 'none-of'))} aria-current={on ? 'page' : undefined} onClick={() => to('project', x.id)}><Icon n="folder" z={18} /><span>{shownName(x.name)}</span></button> })}
          {work.length > 6 && <button type="button" className="nav" aria-expanded={every} onClick={() => setEvery(!every)}><Icon n={every ? 'chevron-down' : 'chevron-right'} className="dim" /><span>{every ? 'Fewer projects' : 'All projects'}</span><small>{work.length}</small></button>}
          {look && s.planet === 'both' && <div className="horizon" aria-hidden><div><Planet id="set" w={296} h={300} top={176} R={640} cx={130} sx={204} k={light ? 1.12 : 1} light={light} /></div></div>}</nav>
        {repo && <button type="button" className="nav feed-l" aria-haspopup="dialog" onClick={openFeedback}><Icon n="message-square" z={18} /><span>Send feedback</span></button>}
      </aside></>
  return <>
    {s.sidebar === 'left' && side}
    <main data-part="chat">{plugins ? <Suspense fallback={<TitleBar />}><Plugins item={now.at === 'settings' ? now.item : undefined} /></Suspense> : <>
      <TitleBar />
      <div className="body"><section ref={box} className="set-page scroll">
        <header className="set-h">{up && !hit && <button type="button" className="set-up" onClick={() => to(up)}><Icon n="arrow-left" z={14} /><span>{nameOf(up)}</span></button>}<div className="set-t"><h1 title={title}>{title}</h1></div>{back}{tabs && <div className="set-tabs">{tabs}</div>}</header>
        {hit ? <div className="set-in">
          {hit.look.length > 0 && <Block t="Appearance" act={go(hit.look[0].page)}>{hit.look.map((r) => <Line key={r.t} r={r} q={q.trim()} />)}</Block>}
          {hit.keys.length > 0 && <Block t="Shortcuts" act={go('keys')}>{hit.keys.map((x) => <Shortcut key={x.id} s={x} q={q.trim()} />)}</Block>}
          {nav.filter((x) => !x.in && (found(x).length || (x.page === 'agents' && hit.agents.length) || (x.page === 'rules' && hit.rules.length))).map((x) => <Block key={x.page} t={x.t} act={x.page === 'agents' || x.page === 'rules' ? go(x.page) : undefined}>
            {x.page === 'agents' && hit.agents.map((a) => <Agent key={a.kind} a={a} q={q.trim()} />)}
            {x.page === 'rules' && hit.rules.length > 0 && <Suspense fallback={null}>{hit.rules.map((r) => <RuleRow key={r.id} r={r} q={q.trim()} />)}</Suspense>}
            {found(x).map((y) => <button key={y.page + y.t} type="button" className="ln to" onClick={() => { if (!y.plug) return to(y.page); setQ(''); set('over', null); goTo({ at: 'settings', page: 'plugins', item: y.plug }) }}><span className="ln-t"><b><Found t={y.t} q={q.trim()} /></b></span><Icon n="chevron-right" z={14} className="dim" /></button>)}</Block>)}
          {hit.projects.length > 0 && <Block t="Projects">{hit.projects.map((x) => <button key={x.id} type="button" className="ln to" onClick={() => to('project', x.id)}><span className="ln-t"><b><Found t={shownName(x.name)} q={q.trim()} /></b><span><Found t={shownName(x.folder)} q={q.trim()} /></span></span><Icon n="chevron-right" z={14} className="dim" /></button>)}</Block>}
          {!sum && <Empty k="low" live t={`Nothing found for “${q.trim()}”`} help="Try another word, such as “dark” or “font”." act={<B h={30} icon="x" onClick={() => setQ('')}>Clear the search</B>} />}
        </div> : page === 'look' ? <Look /> : page === 'layout' ? <Layout /> : page === 'keys' ? <Keys /> : <Suspense fallback={<div className="set-in"><p className="dim" role="status">Loading settings…</p></div>}>{page === 'agents' ? <Agents /> : page === 'computers' ? <Computers /> : page === 'general' ? <General /> : page === 'models' ? <Models /> : page === 'allowed' ? <Allowed /> : page === 'rules' ? <Rules key={project} project={project} /> : page === 'usage' ? <Usage /> : page === 'resources' ? <Resources /> : page === 'privacy' ? <Privacy /> : page === 'old' ? <OldPage /> : page === 'support' ? <Support /> : <Project key={project} id={project ?? ''} rules={() => to('rules', project)} leave={() => to('look')} />}</Suspense>}
      </section></div></>}
    </main>
    {s.sidebar === 'right' && side}
  </>
}
