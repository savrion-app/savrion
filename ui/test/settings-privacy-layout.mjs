import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { withEdge, until, wait } from './edge.mjs'

await withEdge(async p => {
  const see = q => until(p, q, q)
  await p.size(1440, 900)
  await p.open('?full&still')
  await see('document.querySelector(".side-b .nav")')
  await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click())
  await see('[...document.querySelectorAll(".side-l .nav")].some(b => b.innerText.trim() === "Privacy")')
  await p.run(() => [...document.querySelectorAll('.side-l .nav')].find(b => b.innerText.trim() === 'Privacy').click())
  await see('document.querySelector(".set-in")?.innerText.includes("Copy the folder")')
  for (const width of [1440, 1080, 680, 460]) {
    await p.size(width, 900)
    await wait(240)
    if (process.env.PRIVACY_PICS) writeFileSync(join(process.env.PRIVACY_PICS, 'Privacy' + width + '.png'), await p.shot())
    assert(await p.run(() => { const el = document.querySelector('.set-page'); return el.scrollWidth <= el.clientWidth + 1 }), 'privacy ' + width)
    const groups = await p.run(() => [...document.querySelectorAll('.set-in .block')].map(section =>
      [...section.querySelectorAll('.ln')].map(line => {
        const left = selector => line.querySelector(selector).getBoundingClientRect().left
        return { label: left('.ln-t b'), note: left('.ln-t > span') }
      })))
    assert.equal(groups.length, 3)
    for (const lines of groups) {
      for (const row of lines) {
        assert(Math.abs(row.label - lines[0].label) < 2, 'align labels even without a trailing value at ' + width)
        if (width === 1440) assert(Math.abs(row.note - lines[0].note) < 2, 'line up explanations across rows')
      }
    }
  }
  assert.deepEqual(p.errors, [])
})
