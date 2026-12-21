import assert from 'node:assert/strict'
import { join } from 'node:path'
import { writeFileSync } from 'node:fs'
import { until, withEdge } from './edge.mjs'

// Entirely simulated. Reject any attempt to play a sound or notify the desktop.
const labels = ['Notification sounds', 'A task asks a question', 'A task finishes', 'A task fails', 'An automation needs attention', 'Savrion stays in the tray']
const keys = ['asked', 'done', 'failed', 'automation', 'tray']
await withEdge(async p => {
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `
    window.forbidden = []
    for (const name of ['Audio','AudioContext','webkitAudioContext','Notification']) {
      window[name] = function () { window.forbidden.push(name); throw Error(name) }
    }
    HTMLMediaElement.prototype.play = () => { window.forbidden.push('play'); throw Error('play') }
  ` })
  const selector = n => `[role=switch][aria-label="${labels[n]}"]`
  const read = n => p.run(`document.querySelector('${selector(n)}')?.getAttribute('aria-checked')`)
  const toggle = async (n, on) => {
    await p.run(`document.querySelector('${selector(n)}').click()`)
    await until(p, `document.querySelector('${selector(n)}')?.getAttribute('aria-checked') === '${on}'`, labels[n])
  }
  const start = async keep => {
    await p.open('?full&still&keep', keep)
    await until(p, () => document.querySelector('.side-b .nav, aside[aria-label=Settings]'), 'app')
    await p.run(() => { if (!document.querySelector('aside[aria-label=Settings]')) [...document.querySelectorAll('.side-b .nav')].at(-1).click() })
    await until(p, () => document.querySelector('.set-page'), 'settings')
    await p.run(() => [...document.querySelectorAll('.side-l .nav')].find(x => x.innerText.trim() === 'General').click())
    await until(p, `document.querySelector('${selector(0)}')`, 'master')
  }
  const expected = async enabled => {
    const got = await p.run(`[...(${JSON.stringify(keys)}), 'over', 'unknown'].filter(k => window.soundDecision(k) === 'system')`)
    assert.deepEqual(got, enabled)
  }
  await p.size(1440, 900)
  await start(false)
  assert.equal(await read(0), 'false')
  await toggle(0, true)
  // On without any alert chosen would stay silent, so the first click also chooses the three that matter most.
  await until(p, `document.querySelector('${selector(3)}')`, 'the choices')
  assert.deepEqual([await read(1), await read(2), await read(3), await read(4), await read(5)], ['true', 'true', 'true', 'false', 'false'])
  await expected(['asked', 'done', 'failed'])
  // Off again one by one. Then on with none stays what it is: nothing changes by itself.
  for (const i of [1, 2, 3]) await toggle(i, false)
  await expected([])
  for (let i = 1; i <= 5; i++) assert.equal(await read(i), 'false', labels[i] + ' is off')
  // The same row as every setting: the name first, no picture in front, the switch on the right edge.
  const events = await p.run(() => [...document.querySelectorAll('[aria-label="Notifications"] .ln')].map(row => ({
    name: row.querySelector('.ln-t b').innerText,
    first: row.firstElementChild.classList.contains('ln-t'),
    start: row.querySelector('.ln-t b').getBoundingClientRect().left,
    end: row.querySelector('[role=switch]').getBoundingClientRect().right,
  })))
  assert.equal(events.length, labels.length)
  assert.equal(new Set(events.map(e => e.name)).size, labels.length, 'each event has its own name')
  assert.ok(events.every(e => e.first && e.end === events[0].end), 'names first and aligned switches')
  assert.ok(events.slice(1).every(e => e.start === events[1].start && e.start > events[0].start), 'choices sit under the master')
  await expected([])
  for (let i = 1; i <= 5; i++) {
    await toggle(i, true); await expected([keys[i - 1]])
    await toggle(i, false); await expected([])
  }
  // Muting in another window removes the focused event switch.
  await p.run(`document.querySelector('${selector(5)}').focus()`)
  await p.run(() => {
    const key = 'demo-notification-sounds', saved = JSON.parse(localStorage.getItem(key))
    localStorage.setItem(key, JSON.stringify({ ...saved, revision: saved.revision + 1, enabled: false }))
    dispatchEvent(new StorageEvent('storage', { key: 'notification-sounds-changed' }))
  })
  await until(p, `document.querySelector('${selector(0)}').getAttribute('aria-checked') === 'false'`, 'peer mute')
  assert.equal(await read(5), undefined)
  assert.equal(await p.run(`document.activeElement === document.querySelector('${selector(0)}')`), true, 'focus returns to master')
  await p.key(' ')
  await until(p, `document.querySelector('${selector(5)}')`, 'keyboard restores event switches')
  const description = i => p.run(`document.getElementById(document.querySelector('${selector(i)}').getAttribute('aria-describedby'))?.textContent ?? ''`)
  assert.match(await description(0), /Muting keeps your choices/)
  assert.match(await description(5), /first time/i)
  await expected(['asked', 'done', 'failed'])
  await toggle(2, false)
  await toggle(0, false); await expected([])
  assert.deepEqual(await p.run(() => window.forbidden), [])
  await start(true)
  await expected([])
  await toggle(0, true); await expected(['asked', 'failed'])
  assert.equal(await read(1), 'true')
  assert.equal(await read(3), 'true')
  if (process.env.SETTINGS_SHOTS) writeFileSync(join(process.env.SETTINGS_SHOTS, 'events.png'), await p.shot())
  // A failed mute must not be undone by an unrelated click. Retry the failed change.
  await p.run(() => {
    const set = Storage.prototype.setItem
    Storage.prototype.setItem = function (key, value) {
      if (key !== 'demo-notification-sounds') return set.call(this, key, value)
      Storage.prototype.setItem = set
      throw new DOMException('Simulated full disk', 'QuotaExceededError')
    }
  })
  await p.run(`document.querySelector('${selector(1)}').click()`)
  await until(p, () => document.querySelector('.toast')?.innerText.includes('Couldn’t save notification sounds'), 'failed sound change')
  await expected([])
  await p.run(`document.querySelector('${selector(2)}').click()`)
  await expected([])
  await toggle(1, false); await expected(['failed'])
  // Change the record behind an open settings page. A stale click may not overwrite it.
  await p.run(() => {
    const key = 'demo-notification-sounds', saved = JSON.parse(localStorage.getItem(key))
    localStorage.setItem(key, JSON.stringify({ ...saved, revision: saved.revision + 1, tray: true }))
  })
  await p.run(`document.querySelector('${selector(2)}').click()`)
  await until(p, `document.querySelector('${selector(5)}').getAttribute('aria-checked') === 'true'`, 'stale edit refresh')
  await expected(['failed', 'tray'])
  for (const raw of ['1', '0', 'bad', '{"enabled":true,"asked":true}', '{"enabled":true,"revision":0}']) {
    await p.run(`localStorage.setItem('demo-notification-sounds', ${JSON.stringify(raw)})`)
    await expected([])
  }
  assert.deepEqual(await p.run(() => window.forbidden), [])
  assert.deepEqual(p.errors, [])
  console.log('Five separate event choices, mute, restart, invalid settings and silent output passed')
  const search = async () => {
    await p.run(() => document.querySelector('input[aria-label="Search settings"]').focus())
    await p.type('Notification sounds')
  }
  await search()
  await until(p, () => [...document.querySelectorAll('.set-page button.ln.to')].some(x => x.innerText === 'Notification sounds'), 'supported sound search')
  assert.deepEqual(await p.run(() => window.forbidden), [])
  assert.deepEqual(p.errors, [])
  // The Mac and Linux bridge returns null, not a writable Windows switch.
  await p.open('?full&still&nosounds')
  await until(p, () => document.querySelector('.side-b .nav'), 'fresh desktop')
  await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click())
  await until(p, () => document.querySelector('.set-page'), 'settings without sound support')
  await p.run(() => [...document.querySelectorAll('.side-l .nav')].find(x => x.innerText.trim() === 'General').click())
  await until(p, () => document.querySelector('.set-general'), 'general without sounds')
  assert.equal(await read(0), undefined)
  await search()
  await until(p, () => document.querySelector('.set-page .blank, .set-page button.ln.to'), 'sound search')
  assert.deepEqual(await p.run(() => [...document.querySelectorAll('.set-page button.ln.to')].map(x => x.innerText)), [])
  assert.deepEqual(await p.run(() => window.forbidden), [])
  assert.deepEqual(p.errors, [])
  console.log('Search shows notification sounds only on supported desktops')
})
