// Nothing moves under a press: what comes in while the mouse button is down waits for the click. In the list of chats, Overview and the
// pull requests, with the real mouse of Edge. Without that the press lands on the row that came in its place, or on nothing.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify, failed = []
await withEdge(async (p) => {
  const mouse = (type, [x, y]) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', clickCount: type === 'mouseMoved' ? 0 : 1 })
  const one = (sel, t) => `[...document.querySelectorAll(${str(sel)})].find((b) => b.checkVisibility() && (b.title || b.innerText).trim().startsWith(${str(t)}))`
  const place = (sel, t) => p.run(`(() => { const r = ${one(sel, t)}?.getBoundingClientRect(); return r ? [Math.round(r.left + r.width / 2), Math.round(r.top + r.height / 2)] : null })()`)
  /// Where it stands, once it stands still: nothing glides anymore, and a frame later it is in the same place.
  const glides = () => p.run(`document.getAnimations().some((a) => (a.pending || a.playState === 'running') && Number.isFinite(a.effect.getComputedTiming().endTime))`)
  const spot = async (sel, t) => { await until(p, `!!(${one(sel, t)})`, `${sel} ${t}`); for (let was, n = 0; n < 60; n++) { const now = (await glides()) ? '' : str(await place(sel, t)); if (now && now === was) return JSON.parse(now); was = now; await wait(80); await p.run('new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok())))') } throw new Error(`${t} doesn't stand still`) }
  const sees = (t) => until(p, `document.body.innerText.includes(${str(t)})`, t)
  const open = async (q) => { await p.size(1200, 800); await p.open(q); await until(p, 'document.documentElement.dataset.parts !== undefined', 'every screen') }
  /// A task like one that is there, that begins at this moment.
  const another = (like, more) => p.run((like, more) => window.news((w) => { const t = structuredClone(w.tasks.find((x) => x.title.startsWith(like))), at = new Date().toISOString(); return [{ is: 'task', task: { ...t, id: 'new-t', chat: 'new-c', created: at, since: at, ...more } }] }), like, more)
  /// Presses, lets something new come in while the button is down, and lets go in the same place.
  const press = async (sel, t, news) => {
    const at = await spot(sel, t); await mouse('mouseMoved', at); await mouse('mousePressed', at); await news(); await wait(500)
    const now = await place(sel, t); await mouse('mouseReleased', at); assert.equal(now?.[1], at[1], 'it stands still under the press')
  }
  const test = async (name, f) => { p.errors.length = 0; try { await f(); assert.deepEqual(p.errors, []); console.log('ok   ' + name) } catch (e) { failed.push(name); console.log(`NOT  ${name}: ${e.message.slice(0, 400)}`) } }

  await test('the list of chats: the chat you pressed opens, and then the new one stands there', async () => {
    await open('?full&still'); await spot('.nav.task', 'Fix double'); const t = await p.run(`document.querySelectorAll('.nav.task')[2].title`); await press('.nav.task', t, () => another('Fix double', { title: 'Just came in' }))
    await until(p, `document.querySelector('.nav.task.on')`, 'a chat'); assert.equal(await p.run(`document.querySelector('.nav.task.on').title`), t)
    await until(p, `!!(${one('.nav.task', 'Just came in')})`, 'the new one')
  })
  await test('Overview: the row you pressed opens', async () => {
    await open('?full&still'); await p.run(`[...document.querySelectorAll('.side > .nav')].find((b) => b.innerText.startsWith('Overview')).click()`); await until(p, `document.querySelector('.ov-line')`, 'rows')
    // The last row that waits for you: whatever comes before it would push it down.
    const t = await p.run(`(() => { const b = [...document.querySelectorAll('.ov-line')].at(-1); b.title = 'the last one'; return b.closest('[data-row]').dataset.row })()`), asks = await p.run(() => { let l; window.news((w) => { l = w.tasks.find((x) => x.state === 'question')?.title; return [] }); return l })
    await press('.ov-line', 'the last one', () => another(asks, { title: 'Just asked this', since: '2020-01-01T00:00:00.000Z', created: '2020-01-01T00:00:00.000Z' }))
    await until(p, `document.querySelector('.ov-need[data-open]')?.dataset.row === ${str(t)}`, 'the row that was pressed', 4000); await sees('Just asked this')
  })
  await test('Pull requests: the button you pressed does its work', async () => {
    await open('?full&still&ghfits')
    await p.run(() => {
      // The recording gives its lists through this, so one more can come in when the window reads them again.
      const own = structuredClone; let more = false
      window.structuredClone = (x) => { const c = own(x), it = c?.pulls?.find((q) => q.number === 409); if (more && it) c.pulls.push({ ...own(it), number: 900, title: 'Just came in', updated: '2020-01-01T00:00:00Z' }); return c }
      window.readAgain = () => { more = true; const now = Date.now; Date.now = () => now() + 60_000; dispatchEvent(new Event('focus')); Date.now = now }
    })
    await p.run(`[...document.querySelectorAll('.side > .nav')].find((b) => b.innerText.startsWith('Overview')).click()`); await until(p, `document.querySelector('.views button')`, 'the pages'); await p.run(`document.querySelectorAll('.views button')[1].click()`); await sees('Clashes with main')
    await p.run(`[...document.querySelectorAll('.ov-line')].find((b) => b.innerText.includes('Clashes with main')).click()`)
    await press('.ov-acts button', 'Let Claude solve it', () => p.run('readAgain()')); await until(p, `document.querySelector('.gh-s')`, 'the window', 4000); await sees('Just came in')
  })
  await test('a button that stays down holds up the news for a second at most', async () => {
    await open('?full&still'); const at = await spot('.nav.task', 'Fix double'); await mouse('mouseMoved', at); await mouse('mousePressed', at); await another('Fix double', { title: 'Just came in' }); await wait(300)
    assert.equal(await p.run(`!!(${one('.nav.task', 'Just came in')})`), false); await until(p, `!!(${one('.nav.task', 'Just came in')})`, 'the new one', 3000); await mouse('mouseReleased', [at[0], at[1] + 300])
  })
})
if (failed.length) { console.log(`${failed.length} failed`); process.exit(1) }
