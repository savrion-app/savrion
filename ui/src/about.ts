import { systemName } from './startup-label'
import { world } from './store'

declare const __VERSION__: string
/// This copy of Savrion.
export const version = __VERSION__

/// What the system tells every page about itself. On Windows its numbers are steps, not the name that people know.
export async function system() {
  type Data = { platform: string; getHighEntropyValues(x: string[]): Promise<{ platformVersion?: string }> }
  const d = (navigator as { userAgentData?: Data }).userAgentData
  // Without the numbers, which only Windows gives. An unknown system is said as it is.
  if (!d) return systemName() || navigator.platform || 'An unknown system'
  if (d.platform !== 'Windows') return d.platform
  const n = Number.parseInt((await d.getHighEntropyValues(['platformVersion']).catch(() => null))?.platformVersion ?? '')
  return !n ? 'Windows' : n < 13 ? 'Windows 10' : `Windows 11${n >= 19 ? ', 24H2 or newer' : n === 15 ? ', 23H2' : n === 14 ? ', 22H2' : ''}`
}

/// For a question or a report: this version, the system, and the version of each agent that is here. No names, folders or keys.
export function aboutLines(os: string, agents = world.agents): string[] {
  const here = agents.filter((a) => a.version).map((a) => `${a.acp?.name ?? ({ claude: 'Claude Code', codex: 'Codex' } as Record<string, string>)[a.kind] ?? a.kind} ${a.version}`)
  return [`Savrion ${version}`, os, ...here]
}
