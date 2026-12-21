import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async p => {
  await p.size(1440, 900)
  const click = selector => p.run(s => document.querySelector(s).click(), selector)
  await p.open('?empty&still')
  await until(p, () => document.querySelector('.start textarea'), 'new task')
  await p.run(() => document.querySelector('.start textarea').focus())
  await p.type('/later')
  await until(p, () => document.querySelector('.pmt-i.on'), 'send later')
  await p.key('Enter')
  await until(p, () => document.querySelector('.pmt-hold'), 'choose time')
  await p.key('Enter')
  await until(p, () => document.querySelector('.pmt-wait'), 'time')
  await p.type('Review this later')
  await p.key('Enter')
  await until(p, () => document.querySelector('[data-approve-schedule]'), 'confirmation')
  await click('[data-approve-schedule]')
  await until(p, () => document.querySelector('.q.held [data-pen]'), 'scheduled')
  // One waiting message stands as itself, without a count line (that comes from two on): exactly one, and it is the held one.
  assert.deepEqual(await p.run(() => [...document.querySelectorAll('.queue .q:not(.q-all, .soon)')].map((q) => q.classList.contains('held'))), [true], '1 queued message')
  const old = await p.run(() => document.querySelector('.q.held').dataset.q)
  const edit = async text => {
    await click('.q.held [data-pen]')
    await until(p, () => document.activeElement.matches('.q.edit textarea'), 'edit')
    await p.type(text)
  }
  await edit(' please')
  await p.key('Enter')
  await until(p, () => document.querySelector('.q.held')?.innerText.includes('later please'), 'saved')
  assert.notEqual(await p.run(() => document.querySelector('.q.held').dataset.q), old)
  assert.equal(await p.run(() => document.querySelector('.box textarea').value), '')
  assert.doesNotMatch(await p.run(() => document.body.innerText), /already has the old message/)
  await edit(' locally')
  await p.run(() => {
    const clone = window.structuredClone
    window.structuredClone = value => {
      const result = clone(value)
      if (result.t === 'snapshot') {
        const task = result.snapshot.tasks.find(t => t.queue.some(q => q.schedule))
        task.setting = 'plan_first'
        const q = task.queue[0]
        q.schedule.after_plan = window.afterPlan
        q.id = 'changed'
        q.text = 'Another window'
      }
      return result
    }
    window.restart()
  })
  await until(p, () => document.querySelector('.q.held')?.innerText.includes('Another window'), 'external edit')
  await until(p, () => document.querySelector('.box textarea')?.value.includes('later please locally'), 'my words preserved')
  assert.doesNotMatch(await p.run(() => document.body.innerText), /already has the old message/)
  for (const mode of [undefined, 'ask_me', 'on_its_own']) {
    await p.run(value => { window.afterPlan = value; window.restart() }, mode ?? null)
    await until(p, () => [...document.querySelectorAll('.q.held button:not([aria-disabled])')].some(b => b.innerText === 'Review'), 'review available')
    await p.run(() => [...document.querySelectorAll('.q.held button')].find(b => b.innerText === 'Review').click())
    await until(p, () => document.querySelector('[data-cancel-schedule]'), 'review open')
    const text = await p.run(() => document.querySelector('.schedule-review').innerText)
    assert.match(text, mode === 'ask_me' ? /After plan approval .*Ask me/ : /After plan approval .*Full access/)
    assert.equal(text.includes('Full access possible'), !mode)
    assert.equal(text.includes('without asking'), mode !== 'ask_me')
    await click('[data-cancel-schedule]')
  }
  // No composer is mounted for the old chat when its row unmounts during navigation.
  await edit(' on a full disk')
  await p.run(() => {
    const set = Storage.prototype.setItem
    window.restore = () => { Storage.prototype.setItem = set }
    Storage.prototype.setItem = function(key, value) {
      if (key.startsWith('draft:')) throw new DOMException('Full', 'QuotaExceededError')
      return set.call(this, key, value)
    }
    document.querySelector('.side > .nav').click()
  })
  await until(p, () => document.querySelector('.start textarea'), 'new task')
  const warning = await p.run(() => document.body.innerText)
  await p.run(() => { window.restore(); document.querySelector('.nav.task').click() })
  await until(p, () => document.querySelector('.chat .box textarea'), 'return')
  assert.equal(await p.run(() => document.querySelector('.chat .box textarea').value), 'Review this later please locally\nAnother window on a full disk')
  assert.match(warning, /couldn.t save/i)
  assert.deepEqual(p.errors, [])
  console.log('ok   schedule edit preserves only unsaved words')
})
