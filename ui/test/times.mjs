// The one place that writes times: each choice of the clock setting, and a time that somebody types.
import assert from 'node:assert/strict'
import { afterEach, test } from 'node:test'
import * as t from '../src/times.ts'

afterEach(() => t.setHours('auto', null))
const late = new Date(2026, 11, 21, 21, 52), night = new Date(2026, 11, 21, 0, 7), noon = new Date(2026, 11, 21, 12, 5)
// The words for morning and evening, and their place, are those of the language.
const twelve = (n) => new RegExp(`(^|\\D)${n}(\\D|$)`), all = (d) => [t.timeOf(d), t.clock(d.toISOString()), t.wholeTime(d), t.timeAt(d.getHours() * 60 + d.getMinutes())]

test('24-hour says 21:52 and 00:07, whatever this computer says', () => {
  for (const told of [null, '12', '24']) {
    t.setHours('24', told)
    assert.equal(t.timeOf(late), '21:52'); assert.equal(t.timeOf(night), '00:07'); assert.equal(t.timeOf(noon), '12:05')
    for (const s of all(night)) assert.match(s, /00:07$/)
  }
})
test('12-hour says 9:52 and 12:07 with morning or evening, whatever this computer says', () => {
  for (const told of [null, '12', '24']) {
    t.setHours('12', told)
    for (const s of all(late)) { assert.match(s, twelve('9:52')); assert.doesNotMatch(s, /21:52|09:52/) }
    for (const s of all(night)) assert.match(s, twelve('12:07'))
    assert.notEqual(t.timeOf(night), t.timeOf(new Date(2026, 11, 21, 12, 7)), 'midnight is not noon')
  }
})
test('automatic does as this computer, and without an answer as its language', () => {
  t.setHours('auto', '24'); assert.equal(t.hoursNow(), '24'); assert.equal(t.timeOf(late), '21:52')
  t.setHours('auto', '12'); assert.equal(t.hoursNow(), '12'); assert.match(t.timeOf(late), twelve('9:52'))
  t.setHours('auto', null)
  assert.equal(/21/.test(new Intl.DateTimeFormat(undefined, { hour: 'numeric' }).format(late)), t.hoursNow() === '24')
})
test('a day keeps the order of the language, whatever the clock says', () => {
  const day = new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'short' }).format(late)
  for (const h of ['12', '24']) { t.setHours(h, null); assert.equal(t.shortDay(late), day); assert.ok(t.clock(late.toISOString()).startsWith(day + ', ')) }
})
test('a column is wide enough for every time', () => {
  for (const h of ['12', '24']) { t.setHours(h, null); const [time] = t.longestClock(); for (let m = 0; m < 1440; m += 7) assert.ok(t.timeAt(m).length <= time.length, t.timeAt(m)) }
})
test('a typed time is read as people write it, and nothing else', () => {
  for (const [s, want] of [['9', 540], ['9:30', 570], ['930', 570], ['0930', 570], ['21.30', 1290], ['2130', 1290], ['21h30', 1290], ['9:30 pm', 1290], ['9:30PM', 1290], ['9:30\u202fPM', 1290], ['9p', 1260], ['9:30 p.m.', 1290], ['12 am', 0], ['12:05 PM', 725], ['00:00', 0], ['21:30 pm', 1290], [' 7:05 am ', 425]]) assert.equal(t.readTime(s), want, s)
  for (const s of ['', '24:00', '9:60', '0 pm', 'noon', '9:3', '9:30:10', 'am', '-3']) assert.equal(t.readTime(s), null, s)
  // What it writes, it reads.
  for (const h of ['12', '24']) { t.setHours(h, null); if (/^[\d:]+([\s]?[ap]\.?\s?m\.?)?$/i.test(t.timeAt(1290))) for (let m = 0; m < 1440; m += 13) assert.equal(t.readTime(t.timeAt(m)), m, t.timeAt(m)) }
})
