import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async p => {
  const issues = []
  for (const [platform, expected] of [['Win32', 'Match Windows'], ['MacIntel', 'Match macOS'], ['Linux x86_64', 'Match system']]) {
    await p.cdp('Emulation.setNavigatorOverrides', { platform })
    await p.size(1440, 900)
    await p.open('?full&still')
    await until(p, () => document.querySelector('.side-b .nav'), 'settings')
    await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click())
    await until(p, () => document.querySelector('.skin > b'), 'theme labels')
    const label = await p.run(() => document.querySelector('.skin > b').innerText)
    if (label !== expected) issues.push(platform + ' shows ' + label)
    await p.run(() => document.querySelector('input[aria-label="Search settings"]').focus())
    await p.type('colour')
    await until(p, () => document.querySelector('.block .orbs'), 'colour result')
    await p.run(() => document.querySelector('.block [role=radio][aria-label="Your own colour"]').click())
    await until(p, () => document.querySelector('.block .orb[aria-checked=true][aria-label="Your own colour"]'), 'custom colour selected')
    if (!await p.run(() => document.querySelector('.block .hue')?.offsetWidth > 0)) {
      issues.push(platform + ' custom colour has no slider in search')
      continue
    }
    const hue = () => p.run(() => document.querySelector('.hue').getAttribute('aria-valuenow'))
    const before = await hue()
    await p.run(() => document.querySelector('.hue').focus())
    await p.key('ArrowRight')
    await until(p, `document.querySelector('.hue').getAttribute('aria-valuenow') !== ${JSON.stringify(before)}`, 'adjust custom hue')
    const chosen = await hue()
    await p.run(() => document.querySelector('input[aria-label="Search settings"]').focus())
    await p.key('Escape')
    await until(p, () => document.querySelector('.look .hue'), 'custom hue in Appearance')
    assert.equal(await hue(), chosen)
  }
  assert.deepEqual(p.errors, [])
  assert.deepEqual(issues, [])
})
