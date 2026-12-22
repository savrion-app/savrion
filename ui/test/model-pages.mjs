import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { withEdge, until, wait } from './edge.mjs'

await withEdge(async p => {
  const click = async (s, t) => {
    const b = `[...document.querySelectorAll('${s}')].find(x => x.innerText.trim() === '${t}')`
    await until(p, b, t)
    await p.run(b+'.click()')
  }
  const shot = async name => {
    if (!process.env.MODEL_SHOTS) return
    await wait(150)
    writeFileSync(join(process.env.MODEL_SHOTS, name + '.png'), await p.shot())
  }
  await p.size(1440,900)
  await p.open('?full&still&judged')
  await until(p, 'window.savrionDemo && document.querySelector(".box textarea")', 'demo')
  await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click())
  await click('.side-l .nav', 'Agents and models')
  await until(p, 'document.querySelector(".agent-choice")', 'more')
  assert.ok(await p.run(() => document.querySelectorAll('.acc').length >= 2), 'account rows load with switches')
  await shot('agent23')
  await p.run(() => document.querySelector('[data-into=models]').click())
  await until(p, 'document.querySelector(".mod-t .band")', 'bands')
  await shot('models23')
  assert.ok(await p.run(() => !!document.querySelector('.mod-period')), 'comparison period selector')
  const counts = () => p.run(() => [...document.querySelectorAll('.mod-t .tab-r small')].map(e => e.innerText))
  const full = await counts()
  await click('.mod-period button','30 days')
  await click('[role=menuitemradio]', '7 days')
  await until(p, 'document.querySelector(".mod-period").innerText.includes("7 days")', 'seven days')
  assert.notDeepEqual(await counts(), full, 'narrowing the period changes which tasks count')
  await click('.mod-period button','7 days')
  await click('[role=menuitemradio]', '30 days')
  await until(p, 'document.querySelector(".mod-period").innerText.includes("30 days")', 'back to 30 days')
  assert.deepEqual(await counts(), full)
  await p.size(480, 480)
  await shot('models-small23')
  assert.ok(await p.run(() => { const s = document.querySelector('.set-in'); return s.scrollWidth <= s.clientWidth }))
  assert.deepEqual(p.errors, [])
})
