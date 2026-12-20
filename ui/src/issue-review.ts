import type { GitHub, Issue, IssuePage } from './types'

export const issueScope = (g: GitHub, i: Issue) => JSON.stringify([g.project, g.repo, g.me, i.number, i.opened])
export const issueRevision = (g: GitHub | undefined, number: number) => {
  const i = g?.issues.find(x => x.number === number)
  if (!g?.me?.trim() || !g.repo || !i || !Number.isSafeInteger(number) || number < 1 ||
    !/^[\w-]+\/[\w.-]+$/.test(g.repo) || ['.', '..'].includes(g.repo.split('/')[1]) ||
    !/^https:\/\/github\.com\/[\w-]+\/[\w.-]+\/issues\/[1-9]\d*$/.test(i.url) ||
    i.url.toLowerCase() !== 'https://github.com/' + g.repo.toLowerCase() + '/issues/' + number) return null
  return JSON.stringify([issueScope(g, i), i.url, i.title, i.author, i.updated])
}
export function matchesIssue(g: GitHub | undefined, number: number, page: IssuePage) {
  const i = g?.issues.find(x => x.number === number), p = page.issue
  return !!i && !!issueRevision(g, number) && page.open && p.number === number && p.url === i.url &&
    p.opened === i.opened && p.updated === i.updated && p.author === i.author && p.title === i.title
}

export function classify(points: { text: string; was?: string }[], source: string[]) {
  const picked: string[] = [], yours: string[] = []
  let removed = false, rewritten = false
  for (const point of points) {
    const text = point.text.trim()
    if (!text) continue
    if (point.was === undefined) yours.push(text)
    else if (source.includes(text)) picked.push(text)
    else if (point.was.trim() === text) removed = true
    else { rewritten = true; yours.push(text) }
  }
  return { picked, yours, removed, rewritten }
}
