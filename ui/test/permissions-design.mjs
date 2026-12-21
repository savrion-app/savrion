import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async p => {
  for (const theme of ['dark', 'light']) {
    await p.size(1440, 900)
    await p.media({ 'prefers-color-scheme': theme })
    await p.open('?full&still')
    await until(p, () => document.querySelector('.side-b .nav'), 'sidebar')
    await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click())
    await until(p, () => document.querySelector('.set-page'), 'settings')
    await p.run(() => [...document.querySelectorAll('.side-l .nav')].find(x => x.innerText.trim() === 'Permissions').click())
    await until(p, () => document.querySelector('.set-in .allow') && document.querySelector('[role=switch][aria-label^="Go on"]'), 'permissions')
    for (const [width, height] of [[1440, 900], [720, 900], [480, 720], [480, 400]]) {
      await p.size(width, height)
      await wait(220)
      if (process.env.SETTINGS_SHOTS) writeFileSync(join(process.env.SETTINGS_SHOTS, 'Permissions-' + theme + '-' + width + (height === 400 ? '-short' : '') + '.png'), await p.shot())
      const layout = await p.run(() => {
        const page = document.querySelector('.set-page')
        const modes = [...page.querySelectorAll('[role=radio]')]
        const strip = page.querySelector('[role=radiogroup]')
        const warning = page.querySelector('#permission-explainer')
        const rect = warning.getBoundingClientRect()
        if (rect.top < strip.getBoundingClientRect().bottom || rect.bottom > innerHeight || warning.scrollWidth > warning.clientWidth + 1) return 'warning outside the visible area'
        return {
          overflow: page.scrollWidth > page.clientWidth + 1,
          // Words only, like every other switch in Settings.
          icons: modes.filter(m => m.querySelector('svg')).length,
          // One row grammar on every settings page: a rule starts with its words, not a picture.
          rules: [...page.querySelectorAll('.allow')].every(row => row.innerText.trim() && !row.firstElementChild.matches('svg, .i')),
          fits: modes.every(m => m.scrollWidth <= m.clientWidth + 1 && m.clientHeight >= 32),
          fills: Math.abs(strip.clientWidth - strip.parentElement.clientWidth) <= 1,
          warning: page.innerText.includes('It can run anything on this computer.'),
          risks: ['without asking', 'private files', 'delete', 'online', 'Undo'].every(t => warning.innerText.includes(t)),
          away: page.querySelector('[role=switch]').compareDocumentPosition(page.querySelector('.allow')) === Node.DOCUMENT_POSITION_PRECEDING,
        }
      })
      assert.deepEqual(layout, { overflow: false, icons: 0, rules: true, fits: true, fills: true, warning: true, risks: true, away: true }, theme + ' ' + width + 'x' + height)
    }
    await p.run(() => document.querySelector('.set-page [role=radio][aria-checked=true]').focus())
    await p.key('ArrowRight')
    await until(p, () => document.querySelector('.set-page [role=radio][aria-checked=true]').innerText !== 'Full access', 'keyboard choice')
    await p.key('ArrowLeft')
    await until(p, () => document.querySelector('.set-page').innerText.includes('It can run anything on this computer.'), 'Full access warning')
    for (const text of ['Only reads, then shows you a plan.', 'Asks before every edit and command.', 'Asks before something risky or outside its folder.']) {
      await p.key('ArrowRight')
      await until(p, `document.querySelector('#permission-explainer').innerText === ${JSON.stringify(text)}`, text)
    }
    await p.key('ArrowRight')
    await until(p, () => document.querySelector('#permission-explainer').innerText.includes('private files'), 'Full access risks return')
  }
  assert.deepEqual(p.errors, [])
})
