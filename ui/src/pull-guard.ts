import type { GitHub, Pull } from './types'

// Check the destination before a browser handoff. This cannot protect a direct GitHub write.
export function reviewedPull(project: string, repo: string, me: string, p: Pull, text: string) {
  const { number, url, head, branch, fork, into, state, title, author } = p
  return { project, repo, me, number, url, head, branch, fork, into, state, title, author, text }
}

const present = (value: unknown) => typeof value === 'string' && value.trim().length > 0
const repository = (name: string | null): name is string => typeof name === 'string' && /^[\w-]+\/[\w.-]+$/.test(name) && !['.', '..'].includes(name.split('/')[1])

// The remote and the GitHub list can spell the same repository with different capitals.
// Validate the ASCII spelling first so Unicode case folding cannot create a match.
function matches(repo: string | null, p: Pick<Pull, 'url' | 'number'>) {
  if (typeof p.url !== 'string') return false
  const path = /^https:\/\/github\.com\/([\w-]+\/[\w.-]+)\/pull\/([1-9]\d*)$/.exec(p.url)
  return repository(repo) && !!path && path[1].toLowerCase() === repo.toLowerCase()
    && Number.isSafeInteger(p.number) && path[2] === String(p.number)
}

export function exactPull(g: GitHub, p: Pull) {
  return matches(g.repo, p)
}

export function available(g: GitHub, p: Pull) {
  return !g.problem && (p.mine === true || g.can_write === true) && !p.merging && (p.state === 'open' || p.state === 'draft')
    && [g.project, g.me, p.head, p.branch, p.into].every(present) && (p.fork === null || repository(p.fork))
    && exactPull(g, p)
}

export function unchanged(reviewed: ReturnType<typeof reviewedPull>, g: GitHub, p: Pull, text: string) {
  return available(g, p) && reviewed.project === g.project && matches(reviewed.repo, p)
    && reviewed.me === g.me && reviewed.number === p.number && matches(g.repo, reviewed)
    && reviewed.head === p.head && reviewed.branch === p.branch && reviewed.fork === p.fork && reviewed.into === p.into
    && reviewed.state === p.state && reviewed.title === p.title && reviewed.author === p.author && reviewed.text === text
}

export function confirmed(reviewed: ReturnType<typeof reviewedPull>, g: GitHub, p: Pull, text: string) {
  const listed = g.pulls.filter(x => x.number === p.number)
  return listed.length === 1 && !g.merged.some(x => x.number === p.number)
    && unchanged(reviewed, g, p, text) && unchanged(reviewed, g, listed[0], text)
}
