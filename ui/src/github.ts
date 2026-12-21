import { issueRevision, matchesIssue } from './issue-review'
import { useEffect, useRef, useState } from 'react'
import { count } from './kit/kit'
import { ovOnly } from './nav'
import { ask, hears, keep, Signal, useSignal, useWorld, world } from './store'
import type { Ci, GitHub, GitHubAge, GitHubWhat, Id, Issue, IssuePage, MergeWay, Problem, Pull, PullPage, Task } from './types'
import { say, speak } from './ui'

/// What the window knows of GitHub. The engine asks GitHub, and only for what someone looks at here. All text in it comes from
/// strangers, so it's drawn as text and never as HTML.

export const hubs = new Map<Id, GitHub>(), sHub = new Signal()
/// The sign-in that goes on now: the code to type on the page of GitHub.
export const signing = { on: false, code: null as string | null, url: null as string | null, problem: null as Problem | null, done: 0 }, sSigning = new Signal()
hears.add((c) => {
  if (!c) { begun.clear(); void Promise.all([...world.projects.keys()].map((p) => read(p, 'pulls', 'kept'))) }
  else if (c.is === 'github') { hubs.set(c.github.project, c.github); sHub.fire() }
  else if (c.is === 'github_signin') {
    Object.assign(signing, { code: c.code ?? signing.code, url: c.url ?? signing.url, problem: c.problem })
    if (c.done) { signing.on = false; if (!c.problem) { signing.done++; speak('Signed in to GitHub'); for (const p of hubs.keys()) void read(p, 'pulls', 'again') } }
    sSigning.fire()
  }
})

// ---------- reading

const asking = new Map<string, Promise<void>>(), begun = new Set<Id>()
/// Asks the engine, once at a time for the same thing.
export function read(project: Id, what: GitHubWhat, age: GitHubAge, pages = 1): Promise<void> {
  const k = `${project} ${what} ${age} ${pages}`, now = asking.get(k)
  if (now) return now
  const p = ask({ cmd: 'github.read', args: { project, what, age, pages } }).then((r) => { if (r.is === 'github') { hubs.set(project, r.github); sHub.fire() } }, () => {}).finally(() => asking.delete(k))
  asking.set(k, p)
  return p
}
/// The projects of the list, after the filter in the sidebar.
export const shownProjects = (): Id[] => { const all = [...world.projects.values()].sort((a, b) => b.used.localeCompare(a.used)).map((p) => p.id); return ovOnly.id && world.projects.has(ovOnly.id) ? [ovOnly.id] : all }

/// Everything the engine still knows, once, for the numbers in the title bar. It doesn't go to the internet.
export function useHubs() {
  useWorld(); useSignal(sHub); useSignal(ovOnly.s)
  const ids = [...world.projects.keys()].join(' ')
  useEffect(() => { for (const p of world.projects.keys()) if (!begun.has(p)) { begun.add(p); if (!hubs.has(p)) void read(p, 'pulls', 'kept') } }, [ids])
  return hubs
}
const EVERY = 60_000
/// Keeps a list fresh while it's on the screen. One project after the other, so a long list doesn't start twenty programs at once.
export function useFresh(what: GitHubWhat): { busy: boolean; again: () => void } {
  useHubs()
  const [busy, setBusy] = useState(false), ids = shownProjects().join(' ')
  const run = async (age: GitHubAge, live: () => boolean) => { setBusy(true); try { for (const p of shownProjects()) { if (!live()) return; await read(p, what, age) } } finally { setBusy(false) } }
  useEffect(() => {
    let on = true, last = Date.now()
    const go = () => { if (document.hidden) return; last = Date.now(); void run('looked', () => on) }
    const back = () => { if (Date.now() - last > 15_000) go() }, i = setInterval(go, EVERY)
    go(); addEventListener('focus', back); document.addEventListener('visibilitychange', back)
    return () => { on = false; clearInterval(i); removeEventListener('focus', back); document.removeEventListener('visibilitychange', back) }
  }, [what, ids])
  return { busy, again: () => void run('again', () => true) }
}
const pages = new Map<string, PullPage>()
// A project can switch remote, and another account can read the same pull.
export const pullScope = (project: Id, number: number, g = hubs.get(project)) =>
  JSON.stringify([project, g?.repo, g?.me, number])

/// One pull request, for as long as it's open here. While CI runs it's looked at more often.
export function usePull(project: Id, number: number) {
  useSignal(sHub)
  const k = pullScope(project, number), [loaded, setPage] = useState<{ key: string; page: PullPage } | null>(null), [problem, setProblem] = useState<Problem | null>(null), [busy, setBusy] = useState(false)
  const page = loaded?.key === k ? loaded.page : pages.get(k) ?? null
  const load = async (age: GitHubAge) => {
    setBusy(true)
    try {
      const r = await ask({ cmd: 'github.pull', args: { project, number, age } })
      if (r.is === 'pull' && r.page.pull.number === number && k === pullScope(project, number)) {
        pages.set(k, r.page); setPage({ key: k, page: r.page }); setProblem(null)
      }
    } catch (p) { if (k === pullScope(project, number)) setProblem(p as Problem) } finally { setBusy(false) }
  }
  const moves = !!page && (page.pull.fits === 'unknown' || page.pull.ci.some((c) => c.state === 'running' || c.state === 'waiting'))
  useEffect(() => { void load('looked') }, [k])
  useEffect(() => { const i = setInterval(() => { if (!document.hidden) void load('looked') }, moves ? 20_000 : EVERY); return () => clearInterval(i) }, [k, moves])
  // The list hears of a merge first.
  const of = hubs.get(project), now = [...(of?.pulls ?? []), ...(of?.merged ?? [])].find((p) => p.number === number)
  const pull = page && now && now.head === page.pull.head ? { ...page.pull, state: now.state, merging: now.merging, stopped: now.stopped, read: now.read, merged: now.merged, merged_by: now.merged_by } : page?.pull ?? now ?? null
  return { page, pull, hub: of ?? null, problem, busy, again: () => load('again') }
}
export function useIssue(project: Id, number: number) {
  const revision = issueRevision(hubs.get(project), number), serial = useRef(0)
  const [loaded, set] = useState<{ key: string; page: IssuePage } | null>(null), [problem, setProblem] = useState<Problem | null>(null)
  const load = async () => {
    const id = ++serial.current
    set(null); setProblem(null)
    const changed: Problem = { kind: 'github_moved', text: 'Check the GitHub account and refresh the issue.', detail: null }
    if (!revision) {
      // Only a pull list read resolves the account on first use.
      if (!hubs.get(project)?.me) await read(project, 'pulls', 'again')
      if (id === serial.current && !issueRevision(hubs.get(project), number)) setProblem(changed)
      return
    }
    try {
      const r = await ask({ cmd: 'github.issue', args: { project, number } })
      const current = hubs.get(project)
      if (id !== serial.current || revision !== issueRevision(current, number)) return
      if (r.is === 'issue' && matchesIssue(current, number, r.page)) set({ key: revision, page: r.page })
      else setProblem(changed)
    } catch (p) { if (id === serial.current) setProblem(p as Problem) }
  }
  useEffect(() => { void load(); return () => { serial.current++ } }, [project, number, revision])
  const again = async () => {
    const id = ++serial.current
    await read(project, 'issues', 'again')
    if (id === serial.current && revision === issueRevision(hubs.get(project), number)) void load()
  }
  return { page: revision && loaded?.key === revision ? loaded.page : null, problem, again, revision }
}

// ---------- words

const name = (who: string) => who.replace(/\[bot\]$/, '')
export const person = name
const and = (l: string[]) => (l.length < 2 ? l.join('') : `${l.slice(0, -1).join(', ')} and ${l.at(-1)}`)
export const names = (l: string[]) => and(l.map(name))
export const bad = (c: Ci) => c.state === 'failed'
export const runsNow = (c: Ci) => c.state === 'running' || c.state === 'waiting'
export const wayName: Record<MergeWay, string> = { squash: 'As one commit', merge: 'With all its commits', rebase: 'Its commits one after the other' }
export const riskName = { low: 'Low risk', some: 'Some risk', high: 'High risk' } as const
export const unread = (p: Pull) => p.matter.filter((f) => !p.read.includes(f))
/// The task that works on it here.
export const taskOf = (project: Id, number: number, issue = false): Task | undefined => [...world.tasks.values()].filter((t) => t.project === project && !t.deleted && t.github && (issue ? t.github.issue : t.github.pull) === number).sort((a, b) => b.created.localeCompare(a.created))[0]

export type Sort = 'fail' | 'ready' | 'ask' | 'warn' | 'wait' | 'draft' | 'ci' | 'merging'
/// What a pull request waits for. `you`: the user can go on with it now.
export type Stand = { you: boolean; mark: Sort; /** For the row that is open. */ head: string; /** For a closed row. */ line: string; more?: string; check?: Ci }
export function standOf(p: Pull): Stand {
  const failed = p.ci.filter(bad), ok = p.ci.filter((c) => c.state === 'passed').length, open = p.ci.filter(runsNow), left = unread(p).length, files = count(left, 'file')
  if (p.merging) return { you: false, mark: 'merging', head: 'Merging', line: p.merging.started ? `Merging into ${p.into}…` : p.merging.until ? 'Merges in a moment' : 'Merges when CI passes' }
  const asks: Stand = { you: true, mark: 'ask', head: left ? `${name(p.author)} asks you to read ${files}` : `${name(p.author)} asks you to review this`, line: left ? `${name(p.author)} asks you to read ${files}` : `${name(p.author)} asks you to review this`, more: left ? undefined : 'You have read what matters. Approve it, or say what should change.' }
  if (!p.mine) {
    if (p.asks_me && p.state !== 'draft') return asks
    const line = p.state === 'draft' ? `A draft by ${name(p.author)}` : failed.length ? `${failed[0].name} fails` : p.verdict === 'approved' ? `Approved by ${names(p.approved_by) || 'someone'}` : p.verdict === 'changes_asked' ? `${names(p.changes_by) || 'Someone'} asked for changes` : p.asked.length ? `Waits for ${names(p.asked)}` : `By ${name(p.author)}`
    return { you: false, mark: p.state === 'draft' ? 'draft' : open.length ? 'ci' : 'wait', head: line, line }
  }
  if (p.stopped) return { you: true, mark: 'warn', head: 'It wasn’t merged', line: p.stopped, more: p.stopped }
  if (failed.length) {
    const one = failed[0].name, rest = [ok && `${ok === 1 ? 'One other passes' : `The other ${ok} pass`}`, open.length && `${open.length === 1 ? 'one still runs' : `${open.length} still run`}`].filter(Boolean).join(', ')
    return { you: true, mark: 'fail', head: failed.length > 1 ? `${failed.length} checks fail` : `${one} fails`, line: failed.length > 1 ? `${one} and ${count(failed.length - 1, 'other check')} fail` : `${one} fails in CI`, more: failed[0].says ?? (rest ? `${rest}.` : 'It’s the only check.'), check: failed[0] }
  }
  if (p.fits === 'clash') return { you: true, mark: 'warn', head: `It doesn’t fit on ${p.into} anymore`, line: `Clashes with ${p.into}`, more: `Someone changed the same lines in ${p.into}. An agent can solve it in a copy.` }
  if (p.verdict === 'changes_asked') { const who = names(p.changes_by) || 'A reviewer'; return { you: true, mark: 'ask', head: `${who} asks for changes`, line: `${who} asks for changes`, more: p.open_talks ? `${count(p.open_talks, 'comment')} in the files ${p.open_talks === 1 ? 'is' : 'are'} open.` : undefined } }
  if (p.open_talks) return { you: true, mark: 'ask', head: `${count(p.open_talks, 'comment')} ${p.open_talks === 1 ? 'waits' : 'wait'} for an answer`, line: `${count(p.open_talks, 'comment')} to answer` }
  if (p.state === 'draft') return { you: false, mark: 'draft', head: 'Still a draft', line: 'Still a draft' }
  if (open.length) return { you: false, mark: 'ci', head: 'CI runs', line: `CI runs, ${p.ci.length - open.length} of ${p.ci.length} done` }
  if (p.verdict === 'needed') return p.asked.length ? { you: false, mark: 'wait', head: `Waits for ${names(p.asked)}`, line: `Waits for ${names(p.asked)}` } : { you: true, mark: 'ask', head: 'Nobody was asked to review it', line: 'Nobody was asked to review it', more: 'It can only be merged after someone approves it.' }
  if (p.fits === 'unknown') return { you: false, mark: 'wait', head: 'GitHub looks if it fits', line: 'GitHub looks if it fits' }
  if (p.fits === 'behind') return { you: true, mark: 'warn', head: `${p.into} has newer commits`, line: `Has to catch up with ${p.into}`, more: `${p.into} has newer commits, and this repository wants them in here first.` }
  if (p.fits === 'blocked') return { you: false, mark: 'wait', head: 'A rule of this repository holds it', line: 'A rule of this repository holds it' }
  const good = p.verdict === 'approved' ? 'Approved' : p.ci.length ? 'CI passes' : 'Nothing is in the way'
  return left ? { you: true, mark: 'ready', head: `Read ${files}, then merge`, line: `Read ${files}, then merge`, more: `${good}. ${left === 1 ? 'This file matters' : 'These files matter'} most: ${p.risk_why ?? 'the rest is small'}.` }
    : { you: true, mark: 'ready', head: 'Ready to merge', line: `${good}, ready to merge`, more: `${good}, and it fits on ${p.into}.` }
}
export type Row = { g: GitHub; p: Pull; s: Stand }
const order: Record<Sort, number> = { fail: 0, warn: 1, ask: 2, ready: 3, merging: 4, ci: 5, wait: 6, draft: 7 }
/// The lists of the page: what the user can do now, what waits for someone else, and what was merged.
export function listOf(only: Id[], find = ''): { you: Row[]; others: Row[]; merged: Row[] } {
  const q = find.trim().toLowerCase().replace(/^#/, ''), fits = (g: GitHub, p: Pull) => !q || `${p.number}` === q || `${p.title} ${p.author} ${p.branch} ${g.repo}`.toLowerCase().includes(q)
  const all = only.flatMap((id) => { const g = hubs.get(id); return g ? g.pulls.filter((p) => fits(g, p)).map((p) => ({ g, p, s: standOf(p) })) : [] })
  const merged = only.flatMap((id) => { const g = hubs.get(id); return g ? g.merged.filter((p) => fits(g, p)).map((p) => ({ g, p, s: standOf(p) })) : [] })
  return {
    you: all.filter((r) => r.s.you).sort((a, b) => order[a.s.mark] - order[b.s.mark] || a.p.updated.localeCompare(b.p.updated)),
    others: all.filter((r) => !r.s.you).sort((a, b) => order[a.s.mark] - order[b.s.mark] || b.p.updated.localeCompare(a.p.updated)),
    merged: merged.sort((a, b) => (b.p.merged ?? '').localeCompare(a.p.merged ?? '')),
  }
}
export const issuesOf = (only: Id[]): { g: GitHub; i: Issue }[] => only.flatMap((id) => { const g = hubs.get(id); return g ? g.issues.map((i) => ({ g, i })) : [] })

// ---------- what stands in the way

/// Problems that hold for every project at once: they have one way out. `none` means this project isn't on GitHub, which isn't a problem.
export type Trouble = { kind: 'missing' | 'out' | 'offline' | 'wait' | 'rights' | 'other'; text: string; detail: string | null; of: Id[]; until: string | null }
export function troublesOf(only: Id[]): Trouble[] {
  const out = new Map<string, Trouble>()
  for (const id of only) {
    const g = hubs.get(id), p = g?.problem
    if (!g || !p || p.kind === 'github_none') continue
    const kind = ({ github_missing: 'missing', github_signed_out: 'out', offline: 'offline', github_wait: 'wait', github_no_rights: 'rights' } as Record<string, Trouble['kind']>)[p.kind] ?? 'other', k = kind === 'rights' || kind === 'other' ? kind + id : kind, was = out.get(k)
    if (was) was.of.push(id); else out.set(k, { kind, text: p.text, detail: p.detail, of: [id], until: g.wait_until })
  }
  return [...out.values()]
}
export const onGitHub = (id: Id) => { const g = hubs.get(id); return !!g && g.problem?.kind !== 'github_none' }

// ---------- text of strangers

const entity: Record<string, string> = { amp: '&', lt: '<', gt: '>', quot: '"', '#39': "'", nbsp: ' ' }
/// Issues and comments may hold HTML. It's never drawn as HTML. The usual pieces become Markdown, a picture becomes a link, and what
/// only GitHub hides (a comment in a template) isn't shown. Everything else stays there as the text that it is.
export function readable(text: string): string {
  return text.replace(/\r\n/g, '\n').split(/(^(?:```|~~~)[^\n]*\n[\s\S]*?(?:^(?:```|~~~)[^\n]*$|$(?![\s\S])))/m).map((part, i) => (i % 2 ? part : part
    .replace(/<!--[\s\S]*?-->/g, '')
    .replace(/<img\b[^>]*>/gi, (t) => { const at = (n: string) => new RegExp(`\\b${n}\\s*=\\s*(?:"([^"]*)"|'([^']*)')`, 'i').exec(t), src = at('src'), alt = at('alt'), url = src?.[1] ?? src?.[2] ?? ''; return /^https?:\/\/[^\s()<>]+$/.test(url) ? `![${(alt?.[1] ?? alt?.[2] ?? '').replace(/[[\]\\]/g, '') || 'Picture'}](${url})` : '' })
    .replace(/<br\s*\/?>/gi, '  \n').replace(/<summary>([\s\S]*?)<\/summary>/gi, (_, t: string) => `\n**${t.trim()}**\n\n`)
    .replace(/<\/?(?:details|p|div|sub|sup|center|picture|kbd|span|ul|ol)(?:\s[^>]*)?>/gi, '')
    .replace(/<\/?(?:b|strong)>/gi, '**').replace(/<\/?(?:i|em)>/gi, '*').replace(/&(nbsp);/g, (_, n: string) => entity[n])
    .replace(/\n{3,}/g, '\n\n'))).join('').trim()
}
/// The first words, for one line in a list.
export const firstLine = (text: string) => readable(text).split('\n').map((l) => l.replace(/^[#>*\-\s]+|[*_`]/g, '').replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1').trim()).find(Boolean) ?? ''

// ---------- clicks

/// Two presses right after each other post something once.
const posting = new Set<string>()
export async function post(project: Id, repo: string, what: Extract<Parameters<typeof ask>[0], { cmd: 'github.post' }>['args']['post'], done: string): Promise<{ url: string | null; number: number | null } | null> {
  const k = JSON.stringify([project, what])
  if (posting.has(k)) return null
  posting.add(k)
  try { const r = await ask({ cmd: 'github.post', args: { project, repo, post: what } }); say(done); return r.is === 'posted' ? r : { url: null, number: null } }
  catch (p) { say((p as Problem).text, { bad: true }); return null } finally { posting.delete(k) }
}
export const wayOf = (g: GitHub): MergeWay => { const was = keep.get<MergeWay | null>('merge-way:' + g.project, null); return was && g.ways.includes(was) ? was : g.ways[0] ?? 'merge' }
export async function merge(g: GitHub, p: Pull, when_passed: boolean): Promise<boolean> {
  if (!g.repo) return false
  try { await ask({ cmd: 'github.merge', args: { project: g.project, repo: g.repo, number: p.number, head: p.head, into: p.into, way: wayOf(g), when_passed } }) } catch (x) { say((x as Problem).text, { bad: true }); return false }
  speak(when_passed ? 'It merges when CI passes, while Savrion is open' : 'It merges in 10 seconds. Undo is there until then'); return true
}
export const undoPull = (project: Id, number: number) => ask({ cmd: 'github.merge.undo', args: { project, number } }).then(() => say('Not merged', { bad: true }), (p: Problem) => say(p.text, { bad: true }))
/// What can be merged now with one click: nothing is in the way, and the files that matter are read.
export const canMerge = (g: GitHub, p: Pull) => g.can_write && p.state === 'open' && !p.merging && !unread(p).length && p.fits === 'clean' && !p.ci.some((c) => bad(c) || runsNow(c)) && p.verdict !== 'needed' && p.verdict !== 'changes_asked'
// Proved by tests/talks.rs (github) and whole/pulls.rs (engine). Off again when one of those doesn't hold.
const CI_PROVED: boolean = true
export const canWait = (g: GitHub, p: Pull) => CI_PROVED && g.can_write && p.state === 'open' && !p.merging && !unread(p).length && p.fits !== 'clash' && p.ci.some(runsNow) && !p.ci.some(bad)
