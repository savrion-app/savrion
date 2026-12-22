// An error stays about 10 seconds, longer while you are at it, and an ordinary message doesn't push it out.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const shots = process.env.SHOTS
await withEdge(async (p) => {
  await p.size(1440, 900); await p.open('?full&still')
  await until(p, `document.documentElement.dataset.parts !== undefined && document.querySelector('.nav.task')`, 'the app')
  const all = () => p.run(() => [...document.querySelectorAll('.toast')].map((t) => t.querySelector(':scope > span:not(.toast-m)').innerText)), move = (x, y) => p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y })
  /// `through`: the line whose own list has it.
  const choose = async (what, through) => {
    await p.run(() => { const e = document.querySelector('.nav.task'), r = e.getBoundingClientRect(); e.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.x + 20, clientY: r.y + 8 })) })
    for (const t of through ? [through, what] : [what]) {
      await until(p, `[...document.querySelectorAll('.menu .mi')].some((x) => x.innerText.startsWith('${t}'))`, t)
      await p.run((t) => [...document.querySelectorAll('.menu .mi')].find((x) => x.innerText.startsWith(t)).click(), t)
    }
  }
  await p.run(() => { navigator.clipboard.writeText = async () => { if (!window.works) throw Error('no') } }); await move(5, 5)
  await choose('Copy the title', 'Copy or save'); await until(p, `document.querySelector('.toast')`, 'the error'); const began = Date.now()
  assert.deepEqual(await all(), ['Couldn’t copy']); assert.ok(await p.run(() => !!document.querySelector('.toast .toast-m [data-s=warn], .toast .toast-m svg')), 'the warning mark')
  if (shots) for (const theme of ['dark', 'light']) { await p.media({ 'prefers-color-scheme': theme }); await wait(800); writeFileSync(join(shots, `error-${theme}.png`), await p.shot()) }
  await p.key('+', { ctrl: true }); await until(p, `document.querySelectorAll('.toast').length === 2`, 'an ordinary message next to it'); assert.equal((await all())[0], 'Couldn’t copy'); await p.key('0', { ctrl: true })
  await wait(8000 - (Date.now() - began)); assert.deepEqual(await all(), ['Couldn’t copy'], 'the ordinary one is gone, the error is still there')
  // The pointer holds it, and so does the focus, also after the pointer left.
  const [x, y] = await p.run(() => { const r = document.querySelector('.toast').getBoundingClientRect(); return [r.x + r.width / 3, r.y + r.height / 2] })
  await move(x, y); await wait(4000); assert.equal((await all()).length, 1, 'the pointer is on it')
  await p.run(() => document.querySelector('.toast .b').focus()); await move(5, 5); await wait(11_000); assert.equal((await all()).length, 1, 'the focus is on it')
  await p.run(() => document.activeElement.blur()); await wait(500); assert.equal((await all()).length, 1); await until(p, `!document.querySelector('.toast')`, 'it goes by itself', 12_000)
  // Once it works, the old error doesn't stay next to "Copied".
  await choose('Copy the title', 'Copy or save'); await until(p, `document.querySelector('.toast')`, 'again'); await p.run(() => { window.works = true }); await choose('Copy the title', 'Copy or save')
  await until(p, `document.querySelector('.toast')?.innerText.includes('Copied')`, 'copied'); assert.deepEqual(await all(), ['Copied'])
  assert.deepEqual(p.errors, [])
  console.log('ok   an error stays, and has a warning mark')
})
