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
})
// A box that shows 오후 9:05 and can't read it back would lose the time when you change one digit.
const tongues = ['en-US', 'en-GB', 'nl', 'de', 'fr', 'es', 'ko', 'zh-TW', 'zh-CN', 'ja', 'el', 'ar-EG', 'ar', 'fa', 'bn', 'mr', 'ne', 'sq', 'bg', 'hi', 'ta', 'th', 'he', 'tr', 'fi', 'da', 'pt-BR', 'ru', 'uk', 'vi', 'my', 'am']
test('the box writes a time that every language reads back, also with one digit changed', () => {
  for (const [h, how] of [['12', /^\d{1,2}:\d\d [AP]M$/], ['24', /^\d\d:\d\d$/]]) {
    t.setHours(h, null)
    for (let m = 0; m < 1440; m += 7) { assert.match(t.timeInBox(m), how); for (const l of tongues) assert.equal(t.readTime(t.timeInBox(m), l), m, `${l}: ${t.timeInBox(m)}`) }
    for (const l of tongues) assert.equal(t.readTime(t.timeInBox(1265).replace('5', '6'), l), 1266, l)
  }
})
test('a time typed the way of your own language is read too', () => {
  for (const l of tongues) for (const hourCycle of ['h12', 'h23']) {
    const f = new Intl.DateTimeFormat(l, { hour: 'numeric', minute: '2-digit', hourCycle })
    for (let m = 5; m < 1440; m += 13) { const s = f.format(new Date(2000, 0, 1, 0, m)); assert.equal(t.readTime(s, l), m, `${l}: ${s}`) }
  }
  for (const [s, l, want] of [['오후 9:05', 'ko', 1265], ['下午9:05', 'zh-TW', 1265], ['9:05 μ.μ.', 'el', 1265], ['٩:٠٥ م', 'ar-EG', 1265], ['۲۱:۰۵', 'fa', 1265], ['９：０５ pm', 'ja', 1265]]) assert.equal(t.readTime(s, l), want, s)
})
