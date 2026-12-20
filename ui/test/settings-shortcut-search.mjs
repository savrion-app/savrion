import { withEdge, until, wait } from './edge.mjs'
import assert from 'node:assert/strict'

await withEdge(async p => {
  const see = q => until(p, q, q)
  const enter = async (label, query) => {
    await p.run(l => document.querySelector('input[aria-label="' + l + '"]').select(), label)
    await p.type(query); await wait(120)
  }
  const failures = []
  for (const [platform, modifier] of [['Win32', 'Ctrl'], ['MacIntel', 'Cmd']]) {
    await p.cdp('Emulation.setNavigatorOverrides', { platform })
    await p.size(1440, 900); await p.open('?full&still')
    await see('document.querySelector(".side-b .nav")')
    assert.equal(await p.run(() => navigator.platform), platform)
    await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click())
    await see('[...document.querySelectorAll(".side-l .nav")].some(b => b.innerText.trim() === "Shortcuts")')
    await p.run(() => [...document.querySelectorAll('.side-l .nav')].find(b => b.innerText.trim() === 'Shortcuts').click())
    await see('document.querySelector(".keys-c .sc")')
    const note = await p.run(() => document.querySelector('.sc small')?.innerText)
    if (note?.startsWith('It was')) failures.push(platform + ' shows a false remap: ' + note)
    for (const [query, expected] of [['+J', 'J'], ['+Shift+P', 'Shift P'], ['++', '+'], ['+-', '−'], [' K', 'K']]) {
      await enter('Search shortcuts', modifier + query)
      const keys = await p.run(() => [...document.querySelectorAll('.sc .keys')].map(e => [...e.querySelectorAll('kbd')].map(b => b.textContent).join(' ')))
      if (!keys.includes(modifier + ' ' + expected)) failures.push(platform + ' missing ' + modifier + query)
    }
    await enter('Search settings', modifier + '+J')
    if (!await p.run(() => document.querySelector('.block .sc')?.innerText.includes('Next task that needs you'))) failures.push(platform + ' general settings search')
    assert.deepEqual(p.errors, [])
  }
  assert.deepEqual(failures, [])
})
