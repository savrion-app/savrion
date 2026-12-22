/// Where a task stands in Git, in words: the branch in the title of a chat, and at the top of Changes how far its copy is
/// behind and whether it merges. Only what the engine said (`Task::head`, `Task::behind`, `Task::solve`). A field that is
/// missing, also from an engine that doesn't send it yet, says "not known yet" and never a guess.
import type { Task } from './types'

/// In the title, next to the place. `name` null: nothing to name, `lead` says why.
export type BranchLine = { name: string | null; lead?: string; icon: 'git-branch' | 'git-commit' | 'layers'; title: string; known: boolean }

/// `base`: the branch of the project. `last`: the branch your folder was on at the last commit of this chat, only for a hint.
export function branchLine(t: Task, base: string | null, last: string | null = null): BranchLine | null {
  const g = t.github
  if (g?.branch && !g.merged) return { name: g.branch, icon: 'git-branch', title: `Its branch on GitHub, in ${g.branch_repo ?? g.repo}`, known: true }
  if (t.works === 'folder') {
    const h = t.head
    if (h?.branch) return { name: h.branch, icon: 'git-branch', title: 'Open in your folder now', known: true }
    if (h) return { name: h.commit ?? null, lead: 'no branch', icon: 'git-commit', title: h.commit ? `No branch is open in your folder. It stands at commit ${h.commit}` : 'No branch is open in your folder', known: true }
    // A folder without Git, or without a commit, has no branch to know.
    if (!base) return null
    return { name: null, lead: 'Branch not known yet', icon: 'git-branch', known: false,
      title: `Savrion hasn’t seen yet which branch is open in your folder.${last ? ` At the last commit it was ${last}.` : ''}` }
  }
  return t.works === 'copy' && base ? { name: base, lead: 'copy of', icon: 'layers', title: `Works in its own copy of ${base}. Merging brings it back there`, known: true } : null
}

/// One line at the top of Changes. `tone`: the look the list already has for good and for a problem.
export type StandLine = { text: string; title: string; tone?: 'ok' | 'warn'; icon: 'git-branch' | 'git-merge' | 'check'; see?: boolean }

/// How far the copy is behind the branch it goes into. Null: there is no such branch yet.
export function behindLine(t: Task, base: string | null): StandLine | null {
  if (!base) return null
  const n = t.behind
  if (n === 0) return { text: `Up to date with ${base}`, title: `${base} has nothing that this copy doesn’t have`, icon: 'git-branch' }
  if (typeof n === 'number' && n > 0) return { text: `${n.toLocaleString('en')} behind ${base}`, title: `${base} has ${n.toLocaleString('en')} ${n === 1 ? 'commit' : 'commits'} that this copy doesn’t have yet`, icon: 'git-branch' }
  return { text: `Not known yet if ${base} has newer work`, title: 'Savrion hasn’t compared this copy with it yet', icon: 'git-branch' }
}

/// Whether it merges into that branch as it is now, only when that is a fact of the engine's last look. "Merges cleanly": the
/// branch has nothing the copy doesn't have (`behind` 0, also after a solve). "Would clash": the clash check found lines. Behind
/// with no clash found says nothing: a clean check sends no word (`Task::solve` stays null), so it can't be told whether the
/// check ran for this state yet. Null then, and for a pull request, where GitHub says it.
export function mergeLine(t: Task, base: string | null, agent: string): StandLine | null {
  const s = t.solve
  if (s && s.stage !== 'solved') return { text: 'Would clash', title: `It changes the same lines as newer work on ${s.into}`, tone: 'warn', icon: 'git-merge', see: true }
  if (!base || (!s && t.github?.pull && !t.github.merged)) return null
  return t.behind === 0 ? { text: 'Merges cleanly', title: s ? `${agent} put both together, and ${base} has nothing newer` : `Nothing new on ${base} since this copy began`, tone: 'ok', icon: 'check' } : null
}
