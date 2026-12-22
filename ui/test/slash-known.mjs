// The / list right after a start and in a folder where the agent never ran: what it said it knows before is still there.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  const names = async (lists) => {
    await p.size(1280, 800); await p.open('?empty&still'); await until(p, `document.documentElement.dataset.parts !== undefined && document.querySelector('.box textarea')`, 'the box')
    await p.run((l) => { localStorage.setItem('skills', JSON.stringify(l)) }, lists)
    await p.open('?empty&still&keep', true); await until(p, `document.documentElement.dataset.parts !== undefined && document.querySelector('.box textarea')`, 'the box')
    const kind = await p.run(() => JSON.parse(localStorage.getItem('choice') ?? 'null')?.agent ?? 'claude'); assert.equal(kind, 'claude')
    await p.run(() => document.querySelector('.box textarea').focus()); await p.type('/'); await until(p, `document.querySelectorAll('.pmt-i').length > 3`, 'the list'); await wait(100)
    const l = await p.run(() => [...document.querySelectorAll('.pmt-i')].map((b) => b.innerText.replace(/\s+/g, ' ').trim())); return l
  }
  const of = (project, ...n) => ({ project, agent: 'claude', skills: n.map((name) => ({ name, about: 'About ' + name })) }), has = (l, t) => l.some((x) => x.startsWith(t))
  let l = await names([of('one', '/init', 'only-here')])
  assert.ok(has(l, '/init'), 'a command of the agent'); assert.ok(!has(l, 'only-here'), 'a skill that may be that project’s own')
  l = await names([of('one', '/init', 'mine', 'only-one'), of('two', '/init', 'mine')])
  assert.ok(has(l, '/init')); assert.ok(has(l, 'mine'), 'a skill that every project has'); assert.ok(!has(l, 'only-one'), 'not one of a single project')
  assert.ok(!has(await names([]), '/init')); assert.deepEqual(p.errors, [])
  console.log('ok   the / list knows what the agent said before')
})
