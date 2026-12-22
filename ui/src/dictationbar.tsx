import { useEffect, useRef, useState } from 'react'
import { BARS, cancel, type Choice, choose, chosen, fetchModel, finish, hasBetter, languageName, languages, missed, modelFor, openSettings, removeModel, setup, sizeOf, spokenTime, start, stopModel, talk, trouble, usual } from './dictation'
import { B, Icon, usePop } from './kit/kit'
import { Select } from './setkit'
import { useSignal } from './store'
import { act, useLayer } from './ui'
import './dictation.css'

/// What stands in the message box while you speak, in place of its buttons, and the card for the first time.

const still = () => !!document.documentElement.dataset.motion || matchMedia('(prefers-reduced-motion: reduce)').matches
/// A soft voice shows too, and a loud one doesn't go over the top.
const height = (loud: number) => Math.max(0.1, Math.min(1, Math.sqrt(loud * 5)))

/// Follows your voice: the newest sound on the right, going left. It changes the bars itself, so nothing else is drawn again.
function Wave({ from }: { from: number }) {
  const bars = useRef<HTMLSpanElement>(null), time = useRef<HTMLTimeElement>(null), [quiet, setQuiet] = useState(false)
  useEffect(() => {
    let n = 0
    return talk.sLoud.sub(() => {
      const ms = Date.now() - from, t = spokenTime(ms)
      if (time.current && time.current.textContent !== t) time.current.textContent = t
      setQuiet(talk.quiet && ms > 4000)
      // With less motion it only shows now and then how loud it is.
      if (still() && n++ % 10) return
      const all = bars.current?.children ?? [], first = all.length - talk.loud.length
      for (let i = 0; i < all.length; i++) (all[i] as HTMLElement).style.scale = `1 ${height(talk.loud[i - first] ?? 0)}`
    })
  }, [from])
  return <>
    <span ref={bars} className="dct-w" aria-hidden>{Array.from({ length: BARS }, (_, i) => <i key={i} />)}</span>
    <time ref={time} className="dct-t" role="timer" aria-label="Time you have spoken">0:00</time>
    {quiet && <span className="dct-s" role="status">I don’t hear you yet</span>}
  </>
}

export function SpeakBar() {
  useSignal(talk.s)
  // Esc is Cancel. The other keys go on working, so that you can type meanwhile.
  useLayer(cancel, true, true)
  // The button that had the focus went away with its row. Then it goes to the box, so that Enter and Esc work at once.
  useEffect(() => {
    const back = () => { if (!document.activeElement || document.activeElement === document.body) act.focus?.() }
    back()
    return () => { setTimeout(back) }
  }, [])
  const p = talk.phase
  if (p.is === 'trouble') {
    const t = trouble(p.why, p.some, !!talk.now?.settings), c = chosen()
    return <div className="box-r dct dct-bad" role="group" aria-label="Speaking your message">
      <Icon n="mic" z={14} /><span className="dct-s">{t.text}</span><span className="gap" />
      {t.do === 'settings' && <B k="gho" onClick={openSettings}>Open settings</B>}
      {t.do === 'get' ? <B k="def" icon="arrow-down" onClick={() => { if (c) removeModel(modelFor(c)); setup() }}>Download again</B> : <B k="def" onClick={() => void start()}>Try again</B>}
      <B k="gho" icon="x" lab="Close, Esc" onClick={cancel} />
    </div>
  }
  const on = p.is === 'listening'
  return <div className="box-r dct" role="group" aria-label="Speaking your message">
    {on ? <Wave from={p.from} /> : <span className="dct-s" role="status">{p.is === 'writing' ? 'Writing it down…' : 'Opening the microphone…'}</span>}
    <span className="gap" />
    <B k="gho" title="Cancel, Esc" onMouseDown={(e) => e.preventDefault()} onClick={cancel}>Cancel</B>
    {on && <B k="pri" icon="check" title="Stop and write it down, Enter" onMouseDown={(e) => e.preventDefault()} onClick={finish}>Stop</B>}
  </div>
}

/// The first time, and while the model comes in. Nothing is downloaded before the click, and its size stands on the button.
export function SpeakCard() {
  const box = usePop(cancel)
  useSignal(talk.s)
  const [c, set] = useState<Choice>(() => chosen() ?? { language: usual(navigator.languages ?? []), small: false })
  const d = talk.now, m = d?.models.find((x) => x.id === modelFor(c)), other = d?.models.find((x) => x.id === modelFor({ ...c, small: !c.small }))
  const getting = d?.getting, coming = getting && d.models.find((x) => x.id === getting.id)
  // The button you pressed makes way for the progress, and that for Start. The focus stays in the card, so that the keys go on working.
  const step = coming ? 'coming' : m?.here ? 'here' : 'choose'
  useEffect(() => {
    const el = box.current
    if (el && (!document.activeElement || document.activeElement === document.body)) (el.querySelector<HTMLElement>('[data-first]') ?? el.querySelector<HTMLElement>('button') ?? el).focus({ preventScroll: true })
  }, [step])
  const all = [...new Set([...(navigator.languages ?? []).map((l) => usual([l])), ...[...languages].sort((a, b) => languageName(a).localeCompare(languageName(b)))])]
  return <div ref={box} className="menu end dct-c" role="dialog" aria-label="Speak your message" tabIndex={-1}>
    <h3>Speak your message</h3>
    <p>Savrion turns your voice into text on this computer. The sound isn’t saved or sent.</p>
    {coming ? <>
      <div className="dct-g" role="progressbar" aria-label="Downloading the speech model" aria-valuenow={getting.part} aria-valuemin={0} aria-valuemax={100}><i style={{ width: `${getting.part}%` }} /></div>
      <div className="dct-r"><span>Downloading, {getting.part}% of {sizeOf(coming.size)}</span><B k="gho" onClick={stopModel}>Cancel</B></div>
      <small>You can close this and go on working.</small>
    </> : <>
      <div className="dct-r"><span>I speak</span><Select label="Language you speak" value={languageName(c.language)} of={() => all.map((l) => [languageName(l), languageName(l)])} set={(n) => set({ ...c, language: all.find((l) => languageName(l) === n)! })} /></div>
      {d?.trouble && <p className="dct-m" role="alert">{missed(d.trouble)}</p>}
      {m && !m.here && <small>Savrion downloads this once, from Hugging Face. After that it works without internet.</small>}
      {m?.here && <small>Your microphone opens when you start, and closes when you press Stop.</small>}
      <div className="acts">
        {m?.here ? <B k="pri" icon="mic" data-first onClick={() => { choose(c); void start() }}>Start speaking</B>
          : m && <B k="pri" icon="arrow-down" data-first onClick={() => { choose(c); fetchModel(m.id) }}>Download, {sizeOf(m.size)}</B>}
        {!m?.here && other && hasBetter(c.language) && <B k="gho" onClick={() => set({ ...c, small: !c.small })}>{c.small ? `Better one, ${sizeOf(other.size)}` : `Smaller, more mistakes, ${sizeOf(other.size)}`}</B>}
      </div>
    </>}
  </div>
}
