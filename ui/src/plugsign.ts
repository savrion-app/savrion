import { ask, hears, shell, Signal } from './store'
import type { AgentKind, Id, PlugPage, Problem } from './types'

/// Signing in to an online server. The agent does it and keeps the sign-in: the engine only tells which page to open, and this window
/// opens it in the user's own browser. Claude Code and Codex each have a sign-in of their own, so with both it goes one after the other.

export type SignFor = { id: Id; agent: AgentKind }
/// `key`: the row it is about. `url`: the page, once there is one. `at` of `of`: which agent it is at.
export type Waiting = SignFor & { key: string; url: string | null; at: number; of: number }
let now: Waiting | null = null, bad: { key: string; why: string } | null = null, turn = 0
export const sSign = new Signal()
const put = (w: Waiting | null, why: typeof bad = null) => { now = w; bad = why; sSign.fire() }
export const waitingFor = (key: string) => (now?.key === key ? now : null)
export const signBad = (key: string) => (bad?.key === key ? bad.why : '')
/// Where you sign in, so that you know which page is the right one. Never the whole address: it has more in it than you need.
export const signHost = (url: string | null) => { try { return url ? new URL(url).hostname : '' } catch { return '' } }

/// Only the window that asked opens it, and only once.
export const heardPage = (c: { is: string } | null | undefined) => {
  const p = c as { is: string; id: Id; agent: AgentKind; url: string } | null | undefined
  if (p?.is !== 'plug_signin' || !now || now.url || p.id !== now.id || p.agent !== now.agent) return
  put({ ...now, url: p.url }); void shell()?.openUrl(p.url)
}
hears.add(heardPage)
export const openAgain = () => { if (now?.url) void shell()?.openUrl(now.url) }

/// `page` gets the list after each agent. True when all of them are in. Null: stopped, or another one took its place.
export async function connect(key: string, all: SignFor[], project: Id | null, page: (p: PlugPage) => void): Promise<boolean | null> {
  const mine = ++turn
  for (const [i, { id, agent }] of all.entries()) {
    put({ key, id, agent, url: null, at: i + 1, of: all.length })
    try {
      const r = await ask({ cmd: 'plugins.signin', args: { id, agent, project } })
      if (r.is === 'plugins') page(r.page)
      if (mine !== turn) return null
      // One no is enough: the second would ask the same again.
      const of = r.is === 'plugins' ? r.page.plugs.find((p) => p.id === id)?.of.find((o) => o.agent === agent) : undefined
      if (of?.seen?.state.is !== 'works') { put(null); return false }
    } catch (p) {
      if (mine !== turn) return null
      put(null, { key, why: (p as Problem).text }); return false
    }
  }
  put(null); return all.length > 0
}
export function stopSign() { turn++; put(null); void ask({ cmd: 'plugins.signin.stop', args: {} }).catch(() => {}) }
