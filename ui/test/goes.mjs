// What closes goes with motion, and is never in the way: menus, the / list, windows, words at the bottom, files in the box and
// lines of the sidebar fade out, take no click and no focus meanwhile, and are really gone after it. Off means at once.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify, shots = process.env.SHOTS, only = process.argv[2]
if (shots) mkdirSync(shots, { recursive: true })
await withEdge(async (p) => {
  /// Does `act` in the page and follows `.leaving`: how see-through it was in each frame, and what it let through.
  const goes = async (name, act, { off, none } = {}) => {
    const r = await p.run(`(async () => {
      const seen = [], from = performance.now(); let held = 0, focus = false, first = null, ms = 0, long = 0
      ;(${act})()
      while (performance.now() - from < (first ? ms + 300 : 1500)) {
        await new Promise((f) => requestAnimationFrame(f))
        const l = [...document.querySelectorAll('.leaving')].at(-1)
        if (l) { first ??= l.className; for (const a of l.getAnimations()) long = Math.max(long, a.effect.getTiming().duration); ms = performance.now() - from; seen.push(+Number(getComputedStyle(l).opacity).toFixed(2)); if (!l.inert || getComputedStyle(l).pointerEvents !== 'none') held++; if (l.contains(document.activeElement)) focus = true }
      }
      // A busy computer draws late. What stays for good is still there after this.
      for (let i = 0; i < 40 && document.querySelector('.leaving'); i++) await new Promise((f) => setTimeout(f, 50))
      return { first, long, seen, held, focus, ms: Math.round(ms), left: document.querySelectorAll('.leaving').length }
    })()`)
    assert.equal(r.left, 0, `${name}: nothing stays`)
    if (off || none) { assert.deepEqual(r.seen, [], `${name}: at once`); console.log(`ok  ${name}: at once`); return r }
    assert.ok(r.first, `${name}: it goes with motion`); assert.equal(r.held, 0, `${name}: takes no click`); assert.equal(r.focus, false, `${name}: has no focus`)
    assert.ok(r.long >= 150, `${name}: long enough to see, ${r.long} ms`)
    // A very busy computer draws only a few frames, and none of them halfway.
    assert.ok(r.seen.length < 5 || r.seen.some((o) => o > 0.01 && o < 0.99), `${name}: seen halfway, ${r.seen}`); 
    console.log(`ok  ${name}: ${r.first}, ${r.seen.length} frames, ${r.ms} ms`); return r
  }
  const there = (q) => until(p, `document.querySelector(${str(q)})`, q), esc = `() => (document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))`
  const open = async (q = '?full&still&motion') => { await p.size(1366, 820); await p.media({ 'prefers-reduced-motion': 'no-preference' }); await p.open(q); await there('.nav.task'); await until(p, `document.documentElement.dataset.parts !== undefined`, 'the parts'); await wait(1600) }
  const task = async (t) => { await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), t); await there('.dock .box textarea'); await wait(500) }
  const right = (t) => p.run((t) => { const b = [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)), r = b.getBoundingClientRect(); b.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.x + 40, clientY: r.y + 8 })) }, t)
  const shot = async (n) => { if (shots) writeFileSync(join(shots, `goes-${n}.png`), await p.shot()) }
  const part = async (name, f) => { if (only && !name.includes(only)) return; await f(); assert.deepEqual(p.errors.splice(0), [], name) }

  await part('project', async () => {
    // While an agent works (in this demo it never gets done) the sun glows without end. Another project under New task leaves that alone, and once broke off halfway there.
    // The motion comes last here, as on a slow disk: also then the sun glows, though nothing changes any more.
    p.slow(/motion-[^/]*[.]js$/); await p.size(1366, 820); await p.open('?full&still&motion'); await there('.nav.task'); for (let i = 0; i < 200 && !p.held(); i++) await wait(50); assert.ok(p.held(), 'the motion is held back'); await wait(500); p.slow()
    await p.key('n', { ctrl: true }); await there('.start .box textarea'); await until(p, `document.documentElement.hasAttribute('data-alive') && document.querySelector('.sky')?.getAnimations({ subtree: true }).length`, 'the sun glows')
    const plus = '.side-l h2 button[aria-label^="New task in"]', n = await p.run((q) => document.querySelectorAll(q).length, plus); assert.ok(n > 1, 'more than one project')
    for (let i = 0; i < n; i++) { await wait(300); await p.run((q, i) => document.querySelectorAll(q)[i].click(), plus, i); await p.settled() }
    assert.ok(await p.run(() => document.querySelector('.sky').getAnimations({ subtree: true }).some((a) => a.playState === 'running')), 'it still glows'); console.log('ok  another project while an agent works')
  })
  await part('menu', async () => {
    await open(); await right('Faster photo'); await there('.menu'); await wait(250); await goes('a menu, Esc', esc)
    // The next click lands under the menu that goes.
    await right('Faster photo'); await there('.menu'); await wait(250)
    assert.equal(await p.run(`(() => { const m = document.querySelector('.menu'), r = m.getBoundingClientRect(); (${esc})(); return new Promise((f) => setTimeout(() => f(document.querySelector('.leaving') !== null && !document.elementFromPoint(r.x + 30, r.y + 20)?.closest('.menu')), 40)) })()`), true, 'a click goes through it')
  })
  await part('list', async () => {
    await open(); await task('Where do we round'); await p.run(() => document.querySelector('.dock .box textarea').focus()); await p.type('/'); await there('.pmt'); await wait(300); await shot('list')
    await goes('the / list, Esc', esc); assert.equal(await p.run(() => document.activeElement.matches('.box textarea')), true, 'you go on writing')
    await p.run(() => { const t = document.querySelector('.dock .box textarea'); t.select(); document.execCommand('delete') }); await p.type('@'); await there('.pmt'); await wait(300)
    await goes('the @ list, by taking the sign away', `() => document.execCommand('delete')`)
  })
  await part('dialog', async () => {
    await open(); await p.run(`document.querySelector('.scrim') || document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true, cancelable: true }))`); await there('.scrim'); await wait(350); await goes('search, Esc', esc)
    // This one is drawn outside the page itself.
    await task('Where do we round'); await p.run(() => document.querySelector('.dock .box textarea').focus()); await p.type('See https://docs.example.com/guide'); await p.key('Enter'); await there('.bubble a[href]'); await wait(400)
    await p.run(() => document.querySelector('.bubble a[href]').click()); await there('.dialog.ask'); await wait(350); await goes('the question about a website, Esc', esc)
  })
  await part('above', async () => {
    // The menu on a web address, the bar on chosen words and the lines above the box.
    await open(); await task('Where do we round'); await p.run(() => document.querySelector('.dock .box textarea').focus()); await p.type('See https://docs.example.com/guide'); await p.key('Enter'); await there('.bubble a[href]'); await wait(400)
    await p.run(() => { const a = document.querySelector('.bubble a[href]'), r = a.getBoundingClientRect(); a.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.x + 9, clientY: r.y + 9 })) }); await there('[data-nested-dialog] .menu'); await wait(250); await goes('the menu on a link', esc)
    await p.run(() => { const e = document.querySelector('.md p'); getSelection().selectAllChildren(e); e.dispatchEvent(new PointerEvent('pointerup', { bubbles: true })); e.dispatchEvent(new MouseEvent('mouseup', { bubbles: true })) })
    if (await until(p, `document.querySelector('.quote')`, 'the bar', 3000).then(() => true, () => false)) { await wait(300); await goes('the bar on chosen words', `() => { getSelection().removeAllRanges(); document.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })); document.body.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })) }`) } else console.log('     the bar on chosen words did not open here')
  })
  await part('card', async () => {
    await open(); await task('Try the migration'); await there('.dock .card'); await wait(900); await p.run(() => document.querySelector('.dock .box textarea').blur())
    await goes('a question above the box', `() => [...document.querySelectorAll('.card .acts .b, .card .answer')].find((b) => /Alt 2|No|Don|Not/.test(b.innerText)).click()`)
  })
  await part('files', async () => {
    await open(); await task('Where do we round')
    const paste = (n) => p.run((n) => { const d = new DataTransfer(); for (let i = 0; i < n; i++) d.items.add(new File([Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAoAAAAKCAYAAACNMs+9AAAAFUlEQVR42mNk+M9Qz0AEYBxVSF+FAAhKDveksOjmAAAAAElFTkSuQmCC'), (c) => c.charCodeAt(0))], `p${i}.png`, { type: 'image/png' })); document.querySelector('.box textarea').dispatchEvent(new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true })) }, n)
    await paste(1); await until(p, `document.querySelectorAll('.box .chip-x').length === 1`, 'one file'); await paste(1); await until(p, `document.querySelectorAll('.box .chip-x').length === 2`, 'two files'); await wait(400); await shot('files')
    const r = await goes('one of two files', `() => document.querySelector('.box .chip-x').click()`); assert.match(r.first, /chip/)
    await goes('the last file', `() => document.querySelector('.box .chip-x').click()`); assert.equal(await p.run(`document.querySelectorAll('.box .chip').length`), 0)
  })
  await part('sidebar', async () => {
    await open(); await right('Faster photo'); await there('.menu'); await wait(250)
    const r = await p.run(`(async () => { const row = [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Faster photo')), y = row.getBoundingClientRect().y; [...document.querySelectorAll('.menu .mi')].find((b) => b.innerText.startsWith('Archive')).click(); for (let i = 0; i < 90; i++) { await new Promise((f) => requestAnimationFrame(f)); const l = document.querySelector('.side-l .leaving'); if (l) return { y, at: l.getBoundingClientRect().y, clicks: getComputedStyle(l).pointerEvents } } return null })()`)
    assert.ok(r, 'the line fades'); assert.ok(Math.abs(r.at - r.y) < 2, `where it stood: ${r.y} and ${r.at}`); assert.equal(r.clicks, 'none'); console.log('ok  a line of the sidebar'); await shot('sidebar'); await wait(500)
    assert.equal(await p.run(`document.querySelectorAll('.leaving').length`), 0); assert.equal(await p.run(`[...document.querySelectorAll('.nav.task')].some((b) => b.title.startsWith('Faster photo'))`), false)
    await there('.toast'); await wait(300); await goes('the words at the bottom', `() => [...document.querySelectorAll('.toast button')].at(-1).click()`)
  })
  /// Where things stand in each frame while `act` runs: the chat's own place, and the line you look at.
  const track = (q, act) => p.run(`(async () => { const b = document.querySelector('[data-chat]'), e = ${q}, out = [], left = []; const put = () => { out.push([Math.round(b.scrollTop), Math.round(e.getBoundingClientRect().top)]); left.push(document.querySelectorAll('.rows .leaving').length) }; put(); (${act})(); for (let i = 0; i < 40; i++) { await new Promise((f) => requestAnimationFrame(f)); put() } await new Promise((f) => setTimeout(f, 500)); put(); return { out, left } })()`)
  await part('fold', async () => {
    await open(); await task('Where do we round'); await there('.sum[aria-expanded]'); if (await p.run(`document.querySelector('.sum').ariaExpanded === 'false'`)) { await p.run(`document.querySelector('.sum').click()`); await wait(500) }
    await shot('fold-open'); const press = `() => document.querySelector('.sum').click()`, r = await goes('what an answer did, folded', press); assert.match(r.first, /work-in/)
    const back = await p.run(`(async () => { document.querySelector('.sum').click(); await new Promise((f) => requestAnimationFrame(() => requestAnimationFrame(f))); return document.querySelector('.work-in')?.getAnimations().length ?? 0 })()`); assert.ok(back > 0, 'it comes in with motion too'); await wait(500)
    await p.run(() => document.querySelector('.work-in .line[aria-expanded=false]').click()); await wait(500); await goes('the details of one step', `() => document.querySelector('.work-in .line[aria-expanded=true]').click()`)
    // In the middle of a chat of ten thousand messages.
    await open('?many&still&motion'); await task('Ten thousand'); await wait(800); await p.run(() => { const b = document.querySelector('[data-chat]'); b.dispatchEvent(new WheelEvent('wheel', { deltaY: -400, bubbles: true })); b.scrollTop -= 6000 }); await wait(600)
    const some = `[...document.querySelectorAll('[data-chat] .sum[aria-expanded]')]`, seen = `${some}.find((x) => { const y = x.getBoundingClientRect().top; return y > 200 && y < 500 })`
    for (let i = 0; i < 20 && !await p.run(`!!(${seen})`); i++) { await p.run(() => { document.querySelector('[data-chat]').scrollTop -= 200 }); await wait(150) }
    await p.run(`(window.sum = ${seen}).ariaExpanded === 'false' && window.sum.click()`); await wait(700)
    const mid = await track('window.sum', '() => window.sum.click()'), ys = mid.out.map((x) => x[1]), tops = mid.out.map((x) => x[0])
    assert.ok(mid.left.some(Boolean), 'it closes with motion'); assert.ok(Math.max(...ys) - Math.min(...ys) <= 1, `the line you press stays under the mouse: ${ys}`); assert.ok(Math.max(...tops) - Math.min(...tops) <= 1, `the chat stays where it is: ${tops}`); console.log('ok  folding in the middle of a long chat, nothing jumps')
    // Above what you read: opened, scrolled past, and folded from there. It ends exactly where it ends without motion.
    const above = async (off) => {
      await p.run((off) => { if (off) document.documentElement.dataset.motion = 'off'; else delete document.documentElement.dataset.motion; window.sum.ariaExpanded === 'false' && window.sum.click() }, off); await wait(700)
      await p.run(() => { const b = document.querySelector('[data-chat]'), w = window.sum.closest('.work').querySelector('.work-in').getBoundingClientRect(); b.scrollTop += w.bottom - b.getBoundingClientRect().top + 60 }); await wait(500)
      assert.ok(await p.run('window.sum.isConnected'), 'still there above'); const r = await track(`(window.line = [...document.querySelectorAll('[data-chat] .row')].find((x) => x.getBoundingClientRect().top > 140))`, '() => window.sum.click()')
      await p.run(() => { document.querySelector('[data-chat]').scrollTop -= 400 }); await wait(400); return r
    }
    const on = await above(false), off = await above(true), end = (r) => r.out.at(-1)[1] - r.out[0][1]; await p.run(() => { delete document.documentElement.dataset.motion })
    assert.ok(Math.abs(end(on) - end(off)) <= 1, `the line you read ends in the same place: ${end(on)} and ${end(off)} without motion`); console.log(`ok  folding above what you read: it moves ${end(on)} px, without motion ${end(off)}`)
  })
  await part('waits', async () => {
    await open(); await task('Upgrade to Vite'); const say = async (t) => { await p.run(() => document.querySelector('.dock .box textarea').focus()); await p.type(t); await p.key('Enter'); await until(p, `[...document.querySelectorAll('.me.waits')].some((x) => x.innerText.includes(${str(t)}))`, t) }
    await say('first one that waits'); await wait(500); await say('second one that waits'); await wait(600); await shot('waits')
    const cancel = `() => [...document.querySelectorAll('.me.waits')].find((x) => x.innerText.includes('second one')).querySelector('[aria-label=Cancel]').click()`
    const r = await goes('a waiting message that is cancelled', cancel); assert.match(r.first, /row/); assert.ok(await p.run(() => document.querySelector('.chat-mid').innerText.includes('first one that waits')), 'the other one stays')
    // Sent on: the same bubble, so nothing leaves.
    await goes('a waiting message that is sent', `() => [...document.querySelectorAll('.me.waits')].find((x) => x.innerText.includes('first one')).querySelector('[aria-label="Interrupt and send"]').click()`, { none: true })
  })
  await part('rows', async () => {
    const settings = async (page) => { await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click()); await wait(300); await p.run((t) => [...document.querySelectorAll('.side-l .nav')].find((b) => b.innerText.trim().startsWith(t)).click(), page); await wait(400) }
    await open(); await settings('Storage and memory'); await there('li.held .held-b .b'); const n = await p.run(`document.querySelectorAll('li.held').length`)
    const h = await goes('a row of Settings', `() => document.querySelector('.held-b .b').click()`); assert.match(h.first, /held/); assert.equal(await p.run(`document.querySelectorAll('li.held').length`), n - 1)
    await open(); await p.run(() => [...document.querySelectorAll('.side .nav')].find((b) => b.innerText.startsWith('Overview')).click()); await there('.ov .ov-run[data-row]'); await wait(700)
    await p.run(() => { const e = [...document.querySelectorAll('.ov [data-row].ov-task')].at(-1), r = e.getBoundingClientRect(); window.row = e.dataset.row; e.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.x + 60, clientY: r.y + 10 })) }); await until(p, `[...document.querySelectorAll('.menu .mi')].some((x) => x.innerText.startsWith('Archive'))`, 'Archive'); await wait(250)
    const o = await p.run(`(async () => { const seen = []; [...document.querySelectorAll('.menu .mi')].find((x) => x.innerText.startsWith('Archive')).click(); for (let i = 0; i < 60; i++) { await new Promise((f) => requestAnimationFrame(f)); const l = document.querySelector('.ov .leaving.ov-task'); if (l) seen.push(+(+getComputedStyle(l).opacity).toFixed(2)) } return { seen, left: document.querySelectorAll('.leaving').length, there: !!document.querySelector('.ov [data-row="' + window.row + '"]') } })()`)
    assert.ok(o.seen.length > 1, `a row of the overview fades: ${str(o)}`); assert.equal(o.left, 0); assert.equal(o.there, false); console.log('ok  a row of the overview')
  })
  await part('own root', async () => {
    // Windows with a root of their own.
    await p.size(1366, 820); await p.open('?full&still&resets=2&motion'); await there('.nav.task'); await wait(1600)
    await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click()); await wait(300); await p.run(() => [...document.querySelectorAll('.side-l .nav')].find((b) => b.innerText.trim().startsWith('Usage')).click()); await there('.rs-l .b'); await p.run(() => [...document.querySelectorAll('.rs-l .b')].find((b) => b.innerText.trim().startsWith('Use a reset')).click()); await there('.rs-d h2'); await wait(400); await goes('the window of a saved reset, Esc', esc)
    await open('?full&speed=8&programs&motion'); await p.run(() => [...document.querySelectorAll('.side > .nav')].find((b) => b.innerText.startsWith('New task')).click()); await p.run(`dropFolder('C:\\\\Projects\\\\pool-site')`); await there('.folder-trust .b'); await wait(500); await goes('the window about a folder, Cancel', `() => [...document.querySelectorAll('.folder-trust .b')].find((b) => b.innerText.startsWith('Cancel')).click()`)
    await open('?full&still&copies&motion'); await p.run(() => document.querySelector('.box textarea').focus()); await p.type('/later'); await there('.pmt'); await wait(300); await p.key('Enter'); await there('.pmt-hold'); await p.key('Enter'); await there('.pmt-wait'); await p.type('Check the links'); await p.key('Enter'); await there('[data-approve-schedule]'); await wait(500); await goes('the window of a scheduled message, Esc', esc)
  })
  await part('off', async () => {
    // Less motion: it fades, and nothing changes its place or size.
    await open(); await p.run(() => { document.documentElement.dataset.motion = 'less' }); await right('Faster photo'); await there('.menu'); await wait(250)
    const less = await p.run(`(async () => { (${esc})(); for (let i = 0; i < 40; i++) { await new Promise((f) => requestAnimationFrame(f)); const l = document.querySelector('.leaving'); if (l) return l.getAnimations().map((a) => Object.keys(a.effect.getKeyframes().at(-1)).filter((k) => /opacity|transform|width/.test(k)).join()) } return null })()`)
    assert.deepEqual(less, ['opacity'], 'only fades'); console.log('ok  a menu, motion less: only fades'); await wait(400)
    for (const off of ['off', 'reduce']) {
      if (off === 'off') await p.run(() => { document.documentElement.dataset.motion = 'off' }); else { await p.run(() => { delete document.documentElement.dataset.motion }); await p.media({ 'prefers-reduced-motion': 'reduce' }) }
      await right('Faster photo'); await there('.menu'); await wait(100); await goes(`a menu, motion ${off}`, esc, { off: true })
    }
  })
})
