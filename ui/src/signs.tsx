import { lazy, Suspense } from 'react'
import type { Seen } from './accounts'
import { B } from './kit/kit'
import { ask, shell, world } from './store'
import { systemName } from './startup-label'

const on = () => (systemName() ? ` on ${systemName()}` : '')
/// Once its guide was open, Savrion looks for that agent when you come back to the window, until it's there.
const waits = new Set<string>()
let last = 0
const look = () => {
  for (const k of waits) if (world.all.some((a) => a.kind === k && a.found)) waits.delete(k)
  if (!waits.size) return removeEventListener('focus', look)
  if (Date.now() - last > 10_000) { last = Date.now(); void ask({ cmd: 'agents.check', args: {} }).catch(() => {}) }
}
const guide = (kind: string, url: string) => { shell()?.openUrl(url); waits.add(kind); addEventListener('focus', look) }

export function GetCodex() {
  return <B h={28} icon="external-link" title={`Open OpenAI’s instructions for installing Codex CLI${on()}`} onClick={() => guide('codex', 'https://learn.chatgpt.com/docs/codex/cli')}>Get Codex CLI</B>
}

export function GetClaude() {
  return <B h={28} icon="external-link" title={`Open Anthropic’s guide for installing Claude Code${on()}`} onClick={() => guide('claude', 'https://code.claude.com/docs/en/setup')}>Get Claude Code</B>
}

/// The sign-in of an agent, read only when one isn't signed in.
const of = <P extends object>(pick: (m: typeof import('./signin')) => React.ComponentType<P>) => { const X = lazy(() => import('./signin').then((m) => ({ default: pick(m) }))) as unknown as React.ComponentType<P>; return (p: P) => <Suspense fallback={null}><X {...p} /></Suspense> }
export const SignHow = of<{ a: Seen; short?: boolean }>((m) => m.SignHow), SignMore = of<{ a: Seen }>((m) => m.SignMore)
export const SignB = of<{ a: Seen; h?: number; then?: () => void; keys?: string; quiet?: boolean }>((m) => m.SignB)
