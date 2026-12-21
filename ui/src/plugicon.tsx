import type { CSSProperties } from 'react'
import { brands } from './brands'
import { cx } from './kit/kit'

/// The mark of a skill, MCP server or plugin. A known service gets its own logo in its own colour. Everything else gets its first
/// letter on a soft gradient whose colour comes from the name, so the same name looks the same each time.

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
// A few colours that look good as a soft gradient, in dark and light. The name picks one.
const hues = [262, 222, 192, 162, 332, 22, 292, 142, 242, 352]
const hue = (s: string) => { let h = 2166136261; for (const c of s) { h ^= c.charCodeAt(0); h = Math.imul(h, 16777619) } return hues[(h >>> 0) % hues.length] }
const light = (hex: string) => { const n = parseInt(hex.slice(1), 16), r = n >> 16, g = (n >> 8) & 255, b = n & 255; return 0.2126 * r + 0.7152 * g + 0.0722 * b }

/// `bare`: the name is already next to it, so a screen reader doesn't hear it twice.
export function PlugIcon({ name, runs, z = 32, className, bare }: { name: string; runs?: string[]; z?: number; className?: string; bare?: boolean }) {
  const b = brandOf(name, runs)
  if (b) {
    // Near-black marks take the text colour. Deep blues and the like are lifted a little on dark, still in their own hue,
    // so that a thin mark such as PostgreSQL's stays readable. The tile gets a hint of the brand colour.
    const [title, hex, d] = brands[b], l = light(hex)
    return <span className={cx('pi', 'brand', l < 70 ? 'ink' : l < 125 && 'lift', className)} style={{ '--z': z, '--bc': hex } as CSSProperties}><svg role="img" aria-label={title} aria-hidden={bare || undefined} viewBox="0 0 24 24" width="56%" height="56%"><path d={d} /></svg></span>
  }
  const style = { '--z': z } as CSSProperties
  const h = hue(name.toLowerCase()), letter = (/[\p{L}\p{N}]/u.exec(name)?.[0] ?? '?').toUpperCase()
  return <span className={cx('pi', 'mono', className)} aria-hidden style={{ ...style, '--hue': h } as CSSProperties}>{letter}</span>
}
