import assert from 'node:assert/strict'
import test from 'node:test'
import { confirmed, exactPull, reviewedPull } from '../src/pull-guard.ts'

const repo = 'one/project', project = '1', me = 'sam'
const p = { number: 2, url: 'https://github.com/one/project/pull/2', author: me, mine: true, state: 'draft', head: 'a'.repeat(40),
  title: 'Title', branch: 'fix', fork: 'sam/project', into: 'main', merging: null }
const g = { repo, project, me, can_write: false, pulls: [p], merged: [] }
const reviewed = reviewedPull(project, repo, me, p, 'Body')
test('links must be exact strings on the original review, refreshed page and current list independently', () => {
  const other = 'https://github.com/one/other/pull/2'
  for (const url of ['', null, other, p.url.replace('/2', '/3'), p.url.replace('/one/', '/one%2F'),
    p.url.replace('github.com', 'user@github.com'), p.url.replace('github.com', 'github.com:443'), [p.url]]) {
    const changed = { ...p, url }
    assert(!exactPull(g, changed), 'ordinary link: ' + JSON.stringify(url))
    assert(!confirmed({ ...reviewed, url }, g, p, 'Body'), 'review: ' + JSON.stringify(url))
    assert(!confirmed(reviewed, g, changed, 'Body'), 'page: ' + JSON.stringify(url))
    assert(!confirmed(reviewed, { ...g, pulls: [changed] }, p, 'Body'), 'list: ' + JSON.stringify(url))
  }
  assert(!exactPull({ ...g, repo: [repo] }, p))
  for (const number of [0, -1, 1.5, '2', Number.MAX_SAFE_INTEGER + 1])
    assert(!exactPull(g, { ...p, number, url: 'https://github.com/one/project/pull/' + number }))
})
test('only ASCII repository names may differ by case across the list, page and review', () => {
  const mixed = { ...p, url: 'https://github.com/ONE/Project/pull/2' }
  const hub = { ...g, repo: 'One/PROJECT' }
  assert(confirmed(reviewed, hub, mixed, 'Body'))
  for (const url of ['https://GITHUB.com/one/project/pull/2', 'https://github.com/one/project/Pull/2',
    'https://github.com/one/project/pull/02', p.url + '/', p.url + '\n', p.url + '?query', p.url + '#anchor']) {
    assert(!confirmed({ ...reviewed, url }, hub, mixed, 'Body'), url)
    assert(!confirmed(reviewed, hub, { ...mixed, url }, 'Body'), url)
  }
  const other = { ...g, repo: 'one/key' }
  const kelvin = { ...p, url: 'https://github.com/one/Key/pull/2' }
  assert(!confirmed(reviewedPull(project, other.repo, me, kelvin, 'Body'), { ...other, pulls: [kelvin] }, kelvin, 'Body'))
})
test('pull drafts stay in this window and only follow the same project, account and pull', async () => {
  const { readDraft, saveDraft, staleDraft } = await import('../src/pull-change-draft.ts')
  const draft = { original: reviewed, title: 'Edited', text: 'Private draft' }
  saveDraft(reviewed, draft)
  assert.deepEqual(readDraft(reviewed), draft)
  for (const patch of [{ me: 'other' }, { project: 'other' }, { repo: 'one/other' }, { number: 3 }]) {
    const other = { ...reviewed, ...patch }
    assert.equal(readDraft(other), undefined)
    saveDraft(other, draft)
    assert.equal(readDraft(other), undefined)
  }
  for (const patch of [{ title: 'New' }, { text: 'Changed' }, { head: 'new' }, { into: 'other' }, { fork: null }]) {
    const newer = { ...reviewed, ...patch }
    assert.deepEqual(readDraft(newer), draft)
    assert(staleDraft(draft, newer))
  }
  assert(!staleDraft(draft, reviewed))
  saveDraft(reviewed, { original: reviewed, title: reviewed.title, text: reviewed.text })
  assert.equal(readDraft(reviewed), undefined)
})
test('only the exact open or draft pull on GitHub can be handed off', () => {
  assert(confirmed(reviewed, g, p, 'Body'))
  for (const repo of ['one/..', 'one/.', './project', 'one/a/b', 'one/project?x', 'one/%2e%2e']) {
    const bad = { ...p, url: 'https://github.com/' + repo + '/pull/2' }
    assert(!confirmed(reviewedPull(project, repo, me, bad, 'Body'), { ...g, repo, pulls: [bad] }, bad, 'Body'), repo)
  }
  for (const url of [p.url + '?x', p.url + '#x', p.url + '0', 'https://github.com.example.net/one/project/pull/2']) {
    const bad = { ...p, url }
    assert(!confirmed(reviewedPull(project, repo, me, bad, 'Body'), { ...g, pulls: [bad] }, bad, 'Body'), url)
  }
})
test('reject stale details, missing or ambiguous list entries, changed roles and queued merges', () => {
  assert(!confirmed(reviewed, g, p, 'New body'))
  for (const patch of [{ me: 'other' }, { project: 'other' }, { pulls: [] }, { pulls: [p, p] }, { merged: [p] }, { problem: {} }])
    assert(!confirmed(reviewed, { ...g, ...patch }, p, 'Body'))
  for (const patch of [{ author: 'other' }, { mine: false }, { head: 'b'.repeat(40) }, { title: 'Other' }, { into: 'next' },
    { fork: null }, { branch: 'other' }, { state: 'merged' }, { state: 'closed' }, { merging: {} }]) {
    const changed = { ...p, ...patch }
    assert(!confirmed(reviewed, g, changed, 'Body'))
    assert(!confirmed(reviewed, { ...g, pulls: [changed] }, p, 'Body'))
  }
})
