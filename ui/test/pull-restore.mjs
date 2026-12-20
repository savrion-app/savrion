// Only pure helpers and made-up data. No UI, provider, clipboard, disk storage or browser.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { saveDraft, readDraft, staleDraft } from '../src/pull-change-draft.ts'
import { confirmed, reviewedPull } from '../src/pull-guard.ts'

function fixture(number) {
  const project = 'demo', repo = 'garden/desk', me = 'sam'
  const pull = { number, url: 'https://github.com/garden/desk/pull/' + number, author: me, mine: true,
    title: 'Original', branch: 'fix', into: 'main', head: 'a'.repeat(40), fork: null, state: 'open', merging: null }
  const hub = { project, repo, me, pulls: [pull], merged: [] }
  const original = reviewedPull(project, repo, me, pull, 'Original description')
  assert(confirmed(original, hub, pull, original.text))
  return { original, hub, pull }
}

test('a title-only edit does not bring back a teammate’s old description', () => {
  const { original } = fixture(51)
  saveDraft(original, { original, title: 'My title', text: original.text })
  const fresh = { ...original, text: 'Updated by a teammate' }
  const draft = readDraft(fresh)
  assert.equal(draft.title, 'My title')
  assert.equal(draft.text, fresh.text)
  saveDraft(fresh, { ...draft, title: 'My second title' })
  assert.equal(readDraft({ ...fresh, text: 'Another update' }).text, 'Another update')
})

test('a deliberately cleared description stays empty while the latest title follows GitHub', () => {
  const { original } = fixture(52)
  saveDraft(original, { original, title: original.title, text: '' })
  const fresh = { ...original, title: 'New title', text: 'Conflicting description' }
  const draft = readDraft(fresh)
  assert.equal(draft.text, '')
  assert.equal(draft.title, fresh.title)
  assert(staleDraft(draft, fresh))
})

test('conflicting local edits stay intact and cannot be handed off as the old review', () => {
  const { original, hub, pull } = fixture(53)
  const draft = { original, title: 'My title', text: 'My description' }
  saveDraft(original, draft)
  const fresh = { ...original, title: 'Their title', text: 'Their description' }
  assert.deepEqual(readDraft(fresh), draft)
  assert(staleDraft(draft, fresh))
  assert(!confirmed(original, hub, pull, fresh.text))
  for (const change of [{ me: 'other' }, { repo: 'other/desk' }, { number: 54 }, { project: 'second' }])
    assert.equal(readDraft({ ...fresh, ...change }), undefined)
})

test('changing a title back to the currently displayed title releases just that field', () => {
  const { original } = fixture(55)
  saveDraft(original, { original, title: 'Local', text: 'Still editing' })
  const fresh = { ...original, title: 'New title' }
  saveDraft(fresh, { ...readDraft(fresh), title: fresh.title })
  const later = { ...fresh, title: 'Even newer' }
  assert.equal(readDraft(later).title, later.title)
  assert.equal(readDraft(later).text, 'Still editing')
  saveDraft(later, { ...readDraft(later), text: later.text })
  assert.equal(readDraft(later), undefined)
})

