import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async p => {
  await p.size(1440, 900)
  const click = async s => {
    await until(p, `document.querySelector('${s}')`, s)
    await p.run(s => document.querySelector(s).click(), s)
  }
  await p.open('?full&still&accounts')
  await until(p, () => document.querySelector('.start textarea'), 'new task')
  await p.run(() => {
    window.starts = []
    window.heard = r => { if (['task.start', 'task.schedule'].includes(r.cmd)) window.starts.push(r.args) }
    const original = Storage.prototype.setItem
    window.restore = () => { Storage.prototype.setItem = original }
    Storage.prototype.setItem = function (key, value) {
      if (key === 'draft:new:destination') throw new DOMException('Full', 'QuotaExceededError')
      return original.call(this, key, value)
    }
  })
  await click('[aria-label^=Model]')
  await click('[data-account=acc-work]')
  await until(p, () => document.querySelector('[data-account=acc-work]')?.getAttribute('aria-checked') === 'true', 'Work selected')
  await p.key('Escape')
  await p.run(() => document.querySelector('.start textarea').focus())
  await p.type('Only for work')
  await p.key('Enter')
  await until(p, () => window.starts.length || /couldn.t save/i.test(document.body.innerText), 'save refused')
  assert.deepEqual(await p.run(() => window.starts), [])
  assert.equal(await p.run(() => localStorage.getItem('draft:new')), null)
  await click('.nav.task')
  await until(p, () => document.querySelector('.chat textarea'), 'other chat')
  await click('.side > .nav')
  await until(p, () => document.querySelector('.start textarea')?.value === 'Only for work', 'unsaved text retained')
  await click('[aria-label^=Model]')
  await until(p, () => document.querySelector('[data-account=acc-work]'), 'accounts')
  assert.equal(await p.run(() => document.querySelector('[data-account=acc-work]').getAttribute('aria-checked')), 'true')
  await p.key('Escape')
  await p.run(() => { window.restore(); document.querySelector('.start textarea').focus() })
  await p.key('Enter')
  await until(p, () => window.starts.length, 'recovered')
  assert.deepEqual(await p.run(() => window.starts.map(a => [a.text, a.account])), [['Only for work', 'acc-work']])
  await p.open('?full&still&accounts')
  await until(p, () => document.querySelector('.start textarea'), 'new task')
  await click('[aria-label^=Model]')
  await click('[data-account=acc-work]')
  await until(p, () => document.querySelector('[data-account=acc-work]')?.getAttribute('aria-checked') === 'true', 'Work selected')
  await p.key('Escape')
  await p.run(() => document.querySelector('.start textarea').focus())
  await p.type('Keep this at Work')
  await until(p, () => localStorage['draft:new'] === JSON.stringify('Keep this at Work'), 'saved at Work')
  await p.run(() => {
    const original = Storage.prototype.setItem
    Storage.prototype.setItem = function (key, value) {
      if (key === 'draft:new') throw new DOMException('Full', 'QuotaExceededError')
      return original.call(this, key, value)
    }
    document.querySelector('.start textarea').select()
  })
  await p.type('New personal draft')
  await click('[aria-label^=Model]')
  await click('[data-account=usual]')
  await until(p, () => document.querySelector('[data-account=usual]')?.getAttribute('aria-checked') === 'true', 'Personal selected')
  await p.key('Escape')
  await p.run(() => document.querySelector('.start textarea').focus())
  await p.key('Enter')
  await until(p, () => /couldn.t save/i.test(document.body.innerText), 'failed words')
  assert.equal(await p.run(() => JSON.parse(localStorage['draft:new:destination']).account), 'acc-work')
  assert.equal(await p.run(() => JSON.parse(localStorage['draft:new'])), 'Keep this at Work')
  assert.deepEqual(p.errors, [])
  console.log('ok   failed destination writes keep the account and words together')
})

