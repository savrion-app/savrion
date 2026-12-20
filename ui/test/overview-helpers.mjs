// Standalone. Set SAVRION_DEMO to an existing private demo build.
// Check the browser's accessibility tree, including descriptions referenced
// from elsewhere in the row. The visible title must remain the button name.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async p => {
  const task = '.ov-run:has(.ov-helpers) > button.ov-n'
  const issues = []
  await p.size(1440, 900)
  await p.media({ 'prefers-reduced-motion': 'reduce' })
  await p.open('?full&still&subagents&mixedproviders')
  await until(p, () => document.querySelector('.nav.task[title^="Dark mode"]'), 'example project')
  await p.run(() => document.querySelector('.nav.task[title^="Dark mode"]').click())
  await until(p, () => document.querySelector('.subs-l .line'), 'chat with helpers')
  await until(p, () => [...document.querySelectorAll('.side > .nav')].some(el => el.innerText.trim().startsWith('Overview')), 'overview navigation visible')
  await p.run(() => [...document.querySelectorAll('.side > .nav')].find(el => el.innerText.trim().startsWith('Overview')).click())
  await until(p, () => document.querySelector('.ov-helpers .ov-face'), 'subagent previews')
  await p.cdp('Accessibility.enable')
  for (const width of [1440, 760]) {
    await p.size(width, 900)
    await p.run(s => {
      const el = document.querySelector(s)
      el.scrollIntoView({ block: 'center' })
      el.focus()
    }, task)
    // Visit the adjacent button, then Tab back with the keyboard.
    await p.key('Tab')
    await p.key('Tab', { shift: true })
    await until(p, `document.activeElement?.matches('${task}')`, 'keyboard focus on task')
    const { root } = await p.cdp('DOM.getDocument')
    const { nodeId } = await p.cdp('DOM.querySelector', { nodeId: root.nodeId, selector: task })
    const { nodes } = await p.cdp('Accessibility.getPartialAXTree', { nodeId, fetchRelatives: false })
    if (width === 1440) {
      const selector = '.ov-face:has([data-planet="week"])'
      const hit = await p.run(s => {
        const el = document.querySelector(s)
        const r = el.getBoundingClientRect()
        return document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)?.closest('.ov-face') === el
      }, selector)
      assert.ok(hit, 'the pointer reaches the planet tooltip')
      const face = await p.cdp('DOM.querySelector', { nodeId: root.nodeId, selector })
      const tree = await p.cdp('Accessibility.getPartialAXTree', { nodeId: face.nodeId, fetchRelatives: false })
      const icon = tree.nodes.find(n => n.role?.value === 'image')
      assert.equal(icon?.name.value, 'Week view · Working · Codex')
      assert.equal(icon?.description?.value, 'Writing Lesson.tsx')
    }
    const button = nodes.find(n => n.role?.value === 'button')
    assert.ok(button, 'the focused task is a button')
    const title = await p.run(s => document.querySelector(s + ' .ov-t').textContent, task)
    assert.ok(button.name.value.includes(title), 'task name is announced')
    const spoken = [button.name.value, button.description?.value].join(' ')
    if (!/\b5 subagents\b/i.test(spoken)) issues.push({ width, spoken, missing: '5 subagents' })
  }
  await p.key('Enter')
  await until(p, () => document.querySelector('.subs-l .line'), 'task opens from keyboard')
  await p.size(1440, 900)
  await until(p, () => [...document.querySelectorAll('.side > .nav')].some(el => el.innerText.trim().startsWith('Overview')), 'overview navigation visible')
  await p.run(() => [...document.querySelectorAll('.side > .nav')].find(el => el.innerText.trim().startsWith('Overview')).click())
  await until(p, () => document.querySelector('.ov-face [data-planet="week"]'), 'overview with a planet')
  for (const width of [930, 1024, 1120, 1440]) {
    await p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1, y: 1 })
    await p.size(width, 900)
    const layout = await p.run(() => {
      const row = document.querySelector('.ov-run:has(.ov-helpers)')
      const box = row.querySelector('.ov-s').getBoundingClientRect()
      const group = row.querySelector('.ov-helpers').getBoundingClientRect()
      return { overflow: group.right - box.right, visible: [...row.querySelectorAll('.ov-face')].filter(e => e.offsetWidth).length }
    })
    assert.ok(layout.visible > 0, 'planets visible at ' + width)
    assert.ok(layout.overflow <= 1, 'subagent count still fits at ' + width)
    const target = await p.run(() => {
      const row = document.querySelector('.ov-run:has(.ov-helpers)')
      row.scrollIntoView({ block: 'center' })
      const el = [...row.querySelectorAll('.ov-face')].filter(e => e.offsetWidth).at(-1)
      if (!el) return null
      const r = el.getBoundingClientRect()
      return { x: r.x + r.width / 2, y: r.y + r.height / 2, title: el.title }
    })
    assert.ok(target, 'visible planet has a pointer target')
    const { x, y } = target
    await p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y })
    const after = await p.run(async ({ x, y }) => {
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))
      const el = document.elementFromPoint(x, y)
      return el.closest('.ov-face')?.title ?? el.closest('button')?.innerText ?? el.className
    }, { x, y })
    assert.equal(after, target.title, 'planet stays under pointer at ' + width)
  }
  const point = await p.run(() => {
    const el = document.querySelector('.ov-face [data-planet="week"]')
    el.scrollIntoView({ block: 'center' })
    const r = el.getBoundingClientRect()
    return { x: r.x + r.width / 2, y: r.y + r.height / 2 }
  })
  for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) {
    await p.cdp('Input.dispatchMouseEvent', { type, ...point, button: 'left', clickCount: 1 })
  }
  await until(p, () => document.querySelector('.subs-l .line'), 'clicking a planet opens its task')
  assert.deepEqual(p.errors, [])
  assert.deepEqual(issues, [])
})
