import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { undoMerge, useLeft } from './ask'
import { fit, merging, slots, toastPlace } from './frame'
import { B, Mark, Ring } from './kit/kit'
import { Safe } from './safe'
import { keep, sAny, useSignal, world } from './store'
import { ask, Deleting, intoOf, mergeNow } from './tasks'
import type { Task } from './types'
import { say, speak, sToast, type Told, told, unsay, useCol, useUi, useView, view } from './ui'

// The small words at the bottom and a merge that counts down. The place they stand in is in frame.tsx.

/// One small text. It goes away by itself, but not while you point at it or stand on its button. An error stays as long as one
/// with a button.
function Small({ t }: { t: Told }) {
  const [over, setOver] = useState(false), [on, setOn] = useState(false), held = over || on, mark = t.mark ?? (t.bad ? 'warn' : undefined), gone = () => unsay(t.id)
  useEffect(() => { if (held) return; const i = setTimeout(gone, t.undo || t.act || t.bad ? 10_000 : 2500 + t.text.length * 45); return () => clearTimeout(i) }, [held, t])
  return <div className="toast" aria-live={t.mute ? 'off' : undefined} onPointerEnter={() => setOver(true)} onPointerLeave={() => setOver(false)} onFocus={() => setOn(true)} onBlur={() => setOn(false)}>{mark && <span className="toast-m"><Mark s={mark} z={16} /></span>}<span dir="auto">{t.text}</span>
    {t.act && <B h={26} icon={t.act.icon ?? 'retry'} onClick={() => { gone(); t.act!.do() }}>{t.act.t}</B>}
    {t.undo && <B h={26} icon="undo-2" keys={told.findLast((x) => x.undo) === t ? 'Ctrl Z' : undefined} onClick={() => { gone(); t.undo!() }}>Undo</B>}<B k="gho" h={26} icon="x" lab="Close" onClick={gone} /></div>
}
/// A merge that counts down follows you to every screen, until a moment after it's done. Where its own line is in view it isn't said twice.
function Merge({ t, done }: { t: Task; done: boolean }) {
  const m = t.merge, s = Math.ceil(useLeft(m?.until) / 1000), runs = !m || m.started || s <= 0, into = intoOf(t)
  return <div className="toast"><span className="toast-m">{done ? <Mark s="merged" z={16} /> : runs ? <Mark s="work" z={16} /> : <Ring p={s * 10} z={16} />}</span><span title={t.title}><b dir="auto">{t.title}</b><i>{done ? `merged into ${into}` : runs ? mergeNow(t, into) : `merges into ${into} in ${s} ${s === 1 ? 'second' : 'seconds'}`}</i></span>
    {!done && !runs && <B k="pri" h={26} icon="undo-2" keys="Ctrl Z" onClick={() => undoMerge(t)}>Undo</B>}</div>
}
/// The question before deleting can't be shown. The messages stay, and the question is over, or it would break again at each new one.
const unasked = () => { ask([]); say('Nothing is deleted, because the question before it can’t be shown', { bad: true, act: { t: 'Load the window again', do: () => location.reload() } }) }
export function Toast() {
  useSignal(sToast); useSignal(sAny); useView(); useUi(); useCol()
  const toasts = toastPlace()
  const was = useRef(new Set<string>()), [done, setDone] = useState<string[]>([]), v = view(), now = merging()
  useEffect(() => {
    // A merge that didn't happen, for example because Savrion closed or a file changed during the check, says why.
    for (const id of was.current) { const t = world.tasks.get(id); if (t && t.state !== 'merging' && t.state !== 'merged' && t.problem) say(t.problem.text, { bad: true }) }
    const ready = [...was.current].filter((id) => world.tasks.get(id)?.state === 'merged')
    // A new merge makes the news of the one you undid old.
    for (const x of told) if (x.as === 'merge' && [...world.tasks.values()].some((t) => (t.state === 'merging' || t.state === 'merged') && Date.parse(t.since) > x.at)) unsay(x.id)
    was.current = new Set(now.map((t) => t.id))
    if (!ready.length) return
    // What you marked as read was about what is merged now. Comments you didn't send stay.
    for (const id of ready) { const k = 'review:' + id, m = keep.get<{ comments: unknown[] } | null>(k, null); if (m) keep.set(k, m.comments.length ? { ...m, read: [] } : null) }
    for (const id of ready) speak(`${world.tasks.get(id)!.title} is merged`)
    setDone((d) => [...d, ...ready]); setTimeout(() => setDone((d) => d.filter((x) => !ready.includes(x))), 6000)
  })
  const [seen, setSeen] = useState(''), merges = now.length + done.length > 0
  // In a chat in the slot above its message box; elsewhere at the bottom of the page, above a bar that stands there.
  // Placed again when something changes here or the window changes size, not on a timer.
  useLayoutEffect(() => {
    // With nothing to say nothing is measured. The place stays in the window, also when the chat it stood in is closed.
    if (!toasts.isConnected) document.body.append(toasts)
    if (!now.length && !done.length && !told.length && !world.waits.length) return
    const place = () => {
      const on = document.querySelector('.col.on'), home = [...slots].find((s) => s.isConnected && s.getClientRects().length > 0 && (!on || on.contains(s)))
      // A low window has no slot (style.css): the message box needs all of the height, and the words float above it.
      for (const s of slots) if (s !== home) s.style.height = '0px'
      if (home) {
        if (toasts.parentElement !== home) { home.append(toasts); toasts.removeAttribute('style') }
        fit(); return
      }
      if (toasts.parentElement !== document.body) document.body.append(toasts)
      const m = (on ?? document.querySelector('.app > main, main.app, .set-page'))?.getBoundingClientRect(), low = (on ?? document).querySelector('.dock, .review > .bar, .au-f, .start .first-m:not(.short)')?.getBoundingClientRect()
      Object.assign(toasts.style, { left: `${m?.left ?? 0}px`, width: `${m?.width ?? innerWidth}px`, bottom: `${Math.min(innerHeight - 160, low ? innerHeight - low.top + 10 : 24)}px` })
    }
    place(); addEventListener('resize', place); return () => removeEventListener('resize', place)
  })
  // In the overview the line of a merge can be scrolled away, or stand in a project that is hidden. Then the merge is said here.
  useLayoutEffect(() => {
    if (!merges) return
    let f = 0
    const look = () => { f = 0; setSeen([...document.querySelectorAll<HTMLElement>('[data-merge]')].filter((x) => { const r = x.getBoundingClientRect(); return r.top >= 40 && r.bottom <= innerHeight }).map((x) => x.dataset.merge).join(' ')) }
    const later = () => { f ||= requestAnimationFrame(look) }
    look(); addEventListener('scroll', later, { capture: true, passive: true }); addEventListener('resize', later)
    return () => { cancelAnimationFrame(f); removeEventListener('scroll', later, { capture: true }); removeEventListener('resize', later) }
  })
  const own = (t: Task) => ('task' in v && v.task === t.id) || seen.split(' ').includes(t.id)
  return <>{createPortal(<>{now.filter((t) => !own(t)).map((t) => <Merge key={t.id} t={t} done={false} />)}
    {done.map((id) => world.tasks.get(id)).filter((t): t is Task => t?.state === 'merged' && !own(t)).map((t) => <Merge key={t.id} t={t} done />)}
    {told.map((t) => <Small key={t.id} t={t} />)}</>, toasts)}<Safe part="extra" name="deleting" off={unasked}><Deleting /></Safe></>
}
