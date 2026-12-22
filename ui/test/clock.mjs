// The clock setting: Automatic does as the computer, and each choice changes every time at once, also a time you type.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  const see = (f, what) => until(p, f, what), pic = async (n) => { if (process.env.SHOTS) writeFileSync(`${process.env.SHOTS}/clock-${n}.png`, await p.shot()) }
  const press = async (q, t) => { await see(`[...document.querySelectorAll(${JSON.stringify(q)})].some((b) => b.innerText.trim() === ${JSON.stringify(t)})`, t); await p.run((q, t) => [...document.querySelectorAll(q)].find((b) => b.innerText.trim() === t).click(), q, t) }
  const layout = async () => { await p.key(',', { ctrl: true }); await press('.side-l .nav', 'Appearance'); await press('[role=tab]', 'Text and layout'); await see(`document.querySelector('[role=radiogroup][aria-label=Clock]')`, 'the setting') }
  const pick = (group, t) => press(`[role=radiogroup][aria-label="${group}"] button`, t)
  const title = () => p.run(`document.querySelector('.clock')?.innerText.replace(/\\s/g, ' ') ?? ''`)
  const twelve = /^\d{1,2}:\d\d [AP]M$/, full = /^\d\d:\d\d$/
  for (const [locale, auto] of [['en-US', twelve], ['en-GB', full]]) {
    await p.locale(locale); await p.size(1440, 900); await p.open('?full&still&autos'); await see(`document.querySelectorAll('.nav.task').length > 8`, 'the tasks')
    await layout(); await pick('Clock in the title bar', 'Always'); await p.run(`[...document.querySelectorAll('[role=radiogroup][aria-label="Times in lists"] button')].at(-1).click()`)
    assert.match(await title(), auto, `${locale}, automatic`)
    for (const [name, how] of [['12-hour', /^\d{1,2}:\d\d [ap]m$/i], ['24-hour', full]]) {
      await pick('Clock', name); assert.match(await title(), how, `${locale}, ${name}: at once`)
      assert.match(await p.run(`[...document.querySelectorAll('[role=radiogroup][aria-label="Times in lists"] button')].at(-1).innerText.replace(/\\s/g, ' ')`), how); await pic(`${locale}-${name}-settings`)
      await p.key('Escape'); await see(`document.querySelector('.side .nav.task small')`, 'the list')
      const list = await p.run(`[...document.querySelectorAll('.side .nav.task small')].map((x) => x.innerText.replace(/\\s/g, ' ').replace(/^.*, /, '')).filter((x) => x.includes(':'))`)
      assert.ok(list.length > 3); for (const x of list) assert.match(x, how, 'in the sidebar')
      // An automation at a time: what stands there, and what you type.
      await p.run(`[...document.querySelectorAll('.side > .nav')].find((b) => /Automations/.test(b.textContent)).click()`); await see(`document.querySelector('[data-auto=au2] .au-name')`, 'automations')
      await p.run(`document.querySelector('[data-auto=au2] .au-name').click()`); await see(`document.querySelector('.au-s .pick')`, 'when it starts'); await p.run(`document.querySelector('.au-s .pick').click()`); await see(`document.querySelector('[data-time]')`, 'its time')
      assert.match(await p.run(`document.querySelector('[data-time]').value.replace(/\\s/g, ' ')`), how, 'in the box'); await pic(`${locale}-${name}-box`)
      await p.run(`(() => { const x = document.querySelector('[data-time]'); x.focus(); x.select() })()`); await p.type('9:30 pm')
      await p.run(`document.querySelector('[data-time]').blur()`); await wait(60)
      const box = await p.run(`document.querySelector('[data-time]').value.replace(/\\s/g, ' ')`); assert.match(box, how); assert.match(box, name === '12-hour' ? /^9:30/ : /^21:30/)
      await p.key('Escape'); await layout()
    }
    await pick('Clock', 'Automatic'); assert.match(await title(), auto)
  }
  assert.deepEqual(p.errors, [])
  console.log('ok the clock: automatic, 12-hour and 24-hour, at once and everywhere')
})
