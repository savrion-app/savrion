// Words that say what is there: the button of the panel, a stopped task in Overview, and an update that waits for your answer.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify, failed = []
await withEdge(async (p) => {
  const one = (sel, t) => `[...document.querySelectorAll(${str(sel)})].filter((b) => b.checkVisibility() && !b.closest('.leaving')).find((b) => (b.innerText.trim() || b.ariaLabel || '').startsWith(${str(t)}))`
  const press = async (sel, t = '') => {
    await until(p, `!!(${one(sel, t)})`, `${sel} ${t}`); const [x, y] = await p.run(`(() => { const r = ${one(sel, t)}.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2] })()`)
    for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', clickCount: type === 'mouseMoved' ? 0 : 1 })
  }
  const sees = (t) => until(p, `document.body.innerText.includes(${str(t)})`, t), label = (t) => until(p, `document.querySelector('[data-shot=panel]')?.ariaLabel.startsWith(${str(t)})`, `the button says ${t}`)
  const open = async (q) => { await p.open(q); await until(p, 'document.documentElement.dataset.parts !== undefined', 'every screen') }
  /// Someone's first task, up to its first question.
  const first = async (q) => { await open(q); await press('[data-folder]'); await press('.menu .mi', 'Choose a folder'); await until(p, `document.querySelector('[data-folder]')?.innerText.includes('tidepool')`, 'the folder'); await press('.start .box textarea'); await p.type('Make a page that lists my orders'); await p.key('Enter'); await until(p, `document.querySelector('.card .answer')`, 'the question') }
  const there = () => p.run(`!!document.querySelector('.panel:not(.leaving)')`), side = async () => { if (!(await p.run(`!!document.querySelector('.side')`))) await press('.show-side') }
  const test = async (name, f) => { p.errors.length = 0; try { await f(); assert.deepEqual(p.errors, []); console.log('ok   ' + name) } catch (e) { failed.push(name); console.log(`NOT  ${name}: ${e.message.slice(0, 500)}`) } }

  for (const w of [1100, 560]) {
    await p.size(w, 760)
    await test(`${w}: the button of the panel says Hide only when there is a panel`, async () => {
      const what = w === 1100 ? 'files' : 'changes'
      await first('?empty'); assert.equal(await there(), false); await label(`Show the ${what}`)
      await press('[data-shot=panel]'); await until(p, `document.querySelector('.panel')`, 'the panel'); await label(`Hide the ${what}`)
      await press('[data-shot=panel]'); await label(`Show the ${what}`); assert.equal(await there(), false)
      // With changed files the panel stands there by itself in a wide window.
      await open('?full'); await side(); await press('.nav.task', 'Keys for old'); await until(p, `document.querySelector('.card .answer')`, 'the chat')
      if (w === 1100) { await until(p, `document.querySelector('.panel')`, 'the panel'); await label('Hide the changes'); await press('[data-shot=panel]') }
      await label('Show the changes'); assert.equal(await there(), false)
    })
    await test(`${w}: a task that you stopped isn’t in progress`, async () => {
      await first('?empty'); await wait(700); await p.key('Escape'); await sees('You stopped Claude'); await side(); await press('.side .nav', 'Overview'); await sees('Nothing needs you')
      const words = await p.run(`document.querySelector('.ov').innerText`); assert.doesNotMatch(words, /in progress/i); assert.match(words, /Stopped\s+1/); assert.match(words, /Stopped at/)
    })
    await test(`${w}: an update says that it waits for your answer`, async () => {
      await first('?empty&newversion&busywork'); await side(); await press('.nav.upd', 'Restart to update'); await sees('An agent waits for your answer. Savrion restarts once it’s done.')
      await p.run(() => { window.updatesTo({ doing: 'waiting', calm: { works: [document.querySelector('.nav.task').title], runs: [], waits: [], soon: false } }) }); await sees('waits for your answer. Savrion restarts by itself')
      // With an agent at work it says that, as before.
      await open('?full&newversion'); await side(); await press('.nav.upd', 'Restart to update'); await sees('An agent is still working. Savrion restarts once none is.')
    })
  }
})
if (failed.length) { console.log(`${failed.length} failed`); process.exit(1) }
