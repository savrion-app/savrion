import { useEffect, useRef, useState } from 'react'
import { ask, Signal, useSignal, world } from './store'
import type { Call, HouseRule, Id, Problem, Reply, UsageRow } from './types'

/// What the pages of the settings ask the engine.

/// Asks when the page opens, and again every `every` ms while someone can see it. What was there stays until the new answer comes.
export function useAsk<K extends Reply['is']>(call: Call, is: K, every = 0) {
  const [got, setGot] = useState<{ data: Extract<Reply, { is: K }> | null; problem: Problem | null }>({ data: null, problem: null }), key = JSON.stringify(call), n = useRef(0)
  const read = () => { const k = ++n.current; return ask(call).then((r) => { if (k === n.current) setGot({ data: r.is === is ? (r as Extract<Reply, { is: K }>) : null, problem: null }) }, (problem: Problem) => { if (k === n.current) setGot((g) => ({ data: g.data, problem })) }) }
  useEffect(() => {
    let on = true, t = 0
    const go = async () => { if (!document.hidden) await read(); if (on && every) t = window.setTimeout(go, every) }
    void go()
    return () => { on = false; n.current++; clearTimeout(t) }
  }, [key, every])
  return { ...got, again: read }
}

/// Your own rules. Kept here too, so that every page and Search knows them at once.
export const house = { rules: null as HouseRule[] | null, s: new Signal() }
const took = (r: Reply) => { if (r.is === 'rules') { house.rules = r.rules; house.s.fire() } }
export const readRules = () => ask({ cmd: 'rules.read', args: {} }).then(took)
/// Shows at once, and goes back when the engine can't keep it.
export async function setRules(rules: HouseRule[]) {
  const was = house.rules
  house.rules = rules; house.s.fire()
  try { took(await ask({ cmd: 'rules.set', args: { rules } })) } catch (p) { house.rules = was; house.s.fire(); throw p }
}
export const useRules = () => { useSignal(house.s); useEffect(() => { if (!house.rules) void readRules().catch(() => {}) }, []); return house.rules }
export const countsIn = (r: HouseRule, project: Id) => r.on && (!r.projects.length || r.projects.includes(project))

/// The rules files in a project's own folder, which the agents read by themselves: CLAUDE.md and AGENTS.md, also deeper down.
/// From the file names the engine knows of that folder. The top ones first.
const RULE_FILE = /(^|\/)(claude|agents)\.md$/i, ruleFiles = new Map<Id, string[]>()
export const readBy = (path: string) => (/claude\.md$/i.test(path) ? 'Claude Code reads it' : 'Codex and OpenCode read it')
export function useRuleFiles(project: Id | undefined) {
  const [got, setGot] = useState<{ files: string[] | null; problem: Problem | null }>(() => ({ files: (project && ruleFiles.get(project)) || null, problem: null }))
  useEffect(() => {
    if (!project) return
    let on = true
    Promise.all(['CLAUDE.md', 'AGENTS.md'].map((text) => ask({ cmd: 'files.find', args: { project, task: null, text, first: [], limit: 50 } }))).then((rs) => {
      const files = [...new Set(rs.flatMap((r) => (r.is === 'found' ? r.hits.filter((h) => h.files === null && RULE_FILE.test(h.path)).map((h) => h.path) : [])))]
        .sort((a, b) => a.split('/').length - b.split('/').length || a.localeCompare(b))
      ruleFiles.set(project, files); if (on) setGot({ files, problem: null })
    }, (problem: Problem) => { if (on) setGot({ files: null, problem }) })
    return () => { on = false }
  }, [project])
  return got
}

// ---------- numbers in words

/// As Windows counts: 1 GB is 1024 MB.
export const bytes = (n: number) => { const k = n / 1024, m = k / 1024, g = m / 1024; return !n ? '0' : m < 1 ? `${Math.ceil(k)} KB` : m < 1000 ? `${Math.round(m)} MB` : `${g.toFixed(g < 9.95 ? 1 : 0)} GB` }
export const tokens = (n: number) => (n < 1000 ? String(n) : n < 1e6 ? `${Math.round(n / 1e3)}K` : n < 1e9 ? `${(n / 1e6).toFixed(n < 1e7 ? 1 : 0)}M` : `${(n / 1e9).toFixed(2)}B`)
export const total = (r: Pick<UsageRow, 'input' | 'cached' | 'output'>) => r.input + r.cached + r.output
/// The day on this computer's clock: the number of days since 1970, so that summer time doesn't matter.
export const dayOf = (at: number | Date) => { const d = new Date(at); return Math.round(Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()) / 864e5) }
export const dateOf = (day: number) => { const d = new Date(day * 864e5); return new Date(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate()) }
/// Adds up what belongs together, the most first.
export function sums<T, K extends string>(list: T[], key: (x: T) => K, n: (x: T) => number) { const m = new Map<K, { key: K; of: T[]; n: number }>(); for (const x of list) { const k = key(x), g = m.get(k) ?? { key: k, of: [], n: 0 }; g.of.push(x); g.n += n(x); m.set(k, g) } return [...m.values()].sort((a, b) => b.n - a.n) }
/// The likely range of a share, when `k` of `n` went well (Wilson, 90%).
export function likely(k: number, n: number): [number, number] { if (!n) return [0, 1]; const z = 1.645, p = k / n, d = 1 + (z * z) / n, m = (p + (z * z) / (2 * n)) / d, w = (z * Math.sqrt((p * (1 - p)) / n + (z * z) / (4 * n * n))) / d; return [Math.max(0, m - w), Math.min(1, m + w)] }
export const projectName = (id: Id) => world.projects.get(id)?.name ?? 'a project that is gone'

/// Rows in groups of one agent each, in the order the list already has: an agent's logo can then show once, over its rows.
export function byAgent<T, K>(list: T[], key: (x: T) => K): [K, T[]][] {
  const m = new Map<K, T[]>()
  for (const x of list) { const k = key(x); m.set(k, [...(m.get(k) ?? []), x]) }
  return [...m]
}
