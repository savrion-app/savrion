import { type RefObject, useEffect, useRef, useState } from 'react'
import { tell } from './ask'
import { amount, facts, ServiceLogo } from './connect-facts'
import { B, count, cx, Icon, Mark, usePop } from './kit/kit'
import { Block, Line, More, Select } from './setkit'
import { shown } from './shown'
import { ask, shell } from './store'
import type { Call, Connection, Connections as All, ConnectChoice, ConnectService, ConnectWhat, Problem, SpendLimit } from './types'
import { say } from './ui'
import './set-connections.css'

/// Settings, Connections: services with a key of your own. Each is one line, and what belongs to it opens under it.

type Put = (all: All) => void
/// Every call about a connection gives the whole page back.
async function send(call: Call, put: Put, bad?: (p: Problem) => void): Promise<boolean> {
  const r = await tell(call, undefined, bad)
  if (r?.is === 'connections') put(r.connections)
  return !!r
}
const plain = (p: Problem) => shown(p.text)

/// The key goes to the engine and out of the page again. It's never kept here.
function KeyForm({ of, place, again, put, close }: { of: ConnectService; place: string; again?: boolean; put: Put; close: () => void }) {
  const el = useRef<HTMLInputElement>(null), [busy, setBusy] = useState(false), [err, setErr] = useState(''), f = facts[of], id = `cn-${of}`
  useEffect(() => el.current?.focus(), [])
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
  return <form className="cn-k" onSubmit={(e) => { e.preventDefault(); void add() }} onKeyDown={(e) => { if (e.key === 'Escape') { e.stopPropagation(); close() } }}>
    <div className="cn-f"><input ref={el} type="password" autoComplete="off" spellCheck={false} aria-label={`Your ${f.name} key`} placeholder={`Paste your ${f.name} key`} aria-invalid={!!err || undefined} aria-describedby={`${id}-e ${id}-w`} onChange={() => { if (err) setErr('') }} />
      <B k="pri" h={34} off={busy} onClick={() => void add()}>{busy ? 'Trying the key…' : again ? 'Replace' : 'Add'}</B><B k="gho" h={34} onClick={close}>Cancel</B></div>
    <p id={`${id}-e`} role="alert" className="cn-e" hidden={!err}>{err}</p>
    <p id={`${id}-w`}>No key yet? <button type="button" className="a" onClick={() => void shell()?.openUrl(f.key)}>Make one at {f.name}</button>. It’s kept in {place} and only sent to {f.site}. Savrion doesn’t give it to agents.</p>
    <input type="submit" hidden />
  </form>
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

function Open({ c, all, put }: { c: Connection; all: All; put: Put }) {
  const [key, setKey] = useState(false), [busy, setBusy] = useState(false), [sure, setSure] = useState(false), f = facts[c.service], voice = c.service === 'elevenlabs'
  const choose = (choice?: ConnectChoice) => { if (choice) void send({ cmd: 'connect.choose', args: { service: c.service, choice } }, put) }
  const check = async () => { setBusy(true); const ok = await send({ cmd: 'connect.check', args: { service: c.service } }, put); setBusy(false); if (ok) say(`Checked ${f.name}`) }
  return <div className="cn-o">
    <Line r={{ t: voice ? 'Voice' : 'Model for pictures', note: voice ? 'Unless you ask for another one' : undefined, ui: <Pick of={c.service} what={voice ? 'voices' : 'pictures'} label={voice ? 'Voices' : 'Models for pictures'} now={c.choice ? [c.choice.id] : []} text={c.choice ? shown(c.choice.name) : 'Standard'} pick={(l) => choose(l[0])} /> }} />
    {c.service === 'openrouter' && <Line r={{ t: 'Models for agents', note: all.agents.length ? `In the model menu of ${all.agents.join(', ')}` : 'For OpenCode, Codex and Goose. None of them is on this computer yet', ui: <Pick many of="openrouter" what="models" label="Models for agents" now={all.models.map((m) => m.id)} text={count(all.models.length, 'model')} pick={(l) => void send({ cmd: 'connect.models', args: { ids: l.map((m) => m.id) } }, put)} /> }} />}
    <Line r={{ t: c.limit?.per === 'day' ? 'Used today' : 'Used this month', note: c.about ? 'Counted here from the published prices. The bill of the service is what counts' : 'Only what went through Savrion', ui: <span className="val">{amount(c.spent, c.credits)}{c.limit ? ` of ${amount(c.limit.amount, c.credits)}` : ''}</span> }} />
    <Line r={{ t: 'Your limit', note: `${c.credits ? 'In credits' : 'In dollars'}. At this amount nothing new begins`, ui: <Limit key={`${c.limit?.amount} ${c.limit?.per}`} c={c} put={put} /> }} />
    {c.unpriced > 0 && <p className="cn-np">{count(c.unpriced, 'request')} {c.limit?.per === 'day' ? 'today' : 'this month'} gave no price, such as an answer that was stopped halfway. {c.unpriced === 1 ? 'It isn’t' : 'They aren’t'} counted here. {f.name} has all your costs.</p>}
    {key ? <KeyForm of={c.service} place={all.place} again put={put} close={() => setKey(false)} />
      : sure ? <div role="group" aria-label={`Remove ${f.name}?`}><p>This takes your key out of {all.place}. Pictures and speech you have stay. To end the key itself, delete it at {f.name}.</p>
        <div className="cn-a"><B k="gho" autoFocus onClick={() => void send({ cmd: 'connect.remove', args: { service: c.service } }, put).then((ok) => { if (ok) say(`${f.name} removed`) })}>Remove {f.name}</B><B k="gho" onClick={() => setSure(false)}>Keep it</B></div></div>
      : <div className="cn-a"><B k="gho" off={busy} onClick={() => void check()}>{busy ? 'Checking…' : 'Check the key'}</B><B k="gho" onClick={() => setKey(true)}>Replace the key</B><B k="gho" onClick={() => void shell()?.openUrl(f.costs)}>Costs at {f.name}</B><B k="gho" onClick={() => setSure(true)}>Remove</B></div>}
  </div>
}

function Service({ c, all, put }: { c: Connection; all: All; put: Put }) {
  const [open, setOpen] = useState(false), f = facts[c.service], on = !!c.since, was = useRef(on)
  // Right after adding it, its choices are open.
  useEffect(() => { if (on && !was.current) setOpen(true); if (!on && was.current) setOpen(false); was.current = on }, [on])
  const words = <><span className="cn-i"><ServiceLogo of={c.service} /></span><span className="cn-w"><b>{f.name}</b>
    {!on ? <span>{f.does}</span> : c.trouble ? <span className="cn-bad"><Mark s="fail" z={12} />{shown(c.trouble)}</span> : <span><Mark s="ready" z={12} />{['Ready', c.left && shown(c.left)].filter(Boolean).join(' · ')}</span>}</span></>
  return <div className={cx('cn-r', open && 'open')} data-service={c.service}>
    {on ? <button type="button" className="cn-l" aria-expanded={open} onClick={() => setOpen(!open)}>{words}<Icon n="chevron-right" z={14} /></button>
      : <div className="cn-l">{words}{!open && <B lab={`Add ${f.name}`} onClick={() => setOpen(true)}>Add</B>}</div>}
    {open && (on ? <Open c={c} all={all} put={put} /> : <div className="cn-o"><KeyForm of={c.service} place={all.place} put={put} close={() => setOpen(false)} /></div>)}
  </div>
}

export function Connections() {
  const [all, setAll] = useState<All | null>(null), [err, setErr] = useState('')
  const read = () => ask({ cmd: 'connect.read', args: {} }).then((r) => { if (r.is === 'connections') { setAll(r.connections); setErr('') } }, (p: Problem) => setErr(plain(p)))
  useEffect(() => {
    void read()
    // What an agent spends meanwhile.
    const t = setInterval(() => { if (!document.hidden) void read() }, 10_000)
    return () => clearInterval(t)
  }, [])
  if (!all) return <div className="set-in cn">{err ? <p role="alert">{err}</p> : <p className="dim" role="status">Loading…</p>}</div>
  const draw = all.list.filter((c) => c.since && c.service !== 'elevenlabs')
  return <div className="set-in cn">
    <p className="cn-n">Add a service once with your own key, and most agents here can use it. Then ask for it in any chat: “make a picture of a red fox” or “read this aloud”.</p>
    <Block t="Services">{all.list.map((c) => <Service key={c.service} c={c} all={all} put={setAll} />)}</Block>
    {draw.length > 1 && all.pictures && <Block t="Pictures"><Line r={{ t: 'Pictures are made with', ui: <Select label="Pictures are made with" value={facts[all.pictures].name} of={() => draw.map((c) => [facts[c.service].name, facts[c.service].name])} set={(n) => void send({ cmd: 'connect.pictures', args: { service: draw.find((c) => facts[c.service].name === n)!.service } }, setAll)} /> }} /></Block>}
    <More t="What this costs and who sees what"><p>The service bills you, not Savrion. An agent asks before each picture or speech, except with Full access. Savrion has no limit of its own: you can set one for each service. An answer or a picture that is stopped halfway gives no price, so it can’t be counted for that limit.</p>
      <p>What you ask for goes to the service: your words, and a picture when you have it changed. A model of OpenRouter gets the whole chat of its agent, as any model does.</p></More>
  </div>
}
