// Everything works with the keyboard alone, in dark and in light: Tab reaches every part in order and each stop shows
// the violet focus ring and has a name; menus and dialogs take the focus, move with the arrows, close with Esc and give
// the focus back; the task list moves with the arrows; buttons with only an icon have a name and a tooltip; news is read
// out politely; with reduced motion nothing slides.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const inPage = () => {
  const name = (e) => (e.getAttribute('aria-label') || (e.getAttribute('aria-labelledby') ?? '').split(' ').map((id) => document.getElementById(id)?.innerText ?? '').join(' ') || e.innerText || e.value || e.title || e.placeholder || '').trim()
  window.stop = () => {
    const e = document.activeElement, s = getComputedStyle(e), r = e.getBoundingClientRect()
    const ring = (s.outlineStyle !== 'none' && parseFloat(s.outlineWidth) > 0 && s.outlineColor !== 'rgba(0, 0, 0, 0)') || s.boxShadow !== 'none'
      // A field shows its caret; some parts mark the focus with a ground, a line or a ring of their own pseudo element.
      || e.matches('textarea, input:not([type=checkbox], [type=radio], [type=range]), [contenteditable]')
      || ['::before', '::after'].some((x) => { const p = getComputedStyle(e, x); return p.outlineStyle !== 'none' || p.boxShadow !== 'none' })
    return { tag: e.tagName, cls: String(e.className).slice(0, 50), name: name(e).slice(0, 60), ring, seen: r.width > 0 && r.height > 0, inside: r.bottom > 0 && r.top < innerHeight + 2, body: e === document.body }
  }
}

await withEdge(async (p) => {
  for (const theme of ['dark', 'light']) {
    await p.size(1440, 900)
    await p.media({ 'prefers-color-scheme': theme, 'prefers-reduced-motion': 'reduce' })
    await p.open('?full&still')
    await until(p, () => document.querySelector('.side-b .nav'), 'sidebar')
    await p.run(inPage)
    assert.equal(await p.run('getComputedStyle(document.documentElement).colorScheme'), theme, 'theme ' + theme)

    // Tab from the top: every stop has a name and a visible ring, and the order goes from the sidebar to the work.
    await p.run(() => { document.activeElement?.blur(); window.getSelection()?.removeAllRanges() })
    const stops = []
    for (let i = 0; i < 45; i++) { await p.key('Tab'); stops.push(await p.run('stop()')) }
    const bad = stops.filter((s) => !s.body && (!s.name || !s.ring || !s.seen))
    assert.deepEqual(bad, [], `${theme}: Tab stops without a name or a ring`)
    assert.ok(stops.some((s) => s.cls.includes('nav')) && stops.some((s) => s.tag === 'TEXTAREA'), `${theme}: Tab reaches the sidebar and the message box`)
    assert.ok(stops.findIndex((s) => s.cls.includes('nav')) < stops.findIndex((s) => s.tag === 'TEXTAREA'), `${theme}: sidebar comes before the message box`)
    // Shift Tab walks back the same way.
    const back = []
    for (let i = 0; i < 5; i++) { await p.key('Tab', { shift: true }); back.push(await p.run('stop().name')) }
    assert.deepEqual(back, stops.slice(-6, -1).reverse().map((s) => s.name), `${theme}: Shift Tab goes back the same way`)

    // The ring only comes from the keyboard: a click shows none.
    await p.run(() => { const b = document.querySelector('.side > .nav'); const r = b.getBoundingClientRect(); window.at = [r.left + r.width / 2, r.top + r.height / 2] })
    const [x, y] = await p.run('at')
    for (const type of ['mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 })
    await wait(100)
    assert.equal(await p.run(() => document.activeElement.matches('.side > .nav:focus-visible')), false, `${theme}: a click shows no focus ring`)

    // A menu by keyboard: focus goes in, arrows move, Esc closes and gives the focus back.
    await p.run(() => document.querySelector('.side-more').focus())
    await p.key('Enter')
    await until(p, () => document.querySelector('[role=menu]')?.contains(document.activeElement), 'menu takes the focus')
    const first = await p.run('document.activeElement.innerText')
    await p.key('ArrowDown')
    assert.notEqual(await p.run('document.activeElement.innerText'), first, `${theme}: ArrowDown moves in the menu`)
    await p.key('ArrowUp')
    assert.equal(await p.run('document.activeElement.innerText'), first, `${theme}: ArrowUp moves back`)
    await p.key('Tab')
    assert.ok(await p.run(() => !!document.querySelector('[role=menu]')?.contains(document.activeElement)), `${theme}: Tab stays in the menu`)
    await p.key('Escape')
    await until(p, () => !document.querySelector('[role=menu]') && document.activeElement?.matches('.side-more'), 'Esc gives the focus back')
    assert.ok(await p.run(() => document.activeElement.matches(':focus-visible')), `${theme}: the focus came back with its ring`)

    // The search dialog: takes the focus, Tab stays inside, Esc closes and gives the focus back.
    await p.run(() => document.querySelector('.side-more').focus())
    await p.key('k', { ctrl: true })
    await until(p, () => document.querySelector('[role=dialog]')?.contains(document.activeElement), 'search takes the focus')
    for (let i = 0; i < 12; i++) { await p.key('Tab'); assert.ok(await p.run(() => !!document.querySelector('[role=dialog]')?.contains(document.activeElement)), `${theme}: Tab stays in the dialog`) }
    await p.key('Escape')
    await until(p, () => !document.querySelector('[role=dialog]') && document.activeElement?.matches('.side-more'), 'search closed, focus back')

    // The task list: arrows move between tasks, Enter opens one.
    await p.run(() => document.querySelector('.side-l .nav.task[tabindex="0"], .side-l [data-key][tabindex="0"]').focus())
    const was = await p.run('document.activeElement.dataset.key')
    await p.key('ArrowDown')
    const now = await p.run('document.activeElement.dataset.key')
    assert.ok(now && now !== was, `${theme}: ArrowDown moves in the task list`)
    await p.key('ArrowUp')
    assert.equal(await p.run('document.activeElement.dataset.key'), was, `${theme}: ArrowUp moves back`)
    assert.equal(await p.run(() => document.querySelectorAll('.side-l [data-key][tabindex="0"]').length), 1, `${theme}: one Tab stop in the task list`)

    // Buttons with only an icon have a name and a tooltip. Not the window's own buttons: Windows shows the snap layouts there.
    const nameless = await p.run(() => [...document.querySelectorAll('button:not(.win)')].filter((b) => b.offsetParent && !b.innerText.trim() && !(b.getAttribute('aria-label') && (b.title || b.closest('[title]') || b.getAttribute('aria-describedby') || b.matches('[role=tab], [role=switch], [role=radio], [role=menuitemradio]')))).map((b) => b.outerHTML.slice(0, 140)))
    assert.deepEqual(nameless, [], `${theme}: icon buttons without a name or tooltip`)

    // News is read out politely, in one place.
    assert.equal(await p.run(() => document.querySelectorAll('.hidden[aria-live=polite]').length), 1, `${theme}: one polite live region`)

    // Reduced motion: opening a menu doesn't slide.
    await p.run(() => document.querySelector('.side-more').focus())
    await p.key('Enter')
    await until(p, () => document.querySelector('[role=menu]'), 'menu')
    assert.deepEqual(await p.run(() => document.getAnimations().filter((a) => a.playState === 'running' && !['spin', 'pulse'].includes(a.animationName) && a.effect?.getTiming().duration > 1).map((a) => a.animationName ?? a.transitionProperty)), [], `${theme}: with reduced motion nothing slides`)
    await p.key('Escape')
    if (p.errors.length) throw new Error(p.errors.join('\n'))
  }

  // The row of a plan stands there before its ring. When the ring comes, the keyboard stays on that row, and the list of tasks doesn't take it.
  await p.media({ 'prefers-reduced-motion': 'reduce' }); p.slow(/side-usage/); await p.open('?full&still')
  // Something of a task changes, so the list is drawn again.
  const news = (more) => p.run((more) => window.news((w) => [{ is: 'task', task: { ...structuredClone(w.tasks.find((t) => t.id === document.querySelectorAll('.side-l .nav.task')[1].dataset.key)), ...more } }]), more)
  const inList = async () => { await p.run(() => document.querySelector('.side-l [data-key][tabindex="0"]').focus()); const on = () => p.run(() => document.activeElement === document.querySelectorAll('.side-l .nav.task')[1]); for (let i = 0; i < 20 && !(await on()); i++) await p.key('ArrowDown'); assert.ok(await on(), 'the keyboard stands on the second task') }
  const renamed = async () => { await news({ title: 'Another name' }); await until(p, () => document.querySelectorAll('.side-l .nav.task')[1].innerText.includes('Another name'), 'the news in the list') }
  await until(p, () => document.querySelectorAll('.nav.use').length === 2, 'the rows of the plans'); assert.equal(await p.run(() => document.querySelectorAll('.nav.use .gauge').length), 0, 'the rings are not there yet')
  await inList(); await p.run(() => document.querySelectorAll('.nav.use')[1].focus())
  p.slow(); await until(p, () => document.querySelectorAll('.nav.use .gauge').length === 2, 'the rings'); await renamed()
  assert.deepEqual(await p.run(() => { const e = document.activeElement; return [[...document.querySelectorAll('.nav.use')].indexOf(e), e.matches(':focus-visible'), e.className] }), [1, true, await p.run(() => document.querySelectorAll('.nav.use')[1].className)], 'the keyboard stays on the row of the plan')
  // Focus that left the list, such as after the last Tab stop, isn't taken back when the list is drawn again. A row that is gone does give it to the list.
  await p.open('?full&still'); await until(p, () => document.querySelectorAll('.nav.use .gauge').length === 2, 'the rings')
  await inList(); await p.run(() => document.activeElement.blur()); await renamed()
  assert.equal(await p.run(() => document.activeElement === document.body), true, 'the list leaves the focus where it went')
  await inList(); await news({ deleted: new Date().toISOString() }); await until(p, () => document.activeElement?.matches('.side-l'), 'the list has the focus of the row that is gone')
  // The same, but the focus left the row first and nothing has it: the list was not drawn in between, and must not take it.
  await inList(); const id = await p.run(() => { const id = document.activeElement.dataset.key; document.querySelector('.box textarea').focus(); document.activeElement.blur(); return id }); await news({ deleted: new Date().toISOString() })
  await until(p, `!document.querySelector('.side-l [data-key="${id}"]')`, 'the row is gone'); assert.equal(await p.run(() => document.activeElement === document.body), true, 'the list takes no focus that had left it')

  // Agent news is read out: a task that becomes ready is said in the live region.
  await p.media({ 'prefers-reduced-motion': 'reduce' })
  await p.open('?empty&copies&speed=3')
  await until(p, () => document.body.innerText.includes('What do you want to work on?'), 'the start')
  await p.run(() => dropFolder('C:\\Projects\\tidepool')); await until(p, () => document.querySelector('.box-u')?.innerText.includes('tidepool'), 'the folder')
  await wait(150); await p.type('Fix the double charge'); await p.key('Enter')
  await until(p, () => /is ready|failed|asks/.test(document.querySelector('.hidden[aria-live=polite]')?.textContent ?? ''), 'a status change read out', 60_000)
  await wait(50)
})
console.log('keyboard: ok')
