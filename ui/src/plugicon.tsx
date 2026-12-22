import { type CSSProperties, useId } from 'react'
import { brands } from './brands'
import { cx, Icon } from './kit/kit'
import type { IconName } from './kit/icons'
import { marks } from './marks'
import type { PlugKind } from './types'

/// The mark of a skill, MCP server or plugin. A known service gets its own logo in its own colours. Everything else has no logo, so it
/// gets a quiet line icon that says what it is: the same one for every skill, every MCP server and every plugin.
const icons: Record<PlugKind, IconName> = { skill: 'book-open', server: 'plug', plugin: 'component' }

const words = new Map<string, string>()
for (const [k, [, , , also]] of Object.entries(brands)) { words.set(k, k); for (const w of also ?? []) words.set(w, k) }
const starters = new Set(['npx', 'uvx', 'node', 'docker', 'npm', 'pnpm', 'bunx', 'deno', 'python', 'python3', 'pipx', 'mcp', 'run', 'latest'])
/// The service a name or an address points at, by whole words only: "sentry", "mcp.sentry.dev", "@sentry/mcp-server".
export function brandOf(name: string, runs: string[] = []): string | undefined {
  const whole = name.toLowerCase().replace(/[^a-z0-9]/g, '')
  if (words.has(whole)) return words.get(whole)
  const hosts = runs.flatMap((r) => { try { return /^https?:\/\//.test(r) ? [new URL(r).hostname] : [] } catch { return [] } })
  const said = (s: string) => s.toLowerCase().split(/[^a-z0-9]+/)
  // What starts a program says nothing about what it connects to.
  const from = runs.filter((r) => !/^https?:/.test(r)).flatMap(said).filter((w) => !starters.has(w))
  for (const w of [...said(name), ...hosts.flatMap(said), ...from]) if (w.length > 1 && words.has(w)) return words.get(w)
}
const light = (hex: string) => { const n = parseInt(hex.slice(1), 16), r = n >> 16, g = (n >> 8) & 255, b = n & 255; return 0.2126 * r + 0.7152 * g + 0.0722 * b }

/// `bare`: the name is already next to it, so a screen reader doesn't hear it twice. `plain`: never a logo, for something that is only
/// offered: a mark of a maker next to it could look like they had a part in it.
export function PlugIcon({ name, kind, runs, z = 32, className, bare, plain }: { name: string; kind: PlugKind; runs?: string[]; z?: number; className?: string; bare?: boolean; plain?: boolean }) {
  const id = useId().replace(/[^\w-]/g, ''), b = plain ? undefined : brandOf(name, runs), m = b && marks[b], style = { '--z': z } as CSSProperties
  if (m) return <span className={cx('pi', 'pi-own', m.full && 'pi-full', className)} style={style}><svg role="img" aria-label={brands[b][0]} aria-hidden={bare || undefined} viewBox={m.v} fill="none" dangerouslySetInnerHTML={{ __html: m.d.replaceAll('$', id) }} /></span>
  if (b) {
    // Near-black marks take the text colour. Deep blues and the like are lifted a little on dark, still in their own hue,
    // so that a thin mark such as PostgreSQL's stays readable.
    const [title, hex, d] = brands[b], l = light(hex)
    return <span className={cx('pi', 'brand', l < 70 ? 'ink' : l < 125 && 'lift', className)} style={{ ...style, '--bc': hex } as CSSProperties}><svg role="img" aria-label={title} aria-hidden={bare || undefined} viewBox="0 0 24 24" width="56%" height="56%"><path d={d} /></svg></span>
  }
  return <span className={cx('pi', 'pi-none', className)} aria-hidden style={style}><Icon n={icons[kind]} z={Math.round(z * .5)} /></span>
}
