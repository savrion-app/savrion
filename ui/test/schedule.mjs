import { test } from 'node:test'
import assert from 'node:assert/strict'
import { firstCall, reviewFirst } from '../src/schedule-approval.ts'
import { saveScheduled, scheduledDraft } from '../src/schedule.ts'
import * as delivery from '../src/schedule-delivery.ts'
import * as schedule from '../src/schedule.ts'

const now = Date.parse('2026-12-16T18:00:00Z')
const hold = { until: '2026-12-16T20:00:00.000Z', t: 'Goes at 21:00', limit: null }
const draft = { text: 'Check the links', files: ['note.txt'], texts: { 'note.txt': 'example' }, born: null }
const args = { text: draft.text, files: draft.files, project: '', agent: 'fake', works: 'alone' }
const empty = { text: '', files: [], texts: {}, born: null }

function inZone(zone, check) {
  const previous = process.env.TZ
  try { process.env.TZ = zone; return check() }
  finally { if (previous === undefined) delete process.env.TZ; else process.env.TZ = previous }
}

test('a skipped wall time requires another choice and does not shift tomorrow by one hour', () => {
  inZone('America/New_York', () => {
    const pick = now => schedule.nextLocal('02:30', Date.parse(now))
    assert.equal(pick('2027-03-14T06:10:00Z'), null)
    assert.equal(pick('2027-03-13T23:10:00Z'), null)
    assert.equal(pick('2027-03-14T10:00:00Z').toISOString(), '2027-03-15T06:30:00.000Z')
  })
  inZone('Pacific/Apia', () => {
    // The local calendar skipped 30 December 2011 completely.
    assert.equal(schedule.nextLocal('09:00', Date.parse('2011-12-29T22:00:00Z')), null)
  })
})

test('a repeated local time means the next matching instant, even for half-hour transitions', () => {
  inZone('America/New_York', () => {
    const pick = now => schedule.nextLocal('01:30', Date.parse(now))
    const early = pick('2027-11-07T04:30:00Z'), late = pick('2027-11-07T05:40:00Z')
    assert.equal(early.toISOString(), '2027-11-07T05:30:00.000Z')
    assert.equal(late.toISOString(), '2027-11-07T06:30:00.000Z')
    assert.notEqual(schedule.localTime(early), schedule.localTime(late))
    assert.equal(pick('2027-11-07T06:40:00Z').toISOString(), '2027-11-08T06:30:00.000Z')
  })
  inZone('Australia/Lord_Howe', () => {
    assert.equal(schedule.nextLocal('01:45', Date.parse('2027-04-03T14:50:00Z')).toISOString(), '2027-04-03T15:15:00.000Z')
  })
})

test('changing time zone updates the saved label without moving the deadline', () => {
  const key = 'draft:scheduled-new'
  const label = inZone('Europe/Amsterdam', () => schedule.localTime(new Date(hold.until)))
  const saved = { [key]: { draft, hold: { ...hold, t: 'Review at ' + label } } }
  const restored = schedule.scheduledDraft({ get: k => saved[k] }).hold
  const shown = inZone('America/New_York', () => schedule.holdLabel(restored))
  assert.notEqual(shown, saved[key].hold.t)
  assert.equal(shown, 'Review at ' + inZone('America/New_York', () => schedule.localTime(new Date(hold.until))))
  assert.equal(firstCall(args, restored, now).args.at, due)
})

test('a scheduled delivery in progress cannot be reviewed and interrupted ones warn about duplicates', () => {
  for (const state of ['starting', 'working', 'question']) assert.equal(schedule.reviewState(state, true), 'busy')
  for (const state of ['stopped', 'failed']) assert.equal(schedule.reviewState(state, true), 'uncertain')
  for (const state of ['answered', 'ready']) assert.equal(schedule.reviewState(state, true), 'normal')
})

// Only opaque examples. No account files, credentials, command or provider are used.
const due = Date.parse(hold.until)
const message = { id: 'm1', revision: 'body-1', at: due }
const route = {
  project: 'p1', root: 'folder-A', agent: 'fake', account: '', subject: 'provider-account-A', enabled: true, signedIn: true,
  model: 'small', works: 'copy', setting: 'ask_me', afterPlan: 'ask_me', permissions: 'rules-1',
}
const restart = value => JSON.parse(JSON.stringify(value))

test('a late first message still needs the same provider identity after restart', () => {
  for (const account of ['', 'work']) {
    const current = { ...route, account }
    const approved = restart(delivery.approveDelivery(message, current))
    for (const changed of [{ subject: 'provider-account-B' }, { subject: '' }, { account: 'different' },
      { signedIn: false }, { enabled: false }, { agent: 'other' }]) {
      for (const sendNow of [false, true])
        assert.equal(delivery.deliveryDecision(approved, message, () => ({ ...current, ...changed }), sendNow ? now : due + 1, sendNow), 'review')
    }
    assert.equal(delivery.deliveryDecision(approved, message, () => null, due), 'review')
    assert.equal(delivery.deliveryDecision(approved, message, () => { throw Error('unavailable') }, due), 'review')
    assert.equal(delivery.deliveryDecision(approved, message, () => current, due + 1), 'send')
  }
})

test('changed permissions, task destination or scheduled contents require a fresh review', () => {
  const live = { ...route }
  const approved = delivery.approveDelivery(message, live)
  live.setting = 'on_its_own'
  assert.equal(delivery.deliveryDecision(approved, message, () => live, due), 'review')
  for (const changed of [{ afterPlan: 'on_its_own' }, { permissions: 'rules-2' }, { permissions: '' },
    { works: 'folder' }, { model: 'large' }, { project: 'p2' }, { root: 'folder-B' }])
    assert.equal(delivery.deliveryDecision(restart(approved), message, () => ({ ...route, ...changed }), due), 'review')
  for (const changed of [{ id: 'm2' }, { revision: 'body-2' }, { at: due - 1 }])
    assert.equal(delivery.deliveryDecision(restart(approved), { ...message, ...changed }, () => route, due), 'review')
})

test('restart waits for the deadline, then checks again without saving drafts or credentials in the approval', () => {
  let probes = 0
  const current = () => { probes++; return route }
  const approved = restart(delivery.approveDelivery({ ...message, text: 'sample prompt' }, { ...route, unrelated: 'extra data' }))
  assert.doesNotMatch(JSON.stringify(approved), /sample prompt|extra data/)
  assert.equal(delivery.deliveryDecision(approved, message, current, due - 1), 'wait')
  assert.equal(probes, 0)
  assert.equal(delivery.deliveryDecision(approved, message, current, due), 'send')
  assert.equal(delivery.deliveryDecision(approved, message, current, now, true), 'send')
  assert.equal(probes, 2)
})

test('missing, corrupt and legacy approvals do not authorize a queued send', () => {
  const approved = delivery.approveDelivery(message, route)
  for (const missing of [{ signedIn: null }, { account: undefined }, { subject: ' ' }, { permissions: null }, { model: null }])
    assert.equal(delivery.approveDelivery(message, { ...route, ...missing }), null)
  for (const record of [null, {}, false, { ...approved, version: 0 }, { ...approved, subject: null }, { ...approved, at: 'soon' }])
    assert.equal(delivery.deliveryDecision(record, message, () => route, due), 'review')
  assert.equal(delivery.deliveryDecision(approved, message, () => route, NaN), 'review')
})

test('a blocked message stays pending across restart until the new destination is approved', () => {
  const pending = { ...message, text: draft.text, files: draft.files, approval: delivery.approveDelivery(message, route) }
  const changed = { ...route, account: 'work', subject: 'provider-account-B', setting: 'automatic' }
  const blocked = delivery.checkPending(restart(pending), () => changed, due)
  assert.equal(blocked.action, 'review')
  assert.deepEqual(blocked.pending, { ...pending, approval: null })
  const restored = restart(blocked.pending)
  assert.equal(delivery.checkPending(restored, () => route, due + 1, true).action, 'review')
  restored.approval = delivery.approveDelivery(restored, changed)
  assert.equal(delivery.checkPending(restart(restored), () => changed, due + 2).action, 'send')
})

const queued = { ...message, ...draft, files: ['note.txt', 'map.png'], approval: null }
const attachment = path => path === 'note.txt' ? Uint8Array.of(1, 2) : Uint8Array.of(3, 4)

test('a stale revision cannot approve restored edits or substituted attachments', async () => {
  const approval = await delivery.approveDraft(queued, route, attachment)
  assert.ok(approval)
  assert.doesNotMatch(JSON.stringify(approval), /Check the links|note\.txt|map\.png|example/)
  const original = { ...queued, approval }
  for (const [edit, read = attachment] of [
    [{ text: 'Different words' }], [{ files: ['note.txt'] }], [{ files: [...queued.files].reverse() }],
    [{ files: ['note.txt', 'other.png'] }], [{}, () => Uint8Array.of(3, 4)],
    [{}, () => null], [{}, () => { throw Error('unreadable') }], [{ files: null }], [{ text: null }],
  ]) {
    const restored = restart({ ...original, ...edit })
    for (const early of [false, true]) {
      const result = await delivery.recoverDraft(restored, () => route, read, early ? now : due + 1, early)
      assert.equal(result.action, 'review')
      assert.deepEqual(result.pending, { ...restored, approval: null })
    }
  }
})

test('a restored draft waits, checks live folder and access on release and remembers revoked consent', async () => {
  const original = { ...queued, approval: await delivery.approveDraft(queued, route, attachment) }
  let probes = 0
  const current = () => { probes++; return route }
  assert.equal((await delivery.recoverDraft(restart(original), current, attachment, now)).action, 'wait')
  assert.equal(probes, 0)
  assert.equal((await delivery.recoverDraft(restart(original), current, attachment, due)).action, 'send')
  assert.equal(probes, 1)
  for (const edit of [{ root: 'folder-B' }, { project: 'p2' }, { permissions: 'rules-2' },
    { setting: 'automatic' }, { afterPlan: 'on_its_own' }]) {
    const changed = () => ({ ...route, ...edit })
    for (const early of [false, true]) {
      const blocked = await delivery.recoverDraft(restart(original), changed, attachment, early ? now : due + 1, early)
      assert.equal(blocked.action, 'review')
      const restored = restart(blocked.pending)
      assert.deepEqual(restored, { ...original, approval: null })
      assert.equal((await delivery.recoverDraft(restored, current, attachment, due)).action, 'review')
      restored.approval = await delivery.approveDraft(restored, changed(), attachment)
      assert.equal((await delivery.recoverDraft(restored, changed, attachment, due)).action, 'send')
    }
  }
})

test('edits during recovery cannot borrow consent from the previous draft', async () => {
  const restored = restart({ ...queued, approval: await delivery.approveDraft(queued, route, attachment) })
  const result = delivery.recoverDraft(restored, () => route, attachment, due)
  restored.text = 'Edit while checking'
  assert.deepEqual(await result, { action: 'review', pending: { ...restored, approval: null } })
  const next = restart({ ...queued, approval: await delivery.approveDraft(queued, route, attachment) })
  const mutate = () => { next.files.pop(); return route }
  assert.deepEqual(await delivery.recoverDraft(next, mutate, attachment, due), {
    action: 'review', pending: { ...next, approval: null },
  })
})

test('the selected account resolves its own model before any fallback', () => {
  const a = { models: [{ id: 'usual', default: true }], accounts: [{ id: 'extra', models: [{ id: 'custom', default: true }, { id: 'other' }] }] }
  assert.equal(schedule.firstModel(a, 'extra', 'other', 'usual').id, 'other')
  assert.equal(schedule.firstModel(a, 'extra', 'usual', null).id, 'custom')
  assert.equal(schedule.firstModel(a, '', 'other', 'usual').id, 'usual')
  assert.equal(schedule.firstModel(a, 'gone', 'usual', null), undefined)
})

test('changing views, projects or accounts needs approval of the actual destination and attachments', async () => {
  const first = { ...args, project: 'p1', account: 'work', works: 'folder' }
  const overview = { ...first, project: 'p2', account: 'personal', files: [...first.files, 'late paste.txt'] }
  const target = a => ({ folder: a.project === 'p1' ? 'Work' : 'Home', agent: a.agent, account: a.account })
  const seen = []
  for (const to of [first, overview]) {
    assert.equal(await reviewFirst(to, hold, target, async (a, where) => {
      seen.push([where.folder, where.agent, where.account, ...a.files])
      return false
    }, () => now), null)
  }
  assert.deepEqual(seen, [['Work', 'fake', 'work', 'note.txt'], ['Home', 'fake', 'personal', 'note.txt', 'late paste.txt']])
  const yes = await reviewFirst(overview, hold, target, async () => true, () => now)
  assert.deepEqual(yes.args, { ...overview, at: Date.parse(hold.until) })
  assert.equal(await reviewFirst(overview, null, target, async () => false, () => now), null)
})
test('missing account, renamed account, new file and expiry during confirmation block dispatch', async () => {
  const send = { ...args, account: 'home', files: [...args.files] }
  let name = 'Home', clock = now
  const where = () => ({ folder: '', account: name, agent: 'Fake' })
  const check = (a, resolve, fn) => reviewFirst(a, hold, resolve, async () => { fn?.(); return true }, () => clock)
  assert.equal(await check(args, where), null)
  assert.equal(await check(send, () => null), null)
  assert.equal(await check(send, where, () => { name = 'Work' }), null)
  assert.equal(await check(send, where, () => send.files.push('late.txt')), null)
  assert.equal(await check(send, where, () => { clock = Date.parse(hold.until) }), null)
})

test('Overview can only release messages held for the selected usage limit', () => {
  const queue = [
    { id: 'first', until: hold.until, limit: null },
    { id: 'custom', until: hold.until },
    { id: 'weekly', until: hold.until, limit: 'week' },
    { id: 'reset', until: hold.until, limit: '5 hours' },
    { id: 'ordinary' },
  ]
  assert.deepEqual(queue.filter(q => schedule.forLimit(q, '5 hours')).map(q => q.id), ['reset'])
})
test('Overview separates a scheduled first message from answers and active tasks', () => {
  const waiting = { state: 'answered', seq: 0, queue: [{ schedule: { at: due, review: true, revision: 'r' } }] }
  assert.equal(schedule.firstTime(waiting), due)
  for (const change of [{ state: 'working' }, { queue: [{ until: hold.until }] }, { queue: [] }, { queue: [{}] }])
    assert.equal(schedule.firstTime({ ...waiting, ...change }), null)
})

test('a settings change before delivery cannot turn a schedule or cancelled draft into an answer', () => {
  const created = new Date(now).toISOString()
  const waiting = { state: 'answered', seq: 1, queue: [{ schedule: { at: due, review: true, revision: 'r' } }], created, since: created }
  assert.equal(schedule.firstTime(waiting), due)
  assert.equal(schedule.unanswered({ ...waiting, queue: [] }), true)
  assert.equal(schedule.unanswered({ ...waiting, seq: 0, queue: [] }), true)
  assert.equal(schedule.unanswered({ ...waiting, put: { from: { agent: 'claude' } } }), false)
  const answered = { ...waiting, queue: [], seq: 5, since: new Date(due + 10_000).toISOString() }
  assert.equal(schedule.firstTime(answered), null)
  assert.equal(schedule.unanswered(answered), false)
})

function memory() {
  const entries = new Map()
  return {
    get(key, or) { return entries.has(key) ? JSON.parse(entries.get(key)) : or },
    set(key, value) { if (value === null) entries.delete(key); else entries.set(key, JSON.stringify(value)); return true },
  }
}

test('unreadable or corrupt scheduled drafts stay intact even if storage accepts writes', () => {
  for (const get of [() => { throw Error('unavailable') }, () => ({ draft: {} }), () => ({ draft, hold: {} })]) {
    let writes = 0
    const keep = { get, set: () => { writes++; return true } }
    assert.equal(saveScheduled(keep, draft, hold), false)
    assert.equal(saveScheduled(keep, empty, null), false)
    assert.equal(writes, 0)
  }
})
function raw(entries) {
  return { getItem: k => entries.has(k) ? entries.get(k) : null, removeItem: k => entries.delete(k) }
}
test('a damaged scheduled draft is kept as a copy and cleared, so New task can save again', () => {
  const key = 'draft:scheduled-new'
  const cases = [
    [JSON.stringify({ draft: { text: 'Words from a newer version', files: ['a.txt', 3] }, hold: { until: 5 } }), { text: 'Words from a newer version', files: ['a.txt'] }],
    [JSON.stringify({ draft, hold, moving: { 'draft:other': 1 } }), { text: draft.text, files: draft.files }],
    ['{not json', { text: '{not json', files: [] }],
    ['null', { text: 'null', files: [] }],
  ]
  for (const [record, words] of cases) {
    const entries = new Map([[key, record]]), kept = []
    assert.equal(schedule.setAsideDamaged(w => { kept.push(w); return true }, raw(entries)), true)
    assert.deepEqual(kept, [words])
    assert.equal(entries.has(key), false)
    // Before the fix, every save was refused for good.
    const keep = memory()
    assert.equal(saveScheduled(keep, draft, hold), true)
  }
})
test('a damaged scheduled draft stays when its copy fails, when storage fails or when it is readable', () => {
  const key = 'draft:scheduled-new', record = '{"saved":"another window"}'
  const entries = new Map([[key, record]])
  assert.equal(schedule.setAsideDamaged(() => false, raw(entries)), false)
  assert.equal(entries.get(key), record)
  const failing = { getItem: () => { throw Error('unavailable') }, removeItem: () => { throw Error('unavailable') } }
  let asked = 0
  assert.equal(schedule.setAsideDamaged(() => { asked++; return true }, failing), false)
  assert.equal(asked, 0)
  const good = new Map([[key, JSON.stringify({ draft, hold })]])
  assert.equal(schedule.setAsideDamaged(() => { asked++; return true }, raw(good)), true)
  assert.equal(asked, 0)
  assert.ok(good.has(key))
  // Another window replaced the record while the copy was saved: leave its record alone.
  const moved = new Map([[key, record]])
  assert.equal(schedule.setAsideDamaged(() => { moved.set(key, JSON.stringify({ draft, hold })); return true }, raw(moved)), true)
  assert.ok(moved.has(key))
})
test('corrupt helper choices cannot silently replace a saved scheduled draft', () => {
  for (const helper of [false, null, {}, { id: '', version: '1' }, { id: 'm', version: 1 }, { id: 'm', version: '' }]) {
    const keep = memory()
    assert.equal(saveScheduled(keep, { ...draft, helper }, hold), true)
    assert.equal(saveScheduled(keep, empty, null), false)
  }
})
test('interrupted cleanup cannot expose an old file after clearing a scheduled draft', () => {
  const keep = memory()
  keep.set('draft:new', draft.text)
  keep.set('draft:new:files', draft.files)
  const locked = { ...keep, set: (k, v) => k !== 'draft:new:files' && keep.set(k, v) }
  assert.equal(saveScheduled(locked, draft, hold), false)
  assert.deepEqual(scheduledDraft(keep).draft, draft)
  assert.equal(saveScheduled(locked, empty, null), false)
  keep.set('draft:new', 'typed after the failed cleanup')
  assert.ok(saveScheduled(keep, draft, hold))
  assert.ok(saveScheduled(keep, empty, null))
  assert.equal(keep.get('draft:new:files', null), null)
  assert.equal(keep.get('draft:new', ''), 'typed after the failed cleanup')
})

test('scheduled send uses a separate command, even when retried against an older engine', () => {
  for (let attempt = 0; attempt < 2; attempt++)
    assert.deepEqual(firstCall(args, hold, now), { cmd: 'task.schedule', args: { ...args, at: Date.parse(hold.until) } })
})
test('the time passed while saving an attachment or the window was closed', () => {
  assert.equal(firstCall(args, hold, Date.parse(hold.until)), null)
  assert.equal(firstCall(args, hold, Date.parse(hold.until) + 1), null)
  for (const until of [null, '', 'not a date']) assert.equal(firstCall(args, { ...hold, until }, now), null)
  assert.deepEqual(firstCall(args, null, now), { cmd: 'task.start', args })
})
test('a restart before acknowledgement keeps words, attachment and time together, hidden from older windows', () => {
  const keep = memory()
  keep.set('draft:new', draft.text)
  keep.set('draft:new:files', draft.files)
  assert.ok(saveScheduled(keep, draft, hold))
  assert.equal(keep.get('draft:new', ''), '')
  assert.deepEqual(keep.get('draft:new:files', []), [])
  assert.deepEqual(scheduledDraft(keep), { draft, hold })
  const later = { ...draft, text: draft.text + '\nAlso check the footer' }
  assert.ok(saveScheduled(keep, later, hold))
  assert.deepEqual(scheduledDraft(keep), { draft: later, hold })
})
test('failure to save leaves the previous copy intact', () => {
  const keep = memory()
  keep.set('draft:new', draft.text)
  const full = { ...keep, set: (k, v) => v === null && keep.set(k, v) }
  assert.equal(saveScheduled(full, draft, hold), false)
  assert.equal(keep.get('draft:new', ''), draft.text)
  assert.ok(saveScheduled(keep, draft, hold))
  assert.equal(saveScheduled(full, { ...draft, text: 'another' }, hold), false)
  assert.deepEqual(scheduledDraft(keep), { draft, hold })
})
test('clearing the time keeps the text, confirmation leaves a separate older draft alone', () => {
  const keep = memory()
  assert.ok(saveScheduled(keep, draft, hold))
  keep.set('draft:new', 'from a previous version')
  assert.ok(saveScheduled(keep, draft, null))
  assert.deepEqual(scheduledDraft(keep), { draft, hold: null })
  assert.ok(saveScheduled(keep, empty, null))
  assert.equal(scheduledDraft(keep), null)
  assert.equal(keep.get('draft:new', ''), 'from a previous version')
})

test('saved schedules reject normalized dates and missing UTC offsets', () => {
  for (const until of ['2030-02-31T12:00:00.000Z', '2030-03-01T10:00:00', '2030-03-01']) {
    assert.equal(firstCall(args, { ...hold, until }, now), null)
  }
})
