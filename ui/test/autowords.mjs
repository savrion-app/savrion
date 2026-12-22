// The words of automations: what you wrote about the time, and how a time is said.
import assert from 'node:assert/strict'
import { after, test } from 'node:test'
import { createServer } from 'vite'

const web = await createServer({ server: { middlewareMode: true, hmr: false, ws: false }, appType: 'custom', logLevel: 'error' })
const { day, far, fromHm, hm, limitWords, listed, nameOf, leftWords, readStarts, soon, starts, state, whole, whyWords } = await web.ssrLoadModule('/src/autowords.ts')
// The words hold for both clocks (times.mjs); here it is the 24-hour one. A date has the order of the language of this computer.
const { fullDay, setHours, shortDay } = await web.ssrLoadModule('/src/times.ts'); setHours('24', null)
after(() => web.close())

const time = (every) => ({ on: 'time', every }), hub = (event) => ({ on: 'github', event, anyone: false })
test('a sentence says when it starts', () => {
  for (const [said, want] of [
    ['Every Friday at four, write down what we merged', time({ is: 'week', days: [4], at: 960 })],
    ['every monday and thursday at 9:30 update the packages', time({ is: 'week', days: [0, 3], at: 570 })],
    ['On Mondays, look at the packages', time({ is: 'week', days: [0], at: 480 })],
    ['Every weekday at 7 am check the links', time({ is: 'weekdays', at: 420 })],
    ['Every night, run the tests ten times', time({ is: 'day', at: 120 })],
    ['Every day at 04:00 do it', time({ is: 'day', at: 240 })],
    ['every day at 12 am', time({ is: 'day', at: 0 })],
    ['Every 15 minutes look for errors', time({ is: 'minutes', minutes: 15, weekdays: false })],
    ['every two hours on weekdays', time({ is: 'minutes', minutes: 120, weekdays: true })],
    ['Every month, remove old code', time({ is: 'month', day: 1, at: 480 })],
    ['When a task is done, review it', { on: 'task', merged: false }], ['after every task is merged, update the docs', { on: 'task', merged: true }],
    ['For every new issue with the label bug, find the cause', hub({ is: 'issue', label: 'bug' })], ['When an issue is opened, answer it', hub({ is: 'issue', label: null })], ['for each new issue with the label “Needs help”, look', hub({ is: 'issue', label: 'Needs help' })],
    ['For every new pull request, review it', hub({ is: 'pull' })], ['For every comment or review on my pull requests, answer it', hub({ is: 'talk' })], ['After a review on one of my pull requests, look', hub({ is: 'talk' })],
    ['When a check fails on main, repair it', hub({ is: 'check', branch: null })], ['Every time CI fails on the branch release/2.x, look', hub({ is: 'check', branch: 'release/2.x' })], ['when the build fails repair it', hub({ is: 'check', branch: null })],
  ]) assert.deepEqual(readStarts(said), want, said)
  // Nothing about a time, or a time that doesn't fit in a day: no guess. A day that is only mentioned isn't when it starts.
  for (const said of ['Update the packages', 'every 7 minutes', 'every seven hours', 'Fix the bug that Monday shows twice', 'repair every error', 'Answer the new issue about refunds', 'Close old pull requests', '']) assert.equal(readStarts(said), null, said)
})
test('when it starts reads as a sentence', () => {
  assert.equal(whole(time({ is: 'week', days: [3, 0], at: 480 })), 'Every Monday and Thursday at 08:00')
  assert.equal(whole(time({ is: 'month', day: 22, at: 65 })), 'Every month on the 22nd at 01:05'); assert.equal(whole(time({ is: 'month', day: 12, at: 0 })), 'Every month on the 12th at 00:00')
  assert.equal(whole(time({ is: 'minutes', minutes: 60, weekdays: true })), 'Every hour on weekdays'); assert.equal(whole({ on: 'hand' }), 'Only by hand')
  assert.deepEqual(starts({ on: 'files', only: '*.md', quiet: 5 }), ['When', '*.md files change'])
  assert.equal(fromHm('24:00'), null); assert.equal(fromHm('08:05'), 485); assert.equal(hm(485), '08:05')
  assert.equal(limitWords({ limit: { minutes: 1, percent: 5 } }), '1 minute or 5% of the plan'); assert.equal(limitWords({ limit: { minutes: null, percent: null } }), 'no limit')
})
test('what happened on GitHub reads as a sentence', () => {
  assert.equal(whole(hub({ is: 'issue', label: 'bug' })), 'For every new issue with the label bug'); assert.equal(whole(hub({ is: 'check', branch: null })), 'When a check fails on the main branch')
  const why = (o) => whyWords({ why: { is: 'github', number: 12, title: 'It breaks', by: 'mira', url: null, tried: false, ...o } })
  assert.equal(why({ what: 'issue' }), 'It started because of issue #12, “It breaks”, by mira'); assert.equal(why({ what: 'comment', tried: true }), 'You tried it on what mira wrote on pull request #12, “It breaks”')
  assert.equal(why({ what: 'check', number: null, title: 'unit tests', by: 'main' }), 'It started because of unit tests, which failed on main')
  assert.equal(leftWords({ left: ['x'], comments: [{ state: 'draft' }, { state: 'posted' }, { state: 'unsure' }] }), '1 left for you, 2 comments wait'); assert.equal(leftWords({ left: [], comments: [] }), '')
})
test('a name comes from the instruction', () => {
  assert.equal(nameOf('Every Friday at four, write down what we merged this week.\nMore'), 'Write down what we merged this week')
  assert.equal(nameOf('Update the packages'), 'Update the packages'); assert.ok(nameOf('word '.repeat(40)).length <= 48)
})
test('a day is said the way people do', () => {
  const now = new Date(2026, 11, 14, 22, 0), at = (...d) => new Date(...d).toISOString()
  assert.equal(day(at(2026, 11, 15, 1), now), 'tomorrow'); assert.equal(far(at(2026, 11, 15, 1), now), 'in 3 hours'); assert.equal(day(at(2026, 11, 18, 8), now), 'Friday')
  assert.equal(day(at(2026, 11, 21, 8), now), fullDay(new Date(at(2026, 11, 21, 8)))); assert.equal(far(at(2026, 11, 21, 8), now), 'in 7 days'); assert.equal(listed(at(2026, 11, 13, 8), now), 'Yesterday 08:00'); assert.equal(soon(at(2026, 11, 21, 8), now), shortDay(new Date(at(2026, 11, 21, 8))))
})
test('the list says what goes on now, and otherwise how it went', () => {
  const run = (s, text = 'x') => ({ id: s, state: s, text, began: '2026-12-14T07:00:00Z', ended: '2026-12-14T07:01:00Z' }), a = { on: true, fails: 0, paused: null, running: null, runs: [] }
  assert.deepEqual(state(a), { sign: null, text: 'No runs yet', at: null })
  assert.equal(state({ ...a, running: run('waiting', 'Which one?') }).sign, 'ask'); assert.equal(state({ ...a, runs: [run('failed', 'No key')], fails: 3 }).text, 'Failed 3 times in a row. No key')
  assert.equal(state({ ...a, on: false, paused: 'It failed 3 times', runs: [run('failed')] }).text, 'It failed 3 times')
})
