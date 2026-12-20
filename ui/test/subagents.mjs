// The subagents of a task, with the recording: only keys and clicks, and how fast fifty that all report are drawn. One part: node test/subagents.mjs speed
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2]
await withEdge(async (p) => {
  const send = (type, x, y, o) => p.cdp('Input.dispatchMouseEvent', { type, x, y, ...o })
  const there = (s, what = s) => until(p, `document.querySelector(${JSON.stringify(s)})`, what), not = (s) => until(p, `!document.querySelector(${JSON.stringify(s)})`, `no ${s}`)
  const click = async (s, t = '', { right, times = 1 } = {}) => {
    const at = `[...document.querySelectorAll(${JSON.stringify(s)})].find((e) => e.checkVisibility() && (e.innerText || e.title || e.ariaLabel || '').trim().startsWith(${JSON.stringify(t)}))`
    await until(p, at, `${s} ${t}`)
    const [x, y] = await p.run(`(() => { const e = ${at}; e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.left + Math.min(r.width / 2, 60), r.top + r.height / 2] })()`), button = right ? 'right' : 'left'
    await send('mouseMoved', x, y, { button: 'none' })
    for (let k = 1; k <= times; k++) { await send('mousePressed', x, y, { button, clickCount: k }); await send('mouseReleased', x, y, { button, clickCount: k }) }
    await wait(80)
  }
  const away = () => send('mouseMoved', 500, 300, { button: 'none' })
  const n = (s) => p.run((s) => document.querySelectorAll(s).length, s), text = (s) => p.run((s) => document.querySelector(s)?.innerText ?? '', s)
  const sees = (t, s = 'body') => until(p, `(document.querySelector(${JSON.stringify(s)})?.innerText ?? '').includes(${JSON.stringify(t)})`, `${t} in ${s}`)
  const open = async (q, title = 'Dark mode', w = 1440, h = 900) => { await p.size(w, h); await p.open(q); await p.run(() => { window.asked = []; window.heard = (r) => window.asked.push(r) }); await until(p, `document.querySelector('.nav.task, .show-side') || document.querySelector('.side > .nav')`, 'the window'); await wait(150); if (!(await n('.nav.task'))) await (await n('.show-side') ? click('.show-side') : click('.side > .nav', 'New task')); await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), title); await there('.subs-l .line') }
  // Rows use content-visibility:auto. Their nodes can arrive before Edge paints their names.
  const names = async () => {
    await until(p, () => [...document.querySelectorAll('.sa-n')].every(e => e.innerText.trim()), 'subagent names painted')
    return p.run(() => [...document.querySelectorAll('.sa-n')].map((e) => e.innerText))
  }
  const at = () => p.run(() => document.activeElement?.querySelector('.sa-n')?.innerText)
  // One that fails doesn't hide the others.
  const failed = []
  const part = async (name, f) => { if (only && only !== name) return; try { await f() } catch (e) { if (process.env.SHOT) writeFileSync(process.env.SHOT.replace('.png', `-${name.replaceAll(' ', '-')}.png`), await p.shot()); failed.push(name); p.errors.length = 0; return console.error(`not ok  ${name}\n${e.stack}`) } assert.deepEqual(p.errors.splice(0), [], name); console.log(`ok  ${name}`) }

  await part('orbit', async () => {
    const variants = (s) => p.run((s) => [...document.querySelectorAll(s + ' .orbit-planet')].map((e) => [e.dataset.planet, e.dataset.variant]), s)
    await p.media({ 'prefers-color-scheme': 'dark', 'prefers-reduced-motion': 'no-preference' })
    try {
      await open('?full&still&subagents')
      await click('.subs-l .line'); await there('.sa-h[data-sa="week"]')
      const planets = await variants('.sa-h')
      assert.equal(planets.length, await n('.sa-h'), 'one planet for each visible helper')
      assert.equal(await n('.side .orbit-planet, .sa-all [aria-label="Needs you"]'), 0)
      await there('.sa-h [data-planet="week"][data-state="working"]')
      await there('.sa-h [data-planet="shots"][data-state="failed"]')
      const week = `document.querySelector('.sa-h [data-planet="week"]')`
      const moving = `${week}.getAnimations({ subtree: true }).some((a) => a.playState === 'running' && a.effect.getTiming().iterations === Infinity)`
      await until(p, moving, 'visible working planet moves')
      await p.run(`${week}.style.translate = '-200vw'`)
      await until(p, `!${moving}`, 'offscreen planet rests')
      await p.run(`${week}.style.removeProperty('translate')`)
      await until(p, moving, 'working planet resumes')
      await click('.sa-g', 'Finished'); await there('.sa-h [data-planet="month"][data-state="done"]')
      const byId = new Map(await variants('.sa-h'))
      assert.equal(byId.size, 10)
      assert.equal(new Set(byId.values()).size, 10, 'ten distinct planets')
      for (const [id, variant] of planets) assert.equal(byId.get(id), variant, 'expanding a group keeps its planets')
      const same = async (s) => {
        await there(s + ' .orbit-planet')
        for (const [id, variant] of await variants(s)) {
          assert.ok(byId.has(id) && variant, 'the helper in ' + s + ' also appears in the list')
          assert.equal(variant, byId.get(id), 'stable planet in ' + s)
        }
      }
      await same('.subs-l'); await same('.work .line')
      await click('.sa-h', 'Week view'); await click('.sa-o .b', 'Open its chat'); await same('.sv-h')
      await click('.sv-h .b', 'Back'); await click('.side > .nav', 'Overview'); await same('.ov-s')
      await p.media({ 'prefers-color-scheme': 'light', 'prefers-reduced-motion': 'reduce' })
      await open('?full&still&subagents&subask')
      await click('.subs-l .line'); await there('.sa-h [data-planet="week"][data-state="needs"]')
      assert.equal(await p.run(() => document.querySelector('.sa-h').closest('section').ariaLabel), 'Needs you')
      assert.equal(await n('.sa-h[data-sa="week"]'), 1)
      assert.equal(await text('.sa-sum'), 'Needs you: 1, 4 working, 1 failed')
      assert.equal(await text('.subs-l b'), '5 subagents active', 'the total includes the helper waiting for an answer')
      assert.ok(await p.run(() => { const s = document.querySelector('.sa-sum'); return s.scrollWidth <= s.clientWidth }), 'all status counts fit the panel heading')
      assert.equal(await p.run(() => [...document.querySelectorAll('.sa-h .orbit-planet')].some((e) => e.getAnimations({ subtree: true }).some((a) => a.playState === 'running' && a.effect.getTiming().iterations === Infinity))), false, 'no looping motion with reduced motion')
    } finally { await p.media({}) }
  })

  await part('orbit-motion', async () => {
    // A real scroll, including a different helper coming into view while the tab is hidden.
    // Mock only document.hidden. Freezing the whole browser would mask a running animation.
    const hide = hidden => p.run(hidden => {
      if (hidden) Object.defineProperty(document, 'hidden', { configurable: true, value: true })
      else delete document.hidden
      document.dispatchEvent(new Event('visibilitychange'))
    }, hidden)
    const loops = () => p.run(() => [...document.querySelectorAll('.sa-h .orbit-planet')].flatMap(el =>
      el.getAnimations({ subtree: true }).filter(a => a.playState === 'running' && a.effect.getTiming().iterations === Infinity).map(a => a.animationName)))
    const mode = value => p.run(v => {
      if (v) document.documentElement.dataset.motion = v
      else delete document.documentElement.dataset.motion
    }, value)
    const first = '.sa-h [data-state=working]'
    const flying = `document.querySelector('${first}')?.getAnimations({ subtree: true }).some(a => a.animationName === 'orbit-flight' && a.playState === 'running')`
    await p.media({ 'prefers-reduced-motion': 'no-preference' })
    try {
      await open('?full&fifty&still', 'Split')
      await click('.subs-l .line')
      await until(p, flying, 'first moon moves')
      await hide(true)
      assert.deepEqual(await loops(), [], 'hidden tab pauses moving planets')
      await p.run(() => document.querySelector('.sa-all .sheet-b').scrollTo({ top: 100000, behavior: 'instant' }))
      await p.run(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true)))))
      assert.deepEqual(await loops(), [], 'scrolling a hidden list starts no animations')
      await hide(false)
      await until(p, `!${flying} && [...document.querySelectorAll('${first}')].at(-1)?.hasAttribute('data-moving')`, 'only the newly visible helpers resume')
      assert.ok((await loops()).includes('orbit-flight'))
      await p.media({ 'prefers-reduced-motion': 'reduce' })
      assert.deepEqual(await loops(), [], 'Windows reduced motion stops active loops')
      await p.media({ 'prefers-reduced-motion': 'no-preference' })
      await open('?full&still&subagents&subask')
      await click('.subs-l .line')
      await until(p, `document.querySelector('.sa-h [data-state=needs]')?.getAnimations({ subtree: true }).some(a => a.animationName === 'orbit-pulse' && a.playState === 'running')`, 'visible question pulses')
      await hide(true)
      assert.deepEqual(await loops(), [], 'a hidden question rests')
      await hide(false)
      await until(p, flying, 'working helper resumes')
      await mode('off')
      assert.deepEqual(await loops(), [], 'Motion Off stops loops')
      await mode('less')
      assert.deepEqual([...new Set(await loops())], [], 'Motion Less keeps soft fades only')
      await mode(null)
      await until(p, flying, 'switching back to Full resumes motion')
    } finally { await hide(false); await mode(null); await p.media({}) }
  })

  await part('line', async () => {
    await open('?full&still&subagents')
    await sees('5 subagents working', '.subs-l'); assert.equal(await text('.nav.task.on .subs-c'), '5'); assert.equal(await n('.busy:not(:empty)'), 0, 'the line says it, not a second one')
    // It stays where it is while you scroll, and a second fast click doesn't undo the first by accident.
    await click('.subs-l .line'); await there('.sa-all'); await click('.subs-l .line'); await not('.sa-all')
    await click('.side > .nav', 'Overview'); await sees('5 subagents', '.ov')
  })

  await part('list', async () => {
    await open('?full&still&subagents'); await click('.subs-l .line'); await there('.sa')
    assert.deepEqual((await names()).slice(0, 2), ['Week view', 'Print and small screens'], 'the ones that work come first, in the order they began')
    const all = await names(); assert.equal(all.indexOf('Colours in the emails'), all.indexOf('Find other places with fixed colours') + 1, 'one of its own stands under it')
    assert.ok(all.includes('Pictures for the guide'), 'a failed one is in view'); assert.ok(!all.includes('Month view'), 'finished ones are folded')
    await sees('5 of 10 working, 1 failed', '.sa-sum'); await click('.sa-g', 'Finished'); await there('.sa-h[data-sa=month]'); assert.ok((await names()).includes('Month view')); await click('.sa-g', 'Finished'); await not('.sa-h[data-sa=month]')
    await click('.sa-h', 'Week view'); await sees('What Claude asked it', '.sa-o'); await sees('Writing', '.sa.open'); await click('.sa-asked .more', 'Show all'); await sees('which colours you chose', '.sa-asked')
    await click('.sa-h', 'Pictures'); await sees('isn’t installed here', '.sa-o'); assert.equal(await n('.sa.open'), 1)
    // Nothing is invented: no percentage, and no part of a total of steps or files.
    assert.ok(!/%|\d+ of \d+ (step|file)/.test(await text('.sa-all')))
  })

  await part('parent cycle', async () => {
    await open('?full&still&subagents&helpercycle')
    await click('.subs-l .line'); await there('.sa-h[data-sa="other-mail"]')
    const ids = await p.run(() => [...document.querySelectorAll('.sa-h')].map(e => e.dataset.sa))
    for (const id of ['week', 'print']) assert.equal(ids.filter(i => i === id).length, 1, id + ' is still visible once')
    assert.equal(ids.indexOf('other-mail'), ids.indexOf('other') + 1, 'ordinary children stay nested')
    await click('.sa-g', 'Finished'); await there('.sa-h[data-sa="month"]')
    assert.equal(await n('.sa-h'), 10)
  })

  await part('keys', async () => {
    await open('?full&still&subagents'); await click('.subs-l .line'); await until(p, `document.activeElement?.dataset.sa === 'week'`, 'the first one has the keys')
    await p.key('ArrowDown'); assert.equal(await at(), 'Print and small screens'); await p.key('End'); assert.equal(await at(), 'Pictures for the guide'); await p.key('Home'); assert.equal(await at(), 'Week view')
    await p.key('ArrowRight'); await there('.sa.open .sa-o'); await p.key('ArrowLeft'); await not('.sa-o'); await p.key('Enter'); await there('.sa-o')
    await p.key('p'); await until(p, `document.activeElement?.tagName === 'INPUT'`, 'typing looks for one'); await p.type('emails'); await until(p, `document.querySelectorAll('.sa').length < 3`, 'fewer'); await p.key('Escape'); await until(p, `document.querySelectorAll('.sa').length > 4`, 'all again')
    await p.key('Escape'); await not('.sa-all')
  })

  await part('its chat', async () => {
    await open('?full&still&subagents'); await click('.subs-l .line'); await click('.sa-h', 'Week view'); await click('.sa-o .b', 'Open its chat')
    await there('.sv-h'); await sees('Give the week view the colours', '[data-chat]'); assert.equal(await n('.box textarea'), 0, 'you can’t write in it'); assert.equal(await n('[data-chat] [aria-label="Edit, undo what came after"]'), 0)
    assert.ok(!(await text('[data-chat]')).includes('Give the calendar a dark mode'), 'only its own work')
    await p.key('f', { ctrl: true }); await there('.finder input'); await p.type('darker'); await sees('1 of 1', '.finder'); await p.key('Escape')
    await click('.sa-g', 'Finished'); await click('.sa-h', 'Month view'); await sees('Month view', '.sv-h'); assert.equal(await n('.sa.on'), 1, 'the list says whose chat it is'); assert.equal(await n('.sa-o'), 0)
    await click('.sv-h .b', 'Back'); await not('.sv-h'); await sees('Give the calendar a dark mode', '[data-chat]'); await there('.box textarea')
    // From its line in the chat too.
    await click('.sa-all .sheet-h .b'); await click('.work .line', 'Check that all'); await until(p, `document.querySelector('.sa.open')?.innerText.startsWith('Check that all')`, 'that one is open')
  })

  await part('stop', async () => {
    await open('?full&still&subagents'); await click('.subs-l .line'); await click('.sa-h', 'Find other'); await click('.sa-o .b', 'Stop this one', { times: 2 })
    await sees('3 subagents working', '.subs-l'); assert.deepEqual(await p.run(() => window.asked.filter((r) => r.cmd === 'subagent.stop').map((r) => r.args.helper)), ['other'], 'asked once')
    await away(); await click('.sa-h', 'Check that all', { right: true }); await click('.menu .mi', 'Stop this one'); await sees('2 subagents working', '.subs-l')
    await open('?full&still&subagents&nostop'); await click('.subs-l .line'); await click('.sa-h', 'Week'); await there('.sa-o'); assert.ok(!(await text('.sa-all')).includes('Stop')); assert.equal(await n('.sa-x'), 0)
  })

  await part('question', async () => {
    await open('?full&still&subagents&subask'); await sees('Asked by the subagent', '.card'); await sees('Week view', '.asked-by'); assert.ok(await p.run(() => document.querySelector('.card').offsetHeight < 260), 'the card is as high as its words'); await click('.asked-by button'); await until(p, `document.querySelector('.sa.open.asks')`, 'it is open'); await sees('Waits for your answer', '.sa.asks')
    await click('.sa-o .b', 'Open its chat'); await sees('It waits for your answer', '.sv-f'); await click('.sv-f .b', 'Answer'); await there('.card'); await wait(700); await click('.card .answer, .card .acts .b', 'Crossed'); await until(p, `!document.querySelector('.asked-by')`, 'answered')
  })

  await part('other states', async () => {
    await open('?full&still&subagents&background'); await sees('5 subagents working', '.subs-l'); assert.equal(await n('.busy:not(:empty)'), 0, 'the agent isn’t thinking')
    await open('?full&still&subagents&subsfail'); await click('.subs-l .line'); await sees('couldn’t be read', '.sa-all'); await click('.sa-all .b', 'Try again'); await sees('couldn’t be read', '.sa-all')
    // In a small window it lies over the chat.
    await open('?full&still&subagents', 'Dark mode', 480, 700); await click('.subs-l .line'); await there('.panel.over .sa-all'); await p.key('Escape'); await not('.sa-all')
  })

  await part('speed', async () => {
    // Fifty that all report ten times a second: a thousand events, with the list open. The chat has to stay smooth.
    const measure = () => p.run(async () => { const all = []; let last = performance.now(); const end = last + 5000; while (last < end) { const t = await new Promise(requestAnimationFrame); all.push(t - last); last = t } all.sort((a, b) => a - b); return { frames: all.length, middle: all[all.length >> 1], slow: all[Math.floor(all.length * 0.95)], worst: all.at(-1) } })
    const told = async (what) => { const m = await measure(); console.log(`    ${what}: ${m.frames} frames in 5 s, middle ${m.middle.toFixed(1)} ms, 95% under ${m.slow.toFixed(1)} ms, worst ${m.worst.toFixed(0)} ms`); return m }
    await open('?full&fifty&flood', 'Split'); await wait(2500); const a = await told('list closed')
    await click('.subs-l .line'); await wait(500); const b = await told('list open'); await click('.sa-h'); await click('.sa-o .b', 'Open its chat'); await wait(300); const c = await told('one chat open')
    for (const m of [a, b, c]) assert.ok(m.slow < 50, `too slow: ${JSON.stringify(m)}`)
  })
  assert.deepEqual(failed, [])
})
