// A message kept aside after a send that wasn't confirmed: one card that says what, where and the next step.
// RECOVERY_SHOTS=<folder> also saves pictures of every state, in dark and light, wide and narrow.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const shots = process.env.RECOVERY_SHOTS
const hour = 3600_000
const long = ['On mobile, the menu covers the headline. Can you fix the spacing?', '',
  'What I see on an iPhone 15 in portrait:', '- the menu button sits on top of the first word of the headline',
  '- the headline wraps after two words, so the page looks broken', '- in landscape everything is fine', '',
  'Keep the desktop layout exactly as it is. The headline should start below the menu bar, with the same gap as on the pricing page.',
  'Please also check the German version, where the words are longer, and the dark theme.', '',
  'The screenshots are from Sam’s phone. The spreadsheet has every page that uses this header.'].join('\n')

await withEdge(async p => {
  const issues = []
  // Every scenario starts on a fresh computer with the saved copies below.
  async function show({ theme = 'dark', width = 1366, height = 820, copies, box = '', where = 'new' }) {
    await p.size(width, height)
    await p.open('?full&still')
    await until(p, () => document.querySelector('.side-p') && document.querySelector('.start .box'), 'demo')
    await p.run(({ theme, copies, box, hour }) => {
      const tide = [...document.querySelectorAll('.side-p')].find(e => e.textContent.includes('tidepool')).dataset.key.replace(/^p:/, '')
      const task = title => [...document.querySelectorAll('.nav.task')].find(e => e.title.startsWith(title))?.dataset.key
      localStorage.settings = JSON.stringify({ theme })
      if (box) localStorage['draft:new'] = JSON.stringify(box)
      localStorage['draft:starting'] = JSON.stringify(copies.map(c => ({
        ...c, at: c.ago === undefined ? undefined : new Date(Date.now() - c.ago * hour).toISOString(), ago: undefined,
        where: c.where && { agent: c.where, model: c.where === 'claude' ? 'opus-5.5' : 'gpt-6.2-sol', project: tide },
        task: c.task && task(c.task),
      })))
    }, { theme, copies, box, hour })
    await p.open('?full&still&keep', true)
    await until(p, `document.querySelectorAll('[data-recovered-start]').length === ${copies.length}`, 'recovery cards')
    if (where === 'overview') {
      await p.run(() => [...document.querySelectorAll('button.nav')].find(e => e.innerText.startsWith('Overview')).click())
      await until(p, () => document.querySelector('.ov-one [data-recovered-start]'), 'cards on Overview')
    }
    await settle()
  }
  const settle = () => p.run(() => document.fonts.ready.then(() => new Promise(r => setTimeout(() => requestAnimationFrame(() => requestAnimationFrame(r)), 700))))
  async function shot(name) {
    const layout = await p.run(() => [...document.querySelectorAll('[data-recovered-start]')].map(el => {
      const r = el.getBoundingClientRect(), buttons = [...el.querySelectorAll('button')].filter(b => b.offsetParent)
      return { overflow: el.scrollWidth - el.clientWidth, outside: r.right > innerWidth + 1, clipped: buttons.filter(b => { const q = b.getBoundingClientRect(); return q.right > r.right + 1 || q.width < 20 }).map(b => b.innerText) }
    }))
    for (const l of layout) if (l.overflow > 1 || l.outside || l.clipped.length) issues.push({ name, ...l })
    if (shots) writeFileSync(join(shots, name + '.png'), await p.shot())
  }
  const center = sel => p.run(sel => { const r = document.querySelector(sel).getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2] }, sel)
  const mouse = async (type, [x, y], button = 'none') => p.cdp('Input.dispatchMouseEvent', { type, x, y, button, clickCount: button === 'none' ? 0 : 1 })

  const unsent = { text: 'On mobile, the menu covers the headline. Can you fix the spacing?', files: ['C:\\Users\\sam\\Pictures\\mobile-header.png'], kind: 'first', ago: 0.1, where: 'claude' }
  // The demo task began a minute before the page opened. The message went a few seconds before that.
  const started = { text: 'Upgrade to Vite 8\nMove the build to Vite 8 and check that the page still loads on old iPads.', files: [], kind: 'first', ago: 63 / 3600, where: 'claude' }
  const many = { text: long, files: ['C:\\Users\\sam\\Pictures\\mobile-header.png', 'C:\\Users\\sam\\Pictures\\mobile-landscape.png', 'C:\\Users\\sam\\Documents\\Pages with the header.xlsx', 'C:\\Users\\sam\\Documents\\Brand guide 2026.pdf', 'C:\\Users\\sam\\notes.txt'], kind: 'first', ago: 0.05, where: 'codex' }
  const follow = { text: 'Also keep the old export button for one more release.', files: [], kind: 'follow', ago: 0.2, task: 'Fix double charge' }
  const file = { text: '', files: ['C:\\Users\\sam\\Pictures\\receipt.png'], source: 'tidepool · Claude · Work', ago: 0.4 }
  const legacy = { text: 'Rename the settings page to Preferences everywhere.', files: [] }

  for (const theme of ['dark', 'light']) {
    for (const [width, w] of [[1366, ''], [900, '-900']]) {
      await show({ theme, width, copies: [unsent], box: 'Keep the desktop layout as it is.' })
      assert.match(await p.run(() => document.querySelector('[data-recovered-start] h3').textContent), /wasn.t sent/)
      await shot(`${theme}${w}-1-not-sent`)
      await show({ theme, width, copies: [started] })
      await until(p, () => document.querySelector('.rc-to.task'), 'the task it started')
      assert.match(await p.run(() => document.querySelector('.rc-to.task').innerText), /Started.*Upgrade to Vite 8/s)
      await settle()
      await shot(`${theme}${w}-2-started-a-task`)
      await show({ theme, width, copies: [many] })
      await shot(`${theme}${w}-3-long-text-five-files`)
      await show({ theme, width, copies: [unsent, follow, file, legacy] })
      await p.run(() => document.querySelector('.start-in').scrollTop = 1e4)
      await settle()
      await shot(`${theme}${w}-4-four-kinds`)
    }
    // Hover, keyboard focus, right click and the steps after a choice.
    await show({ theme, copies: [started] })
    await until(p, () => document.querySelector('.rc .b.rc-go'), 'Open task')
    await mouse('mouseMoved', await center('.rc .b.rc-go'))
    await wait(250)
    await shot(`${theme}-5-hover-open-task`)
    await mouse('mouseMoved', [5, 5])
    await p.run(() => document.querySelector('[data-recovered-start] textarea').focus())
    await p.key('Tab')
    await wait(150)
    assert.equal(await p.run(() => document.activeElement.textContent), 'Open task')
    await p.key('Tab')
    await wait(150)
    await shot(`${theme}-6-keyboard-focus`)
    const at = await center('[data-recovered-start] .rc-t')
    await mouse('mousePressed', at, 'right'); await mouse('mouseReleased', at, 'right')
    await until(p, () => document.querySelector('.rc .menu'), 'right-click menu')
    await wait(200)
    await shot(`${theme}-7-right-click`)
    await p.key('Escape')
    // Open the task: the chat asks whether the copy can go.
    await p.run(() => document.querySelector('.rc .b.rc-go').click())
    await until(p, () => document.querySelector('.dock .rc-check'), 'check in the chat')
    await settle()
    await shot(`${theme}-8-chat-check`)
    await p.run(() => [...document.querySelectorAll('.rc-check .b')].find(b => b.innerText === 'Discard copy').click())
    await until(p, () => !document.querySelector('.rc-check') && document.querySelector('.toast'), 'discarded with undo')
    await wait(250)
    await shot(`${theme}-9-chat-discarded-undo`)
    assert.equal(await p.run(() => JSON.parse(localStorage['draft:starting'] ?? 'null')), null)
    await p.run(() => [...document.querySelectorAll('.toast .b')].find(b => b.innerText.startsWith('Undo')).click())
    await until(p, () => document.querySelector('.rc-check'), 'undo brings the copy back')
    // Put back goes where the message was going (Claude in tidepool), not to what is selected now.
    // A box with other words for another place stays as it is, and the copy stays.
    await show({ theme, copies: [unsent], box: 'Keep the desktop layout as it is.' })
    await p.run(() => { window.sent = []; const h = window.heard; window.heard = r => { if (r.cmd?.startsWith('task.')) window.sent.push(r.cmd); h?.(r) } })
    assert.equal(await p.run(() => document.querySelector('.start .box textarea').getAttribute('aria-label')), 'New chat', 'the box is set to another place')
    await p.run(() => [...document.querySelectorAll('[data-recovered-start] .b')].find(b => b.innerText === 'Put back in the box').click())
    await until(p, () => /different place/.test(document.querySelector('.toast')?.innerText ?? ''), 'says the box goes elsewhere')
    assert.equal(await p.run(() => document.querySelectorAll('[data-recovered-start]').length), 1)
    assert.equal(await p.run(() => document.querySelector('.start .box textarea').value), 'Keep the desktop layout as it is.')
    // An empty box takes the copy's own place.
    await show({ theme, copies: [unsent] })
    await p.run(() => { window.sent = []; const h = window.heard; window.heard = r => { if (r.cmd?.startsWith('task.')) window.sent.push(r.cmd); h?.(r) } })
    await p.run(() => [...document.querySelectorAll('[data-recovered-start] .b')].find(b => b.innerText === 'Put back in the box').click())
    await until(p, () => !document.querySelector('[data-recovered-start]') && document.querySelector('.start .box textarea')?.value, 'card gone')
    assert.equal(await p.run(() => document.querySelector('.start .box textarea').value), 'On mobile, the menu covers the headline. Can you fix the spacing?')
    assert.equal(await p.run(() => document.querySelector('.start .box textarea').getAttribute('aria-label')), 'New task in tidepool')
    assert.match(await p.run(() => document.querySelector('.start .box [aria-label^="Model:"]').innerText), /Opus 5\.5/)
    assert.match(await p.run(() => document.querySelector('.start .box').innerText), /mobile-header\.png/)
    assert.deepEqual(await p.run(() => window.sent), [])
    await wait(300)
    await shot(`${theme}-10-put-back`)
    // A very fast double click on Discard removes one copy and offers one Undo.
    await show({ theme, copies: [unsent, legacy] })
    const d = await p.run(() => { const b = [...document.querySelectorAll('[data-recovered-start]')[0].querySelectorAll('.b')].find(b => b.innerText === 'Discard'); const r = b.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2] })
    for (let i = 0; i < 2; i++) { await mouse('mousePressed', d, 'left'); await mouse('mouseReleased', d, 'left') }
    await until(p, () => document.querySelectorAll('[data-recovered-start]').length === 1, 'one discarded')
    await wait(300)
    assert.equal(await p.run(() => document.querySelectorAll('.toast').length), 1)
    assert.equal(await p.run(() => JSON.parse(localStorage['draft:starting']).length), 1)
    await shot(`${theme}-11-discard-undo`)
    // Just after a crash the engine may still be starting it: no Put back yet, so it can't be sent twice.
    // (OpenCode: the demo has no task of its own from this moment.)
    await show({ theme, copies: [{ ...unsent, ago: 0, where: 'opencode' }] })
    assert.equal(await p.run(() => document.querySelector('[data-recovered-start] h3').textContent), 'Still starting')
    assert.deepEqual(await p.run(() => [...document.querySelectorAll('[data-recovered-start] .b')].map(b => b.innerText).filter(t => /Put back|Search/.test(t))), [])
    // Savrion can't tell: the step searches every chat for the words, nothing is sent.
    await show({ theme, copies: [legacy] })
    await p.run(() => document.querySelector('.rc .b.rc-go').click())
    await until(p, () => document.querySelector('.find-h input')?.value === 'Rename the settings page to Preferences everywhere.', 'search with the words')
    await wait(400)
    await shot(`${theme}-13-search`)
    await p.key('Escape')
    // Add to the task fails on a full disk: it says so, the copy stays, and pressing again works once there's room.
    await show({ theme, copies: [follow] })
    await p.run(() => {
      window.put = Storage.prototype.setItem
      Storage.prototype.setItem = function (k, v) { if (k.startsWith('draft:') && !k.startsWith('draft:starting') && k !== 'draft:new') throw new DOMException('Full', 'QuotaExceededError'); return window.put.call(this, k, v) }
      ;[...document.querySelectorAll('[data-recovered-start] .b')].find(b => b.innerText.startsWith('Add to the task')).click()
    })
    await until(p, () => /Couldn.t add it/.test(document.querySelector('.toast')?.innerText ?? ''), 'the error is shown')
    assert.equal(await p.run(() => document.querySelectorAll('[data-recovered-start]').length), 1)
    await p.run(() => {
      Storage.prototype.setItem = window.put
      ;[...document.querySelectorAll('[data-recovered-start] .b')].find(b => b.innerText.startsWith('Add to the task')).click()
    })
    await until(p, () => !document.querySelector('[data-recovered-start]') && document.querySelector('.chat .dock .box textarea')?.value.includes('Also keep the old export button'), 'added on the second press')
    // A full disk: the copy stays in this window and says so, in words and with a warning mark.
    await show({ theme, copies: [unsent, legacy] })
    await p.run(() => {
      const put = Storage.prototype.setItem
      Storage.prototype.setItem = function (k, v) { if (k.startsWith('draft:starting')) throw new DOMException('Full', 'QuotaExceededError'); return put.call(this, k, v) }
      ;[...document.querySelectorAll('[data-recovered-start]')[1].querySelectorAll('.b')].find(b => b.innerText === 'Discard').click()
    })
    await until(p, () => document.querySelector('.rc-disk'), 'not saved warning')
    await p.run(() => document.querySelector('.toast .b[aria-label=Close], .toast button:last-child')?.click())
    await wait(400)
    await shot(`${theme}-12-disk-full`)
  }
  assert.deepEqual(issues, [])
  assert.deepEqual(p.errors, [])
  console.log('ok  recovery cards say what, where and the next step, in every state')
})
