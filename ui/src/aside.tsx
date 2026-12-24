import { type KeyboardEvent, useEffect, useLayoutEffect, useRef } from 'react'
import { giveBack } from './composer'
import { B, Icon } from './kit/kit'
import { Over } from './kit/more'
import { Linked } from './linked'
import { CopyB, Markdown } from './md'
import { quoted } from './quotes'
import { agentName, ask, hears, Signal, useSignal } from './store'
import type { Id, Problem, Task } from './types'
import { act, layerOpen, say, speak, useLayer } from './ui'
import './aside.css'

/// Questions on the side: about a chat, while it goes on. A temporary copy of the agent answers, and nothing of it is kept: these are
/// here until the window closes. Only "Put it in the chat" brings one to the message box, and you send it yourself.

type Said = { id: Id; question: string; answer: string; doing: string | null; state: 'busy' | 'done' | 'failed'; why?: string; used?: { fresh: number; again: number } }
const all = new Map<Id, Said[]>(), drafts = new Map<Id, string>(), sSaid = new Signal()
const of = (task: Id) => all.get(task) ?? []
const change = (id: Id, c: (s: Said) => Partial<Said>) => {
  for (const [task, l] of all) if (l.some((s) => s.id === id)) all.set(task, l.map((s) => (s.id === id ? { ...s, ...c(s) } : s)))
  sSaid.fire()
}
hears.add((c) => {
  // A change can still be on its way when the whole answer is there already.
  if (c?.is === 'aside') change(c.id, (s) => (s.state !== 'busy' ? {} : { answer: s.answer + c.add, doing: c.add ? null : c.doing ?? s.doing }))
})

/// Asks it. What was asked here before goes along, so that you can ask on about an answer.
export async function askAside(t: Task, question: string) {
  const text = question.trim(), before = of(t.id)
  if (!text) return
  // One at a time. This one waits in the box below, behind what you were writing there.
  if (before.some((s) => s.state === 'busy')) { drafts.set(t.id, [drafts.get(t.id)?.trim(), text].filter(Boolean).join('\n')); sSaid.fire(); return }
  const id = crypto.randomUUID()
  all.set(t.id, [...before, { id, question: text, answer: '', doing: null, state: 'busy' }]); sSaid.fire()
  try {
    const r = await ask({ cmd: 'aside.ask', args: { id, task: t.id, text, before: before.filter((s) => s.state === 'done').map(({ question, answer }) => ({ question, answer })) } })
    if (r.is === 'aside') { change(id, () => ({ answer: r.text, state: 'done', doing: null, used: { fresh: r.input + r.output, again: r.cached } })); speak('The answer on the side is there') }
  } catch (e) { const why = (e as Problem).text; change(id, () => ({ state: 'failed', doing: null, why })); speak(`No answer on the side. ${why}`) }
}
const stop = (id: Id) => void ask({ cmd: 'aside.stop', args: { id } }).catch(() => {})
/// Above the message box as a quote. Nothing is sent by this.
function toChat(t: Task, s: Said) {
  const text = `Asked on the side: ${s.question}\n\n${s.answer}`
  if (act.quote) act.quote(text); else giveBack(t.id, quoted(text), [])
  say('It’s in the message box. The chat gets it when you send it')
}
const short = (n: number) => (n < 1000 ? String(n) : `${(n / 1000).toFixed(n < 10_000 ? 1 : 0)}k`)

export function Aside({ task, close }: { task: Task; close: () => void }) {
  useSignal(sSaid)
  const list = of(task.id), busy = list.findLast((s) => s.state === 'busy'), who = agentName(task.agent), el = useRef<HTMLDivElement>(null), field = useRef<HTMLTextAreaElement>(null), text = drafts.get(task.id) ?? '', end = useRef<HTMLDivElement>(null)
  useLayer(close, true, true)
  // A tab above it is another part of the panel, so then this makes way.
  useEffect(() => { const t = el.current?.closest('.panel')?.querySelector('.tabs'); t?.addEventListener('click', close); return () => t?.removeEventListener('click', close) }, [close])
  useEffect(() => { if (!layerOpen()) field.current?.focus({ preventScroll: true }) }, [])
  useLayoutEffect(() => { const s = end.current?.closest('.scroll'); if (s) s.scrollTop = s.scrollHeight }, [list.length, list.at(-1)?.state])
  const put = (t: string) => { if (t) drafts.set(task.id, t); else drafts.delete(task.id); sSaid.fire() }
  const send = () => { if (!text.trim() || busy) return; void askAside(task, text); put('') }
  const typed = (e: KeyboardEvent) => { if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); send() } }
  return <div ref={el} className="as-all" data-part="aside" role="region" aria-label="On the side">
    <header className="sheet-h"><h2>On the side</h2><span className="gap" />
      {list.length > 0 && !busy && <B k="gho" icon="trash" lab="Clear these questions" onClick={() => { all.delete(task.id); sSaid.fire(); field.current?.focus() }} />}
      <B k="gho" icon="x" lab="Close, Esc" onClick={close} /></header>
    <div className="as-l scroll" tabIndex={-1}><Over>
      {!list.length && <div className="as-none"><p>Ask something about this chat. {who} goes on with its work and doesn’t hear of it.</p><p>It answers from what was said so far, and can read files of the project. It changes nothing. Each question uses some of your plan, and more in a long chat that was quiet for a while.</p></div>}
      {list.map((s) => <section key={s.id} className="as" aria-label={s.question}>
        <p className="as-q" dir="auto"><Linked text={s.question} /></p>
        <div className="as-a" aria-busy={s.state === 'busy'}>
          {s.answer && <Markdown text={s.answer} live={s.state === 'busy'} />}
          {s.state === 'busy' && (!s.answer || s.doing) && <p className="as-w" role="status">{s.doing ? `Reads ${s.doing}` : 'Thinking…'}</p>}
          {s.state === 'failed' && <p className="as-w"><Linked text={s.why ?? ''} /></p>}
        </div>
        {s.state !== 'busy' && <div className="as-f">
          {s.state === 'done' ? <><B k="gho" h={26} icon="message-square" onClick={() => toChat(task, s)}>Put it in the chat</B><CopyB lab="Copy the answer" text={() => s.answer} md />
            {!!s.used && s.used.fresh + s.used.again > 0 && <small title={`${s.used.fresh.toLocaleString('en')} new tokens. ${s.used.again.toLocaleString('en')} were read again from what ${who} still had, and those count for much less`}>{short(s.used.fresh)} tokens</small>}</>
            : <B k="gho" h={26} icon="retry" off={!!busy} onClick={() => { all.set(task.id, of(task.id).filter((x) => x.id !== s.id)); void askAside(task, s.question) }}>Ask again</B>}
        </div>}
      </section>)}
      <div ref={end} />
    </Over></div>
    <div className="as-b"><textarea ref={field} rows={1} dir="auto" value={text} aria-label="Question on the side" placeholder={list.length ? 'Ask something else' : 'What do you want to know?'} onChange={(e) => put(e.target.value)} onKeyDown={typed} />
      {busy ? <B k="gho" icon="stop" lab="Stop this answer" onClick={() => stop(busy.id)} /> : <button type="button" className="as-s" aria-label="Ask" title="Ask, Enter" aria-disabled={!text.trim()} onClick={send}><Icon n="arrow-up" z={16} /></button>}</div>
  </div>
}
