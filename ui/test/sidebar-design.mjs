import { withEdge, until, wait } from './edge.mjs'
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'

await withEdge(async p => {
  const see = s => until(p, s, s)
  const focus = s => p.run(s => document.querySelector(s).focus(), s)
  for (const [width, height, size] of [[1366, 768, 1], [1366, 768, 1.5], [1024, 600, 1]]) {
    await p.size(width, height)
    await p.open('?full&still')
    await see('document.querySelector(".side .nav.task") && document.querySelector(".side .nav.use .gauge")')
    if (size !== 1) await p.run(s => { document.documentElement.style.fontSize = s + 'px' }, size)
    await wait(250)
    const details = await p.run(() => {
      const row = document.querySelector('.side .nav.use')
      return { button: row.tagName, name: row.getAttribute('aria-label'), label: row.innerText, title: row.title }
    })
    assert.equal(details.button, 'BUTTON', 'keyboard can reach usage details')
    assert.ok(details.name.includes(details.title))
    assert.doesNotMatch(details.label, /% used/)
    await focus('.side .nav.use')
    await p.key('Tab')
    await p.key('Tab', { shift: true })
    await see('document.activeElement.matches(".side .nav.use:focus-visible")')
    assert.equal(await p.run(() => getComputedStyle(document.activeElement, '::after').content.includes('%')), true)
    assert.equal(await p.run(() => getComputedStyle(document.activeElement, '::after').position), 'static', 'details occupy their own row')
    assert.ok(await p.run(() => document.querySelector('.side-l').clientHeight >= 110))
    if (process.env.SHOTS) writeFileSync(process.env.SHOTS + '/sidebar-' + height + '-' + size + '.png', await p.shot())
    await focus('.side-more')
    await p.key('Enter')
    await see('document.querySelector("[role=menu]")')
    const choices = await p.run(() => document.querySelector('[role=menu]').innerText)
    for (const name of ['Pull requests', 'Issues', 'Usage', 'Storage and memory', 'Shortcuts']) assert.ok(choices.includes(name), name)
    await p.key('Escape')
    await see('!document.querySelector("[role=menu]")')
    if (size === 1 && height === 768) {
      await focus('.side-plugins')
      await p.key('Enter')
      await see('document.querySelector(".side .nav.on")?.innerText.includes("Plugins")')
    }
    console.log('ok', width, height, size)
  }
})
