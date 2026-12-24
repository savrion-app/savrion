// Search (Ctrl K) finds tasks with their times, files, settings and commands, and opens one beside with Ctrl Enter.
// The sidebar stays short with 5,000 tasks: Older per project, a calm Overview count, a fade at the edge, narrower at 900.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  const J = JSON.stringify
  const there = (s, what = s) => until(p, `!!document.querySelector(${J(s)})`, what)
  const task = async (title) => { await p.run(`document.querySelector('.nav.task[title^=${J(title)}]').click()`); await until(p, `document.querySelector('.title-l h1')?.innerText.startsWith(${J(title)})`, title) }
  const search = async () => { await p.key('k', { ctrl: true }); await until(p, () => document.activeElement?.matches('.find-h input'), 'search') }
  const groups = () => p.run(() => [...document.querySelectorAll('.find-l [role=group]')].map((g) => g.getAttribute('aria-label')))
  const on = () => p.run(() => document.querySelector('.hit.on')?.innerText.replace(/\s+/g, ' ').trim())
  const clear = () => p.run(() => { const i = document.querySelector('.find-h input'); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, ''); i.dispatchEvent(new Event('input', { bubbles: true })) })

  await p.size(1440, 900); await p.media({ 'prefers-color-scheme': 'dark' })
  await p.open('?full&still')
  await there('.side .nav.task')
  await task('Keys for old'); await task('Where do we round')
  await search()
  assert.equal(await p.run(() => document.querySelector('.find-h input').placeholder), 'Find a task, file, chat, command or setting')
  assert.deepEqual((await groups()).slice(0, 2), ['Last opened', 'From here'])
  assert.match(await on(), /^Keys for old orders .* \d{1,2}:\d\d( ?[AP]M)?$/, 'last opened has its time, as this computer writes the time')
  // The whole app steps back, not only the sidebar.
  assert.ok(await p.run(() => /0\.7/.test(getComputedStyle(document.querySelector('.scrim:has(.find)')).backgroundColor)))
  // Keys walk over the rows, and Ctrl Enter puts a task beside the open chat.
  await p.key('ArrowDown'); assert.doesNotMatch(await on(), /^Keys for old/); await p.key('ArrowUp'); assert.match(await on(), /^Keys for old/)
  assert.match(await p.run(() => document.querySelector('.find-f').innerText), /Open beside\s*Ctrl Enter/)
  await p.key('Enter', { ctrl: true })
  await until(p, () => !document.querySelector('.find-h') && document.querySelectorAll('.cols [data-chat]').length === 2, 'two chats side by side')

  // A setting, by one of its words.
  await search(); await p.type('theme')
  await until(p, () => [...document.querySelectorAll('.find-l [role=group]')].some((g) => g.getAttribute('aria-label') === 'Settings'), 'settings group')
  assert.ok(await p.run(() => [...document.querySelectorAll('[aria-label=Settings] .hit')].some((h) => /^Theme\s+Settings, Appearance/.test(h.innerText.trim()))))
  // A file that only has the letters of it somewhere comes after the setting itself.
  await wait(300)
  assert.ok(await p.run(() => { const g = [...document.querySelectorAll('.find-l [role=group]')].map((x) => x.getAttribute('aria-label')); return !g.includes('Files') || g.indexOf('Files') > g.indexOf('Settings') }), 'Theme before a file that only has its letters')
  // Nothing found: one clear way on.
  await clear(); await p.type('zzqqx'); await there('.find-n', 'nothing found'); assert.match(await on(), /Start a task with/)
  await p.key('Escape'); await until(p, () => !document.querySelector('.find-h'), 'closed')

  // Files of the open task, opened in its panel.
  await p.open('?full&still'); await there('.side .nav.task'); await task('Fix double')
  await search(); await p.type('retry')
  await until(p, () => document.querySelector('[aria-label=Files] .hit'), 'files')
  assert.ok((await groups()).indexOf('Files') < (await groups()).indexOf('In chats'), 'files before what was said')
  await p.run(() => document.querySelector('[aria-label=Files] .hit').click())
  await until(p, () => !document.querySelector('.find-h') && document.querySelector('[data-part=panel]')?.getAttribute('aria-label') === 'Files', 'file shown in the panel')

  // A chat that waits shows its question under its name. A real click on that line opens the chat, and only its buttons answer.
  const waiting = async (title) => { await p.open('?full&still'); await there('.side .nav.task'); await task('Where do we round'); await search(); await p.type(title); await until(p, `document.querySelector('.hit.on .hit-t')?.title.startsWith(${J(title)}) && document.querySelector('.hit.on .hit-q')`, `the question of ${title}`) }
  const press = async (point, what) => {
    const [x, y, hit] = await p.run(point); assert.equal(hit, what)
    for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', clickCount: type === 'mouseMoved' ? 0 : 1 })
  }
  const spot = (js) => `(() => { const q = document.querySelector('.hit.on .hit-q'), [x, y] = (${js})(q); const e = document.elementFromPoint(x, y); return [x, y, e.closest('button') ? 'button' : q.contains(e) ? 'line' : 'outside'] })()`
  const middle = (s) => spot(`(q) => { const r = document.createRange(); r.selectNodeContents(q.querySelector(${J(s)})); const b = r.getClientRects()[0]; return [b.left + b.width / 2, b.top + b.height / 2] }`)
  const opens = async (title) => { await until(p, `!document.querySelector('.find-h') && document.querySelector('.title-l h1')?.innerText.startsWith(${J(title)})`, `${title} opens`, 5000) }
  await waiting('Change the rules'); assert.match(await p.run(() => document.querySelector('.hit.on .hit-q').innerText), /Open it to see all of it and answer/)
  await press(middle('small'), 'line'); await opens('Change the rules')
  await waiting('Change the rules'); await press(middle('span'), 'line'); await opens('Change the rules')
  // Next to the buttons, and then on one: that answers, and you stay where you were.
  await waiting('Try the migration'); await until(p, () => document.querySelectorAll('.hit.on .hit-q button').length > 1, 'its answers')
  await press(spot(`(q) => { const [a, b] = [...q.querySelectorAll('button')].map((x) => x.getBoundingClientRect()); return [(a.right + b.left) / 2, a.top + a.height / 2] }`), 'line'); await opens('Try the migration')
  await waiting('Try the migration'); await until(p, () => document.querySelectorAll('.hit.on .hit-q button').length > 1, 'its answers')
  // An answer that only just appeared doesn't listen for 0.6 seconds (nav.tsx).
  await wait(800); assert.ok(await p.run(() => !!document.querySelector('.nav.task[title^="Try the migration"] [data-s=ask]')), 'it asks'); await press(spot(`(q) => { const b = q.querySelector('button').getBoundingClientRect(); return [b.left + b.width / 2, b.top + b.height / 2] }`), 'button')
  await until(p, () => !document.querySelector('.find-h') && !document.querySelector('.nav.task[title^="Try the migration"] [data-s=ask]'), 'answered'); assert.match(await p.run(() => document.querySelector('.title-l h1').innerText), /^Where do we round/, 'an answer opens nothing')
  // The keyboard as before.
  await waiting('Change the rules'); await p.key('Enter'); await opens('Change the rules')

  // 5,000 tasks.
  await p.open('?full&tasks&still'); await there('.side .nav.older', 'Older')
  assert.equal(await p.run(() => document.querySelector('.ov-count').innerText), '99+')
  assert.match(await p.run(() => document.querySelector('.ov-count').getAttribute('aria-label')), /^[\d,]{4,} need you$/)
  const before = await p.run(() => { const all = [...document.querySelectorAll('.side-l [data-line]')], i = all.findIndex((l) => l.dataset.line === 'older'); return all.slice(1, i).filter((l) => l.dataset.line === 'task').length })
  assert.ok(before >= 6 && before < 14, `a short list before Older, so that the next projects show too, not ${before}`)
  assert.ok(await p.run(() => document.querySelector('.side-l').classList.contains('more')), 'the list fades into the footer')
  await p.run(() => document.querySelector('.nav.older').focus()); await p.key('ArrowRight')
  await there('.nav.older[aria-expanded=true]', 'Older opened by key'); await p.key('ArrowLeft'); await there('.nav.older[aria-expanded=false]', 'and closed')
  // Opened with a click at the bottom edge, its first tasks glide into view, and Older stays on screen.
  await p.run(() => { const l = document.querySelector('.side-l'), o = document.querySelector('.nav.older'); l.scrollTop = o.offsetTop - l.clientHeight + 20; o.click() })
  await until(p, () => { const l = document.querySelector('.side-l').getBoundingClientRect(), o = document.querySelector('.nav.older').getBoundingClientRect(), all = [...document.querySelectorAll('.side-l [data-line]')], i = all.findIndex((x) => x.dataset.line === 'older'), next = all[i + 3]?.getBoundingClientRect(); return o.top >= l.top && next && next.bottom <= l.bottom - 30 }, 'older tasks in view')
  await p.run(() => document.querySelector('.nav.older').click()); await there('.nav.older[aria-expanded=false]', 'closed again')
  // Scrolling through all of them stays quick: only what is in view is drawn.
  assert.ok(await p.run(() => document.querySelectorAll('.side-l .nav.task').length < 80))
  // A busy computer can take a moment to lay out the new size.
  await p.size(900, 820)
  await until(p, () => document.querySelector('aside.side').getBoundingClientRect().width <= 250, 'narrower at 900')
  assert.deepEqual(p.errors, [])
})
