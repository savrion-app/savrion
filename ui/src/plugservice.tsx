import { type CSSProperties, type RefObject, useEffect, useRef, useState } from 'react'
import { tell } from './ask'
import { amount, facts, ServiceLogo } from './connect-facts'
import type { IconName } from './kit/icons'
import { B, count, cx, Dialog, Icon, Mark, usePop } from './kit/kit'
import { Ln, Sec } from './plugkit'
import { Found, Select } from './setkit'
import { shown } from './shown'
import { ask, shell } from './store'
import type { Call, Connection, Connections as All, ConnectChoice, ConnectService, ConnectWhat, Problem, SpendLimit } from './types'
import { say } from './ui'
import './plugservice.css'

/// The apps on the Plugins screen that work with a key of your own: OpenAI, OpenRouter and ElevenLabs. A row in the list, a window
/// that asks for the key, and a page with what you choose, what it costs and where the key is.

export type Put = (all: All) => void
/// Every call about a service gives all of them back.
async function send(call: Call, put: Put, bad?: (p: Problem) => void): Promise<boolean> {
  const r = await tell(call, undefined, bad)
  if (r?.is === 'connections') put(r.connections)
  return !!r
}
const plain = (p: Problem) => shown(p.text)

// What was there last time, so that the list is whole at once when you come back.
let last: All | null = null
export function useServices() {
  const [all, setAll] = useState(last), [err, setErr] = useState('')
  const put = (a: All) => { last = a; setAll(a); setErr('') }
  useEffect(() => {
    const read = () => void ask({ cmd: 'connect.read', args: {} }).then((r) => { if (r.is === 'connections') put(r.connections) }, (p: Problem) => setErr(plain(p)))
    read()
    // What an agent spends meanwhile.
    const t = setInterval(() => { if (!document.hidden) read() }, 10_000)
    return () => clearInterval(t)
  }, [])
  return { all, err, put }
}
/// Right after its window closed: whether it was added there.
export const isAdded = (s: ConnectService) => !!last?.list.find((c) => c.service === s)?.since
export const keyOf = (s: ConnectService) => `service:${s}`
export const nameOf = (s: ConnectService) => facts[s].name
/// Old and new words for it: this was a page of the settings called Connections.
const also: Record<ConnectService, string> = { openai: 'pictures images image generation', openrouter: 'models pictures images image generation', elevenlabs: 'voice speech text to speech tts sound' }
export const fits = (c: Connection, f: string) => !f || `${facts[c.service].name} ${facts[c.service].does} ${also[c.service]} app api key connection service`.toLowerCase().includes(f.toLowerCase())
const full = (c: Connection) => !!c.limit && c.spent >= c.limit.amount
/// Something to do: it said no, or your own limit is reached.
export const needs = (c: Connection) => !!c.since && (!!c.trouble || full(c))
const during = (c: Connection) => (c.limit?.per === 'day' ? 'today' : 'this month')
const money = (c: Connection) => `${amount(c.spent, c.credits)}${c.limit ? ` of ${amount(c.limit.amount, c.credits)}` : ''}`
const checking = async (c: Connection, put: Put) => send({ cmd: 'connect.check', args: { service: c.service } }, put)
export const checkAll = (all: All, put: Put) => Promise.all(all.list.filter((c) => c.since).map((c) => checking(c, put)))

const Logo = ({ of, z = 32 }: { of: ConnectService; z?: number }) => <span className="pi pi-own" style={{ '--z': z } as CSSProperties}><ServiceLogo of={of} z={Math.round(z * 0.6)} /></span>

/// One in the list. Before you add it: what it does, and Add. After that: what is left, and what you used of your own limit.
export function ServiceRow({ c, q, open, add, put }: { c: Connection; q: string; open: () => void; add: () => void; put: Put }) {
  const f = facts[c.service], on = !!c.since, bad = needs(c), [busy, setBusy] = useState(false)
  const line = !on ? <><Found t={f.does} q={q} />. With your own key</> : c.trouble ? shown(c.trouble) : full(c) ? `You used ${money(c)} ${during(c)}. Nothing new begins until you change your limit`
    : [c.left && shown(c.left), (c.spent > 0 || c.limit) && `${money(c)} used ${during(c)}`, c.unpriced > 0 && `${count(c.unpriced, 'request')} without a known price`].filter(Boolean).join(' · ') || f.does
  const check = async () => { setBusy(true); await checking(c, put); setBusy(false) }
  return <div className={cx(bad ? 'pl-card' : 'pl', 'sv')} role="listitem" data-service={c.service} data-key={keyOf(c.service)}>
    <button type="button" className="pl-open" onClick={open}>
      <Logo of={c.service} />
      <span className="pl-n"><b><span><Found t={f.name} q={q} /></span>{bad && <>{' '}<span className="pl-st"><Mark s={c.trouble ? 'fail' : 'warn'} />{' '}{c.trouble ? 'Doesn’t work' : 'Your limit is reached'}</span></>}</b>{' '}<small>{line}</small></span>
      {on && !bad && <><span className="pl-st"><Mark s="ready" />Ready</span><Icon n="chevron-right" z={14} className="pl-go" /></>}
    </button>
    {!on ? <B lab={`Add ${f.name}`} onClick={add}>Add</B> : !bad ? <span className="pl-no" /> : <span className="pl-card-r">{c.trouble ? <B icon="refresh-cw" off={busy} aria-label={`${busy ? 'Checking' : 'Check again'}: ${f.name}`} onClick={() => void check()}>{busy ? 'Checking' : 'Check again'}</B> : <B aria-label={`Change it: the limit of ${f.name}`} onClick={open}>Change it</B>}</span>}
  </div>
}

/// Who gets what, for the window and for the page.
const sees: Record<ConnectService, string> = {
  openai: 'Your words go there, and a picture when you have it changed',
  openrouter: 'Your words go there, and a picture when you have it changed. A model of OpenRouter gets the whole chat of its agent, as any model does',
  elevenlabs: 'The words that you have read aloud go there',
}
/// The key goes to the engine and out of the page again. It's never kept here.
export function AddService({ of, place, again, put, close }: { of: ConnectService; place: string; again?: boolean; put: Put; close: () => void }) {
  const el = useRef<HTMLInputElement>(null), [busy, setBusy] = useState(false), [err, setErr] = useState(''), f = facts[of], id = `cn-${of}`, title = again ? `A new key for ${f.name}` : `Add ${f.name}?`
  const add = async () => {
    const key = el.current!.value.trim()
    if (busy) return
    if (!key) { setErr('Paste your key first.'); return el.current!.focus() }
    setBusy(true); setErr('')
    let why = ''
    const ok = await send({ cmd: 'connect.add', args: { service: of, key } }, put, (p) => { why = plain(p) })
    setBusy(false)
    if (!ok) { setErr(why || 'That didn’t work. Try again.'); return el.current?.focus() }
    if (el.current) el.current.value = ''
    say(again ? `New key for ${f.name} saved` : `${f.name} added`); close()
  }
  const told: [IconName, string][] = again ? [] : [['circle-dot', `${f.name} bills you, not Savrion. An agent asks before each ${of === 'elevenlabs' ? 'speech' : 'picture'}, except with Full access`], ['globe', sees[of]]]
  return <Dialog label={title} className="pl-add" close={() => { if (!busy) close() }}>
    <form className="cn-k" onSubmit={(e) => { e.preventDefault(); void add() }}>
      <div className="pl-addh"><Logo of={of} z={36} /><h2>{title}</h2></div>
      {!again && <p>{f.does}. Add it once, and most agents here can use it.</p>}
      <ul className="pl-facts">{[...told, ['lock', `Your key is kept in ${place} and only sent to ${f.site}. Savrion doesn’t give it to agents`] as const].map(([icon, t]) => <li key={t}><Icon n={icon as IconName} z={16} /><span>{t}.</span></li>)}</ul>
      <input ref={el} data-first type="password" autoComplete="off" spellCheck={false} aria-label={`Your ${f.name} key`} placeholder={`Paste your ${f.name} key`} aria-invalid={!!err || undefined} aria-describedby={`${id}-e ${id}-w`} onChange={() => { if (err) setErr('') }} />
      <p id={`${id}-e`} role="alert" className="cn-e" hidden={!err}>{err}</p>
      <p id={`${id}-w`}>No key yet? <button type="button" className="a" onClick={() => void shell()?.openUrl(f.key)}>Make one at {f.name}</button></p>
      <div className="acts"><B k="gho" off={busy} onClick={close}>Cancel</B><B k="pri" off={busy} onClick={() => void add()}>{busy ? 'Trying the key…' : again ? 'Replace' : 'Add'}</B></div>
      <input type="submit" hidden />
    </form>
  </Dialog>
}

/// One of a long list, or more of them.
function Choose({ of, what, now, many, label, close, pick }: { of: ConnectService; what: ConnectWhat; now: string[]; many?: boolean; label: string; close: () => void; pick: (c: ConnectChoice[]) => void }) {
  const box = usePop(close) as RefObject<HTMLDivElement>, [list, setList] = useState<ConnectChoice[] | null>(null), [err, setErr] = useState(''), [q, setQ] = useState(''), [on, setOn] = useState(now), search = useRef<HTMLInputElement>(null)
  useEffect(() => {
    let there = true
    ask({ cmd: 'connect.choices', args: { service: of, what } }).then((r) => { if (there && r.is === 'connect_choices') setList(r.choices) }, (p: Problem) => { if (there) setErr(plain(p)) })
    search.current?.focus()
    return () => { there = false }
  }, [of, what])
  const f = q.trim().toLowerCase(), fits = (list ?? []).filter((c) => !f || `${c.name} ${c.id} ${c.about}`.toLowerCase().includes(f))
  // What is on comes first, so that it can be found back in a list of hundreds.
  const sorted = many ? [...fits.filter((c) => now.includes(c.id)), ...fits.filter((c) => !now.includes(c.id))] : fits, few = sorted.slice(0, 60)
  return <div ref={box} className="menu cn-p end" role="dialog" aria-label={label}>
    <input ref={search} data-first type="text" aria-label={`Search ${label.toLowerCase()}`} placeholder="Search" value={q} spellCheck={false} autoComplete="off" onChange={(e) => setQ(e.target.value)} />
    <div className="cn-pl" role={many ? 'group' : 'radiogroup'} aria-label={label}>
      {err ? <p role="alert">{err}</p> : !list ? <p role="status">Loading…</p> : !few.length ? <p>Nothing found.</p> : null}
      {few.map((c) => { const is = on.includes(c.id); return <button key={c.id} type="button" className="mi" role={many ? 'checkbox' : 'radio'} aria-checked={is} onClick={() => {
        if (!many) { pick([c]); return close() }
        const next = is ? on.filter((x) => x !== c.id) : [...on, c.id]
        setOn(next); pick(list!.filter((x) => next.includes(x.id)))
      }}><span dir="auto">{shown(c.name)}{c.about && <small>{shown(c.about)}</small>}</span>{is && <Icon n="check" z={14} />}</button> })}
      {sorted.length > few.length && <p>And {count(sorted.length - few.length, 'more', 'more')}. Search to find them.</p>}
    </div>
  </div>
}
function Pick({ text, ...p }: { text: string; of: ConnectService; what: ConnectWhat; now: string[]; many?: boolean; label: string; pick: (c: ConnectChoice[]) => void }) {
  const [on, setOn] = useState(false)
  return <span className="drop down"><B k="gho" aria-label={`${p.label}: ${text}`} aria-haspopup="dialog" aria-expanded={on} data-opens={on ? 'on' : undefined} after={<Icon n="chevron-down" z={12} className="dim" />} onClick={() => setOn(!on)}>{text}</B>
    {on && <Choose {...p} close={() => setOn(false)} />}</span>
}

function Limit({ c, put }: { c: Connection; put: Put }) {
  const [text, setText] = useState(c.limit ? String(c.limit.amount) : ''), [per, setPer] = useState<SpendLimit['per']>(c.limit?.per ?? 'month'), [bad, setBad] = useState(false)
  const save = (t: string, p: SpendLimit['per']) => {
    const n = t.trim() ? Number(t.replace(',', '.').replace(/^\$/, '')) : null
    if (n !== null && (!Number.isFinite(n) || n < 0)) return setBad(true)
    if (n === (c.limit?.amount ?? null) && p === (c.limit?.per ?? p)) return
    void send({ cmd: 'connect.limit', args: { service: c.service, limit: n === null ? null : { amount: n, per: p } } }, put)
  }
  return <span className="cn-lim"><input type="text" inputMode="decimal" aria-label={`Limit for ${facts[c.service].name}, in ${c.credits ? 'credits' : 'dollars'}`} aria-invalid={bad || undefined} placeholder="None" value={text}
    onChange={(e) => { setText(e.target.value); setBad(false) }} onBlur={() => save(text, per)} onKeyDown={(e) => { if (e.key === 'Enter') save(text, per) }} />
    <Select label="Limit for each" value={per === 'day' ? 'a day' : 'a month'} of={() => [['a day', 'a day'], ['a month', 'a month']]} set={(v) => { const p = v === 'a day' ? 'day' as const : 'month' as const; setPer(p); if (text.trim()) save(text, p) }} /></span>
}

/// The page of one: the same parts as the page of a plugin.
export function ServicePage({ c, all, put, add }: { c: Connection; all: All; put: Put; add: (again: boolean) => void }) {
  const [busy, setBusy] = useState(false), [sure, setSure] = useState(false), head = useRef<HTMLHeadingElement>(null), f = facts[c.service], voice = c.service === 'elevenlabs', on = !!c.since, was = useRef(on)
  const draw = all.list.filter((x) => x.since && x.service !== 'elevenlabs')
  // The button that was pressed is gone after it: the name of the page gets the focus.
  useEffect(() => { if (on !== was.current && (!document.activeElement || document.activeElement === document.body)) head.current?.focus({ preventScroll: true }); was.current = on }, [on])
  const choose = (choice?: ConnectChoice) => { if (choice) void send({ cmd: 'connect.choose', args: { service: c.service, choice } }, put) }
  const check = async () => { setBusy(true); const ok = await checking(c, put); setBusy(false); if (ok) say(`Checked ${f.name}`) }
  return <div className="pl-det" data-service={c.service} data-key={keyOf(c.service)}>
    <header className="pl-hero"><Logo of={c.service} z={48} />
      <div className="pl-ht"><h2 ref={head} tabIndex={-1}>{f.name}</h2>
        <p className="pl-meta">{['App', !on ? 'With your own key' : c.trouble ? 'Doesn’t work' : full(c) ? 'Your limit is reached' : 'Ready', on && !c.trouble && c.left && shown(c.left)].filter(Boolean).join(' · ')}</p>
        <p className="pl-about">{f.does}</p></div>
      <span className="pl-do">{on ? <B off={busy} onClick={() => void check()}>{busy ? 'Checking…' : 'Check the key'}</B> : <B k="pri" onClick={() => add(false)}>Add</B>}</span></header>
    {on && c.trouble && <div className="pl-prob failed" role="note"><Mark s="fail" /><span><b>Doesn’t work</b><span>{shown(c.trouble)}</span></span></div>}
    {on && !c.trouble && full(c) && <div className="pl-prob" role="note"><Mark s="warn" /><span><b>Your limit is reached</b><span>You used {money(c)} {during(c)}. Nothing new begins until you change your limit below.</span></span></div>}

    <Sec t="What it can do">
      <Ln t="Ask for it in any chat" note={`${voice ? '“Read this aloud”' : '“Make a picture of a red fox”'}. Most agents here can use it.`} />
      {on && <Ln ctl t={voice ? 'Voice' : 'Model for pictures'} note={voice ? 'Unless you ask for another one' : undefined}><Pick of={c.service} what={voice ? 'voices' : 'pictures'} label={voice ? 'Voices' : 'Models for pictures'} now={c.choice ? [c.choice.id] : []} text={c.choice ? shown(c.choice.name) : 'Standard'} pick={(l) => choose(l[0])} /></Ln>}
      {on && !voice && draw.length > 1 && all.pictures && <Ln ctl t="Pictures are made with" note="More than one of your apps can make them"><Select label="Pictures are made with" value={facts[all.pictures].name} of={() => draw.map((x) => [facts[x.service].name, facts[x.service].name])} set={(n) => void send({ cmd: 'connect.pictures', args: { service: draw.find((x) => facts[x.service].name === n)!.service } }, put)} /></Ln>}
      {on && c.service === 'openrouter' && <Ln ctl t="Models for agents" note={all.agents.length ? `In the model menu of ${all.agents.join(', ')}` : 'For OpenCode, Codex and Goose. None of them is on this computer yet'}><Pick many of="openrouter" what="models" label="Models for agents" now={all.models.map((m) => m.id)} text={count(all.models.length, 'model')} pick={(l) => void send({ cmd: 'connect.models', args: { ids: l.map((m) => m.id) } }, put)} /></Ln>}
    </Sec>

    <Sec t="What it costs">
      {on && <>
        <Ln t={c.limit?.per === 'day' ? 'Used today' : 'Used this month'} note={c.about ? 'Counted here from the published prices. The bill of the service is what counts' : 'Only what went through Savrion'}><span className="pl-v">{money(c)}</span></Ln>
        {c.unpriced > 0 && <p className="cn-np"><Mark s="warn" z={12} /><span>{count(c.unpriced, 'request')} {during(c)} gave no price, such as an answer that was stopped halfway. {c.unpriced === 1 ? 'It isn’t' : 'They aren’t'} counted here. {f.name} has all your costs.</span></p>}
        <Ln ctl t="Your limit" note={`${c.credits ? 'In credits' : 'In dollars'}. At this amount nothing new begins`}><Limit key={`${c.limit?.amount} ${c.limit?.per}`} c={c} put={put} /></Ln>
        <Ln t={`Costs at ${f.name}`} open={() => void shell()?.openUrl(f.costs)} /></>}
      <p className="pl-note">{f.name} bills you, not Savrion. An agent asks before each {voice ? 'speech' : 'picture'}, except with Full access.{on && ' Without a limit of yours there is none. What is stopped halfway gives no price, so it can’t be counted for a limit.'}</p>
    </Sec>

    <Sec t="What it can reach">
      <Ln t={`Connects to ${f.site}`} note={`${sees[c.service]}.`} />
      <Ln ctl t="Your key" note={`${on ? 'Kept in' : 'It will be kept in'} ${all.place}. Savrion doesn’t give it to agents.`}>{on && <B k="gho" onClick={() => add(true)}>Replace the key</B>}</Ln>
    </Sec>

    {on && <footer className="pl-end"><B k="gho" icon="trash" onClick={() => setSure(true)}>Remove</B><small>Pictures and speech you have stay.</small></footer>}
    {sure && <Dialog label={`Remove ${f.name}?`} className="ask" close={() => setSure(false)}><h2>Remove {f.name}?</h2><p>This takes your key out of {all.place}. Pictures and speech you have stay. To end the key itself, delete it at {f.name}.</p>
      <div className="acts"><B h={34} onClick={() => { setSure(false); void send({ cmd: 'connect.remove', args: { service: c.service } }, put).then((ok) => { if (ok) say(`${f.name} removed`) }) }}>Remove {f.name}</B><B data-first h={34} k="pri" keys="Esc" onClick={() => setSure(false)}>Keep it</B></div></Dialog>}
  </div>
}
