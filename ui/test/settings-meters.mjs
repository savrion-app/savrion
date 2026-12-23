import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { withEdge, until, wait } from './edge.mjs'

await withEdge(async p => {
  const see = q => until(p, q, q)
  // American times are the longest ("12:24 AM"), so what fits with them fits everywhere.
  await p.locale('en-US')
  await p.size(1440, 900)
  await p.open('?full&still&forecast')
  await see('document.querySelector(".side-b .nav")')
  await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click())
  for (const name of ['Usage', 'Storage and memory']) {
    await see(`[...document.querySelectorAll('.side-l .nav')].some(b => b.innerText.trim() === '${name}')`)
    await p.run(t => [...document.querySelectorAll('.side-l .nav')].find(b => b.innerText.trim() === t).click(), name)
    await see(name === 'Usage' ? 'document.querySelector(".days .bars")' : 'document.querySelector(".res .tab-r")')
    for (const width of [1440, 1040, 680]) {
      await p.size(width, 900)
      await wait(240)
      if (process.env.METER_PICS) writeFileSync(join(process.env.METER_PICS, name + width + '.png'), await p.shot())
      // The graph measures itself again after the page did, a moment later on a busy computer.
      await until(p, () => { const el = document.querySelector('.set-page'); return el.scrollWidth <= el.clientWidth + 1 }, name + ' fits at ' + width)
      if (name === 'Usage') {
        assert.match(await p.run(() => document.querySelector('.days').previousElementSibling.innerText), /last 2 weeks/i)
        if (width === 1440) {
          // No column headings: each plan says whose it is and what its numbers are.
          assert(await p.run(() => [...document.querySelectorAll('.plan')].every((r) => r.querySelector('.plan-n b')?.offsetWidth > 0)), 'each plan names its agent')
          assert(await p.run(() => document.querySelector('.days .bars').getBoundingClientRect().bottom < innerHeight), 'visible usage chart')
          const issues = []
          const bottom = await p.run(() => document.querySelector('.days .names').getBoundingClientRect().bottom)
          if (bottom > 900) issues.push('Usage dates extend to ' + bottom + 'px')
          for (const group of ['Models', 'Projects', 'Tasks']) {
            await p.run(name => [...document.querySelectorAll('.use-h [role=radio]')].find(b => b.innerText === name).click(), group)
            await see(`document.querySelector('.use-t [role=columnheader]')?.innerText === '${group.slice(0, -1)}'`)
            const bars = await p.run(() => [...document.querySelectorAll('.use-t .part')].map(bar => [
              Math.round(100 * Number(getComputedStyle(bar).getPropertyValue('--at'))),
              parseInt(bar.nextElementSibling.innerText)
            ]))
            assert(bars.length, group + ' share bars')
            for (const [bar, label] of bars) if (bar !== label) issues.push(group + ' bar ' + bar + '% labelled ' + label + '%')
          }
          assert.deepEqual(issues, [])
        }
      } else {
        assert.match(await p.run(() => document.querySelector('.res').innerText), /Saving memory/)
        if (width === 1440) assert(await p.run(() => {
          const bar = document.querySelector('.res-bar').getBoundingClientRect()
          const amount = document.querySelector('.res-h b').getBoundingClientRect()
          return bar.right < amount.left && Math.abs(bar.y + bar.height / 2 - amount.y - amount.height / 2) < 3
        }), 'align the total with the memory bar')
      }
    }
    await p.size(1440, 900)
    if (name === 'Usage') {
      await p.run(() => [...document.querySelectorAll('.use-h [role=radio]')].find(b => b.innerText === 'Tokens').click())
      await see('document.querySelector(".days").previousElementSibling.innerText.includes("New tokens per day")')
      await p.run(() => document.querySelector('[aria-label="Your limits"] button').click())
      await see('document.querySelector(".cap-f")')
    } else {
      await p.run(() => document.querySelector('.res button.tab-r').click())
      await see('document.querySelector(".chat")')
    }
  }
  assert.deepEqual(p.errors, [])
})
