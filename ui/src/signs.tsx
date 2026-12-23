import { lazy, Suspense } from 'react'
import type { Seen } from './accounts'
import { B } from './kit/kit'
import { ask, shell, world } from './store'
import type { AgentKind } from './types'
import { systemName } from './startup-label'

const on = () => (systemName() ? ` on ${systemName()}` : '')
const away = new Set<AgentKind>()
/// Opens the guide, and looks for the agent each time you come back, until it's there. The menu this was in can be closed by then.
function get(kind: AgentKind, page: string) {
  shell()?.openUrl(page); if (away.has(kind)) return
  away.add(kind); let last = 0
  const back = () => {
    if (world.agents.find((a) => a.kind === kind)?.found) { away.delete(kind); removeEventListener('focus', back) }
    else if (Date.now() - last > 10_000) { last = Date.now(); ask({ cmd: 'agents.check', args: {} }).catch(() => {}) }
  }
  addEventListener('focus', back)
}
export function GetCodex() {
  return <B h={28} icon="external-link" title={`Open OpenAI’s instructions for installing Codex CLI${on()}`} onClick={() => get('codex', 'https://learn.chatgpt.com/docs/codex/cli#getting-started')}>Get Codex CLI</B>
}

export function GetClaude() {
  return <B h={28} icon="external-link" title={`Open Anthropic’s guide for installing Claude Code${on()}`} onClick={() => get('claude', 'https://code.claude.com/docs/en/setup#install-claude-code')}>Get Claude Code</B>
}

/// The sign-in of an agent, read only when one isn't signed in.
const of = <P extends object>(pick: (m: typeof import('./signin')) => React.ComponentType<P>) => { const X = lazy(() => import('./signin').then((m) => ({ default: pick(m) }))) as unknown as React.ComponentType<P>; return (p: P) => <Suspense fallback={null}><X {...p} /></Suspense> }
export const SignHow = of<{ a: Seen; short?: boolean }>((m) => m.SignHow), SignMore = of<{ a: Seen }>((m) => m.SignMore)
export const SignB = of<{ a: Seen; h?: number; then?: () => void; keys?: string; quiet?: boolean }>((m) => m.SignB)
