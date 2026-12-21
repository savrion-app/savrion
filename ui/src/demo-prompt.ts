import { LIST } from './demo-panel'
import type { Hit, SkillList } from './types'

/// `@` of the pretend engine. The real one (crates/engine/src/find.rs) knows better which fits best.
const ODD = ['docs/My notes (old).md', 'docs/Überblick 2026.md', 'docs/say "hi" now.md', 'docs/pay\u2215roll.md', 'docs/a\u202Egnp.exe', 'docs/文件/计划.md', 'app/[$lang]/page.tsx', `docs/${'a-very-long-folder-name/'.repeat(5)}the-name-of-this-file-is-long-too.test.ts`]
const aside = (p: string) => /(^|\/)(\.|dist\/|build\/|node_modules\/)|-lock\.\w+$/.test(p)
/// `alone`: a chat without a folder has only what it made.
export function found(changed: string[], text: string, first: string[], limit: number, alone = false): Hit[] {
  const files = alone ? changed : [...new Set([...LIST.filter((f) => !f.includes('node_modules/')), ...changed, ...ODD])], folders = new Map<string, number>()
  for (const f of files) for (let i = f.indexOf('/'); i > 0; i = f.indexOf('/', i + 1)) folders.set(f.slice(0, i + 1), (folders.get(f.slice(0, i + 1)) ?? 0) + 1)
  const all: Hit[] = [...files.map((path) => ({ path, files: null, at: [] })), ...[...folders].map(([path, n]) => ({ path, files: n, at: [] }))]
  const words = text.toLowerCase().replace(/\\/g, '/').split(/\s+/).filter(Boolean), rank = (p: string) => { const i = first.indexOf(p); return i < 0 ? 0 : 30 - Math.min(i, 20) }
  const near = first.flatMap((p) => all.filter((h) => h.path === p)), dirs = [...new Set(near.map((h) => h.path.replace(/[^/]+\/?$/, '')))].filter((d) => d && !aside(d)).slice(0, 4).flatMap((p) => all.filter((h) => h.path === p))
  if (!words.length) return [...new Set([...near, ...dirs, ...all.filter((h) => !h.path.replace(/\/$/, '').includes('/')).sort((a, b) => +aside(a.path) - +aside(b.path) || +(a.files === null) - +(b.files === null) || a.path.localeCompare(b.path))])].slice(0, limit)
  return all.flatMap((h) => {
    const low = h.path.toLowerCase(), base = low.replace(/\/$/, '').lastIndexOf('/') + 1; let score = rank(h.path) - low.length / 10 - (h.files === null ? 0 : 5); const at: number[] = []
    for (const w of words) {
      const i = low.indexOf(w, base), k = i >= 0 ? i : low.indexOf(w)
      if (k >= 0) { score += i === base ? 100 : i >= 0 ? 70 : 40; for (let n = 0; n < w.length; n++) at.push(k + n); continue }
      score -= 60; let j = 0; const mine: number[] = []
      for (const c of w) { j = low.indexOf(c, j); if (j < 0) return []; mine.push(j++) }
      at.push(...mine)
    }
    return [{ ...h, at, score }]
  }).sort((a, b) => b.score - a.score).filter((h, _, l) => h.score > 0 || l[0].score <= 0).slice(0, limit).map(({ score: _, ...h }) => h)
}
export const skillsOf = (project: string): SkillList[] => [
  { project, agent: 'claude', skills: [{ name: 'release-notes', about: 'Writes what changed since the last version, in words a customer understands.' }, { name: 'db-migrate', about: 'Makes a migration for the database and tries it on a copy first.' }, { name: 'say "hi"', about: '' },
    // Claude's own commands, as it lists them: Savrion's own items stand for some of them.
    { name: '/init', about: 'Write a CLAUDE.md file with what to know about this project' }, { name: '/goal', about: 'Set a goal Claude checks before stopping' }, { name: '/compact', about: 'Clear the chat but keep a summary' }, { name: '/security-review', about: 'Look for security problems in the changes' }] },
  { project, agent: 'codex', skills: [{ name: 'release-notes', about: 'Writes what changed since the last version.' }] },
]
