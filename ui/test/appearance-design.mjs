import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async p => {
  const issues = []
  async function shot(key) {
    await wait(180)
    if (process.env.SETTINGS_SHOTS) writeFileSync(join(process.env.SETTINGS_SHOTS, key + '.png'), await p.shot())
  }
  for (const theme of ['dark', 'light']) {
    await p.size(1440, 900)
    await p.media({ 'prefers-color-scheme': theme })
    await p.open('?full&still')
    await until(p, () => document.querySelector('.side-b .nav'), 'settings')
    await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click())
    await until(p, () => document.querySelectorAll('.skin').length === 8, 'themes')
    assert.equal(await p.run(() => document.querySelector('.glass-r input').value), '10')
    await shot(theme)
    const errors = await p.run(() => {
      const failures = []
      const rows = [...document.querySelectorAll('.look > div:first-child > b')].map(x => x.innerText)
      if (rows.indexOf('Planet') !== rows.indexOf('Background') + 1 || rows.indexOf('Glass') !== rows.indexOf('Planet') + 1) failures.push('planet separated from background')
      const dark = document.querySelectorAll('.skin')[1]
      if (getComputedStyle(dark.querySelector('.mini > i')).backgroundColor !== 'rgb(11, 12, 14)' ||
          getComputedStyle(dark.querySelector('.mini > b')).backgroundColor !== 'rgb(19, 20, 22)') failures.push('Dark preview does not match Dark')
      const check = document.querySelector('.skin[aria-checked=true] .on-it')
      if (getComputedStyle(check).backgroundColor !== 'rgb(22, 23, 26)') failures.push('selection lost on light half of the split preview')
      return failures
    })
    issues.push(...errors.map(e => theme + ' ' + e))
    for (const width of [1056, 480]) {
      await p.size(width, 720)
      await shot(theme + '-' + width)
      if (await p.run(() => [...document.querySelectorAll('.mini > b > i:last-child')].some(x => x.getBoundingClientRect().bottom > x.closest('.mini').getBoundingClientRect().bottom))) issues.push('cut off miniatures at ' + width)
      if (await p.run(() => [...document.querySelectorAll('.skin > span')].some(x => x.getBoundingClientRect().right > x.parentElement.getBoundingClientRect().right + 1))) issues.push('theme previews overlap at ' + width)
    }
    await p.size(1440, 900)
    await p.run(() => document.querySelector('.skin[aria-checked=true]').focus())
    await p.key('ArrowRight')
    await until(p, () => document.querySelector('.skin[aria-checked=true] > b').innerText === 'Dark', 'keyboard choice')
    await p.run(() => document.querySelectorAll('.skin')[4].click())
    await p.run(() => document.querySelector('[aria-label^="Planet,"]').focus())
    await p.run(() => document.querySelector('[aria-label^="Planet,"]').click())
    await until(p, () => document.querySelector('[role=menuitemradio]'), 'planet choices')
    await p.run(() => [...document.querySelectorAll('[role=menuitemradio]')].find(x => x.innerText.includes('Also in the sidebar')).click())
    await until(p, () => document.querySelector('.horizon .planet'), 'planet')
    await shot(theme + '-nebula')
    assert.equal(await p.run(() => document.querySelector('.glass-r input').value), '10')
  }
  assert.deepEqual(p.errors, [])
  assert.deepEqual(issues, [])
  console.log('Appearance previews, keyboard, sidebar planet and 10% glass passed')
})
