import { useState } from 'react'
import { tell } from './ask'
import { B } from './kit/kit'
import { copy } from './md'
import { oldTold } from './paysay'
import { Switch } from './setkit'
import { agentName, keep } from './store'
import type { AgentInfo } from './types'
import { act } from './ui'

/// What pays for Claude when there is an API key for it on this computer, and a program that is too old. The plan goes first:
/// a key never costs money because nobody looked.

const name = (a: AgentInfo) => (a.kind === 'claude' ? 'Claude Code' : agentName(a.kind))
const pay = (a: AgentInfo, used: boolean) => tell({ cmd: 'agent.key', args: { agent: a.kind, used } })
const older = (a: AgentInfo) => a.version === null ? `The ${name(a)} on this computer is too old for Savrion.` : `${name(a)} ${a.version} is older than what Savrion was tried with, so some things may not work.`

/// Above the box of a new task, until you answered.
export function PayLine({ a }: { a: AgentInfo }) {
  const [gone, setGone] = useState(false), [wait, setWait] = useState(false), k = a.key
  if (gone) return null
  const choose = async (used: boolean) => { setWait(true); const r = await pay(a, used); setWait(false); if (r) act.focus?.() }
  if (k && !k.chosen) return <div className="mode-l" role="note">
    <span>{k.plan ? 'There is an API key for Claude on this computer. It’s paid per use, so Savrion uses your plan.' : 'Claude uses the API key on this computer, so what you do here is paid per use.'}</span>
    {k.plan && <B k="gho" h={26} off={wait} onClick={() => void choose(true)}>Use the key</B>}
    <B h={26} off={wait} onClick={() => void choose(!k.plan)}>{k.plan ? 'Use my plan' : 'OK'}</B></div>
  return <div className="mode-l" role="note"><span>{older(a)} Type <code>{a.old}</code> in a terminal to update it.</span>
    <B k="gho" h={26} onClick={() => copy(a.old!)}>Copy</B><B h={26} onClick={() => { keep.set(oldTold(a), a.version); setGone(true); act.focus?.() }}>OK</B></div>
}

/// The same in Settings, under the agent, where it stays.
export function PayRow({ a }: { a: AgentInfo }) {
  const k = a.key
  return <>
    {k && <div className="agent-more"><span>{k.plan ? <>Pay with the API key on this computer<small>{k.used ? 'Every message is paid per use, and your plan isn’t used.' : 'Off: Claude uses your plan. This counts from the next message that starts Claude.'}</small></> : <>Claude uses the API key on this computer<small>What you do is paid per use. Sign in with a plan to use that.</small></>}</span>
      {k.plan && <Switch label="Pay with the API key on this computer" on={k.used} set={(on) => void pay(a, on)} />}</div>}
    {a.old && <div className="agent-more"><span>{older(a)}<small>Type <code>{a.old}</code> in a terminal to update it, then check again.</small></span><B h={28} icon="copy" onClick={() => copy(a.old!)}>Copy</B></div>}
  </>
}
