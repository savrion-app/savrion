// A scheduled draft this version can't read must not block New task for good.
import { until, withEdge } from './edge.mjs'
import assert from 'node:assert/strict'

const damaged = JSON.stringify({ draft: { text: 'Words from another version', files: [] }, hold: { until: 5 } })
await withEdge(async p => {
  await p.size(1440, 900)
  await p.open('?empty&still')
  await until(p, () => document.activeElement?.matches('.start textarea'), 'new task')
  await p.run(r => { localStorage['draft:scheduled-new'] = r }, damaged)
  await p.open('?empty&still&keep', true)
  await until(p, () => document.activeElement?.matches('.start textarea'), 'new task again')
  await p.type('Fresh words')
  await until(p, () => localStorage['draft:new']?.includes('Fresh words'), 'new draft saved')
  assert.equal(await p.run(() => localStorage.getItem('draft:scheduled-new')), null)
  await until(p, () => [...document.querySelectorAll('[data-recovered-start] textarea')].some(t => t.value === 'Words from another version'), 'old words kept')
  await until(p, () => document.body.innerText.includes('couldn’t read an earlier scheduled draft'), 'told once')
  assert.equal(await p.run(() => document.body.innerText.includes('couldn’t save this draft')), false)
  await p.open('?empty&still&keep', true)
  await until(p, () => document.querySelector('.start textarea')?.value === 'Fresh words', 'draft restored')
  await until(p, () => document.querySelector('[data-recovered-start]'), 'copy restored')
  assert.equal(await p.run(() => document.body.innerText.includes('couldn’t read an earlier scheduled draft')), false)
  assert.deepEqual(p.errors, [])
  console.log('ok   damaged scheduled draft is set aside')
})
