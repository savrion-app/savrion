import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async p => {
  await p.size(1440, 900)
  await p.open('?full&still')
  const click = async (selector, index = 0) => {
    const target = `document.querySelectorAll(${JSON.stringify(selector)})[${index}]`
    await until(p, target, selector)
    const [x, y] = await p.run(`(() => { const r = ${target}.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
    for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased'])
      await p.cdp('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', clickCount: 1 })
    await wait(80)
  }
  await until(p, 'document.documentElement.dataset.parts !== undefined', 'screens ready')
  await click('.side > .nav', 2)
  await click('.views button', 1)
  await click('.ov-need.open .ov-n')
  await until(p, "document.querySelector('.gh-p .sect')", 'pull loaded')
  const draft = async () => {
    await click('[aria-label="More for this pull request"]')
    const button = "[...document.querySelectorAll('.menu button')].find(b => b.innerText.trim().startsWith('Draft changes'))"
    await until(p, button, 'draft action')
    await p.run(button + '.click()')
    await until(p, "document.querySelector('.dialog textarea')", 'draft fields')
  }
  await draft()
  const warning = () => p.run("document.querySelector('.dialog [role=status]')?.innerText ?? ''")
  assert.equal(await warning(), '')
  await click('.dialog textarea')
  await p.run("document.querySelector('.dialog textarea').focus()")
  await p.key('a', { ctrl: true })
  await p.type('Private draft only')
  assert.match(await warning(), /Unsaved.*window/)
  await p.key('Escape')
  await until(p, "!document.querySelector('.dialog')", 'back')
  await until(p, "document.body.innerText.includes('Draft kept in this window')", 'closing warning')
  await draft()
  assert.equal(await p.run("document.querySelector('.dialog textarea').value"), 'Private draft only')
  assert.match(await warning(), /Unsaved.*window/)
  assert.equal(await p.run(() => JSON.stringify(localStorage).includes('Private draft only')), false)
})
