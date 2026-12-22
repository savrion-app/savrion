import { type PointerEvent as Press, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { Diff, flowOf, Lines } from './diff'
import { pic, shows } from './files'
import { Finding, type Hit, type Look, spots } from './find'
import { B, base, cx, fileIcon, Icon, Mark, Over } from './kit/kit'
import { copy, InFile, Markdown } from './md'
import { fold } from './nav'
import { noDiff, readDiff } from './changes'
import { Ghost } from './panel'
import { Path } from './row-tools'
import { shownName } from './shown'
import { agentName, ask, busy, useSignal } from './store'
import { useInk } from './ink'
import './answerpic.css'
import { linkIn, secret, type Tree, up } from './tree'
import type { FileChange, Problem, Task } from './types'
import { act, bigPanel, medium, scale, showFile, speak, tabs } from './ui'
import { editAt } from './goto'
import { EditButtons, Editor, useEditing } from './fileedit'
import { canWork } from './fileacts'

/// One file of a task's copy: text with the colours of its language, Markdown as a page, or a picture. It's read again while
/// the agent works, and your place stays.

/// What the agent writes right now, as the engine names it.
export const writingOf = (t: Task) => (busy(t) && t.now ? t.now.replace(/\\/g, '/') : null)
export const isNow = (now: string | null, path: string) => !!now && (now === path || now.endsWith('/' + path))
const isMd = (p: string) => /\.(md|markdown|mdx)$/i.test(p)
/// A drawing and the text it's written in: it shows as the first, and one press goes to the other.
const isSvg = (p: string) => /\.svg$/i.test(p)

type Props = { t: Tree; task: Task; open: { path: string; line?: number; n: number }; change?: FileChange; back: boolean; add: () => void }
export function Preview({ t, task, open, change, back, add }: Props) {
  const { path, line, n } = open, p = pic(path, task.id), own = useRef<{ find?: () => void }>({}).current, el = useRef<HTMLElement>(null)
  const [source, setSource] = useState(t.source.has(path) || !!line), picture = fileIcon(path) === 'image' && shows(p) && !(isSvg(path) && source), now = isNow(writingOf(task), path), entry = t.dirs.get(up(path))?.find((e) => e.name === base(path)), size = entry?.size ?? null
  // Text can be changed here. `off`: this file or this task can't.
  const e = useEditing(t, path, !picture && canWork(task)), off = picture || !canWork(task) || secret(path)
  useSignal(t.sig)
  const close = () => { showFile(task.id, null); requestAnimationFrame(() => document.querySelector<HTMLElement>('.ft-r')?.focus({ preventScroll: true })) }
  useEffect(() => { if (line) setSource(true) }, [n])
  // Enter in the folders goes to the file as soon as it's there.
  const focus = () => { const s = el.current!.querySelector<HTMLElement>('.fp-s'); if (tabs.focus === 'file' && s) { tabs.focus = null; s.focus({ preventScroll: true }) } }
  useEffect(focus)
  const edit = () => void editAt(task.id, path, { line: line ?? null, changed: !!change && change.state !== 'added' })
  const who = agentName(task.agent)
  return <section ref={el} className="fp" aria-label={shownName(path)} data-path={path} onKeyDown={(e) => {
    if (e.ctrlKey && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'f' && own.find) { e.preventDefault(); e.stopPropagation(); own.find() }
    if (back && e.altKey && e.key === 'ArrowLeft') { e.preventDefault(); e.stopPropagation(); close() }
  }}>
    <header>{back && <B k="gho" h={26} icon="arrow-left" lab="Back to all files" onClick={close} />}<Path p={path} />{now && <span className="fp-now" role="status" title={`${who} is writing here`}><Mark s="work" z={12} /><span>{who} is writing here</span></span>}<span className="gap" />
      <EditButtons e={e} path={path} off={off} />
      {!e.on && (isMd(path) || isSvg(path)) && <B k="gho" h={26} icon={source ? 'eye' : 'file-code'} lab={source ? (isSvg(path) ? 'Show as a picture' : 'Show as a page') : 'Show the text itself'} onClick={() => { if (source) t.source.delete(path); else t.source.add(path); setSource(!source) }} />}
      {!e.on && change && !noDiff(change) && <B k="gho" h={26} onClick={() => act.change?.(path)}>Show changes</B>}
      {!e.on && <B k="gho" h={26} icon="external-link" lab="Open in your editor" onClick={edit} />}
      {!medium() && <B k="gho" h={26} icon={tabs.big ? 'minimize' : 'maximize'} lab={tabs.big ? 'Back next to the chat, Esc' : 'Larger'} onClick={() => bigPanel(!tabs.big)} />}
      {!back && <B k="gho" h={26} icon="x" lab="Close the file" onClick={close} />}</header>
    {picture ? <Picture src={p.src!} path={path} size={size} stamp={`${change?.added} ${change?.removed} ${size}`} add={add} />
      : e.on ? <Editor t={t} task={task} path={path} line={line} ed={e.ed} own={own} done={e.end} />
      : <Text t={t} task={task} open={open} change={change} size={size} page={isMd(path) && !source} own={own} edit={edit} there={focus} />}
  </section>
}

type TextProps = { t: Tree; task: Task; open: Props['open']; change?: FileChange; size: number | null; page: boolean; own: { find?: () => void }; edit: () => void; there: () => void }
function Text({ t, task, open: { path, line, n }, change, size, page, own, edit, there }: TextProps) {
  const [r, setR] = useState<{ text: string; d: Diff } | { problem: Problem } | null>(null), [bars, setBars] = useState<Set<number>>(), box = useRef<HTMLDivElement>(null), [look, setLook] = useState(0)
  const was = useRef<string | null>(null), old = useRef(false), place = useRef(t.seen.get(path)).current
  useEffect(() => { const f = () => setLook((x) => x + 1); addEventListener('focus', f); return () => removeEventListener('focus', f) }, [])
  // Another program can write in it without a change in its folder, and then nobody tells. So a small file is looked at again while it is in view.
  useEffect(() => { if ((size ?? 0) > 1 << 18) return; const i = setInterval(() => { if (!document.hidden) setLook((x) => x + 1) }, 3000); return () => clearInterval(i) }, [size])
  useEffect(() => {
    let on = true
    const i = setTimeout(() => void ask({ cmd: 'task.read', args: { task: task.id, path } }).then((a) => {
      old.current = true
      if (on && a.is === 'text' && a.text !== was.current) { was.current = a.text; setR({ text: a.text, d: Diff.of(a.text, path) }) }
    }, (problem: Problem) => { old.current = true; if (on) { was.current = null; setR({ problem }) } }), old.current ? 200 : 0)
    return () => { on = false; clearTimeout(i) }
    // A step of the agent can change a file without another length. A large file waits until its length changes.
  }, [task.id, path, change?.added, change?.removed, size, look, (size ?? 0) < 1 << 20 ? task.seq : 0])
  useEffect(() => {
    if (!change || noDiff(change)) { setBars(undefined); return }
    let on = true
    void readDiff(task, change, null).then((d) => { if (on) setBars(new Set(d.num.filter((_, i) => d.sign[i] === '+'))) }, () => {})
    return () => { on = false }
  }, [change?.added, change?.removed, r])
  const d = r && 'd' in r ? r.d : null, i = d && line ? d.find(line) : -1, h = 20 * scale(), gap = 28 * scale(), did = useRef(0)
  useLayoutEffect(() => {
    const b = box.current
    if (!d || !b) return
    if (line && did.current !== n) { if (!page && i >= 0) b.scrollTop = flowOf(d, h, gap).pos[i] - b.clientHeight * 0.3 } else if (!did.current && place) { b.scrollTop = place.top; b.scrollLeft = place.left }
    did.current = n; there()
  }, [d, n, page])
  const inFile = useMemo(() => ({
    at: (href: string) => linkIn(path, href),
    pic: (href: string, text: string) => { if (/^([a-z][a-z0-9+.-]*:|\/\/)/i.test(href)) return null; const p = pic(linkIn(path, href), task.id); return shows(p) ? <img className="fp-in" src={p.src!} alt={text} title={text || undefined} /> : null },
  }), [path, task.id])
  if (!r) return <div className="fp-g"><Ghost n={8} /></div>
  if ('problem' in r) { const t = r.problem.text, shut = /secret/.test(t); return <div className="ft-none big"><Icon n={shut ? 'lock' : fileIcon(path)} z={20} /><span>{t}</span>{!shut && !/there anymore/.test(t) && <B onClick={edit} icon="external-link">Open in your editor</B>}</div> }
  const find: Look = async function* (q) {
    let hits: Hit[] = []
    for (let x = 0; x < r.d.length; x++) {
      spots(fold(r.d.text[x]), q).forEach((_, k) => hits.push({ key: `${x} ${k}`, at: x / r.d.length, n: k, part: () => box.current?.querySelector(`.dl[data-l="${x}"] > span`), show: () => { const b = box.current!, y = flowOf(r.d, h, gap).pos[x]; if (y < b.scrollTop + 60 || y > b.scrollTop + b.clientHeight - 40) b.scrollTop = y - b.clientHeight * 0.35 } }))
      if (x % 4000 === 3999) { yield hits; hits = [] }
    }
    yield hits
  }
  return <>
    {!page && <Finding box={() => box.current} look={find} stamp={`${r.text.length} ${r.d.length}`} mine={own} />}
    {line && i < 0 && !page ? <p className="fp-no">This file has no line {line}.</p> : null}
    <div ref={box} className={cx('fp-s scroll bare', page && 'page')} tabIndex={0} onScroll={(e) => t.seen.set(path, { top: e.currentTarget.scrollTop, left: e.currentTarget.scrollLeft })}><Over>
      {!r.text ? <p className="ft-none">This file is empty.</p> : page ? <InFile value={inFile}><Markdown text={r.text} /></InFile> : <Lines d={r.d} mark={i >= 0 ? { a: i, b: i } : null} bars={bars} />}
    </Over></div>
  </>
}

const bytes = (n: number) => (n < 1000 ? `${n} bytes` : n < 1e6 ? `${Math.round(n / 1000)} KB` : `${(n / 1e6).toFixed(1)} MB`)
function Picture({ src, path, size, stamp, add }: { src: string; path: string; size: number | null; stamp: string; add: () => void }) {
  // Null: as large as fits, but never larger than it is.
  const [z, setZ] = useState<number | null>(null), [wh, setWh] = useState<[number, number] | null>(null), [lost, setLost] = useState(false), [room, setRoom] = useState<[number, number]>([0, 0]), box = useRef<HTMLDivElement>(null), v = useRef({ stamp, n: 0 })
  // The file changed, so it needs another address, or else the old picture stays.
  if (v.current.stamp !== stamp) v.current = { stamp, n: v.current.n + 1 }
  useLayoutEffect(() => { const f = () => setRoom([box.current!.clientWidth - 48, box.current!.clientHeight - 48]), ro = new ResizeObserver(f); ro.observe(box.current!); f(); return () => ro.disconnect() }, [])
  const k = z ?? (wh ? Math.min(1, Math.max(0.01, Math.min(room[0] / wh[0], room[1] / wh[1]))) : 1)
  const to = (want: number) => {
    const b = box.current!, n = Math.max(0.01, Math.min(64, want)), x = (b.scrollLeft + b.clientWidth / 2) / k, y = (b.scrollTop + b.clientHeight / 2) / k
    setZ(n); speak(`${Math.round(n * 100)}%`)
    // What was in the middle stays in the middle.
    requestAnimationFrame(() => { b.scrollLeft = x * n - b.clientWidth / 2; b.scrollTop = y * n - b.clientHeight / 2 })
  }
  // Ctrl and the wheel make the picture larger here, and not the window.
  const wheel = useRef((_: number) => {}); wheel.current = (by) => to(k * by)
  useEffect(() => { const b = box.current!, f = (e: WheelEvent) => { if (!e.ctrlKey) return; e.preventDefault(); e.stopPropagation(); wheel.current(e.deltaY < 0 ? 1.2 : 1 / 1.2) }; b.addEventListener('wheel', f, { passive: false }); return () => b.removeEventListener('wheel', f) }, [])
  const hold = (e: Press) => { if (e.button) return; const b = box.current!, x = e.clientX + b.scrollLeft, y = e.clientY + b.scrollTop, mv = (m: PointerEvent) => { b.scrollLeft = x - m.clientX; b.scrollTop = y - m.clientY }; b.setPointerCapture(e.pointerId); b.addEventListener('pointermove', mv); b.addEventListener('lostpointercapture', () => b.removeEventListener('pointermove', mv), { once: true }) }
  const ink = useInk(lost ? null : src, path)
  const big = !!wh && (wh[0] * k > room[0] + 49 || wh[1] * k > room[1] + 49)
  return <>
    <div className="fp-p"><div ref={box} className={cx('fp-s fp-pic scroll', big && 'big', ink)} tabIndex={0} onPointerDown={big ? hold : undefined} onDoubleClick={() => (z === null ? to(1) : setZ(null))}
      onKeyDown={(e) => { if (e.ctrlKey || e.altKey) return; if (e.key === '+' || e.key === '=') to(k * 1.2); else if (e.key === '-') to(k / 1.2); else if (e.key === '0') setZ(null); else return; e.preventDefault(); e.stopPropagation() }}>
      {lost ? <div className="ft-none big"><Icon n="image" z={20} /><span>This picture can’t be shown.</span></div>
        : <img src={src.startsWith('http') && v.current.n ? `${src}?v=${v.current.n}` : src} alt={shownName(base(path))} draggable={false} style={wh ? { width: wh[0] * k, height: wh[1] * k } : { opacity: 0 }} onLoad={(e) => setWh([e.currentTarget.naturalWidth, e.currentTarget.naturalHeight])} onError={() => setLost(true)} />}
    </div>{!lost && <div className="fp-z"><B k="gho" h={26} lab="Smaller" onClick={() => to(k / 1.2)}>−</B><span>{Math.round(k * 100)}%</span><B k="gho" h={26} icon="plus" lab="Larger" onClick={() => to(k * 1.2)} /><B k="gho" h={26} off={z === null} onClick={() => setZ(null)}>Fit</B></div>}</div>
    <footer><B icon="message-square" onClick={add}>Add to message</B><B k="gho" icon="copy" onClick={() => copy(path)}>Copy path</B><span className="gap" /><small>{[wh && `${wh[0]} by ${wh[1]}`, size !== null && bytes(size)].filter(Boolean).join(', ')}</small></footer>
  </>
}
