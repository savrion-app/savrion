// What a press does at once: the row you click in the sidebar is marked while its screen is still read from a slow disk, and
// Enter in the empty search of the model menu changes nothing, because another agent can be another plan that pays.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  const marked = () => p.run(`[...document.querySelectorAll('.side .nav.on')].map((b) => b.title || b.innerText.trim().split('\\n')[0])`)
  const row = (t) => p.run((t) => [...document.querySelectorAll('.side .nav')].find((b) => b.title === t || b.innerText.trim().startsWith(t)).click(), t)
  const there = () => p.run(`!!document.querySelector('.start')`)
  await p.size(1440, 900)
  // The files of these screens stay on their way until the test lets them go.
  p.slow(/assets[\\/](overview|autos)-[\w-]*\.js$/)
  await p.open('?full&still&autos'); await until(p, `document.querySelectorAll('.side .nav.task').length > 5`, 'the tasks')
  assert.deepEqual(await marked(), ['New task'])
  await row('Overview'); await wait(60); assert.deepEqual(await marked(), ['Overview'], 'marked at once'); assert.ok(await there(), 'the old screen stays until the new one is read')
  if (process.env.SHOTS) writeFileSync(`${process.env.SHOTS}/first-press.png`, await p.shot())
  await row('Automations'); await wait(60); assert.deepEqual(await marked(), ['Automations'], 'the last press counts')
  p.slow(); await until(p, `document.querySelector('h1')?.innerText === 'Automations'`, 'it opens'); assert.deepEqual(await marked(), ['Automations'])
  await until(p, `document.documentElement.dataset.parts !== undefined`, 'every screen')
  await p.key('n', { ctrl: true }); await until(p, `document.querySelector('.start')`, 'New task'); assert.deepEqual(await marked(), ['New task'], 'no mark stays behind')

  const label = () => p.run(`document.querySelector('.start [aria-label^=Model]').getAttribute('aria-label')`), menu = `document.querySelector('.models input[aria-label="Search models"]')`
  const open = async () => { await p.run(`document.querySelector('.start [aria-label^=Model]').click()`); await until(p, menu, 'the search'); await p.run(`${menu}.focus()`) }
  // Start with an agent that isn't the first one in the list, so a wrong pick shows.
  await p.open('?full&still&opencode&ownagent'); await until(p, `document.querySelector('.start [aria-label^=Model]')`, 'New task')
  // A pick leaves the menu open, for its effort.
  const shut = async () => { await p.run(`document.querySelector('.models') && document.querySelector('.start [aria-label^=Model]').click()`); await until(p, `!document.querySelector('.models')`, 'the menu closes') }
  const usual = await label()
  await open(); await p.run(`[...document.querySelectorAll('.models .pk-g')].filter((g) => g.querySelector('[role=option]')).at(-1).querySelector('[role=option]').click()`); await wait(100); await shut(); const was = await label(); assert.notEqual(was, usual, 'another agent')
  await open(); await p.key('Enter'); await wait(150); assert.equal(await label(), was, 'nothing changed'); assert.equal(await p.run(`!!document.querySelector('.models')`), false, 'and the menu closes')
  await open(); await p.type('sonnet'); await wait(60); await p.key('Enter'); await wait(100); await shut(); assert.match(await label(), /sonnet/i, 'a search still picks')
  assert.deepEqual(p.errors, [])
  console.log('ok the row you press is marked at once, and Enter in an empty search changes nothing')
})
