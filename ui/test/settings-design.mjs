import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, withEdge } from './edge.mjs'

async function resizeSettings(p, width) {
  await p.size(width, width === 480 ? 720 : 900)
  // Browser emulation can finish before the app has handled the resize.
  const layout = width === 480 ? 'narrow' : 'wide'
  await until(p, `innerWidth === ${width} && document.documentElement.dataset.w === '${layout}' &&
    document.querySelector('.set-page')?.clientWidth > 400`, 'settings layout at ' + width)
}

await withEdge(async p => {
  const errors = []
  for (const theme of ['light', 'dark']) {
    await p.size(1440, 900)
    await p.media({ 'prefers-color-scheme': theme })
    await p.open('?full&still')
    await until(p, () => document.querySelector('.side-b .nav'), 'sidebar')
    await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click())
    await until(p, () => document.querySelector('.set-page'), 'settings')
    const last = await p.run(() => document.querySelector('.side-l .nav-h')?.previousElementSibling?.innerText.trim())
    if (last !== 'Privacy') errors.push('Privacy should be the last page before Projects, saw ' + last)
    for (const page of ['General', 'Agents and models', 'Appearance']) {
      await p.run(`[...document.querySelectorAll('.side-l .nav')].find(x => x.innerText.trim() === '${page}').click()`)
      await until(p, `document.querySelector('.set-t h1')?.innerText === '${page}' && document.querySelector('.set-page .set-in')`, page)
      // The loading placeholder shares .set-in. Wait for the controls before measuring them.
      if (page === 'General') await until(p, () => document.querySelector('.set-general [aria-label="Notification sounds"]') && document.querySelector('.set-general [aria-label="Speaking a message"]'), 'General notification and speaking options')
      if (page === 'Agents and models') await until(p, () => document.querySelector('.set-page [aria-label="Ready to work"]'), 'Agents options')
      for (const width of [1440, 480]) {
        await resizeSettings(p, width)
        const key = `${page}-${theme}-${width}`
        if (page === 'General') {
          const issues = await p.run(() => {
            const issues = []
            const switches = document.querySelectorAll('.set-page .ln > .tog')
            if (!switches.length) issues.push('no switches')
            for (const toggle of switches) {
              const label = toggle.previousElementSibling.getBoundingClientRect()
              const rect = toggle.getBoundingClientRect()
              if (rect.left < label.right || rect.top >= label.bottom || rect.bottom <= label.top) issues.push(toggle.getAttribute('aria-label') + ' detached from label')
            }
            const version = document.querySelector('.set-page .ln-t:has([role=status])')
            if (!version || version.getBoundingClientRect().left - version.previousElementSibling.getBoundingClientRect().right > 18) issues.push('version detached from logo')
            const header = document.querySelector('.set-general > [aria-label=Updates]')
            // The column's own width, without the side room where ghost buttons reach past the text.
            const column = document.querySelector('.set-general'), room = parseFloat(getComputedStyle(column).paddingLeft) + parseFloat(getComputedStyle(column).paddingRight)
            const area = { width: column.getBoundingClientRect().width - room }
            const blocks = [...document.querySelectorAll('.set-general .block')].map(e => e.getAttribute('aria-label'))
            if (blocks.join('|') !== 'The app|Messages|Code|Speaking a message|Notifications|More') issues.push('wrong groups ' + blocks)
            if (!header || header.getBoundingClientRect().width < area.width - 1 ||
              header.getBoundingClientRect().bottom > document.querySelector('.set-general .block').getBoundingClientRect().top ||
              version.previousElementSibling.getBoundingClientRect().width < 34) issues.push('missing full-width version header')
            if (!document.querySelector('.set-general [aria-label="Notifications"] [aria-label="Notification sounds"]')) issues.push('missing notification switch')
            return issues
          })
          errors.push(...issues.map(issue => key + ' ' + issue))
        }
        if (page === 'Agents and models') {
          // A switched-off agent still has a usable switch. Keep its name and status readable.
          await until(p, () => document.querySelector('.ag.off')?.innerText.includes('Found on this computer'), 'agent found but off')
          const clear = await p.run(() => {
            const words = [...document.querySelectorAll('.ag.off > span:not(.drop)')].filter(e => e.innerText.trim())
            return words.length >= 2 && words.every(e => e.clientHeight && getComputedStyle(e).opacity === '1')
          })
          if (!clear) errors.push(key + ' faded or hidden agent name or status')
        }
        if (process.env.SETTINGS_SHOTS) writeFileSync(join(process.env.SETTINGS_SHOTS, key + '.png'), await p.shot())
        if (await p.run(() => document.querySelector('.set-page').scrollWidth > document.querySelector('.set-page').clientWidth + 1)) errors.push(key + ' overflows')
      }
      await p.size(1440, 900)
      await until(p, () => document.querySelector('.side-l .nav'), 'sidebar back')
    }
    await p.open('?full&still&newversion')
    await until(p, () => document.querySelector('.side-b .nav'), 'sidebar')
    await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click())
    await until(p, () => document.querySelector('.set-page'), 'settings')
    await p.run(() => [...document.querySelectorAll('.side-l .nav')].find(x => x.innerText.trim() === 'General').click())
    await until(p, () => document.querySelector('[aria-label="Updates"] .b'), 'ready')
    if (!await p.run(() => !!document.querySelector('[aria-label="The app"] [aria-label="Look for new versions"]'))) errors.push('updates switch outside The app')
    for (const width of [1440, 480]) {
      await resizeSettings(p, width)
      if (process.env.SETTINGS_SHOTS) writeFileSync(join(process.env.SETTINGS_SHOTS, `Ready-${theme}-${width}.png`), await p.shot())
    }
  }
  assert.deepEqual(p.errors, [])
  assert.deepEqual(errors, [])
  console.log('Settings design passed at both widths in both themes')
})
