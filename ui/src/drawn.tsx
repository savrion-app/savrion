import './drawn.css'
import { Component, type ReactNode, useEffect, useMemo, useState } from 'react'
import { Draw, Legend, Table, tooMany } from './chart'
import { asMarkdown, read } from './chartdata'
import { type Kind, room, tall, widthOf } from './drawnkind'
import { B, cx } from './kit/kit'
import { Code, CopyB } from './md'
import { FRAME, page, ready } from './visual'

/// A chart or a small visual in an answer, in the place that md.tsx kept for it. What can't be drawn is shown as the code it is,
/// with one sentence that says why.
type Props = { kind: Kind; text: string; info: string; open: boolean }
export function Drawn(p: Props) {
  // While it's being written its place is there already, as high as it will be, so the answer around it stays where it is.
  if (p.open) return <div className="drawn" data-drawn style={{ height: room(p.kind, p.text, p.info) }}><p className="vz-wait">{p.kind === 'chart' ? 'Drawing the chart…' : 'Drawing…'}</p></div>
  return <Whole key={p.text} {...p}>{p.kind === 'chart' ? <ChartBox {...p} /> : <VisualBox {...p} />}</Whole>
}
/// One that breaks while it's drawn is shown as its code, and the chat around it stays.
class Whole extends Component<Props & { children: ReactNode }, { broke: boolean }> {
  state = { broke: false }
  static getDerivedStateFromError = () => ({ broke: true })
  render() { const { kind, text, info, children } = this.props; return this.state.broke ? <AsCode why={`This ${kind} can’t be ${kind === 'chart' ? 'drawn' : 'shown'}: something in it went wrong, so here is its code.`} text={text} info={info} /> : children }
}
const AsCode = ({ why, text, info }: { why: string; text: string; info: string }) => <div className="vz-no"><p>{why}</p><Code text={text} info={info === 'chart' ? 'json' : /^\s*<svg/i.test(text) ? 'svg' : 'html'} /></div>

function ChartBox({ text, info }: Props) {
  const c = useMemo(() => read(text), [text]), [table, setTable] = useState(false)
  if ('why' in c) return <AsCode why={c.why} text={text} info={info} />
  const many = tooMany(c), rows = table || many
  return <figure className={cx('drawn vz-chart', c.type === 'share' && 'vz-share')} data-drawn style={c.type === 'share' ? { minHeight: room('chart', text, info) } : { height: room('chart', text, info) }}>
    <div className="vz-h"><figcaption title={c.title}>{c.title || 'Chart'}{c.unit.length > 1 && c.type !== 'share' && <small>{c.unit}</small>}</figcaption>
      {!many && <B k="gho" h={26} icon={table ? 'chart-column' : 'list-checks'} lab={table ? 'Show as chart' : 'Show as table'} onClick={() => setTable(!table)} />}
      <CopyB lab="Copy the numbers" text={() => asMarkdown(c)} md /></div>
    {many && <p className="vz-m">Too many series to tell apart in a chart, so here are the numbers.</p>}
    {rows ? <Table c={c} /> : <><Legend c={c} /><Draw c={c} /></>}
  </figure>
}

const root = () => document.documentElement, reduced = matchMedia('(prefers-reduced-motion: reduce)')
const lookNow = () => { const d = root().dataset; return [d.theme, d.skin, d.contrast, d.motion, d.glass, reduced.matches].join() }
/// The frame has its own page, so the colours of the app go along, and again when they change.
function useLook() {
  const [look, set] = useState(lookNow)
  useEffect(() => {
    const on = () => set(lookNow()), o = new MutationObserver(on); on()
    o.observe(root(), { attributes: true, attributeFilter: ['data-theme', 'data-skin', 'data-contrast', 'data-motion', 'data-glass'] }); reduced.addEventListener('change', on)
    return () => { o.disconnect(); reduced.removeEventListener('change', on) }
  }, [])
  return look
}
function VisualBox({ text, info }: Props) {
  const v = useMemo(() => ready(text), [text]), [code, setCode] = useState(false), [big, setBig] = useState(false), look = useLook()
  const doc = useMemo(() => {
    if ('why' in v) return ''
    const s = getComputedStyle(root()), d = root().dataset
    return page(v, { dark: d.theme !== 'light', still: d.motion === 'off' || reduced.matches, px: parseFloat(getComputedStyle(document.body).fontSize) || 13, colour: (n) => s.getPropertyValue(n).trim() })
  }, [v, look])
  if ('why' in v) return <AsCode why={v.why} text={text} info={info} />
  const h = tall(text, info), name = v.title || (v.svg ? 'Drawing' : 'Visual')
  return <figure className="drawn vz-visual" data-drawn={code ? undefined : ''}>
    <div className="vz-h"><figcaption title={v.title || undefined}>{name}</figcaption>
      {!v.svg && !code && <B k="gho" h={26} icon={big ? 'minimize' : 'maximize'} lab={big ? 'Make it smaller' : 'Make it larger'} onClick={() => setBig(!big)} />}
      <B k="gho" h={26} icon={code ? 'eye' : 'file-code'} lab={code ? 'Show the visual' : 'Show the code'} onClick={() => setCode(!code)} /></div>
    {code ? <Code text={text} info={v.svg ? 'svg' : 'html'} />
      : <iframe className={cx(!v.own && 'vz-paper', !v.moves && 'vz-flat')} {...FRAME} srcDoc={doc} title={name} tabIndex={v.moves ? undefined : -1}
        style={{ width: widthOf(text), height: big ? `max(${h}, 70vh)` : h, colorScheme: v.own && root().dataset.theme !== 'light' ? 'dark' : 'light' }} />}
  </figure>
}
