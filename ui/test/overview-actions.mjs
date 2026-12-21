import assert from 'node:assert/strict'
import { withEdge, until, wait } from './edge.mjs'

// Keep the task, status, controls and elapsed time separate even at a narrow width.
await withEdge(async p => {
  await p.size(1440, 900)
  await p.open('?full&still')
  await until(p, 'document.querySelector(".side .nav.task")', 'tasks')
  await p.run(() => [...document.querySelectorAll('.side .nav')].find(e => e.innerText.startsWith('Overview')).click())
  await until(p, 'document.querySelector(".ov-run .ov-more")', 'in progress')
  const task = '.ov-run:has(.ov-more) .ov-n'
  const check = async (how, height) => {
    // The actions fade in (120 ms). On a busy computer that can take longer than the wait: read them once it ended.
    await until(p, `!document.querySelector(${JSON.stringify(task)}).parentElement.querySelector('.ov-more').getAnimations().length`, how + ' actions done fading')
    const state = await p.run(s => {
      const row = document.querySelector(s).parentElement
      const status = row.querySelector('.ov-s'), more = row.querySelector('.ov-more'), time = row.querySelector('.ov-time')
      return {
        height: row.offsetHeight,
        time: time.innerText && getComputedStyle(time).visibility,
        actions: getComputedStyle(more).opacity,
        gap: more.getBoundingClientRect().left - status.getBoundingClientRect().right,
        width: status.clientWidth,
        visible: more.getBoundingClientRect().right <= row.getBoundingClientRect().right,
      }
    }, task)
    assert.equal(state.time, 'visible', how + ' keeps the time')
    assert.equal(state.actions, '1', how + ' shows actions')
    assert.ok(state.gap >= -0.5 && state.width > 40 && state.visible, how + ' keeps actions beside status')
    assert.equal(state.height, height, how + ' keeps the row steady')
  }
  const move = (x, y) => p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y })
  for (const [width, scale] of [[760, 1], [420, 1], [760, 1.5], [1440, 1]]) {
    await p.size(width, 900)
    await move(1, 1)
    await p.run(n => { document.activeElement.blur(); document.documentElement.style.fontSize = n + 'px' }, scale)
    await wait(300)
    await p.run(s => document.querySelector(s).scrollIntoView({ block: 'center', behavior: 'instant' }), task)
    const rect = await p.run(s => document.querySelector(s).parentElement.getBoundingClientRect().toJSON(), task)
    await move(rect.x + 55, rect.y + rect.height / 2)
    await until(p, 'document.querySelector(".ov-run:hover")', 'pointer on task')
    await wait(180)
    await check('Pointer', Math.round(rect.height))
    await move(1, 1)
    await p.run(s => document.querySelector(s).focus(), task)
    await p.key('Tab')
    await p.key('Tab', { shift: true })
    await until(p, 'document.activeElement.matches(".ov-run .ov-n:focus-visible")', 'keyboard on task')
    await wait(180)
    await check('Keyboard', Math.round(rect.height))
    console.log('ok', width, scale)
  }
  assert.deepEqual(p.errors, [])
})
