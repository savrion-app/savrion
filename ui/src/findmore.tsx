import { useEffect, useMemo, useRef, useState } from 'react'
import './findmore.css'
import { byWord, groups, mostUsed, number, type Group, type Offer, recommended, runsWord, search } from './catalogue'
import { B, cx, Icon } from './kit/kit'
import { PlugIcon } from './plugicon'
import { Found, roam } from './setkit'
import type { PlugKind } from './types'

/// What there is to add, under what you have: a few that we recommend, then the rest with the most used first. Only a part of it shows
/// until you ask for more. The names and lines were chosen by us, and every number says who counted it and when.

const SHOWN = 10, STEP = 30
const mem: { group: Group | 'all'; shown: number } = { group: 'all', shown: SHOWN }

export type Have = 'yours' | 'update' | ''
function Offered({ o, q, have, wait, add }: { o: Offer; q: string; have: Have; wait: boolean; add: (o: Offer) => void }) {
  const n = number(o), row = useRef<HTMLDivElement>(null), pressed = useRef(false)
  // The button goes when it's done, and the keyboard stays in this row.
  useEffect(() => { if (have !== 'yours' || !pressed.current) return; pressed.current = false; if (document.activeElement === document.body) row.current?.querySelector<HTMLElement>('.pl-yours')?.focus() }, [have])
  return <div className="pl-offer fm" role="listitem" ref={row} data-offer={o.id}>
    <PlugIcon kind={o.kind} name={o.name} z={36} plain bare />
    <span className="pl-n"><b><span><Found t={o.name} q={q} /></span><small className={cx('fm-by', o.by)} title={runsWord[o.runs]}>{o.by !== 'community' && <Icon n="shield-check" z={12} />}{o.by === 'savrion' ? byWord.savrion : `${byWord[o.by]}, ${o.maker}`}</small></b>
      <small title={o.about}><Found t={o.about} q={q} /></small></span>
    <span className="fm-n" title={n?.full}>{n?.t}</span>
    {have === 'yours' ? <span className="pl-yours" tabIndex={-1}><Icon n="check" z={14} />Added</span> : <B k="gho" h={30} icon={have ? 'refresh-cw' : 'plus'} lab={wait ? `Adding ${o.name}` : `${have ? 'Update' : 'Add'} ${o.name}`} off={wait} onClick={() => { pressed.current = true; add(o) }} />}
  </div>
}

export function FindMore({ list, q, tab, have, busy, add }: { list: Offer[]; q: string; tab: 'all' | PlugKind; have: (o: Offer) => Have; busy: ReadonlySet<string>; add: (o: Offer) => void }) {
  const [group, setGroup] = useState(mem.group), [shown, setShown] = useState(mem.shown)
  mem.group = group; mem.shown = shown
  const here = useMemo(() => (tab === 'all' ? list : list.filter((o) => o.kind === tab)), [list, tab])
  const sorted = useMemo(() => (q ? search(here, q) : mostUsed(here, list)), [here, list, q])
  const chips = groups.filter(([g]) => here.some((o) => o.group === g)), at = chips.some(([g]) => g === group) ? group : 'all'
  const best = q || at !== 'all' ? [] : recommended(here), rest = sorted.filter((o) => (q || at === 'all' || o.group === at) && !best.includes(o))
  // In one group ours come first: nobody has counted them yet, so they would always be at the bottom.
  const rows = !q && at !== 'all' ? [...rest.filter((o) => o.by === 'savrion'), ...rest.filter((o) => o.by !== 'savrion')] : rest, part = rows.slice(0, shown)
  if (!here.length || (q && !rows.length)) return null
  const rowsOf = (of: Offer[]) => <div className="pl-offers" role="list">{of.map((o) => <Offered key={o.id} o={o} q={q} have={have(o)} wait={busy.has(o.id)} add={add} />)}</div>
  return <section className="pl-disc" aria-label="Find more">
    <div className="pl-dh"><h2>{q ? 'You can add' : 'Find more'}</h2></div>
    {best.length > 0 && <><h3>Recommended</h3>{rowsOf(best)}</>}
    {!q && <div className="fm-h"><h3>{at === 'all' ? 'Most used' : chips.find((c) => c[0] === at)![1]}</h3>
      {chips.length > 1 && <span className="fm-g" role="radiogroup" aria-label="What it is for" onKeyDown={roam}>{[['all', 'All'] as const, ...chips].map(([g, t]) => <button key={g} type="button" role="radio" aria-checked={at === g} tabIndex={at === g ? 0 : -1} onClick={() => { setGroup(g); setShown(SHOWN) }}>{t}</button>)}</span>}</div>}
    {rowsOf(part)}
    {part.length < rows.length && <B k="gho" h={28} className="pl-more" icon="chevron-down" onClick={() => setShown(shown + STEP)}>Show more<small className="dim">{rows.length - part.length} left</small></B>}
    <p className="fm-note">Names belong to their makers, who aren’t connected to Savrion. Point at a number to see who counted it.</p>
  </section>
}
