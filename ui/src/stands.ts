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
    return { name: null, lead: 'Branch not known yet', icon: 'git-branch', known: false,
      title: `Savrion hasn’t seen yet which branch is open in your folder, or the folder has no Git of its own.${last ? ` At the last commit it was ${last}.` : ''}` }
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

/// Whether it merges into that branch as it is now. Null: a pull request, where GitHub says it, or no branch yet.
export function mergeLine(t: Task, base: string | null, agent: string): StandLine | null {
  const s = t.solve
  if (s) return s.stage === 'solved' ? { text: 'Merges cleanly', title: `${agent} put both together. It fits on ${s.into} again`, tone: 'ok', icon: 'check' }
    : { text: 'Would clash', title: `It changes the same lines as newer work on ${s.into}`, tone: 'warn', icon: 'git-merge', see: true }
  if (!base || (t.github?.pull && !t.github.merged)) return null
  const n = t.behind
  if (n === 0) return { text: 'Merges cleanly', title: `Nothing new on ${base} since this copy began`, tone: 'ok', icon: 'check' }
  if (typeof n !== 'number') return { text: 'Not known yet if it merges cleanly', title: `Savrion compares it with ${base} once it knows how far it is behind`, icon: 'git-merge' }
  // The engine compares the lines once the agent is done, not while it still changes them.
  if (t.state !== 'ready') return { text: `Checked for clashes once ${agent} is done`, title: `${base} moved on. Savrion compares the lines when the work stops`, icon: 'git-merge' }
  return { text: 'Merges cleanly', title: `Compared with the newest ${base}: no line clashes`, tone: 'ok', icon: 'check' }
}
