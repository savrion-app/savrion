import { useState } from 'react'
import { accountName, rateKey, type Seen } from './accounts'
import { Gauge } from './kit/gauge'
import { AgentLogo, cx } from './kit/kit'
import { agentName } from './store'
import { go } from './ui'
import { fullest, limitNow, unknownWhy, usagePeek, usageTitle, useUsageNow } from './usage'

/// How much of a plan is used, as a gauge, and only what matters next to it: when it runs out, or that it's used up. Pointing
/// at it shows the number and the time until it starts again. A plan without a number says so, instead of leaving the row out.
/// The words come from the same place as the Usage page. The name read out starts with the words you see (a11y.mjs).
export function Usage({ a }: { a: Seen }) {
  useUsageNow()
  const l = fullest(a), why = l ? null : unknownWhy(a), [, look] = useState(0)
  const name = a.account || a.usual ? `${agentName(a.kind)}, ${accountName(a.kind, a.account)}` : agentName(a.kind)
  // Only what is connected. How to install one or sign in is on the New task page and in Settings, Agents and models.
  if (!a.found || a.signed_in === false) return null
  if (!l && !why) return null
  if (!l) return <button type="button" data-plan={rateKey(a)} onClick={() => go({ at: 'settings', page: 'usage' })} aria-label={`${name}, usage not known. ${why}. Open usage`} className="nav use unknown" title={why!}>
    <i className="use-mark"><Gauge p={null} z={22} /><AgentLogo a={a.kind} z={12} /></i><span title={name}>{name}</span>{' '}<small>Not known</small></button>
  const u = limitNow(rateKey(a), l), details = usageTitle(a)
  return <button type="button" data-plan={rateKey(a)} onClick={() => go({ at: 'settings', page: 'usage' })} onPointerEnter={() => look((x) => x + 1)} aria-label={`${name}, ${u.short || u.line}. ${details}. Open usage`} className={cx('nav use', u.tone && 'tight')} title={details}>
    <i className="use-mark"><Gauge p={u.pct} z={22} /><AgentLogo a={a.kind} z={12} /></i><span title={name}>{name}</span>{u.short && <>{' '}<small className="use-w">{u.short}</small></>}<small className="use-peek" aria-hidden>{usagePeek(l)}</small></button>
}
