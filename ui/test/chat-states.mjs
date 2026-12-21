// The queue as one row, Latest in its own strip, a message that couldn't be sent, a stop said once, and an undone merge in
// time order. With SHOTS=<folder> it saves `r2-{theme}-{width}-{state}.png` of each, dark and light, wide and narrow.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify, shots = process.env.SHOTS, all = !!shots
if (shots) mkdirSync(shots, { recursive: true })
await withEdge(async (p) => {
  const spot = (s, t = '') => `[...document.querySelectorAll(${str(s)})].find((e) => e.checkVisibility() && [e.ariaLabel, e.innerText, e.title].some((x) => (x || '').trim().startsWith(${str(t)})))`
  const mouse = (type, [x, y], o = {}) => p.cdp('Input.dispatchMouseEvent', { type, x, y, ...o })
  const click = async (s, t) => {
    await until(p, spot(s, t), `${s} ${t}`)
    const xy = await p.run(`(() => { const r = ${spot(s, t)}.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
    await mouse('mouseMoved', xy, { button: 'none' }); await mouse('mousePressed', xy, { button: 'left', clickCount: 1 }); await mouse('mouseReleased', xy, { button: 'left', clickCount: 1 })
  }
  let look = ''
  const shot = async (name) => { if (!shots) return; await mouse('mouseMoved', [2, 2], { button: 'none' }); await wait(450); writeFileSync(join(shots, `r2-${look}-${name}.png`), await p.shot()) }
  const open = async (q, title, { w, theme }) => {
    look = `${theme}-${w}`
    await p.size(w, 820); await p.media({ 'prefers-color-scheme': theme }); await p.open(`?full&still${q}`)
    await until(p, spot('.nav.task', title), title)
    const came = `document.querySelector('.title h1')?.innerText.startsWith(${str(title)}) && document.querySelector('[data-chat] .row')`
    await click('.nav.task', title); await until(p, came, 'the chat').catch(async () => { await click('.nav.task', title); await until(p, came, 'the chat') })
    await wait(400)
  }
  const part = async (name, f) => { await f(); assert.deepEqual(p.errors.splice(0), [], name); console.log(`ok  ${name}`) }
  const looks = all ? [['dark', 1366], ['light', 1366], ['dark', 900], ['light', 900]] : [['dark', 1366]]

  for (const [theme, w] of looks) {
    const o = { theme, w }
    await part(`${look || theme} the waiting messages fold into one row`, async () => {
      await open('', 'Upgrade to Vite 8', o)
      await until(p, `document.querySelector('.q-all')`, 'one row')
      const row = await p.run(() => { const q = document.querySelector('.queue'); return { text: q.innerText.replace(/\s+/g, ' ').trim(), h: q.getBoundingClientRect().height, rows: q.querySelectorAll('[data-q]').length } })
      assert.match(row.text, /^2 waiting Use port 8080/); assert.ok(row.h <= 40, `${row.h} px high`); assert.equal(row.rows, 0)
      await shot('queue-folded')
      await click('.q-all', '2 waiting'); await until(p, `document.querySelectorAll('.queue [data-q]').length === 2`, 'both open'); await until(p, `!document.querySelector('.q-pop')?.getAnimations().some((a) => a.playState === 'running')`, 'the list stands still')
      assert.match(await p.run(() => document.querySelector('.queue').innerText), /After this step[\s\S]*When it’s done/)
      await shot('queue-open')
      // Folding again, and it stays as you left it when the chat comes back.
      await click('.q-fold', 'Fold'); await until(p, `document.querySelector('.q-all[aria-expanded=false]') && !document.querySelector('.queue [data-q]')`, 'folded again')
      await p.run(() => document.querySelector('.q-all').focus()); await p.key('Enter'); await until(p, `document.querySelectorAll('.queue [data-q]').length === 2`, 'by keyboard'); await until(p, `!document.querySelector('.q-pop')?.getAnimations().some((a) => a.playState === 'running')`, 'the list stands still')
      await click('.q-fold', 'Fold'); await until(p, `document.querySelector('.q-all[aria-expanded=false]') && !document.querySelector('.queue [data-q]')`, 'folded')
    })
    await part(`${look} Latest stands in a strip above the box`, async () => {
      // A long chat, read halfway up while Claude works on another task.
      await open('&many', 'Ten thousand messages', o)
      await p.run(async () => { const c = document.querySelector('[data-chat]'); for (let i = 0; i < 6; i++) { c.scrollTop = c.scrollHeight - c.clientHeight - 2400; await new Promise((r) => setTimeout(r, 80)) } })
      await until(p, `document.querySelector('.latest')`, 'Latest')
      const r = await p.run(() => { const l = document.querySelector('.latest').getBoundingClientRect(), c = document.querySelector('[data-chat]').getBoundingClientRect(), d = document.querySelector('.dock').getBoundingClientRect(); return { l: l.top, lb: l.bottom, c: c.bottom, d: d.top } })
      assert.ok(r.l >= r.c - 0.5, `Latest (${r.l}) starts below the chat (${r.c})`); assert.ok(r.lb <= r.d + 0.5, `and above the box (${r.d})`)
      await shot('latest')
    })
    await part(`${look} a message that couldn't be sent stays in place`, async () => {
      await open('&refuse', 'Where do we round prices?', o)
      await p.run(() => document.querySelector('.chat .box textarea').focus()); await p.type('Can you also check how tax is rounded?'); await p.key('Enter')
      await until(p, `document.querySelector('.me.unsent .ns')?.innerText.includes('The disk is full')`, 'in place')
      assert.equal(await p.run(() => document.querySelector('.chat .box textarea').value), '')
      assert.deepEqual(await p.run(() => [...document.querySelectorAll('.ns .b')].map((b) => b.innerText.trim())), ['Retry', 'Edit', 'Copy', 'Remove'])
      await until(p, `!document.querySelector('.toast')`, 'no note').catch(() => {}); await shot('not-sent')
      await click('.ns .b', 'Retry'); await until(p, `document.querySelector('.ns')?.innerText.includes('Tried 2 times')`, 'again'); await shot('not-sent-again')
      // Kept on this computer for a restart. (The demo makes new chats on each start, so the restart itself isn't shown here.)
      assert.ok(await p.run(() => Object.keys(localStorage).some((k) => k.startsWith('notsent:') && localStorage.getItem(k).includes('Can you also check how tax is rounded?'))), 'kept')
      await click('.ns .b', 'Remove'); await until(p, `!document.querySelector('.me.unsent')`, 'removed')
    })
    await part(`${look} a stop is said once`, async () => {
      await open('', 'Old price table', o)
      await until(p, `document.querySelector('.halt-r')?.innerText.includes('The question closed without an answer')`, 'in the row above the box')
      const chat = await p.run(() => document.querySelector('[data-chat]').innerText)
      assert.ok(!chat.includes('You stopped it') && !chat.includes('closed without an answer'), chat)
      await shot('stopped')
    })
    await part(`${look} an undone merge reads in time order`, async () => {
      await open('', 'Faster photo upload', o)
      const t = await p.run(() => document.querySelector('[data-chat]').innerText)
      assert.ok(t.indexOf('You took back the merge before it began') < t.indexOf('Merged into'), t); assert.match(t, /Nothing went into main/)
      await shot('merge-order')
    })
  }
})
