// "Put the files back" in a task with its own copy has an Undo, which leaves alone what changed since.
// node test/copy-undo.mjs, after npm run demo. SHOTS=<folder> keeps pictures.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const BACK = 'Put the files back as they were before this'
await withEdge(async (p) => {
  const shot = async (n) => { if (process.env.SHOTS) writeFileSync(join(process.env.SHOTS, n + '.png'), await p.shot()) }
  const sees = (t) => until(p, `document.body.innerText.includes(${JSON.stringify(t)})`, t)
  let at = 0
  const start = async (q) => { await p.size(1280, 800); await p.open(`?${q}&still`); await until(p, `document.querySelector('.nav.task') && document.documentElement.dataset.parts !== undefined`, 'the tasks', 15000) }
  const chat = async (i) => { await p.run((i) => document.querySelectorAll('.nav.task')[i].click(), i); await wait(500); await p.run(() => [...document.querySelectorAll('.review .bar .b')].find((b) => /^Chat/.test(b.innerText))?.click()); await wait(200) }
  /// Presses the first of those buttons in this chat, and says yes. Gives what the window says then.
  const press = async () => {
    const there = await p.run((b) => { window.asked = []; window.heard = (r) => { if (/^task\.(undo|restore)/.test(r.cmd)) window.asked.push(r) }; const x = [...document.querySelectorAll('.foot .b')].find((x) => x.ariaLabel === b); x?.click(); return !!x }, BACK)
    if (!there) return ''
    await until(p, `[...document.querySelectorAll('[role=menuitem]')].some((x) => x.innerText.trim() === 'Put them back')`, 'the question'); await p.run(() => [...document.querySelectorAll('[role=menuitem]')].find((x) => x.innerText.trim() === 'Put them back').click()); await until(p, `document.querySelector('.toast, .dialog')`, 'it says so')
    return p.run(() => document.querySelector('.toast, .dialog').innerText.replace(/\s+/g, ' '))
  }
  const open = async (q) => { await start(q); await chat(at) }
  const back = async () => assert.match(await press(), /as before/)
  /// The first task where that button changes something.
  await start('full'); const n = await p.run(() => document.querySelectorAll('.nav.task').length), saw = []
  for (; at < n; at++) { await open('full'); const s = await press(); saw.push(s); if (/as before/.test(s)) break }
  assert.ok(at < n, 'no task to try it on: ' + saw.join(' | '))
  const undo = () => p.run(() => [...document.querySelectorAll('.toast .b')].find((x) => x.innerText.startsWith('Undo')).click())
  const calls = () => p.run(() => window.asked.map((r) => [r.cmd, r.args.look, r.args.from]))

  await open('full'); await back(); await sees('Put back')
  for (const c of ['dark', 'light']) { await p.media({ 'prefers-color-scheme': c }); await wait(300); await shot(`copy-undo-${c}`) }
  await undo(); await sees('The changes are back'); await sees('Brought back')
  const said = await calls(); assert.deepEqual(said.map((x) => x.slice(0, 2)), [['task.undo', true], ['task.undo', false], ['task.undo', false]]); assert.match(said[2][2], /^undone/, 'from the moment just before'); assert.deepEqual(p.errors, []); console.log('ok   Undo brings them back')

  // The words at the bottom are gone, and the line in the chat still has the way back.
  await open('full'); await back(); await p.run(() => document.querySelector('.toast [aria-label=Close]')?.click())
  await until(p, `[...document.querySelectorAll('.info .b')].some((b) => /^Bring (it|them) back/.test(b.innerText))`, 'the way back'); await p.run(() => [...document.querySelectorAll('.info .b')].find((b) => /^Bring (it|them) back/.test(b.innerText)).click()); await sees('The changes are back'); console.log('ok   from the line in the chat')

  await open('full&changedsince'); await back(); await undo(); await sees('couldn’t come back. The chat says why'); await sees('and left 1')
  await p.run(() => [...document.querySelectorAll('.info button')].find((b) => /and left 1/.test(b.innerText)).click()); await sees('It changed again afterwards, so it stays as it is now.'); await p.media({ 'prefers-color-scheme': 'dark' }); await wait(200); await shot('copy-undo-left'); console.log('ok   what changed since stays, and it says so')

  await open('full&changedsince&allchanged'); await back(); await undo(); await until(p, `document.querySelector('.dialog')`, 'why'); await sees('can’t be put back'); assert.deepEqual(p.errors, []); console.log('ok   nothing can come back')
})
