import { AgentLogo, Mark } from './kit/kit'
import { agentName } from './store'
import { Planet } from './orbit'
import { type Subs, useSubs, works, doing, nameOf, stateOf } from './subagents'
import type { Subagent } from './types'

export function Face({ s, subs, size, mixed = subs.mixed }: { s: Subagent; subs: Subs; size: 16 | 24 | 40; mixed?: boolean }) {
  // Live updates can beat the list from disk. Reserve the same space until we
  // know the creation order, so a helper never borrows another helper's planet.
  const icon = s.state === 'stopped' ? <Mark s="pause" /> : subs.state !== 'ready'
    ? <span className="orbit-planet" style={{ width: size, height: size }} aria-hidden="true">
      {s.state === 'working' && !s.asks
        ? <span style={{ inset: '14%', background: 'var(--f)', borderRadius: '50%' }} />
        : <span style={{ display: 'grid', placeItems: 'center' }}><Mark s={s.asks ? 'ask' : s.state === 'failed' ? 'fail' : 'ready'} /></span>}
    </span>
    : <Planet id={s.id} state={s.asks ? 'needs' : s.state} variant={subs.variant(s.id)} size={size} />
  if (!mixed || !s.agent || s.agent === 'fake') return icon
  const name = agentName(s.agent)
  return <span className="sa-pair" style={{ display: 'inline-flex', flex: 'none', alignItems: 'center', gap: 3 }}>{icon}
    <span data-provider={s.agent} title={name} role="img" aria-label={name} style={{ display: 'flex' }}><AgentLogo a={s.agent} z={size === 16 ? 11 : 13} /></span>
  </span>
}

export function Asker({ task, id }: { task: string; id: string }) {
  const subs = useSubs(task), s = subs.all.get(id)
  return s ? <Face subs={subs} s={s} size={16} /> : <Mark s="ask" />
}

export function ActiveFaces({ task }: { task: string }) {
  const subs = useSubs(task)
  const waiting: Subagent[] = [], active: Subagent[] = []
  for (const s of subs.all.values()) {
    if (!works(s)) continue
    if (s.asks) waiting.push(s)
    else if (active.length < 3) active.push(s)
    if (waiting.length === 3) break
  }
  return <>{waiting.concat(active.slice(0, 3 - waiting.length)).map((s) => {
    const provider = subs.mixed && s.agent && s.agent !== 'fake' ? agentName(s.agent) : ''
    const label = [nameOf(s), stateOf(s), provider].filter(Boolean).join(' · ')
    const activity = !s.asks && s.doing && s.step ? doing(s) : undefined
    return <span className="ov-face" key={s.id} role="img" aria-label={label} aria-description={activity} title={activity ? `${label} · ${activity}` : label}><Face subs={subs} s={s} size={16} /></span>
  })}</>
}
