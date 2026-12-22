// Where a task stands in Git, as the engine says it: the branch in the title of a chat, and at the top of Changes how far a copy
// is behind and whether it merges. Every state of the demo, also "not known yet" from an older engine. With SHOTS=<folder> it
// saves pictures, dark and light, at 1366.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify, shots = process.env.SHOTS
if (shots) mkdirSync(shots, { recursive: true })
await withEdge(async (p) => {
  const n = (s) => p.run(`document.querySelectorAll(${str(s)}).length`), text = (s) => p.run(`document.querySelector(${str(s)})?.innerText.replace(/\\s+/g, ' ').trim() ?? ''`)
  const sees = (t, s = 'body') => until(p, `(document.querySelector(${str(s)})?.innerText ?? '').replace(/\\s+/g, ' ').includes(${str(t)})`, `${t} in ${s}`)
  const spot = (s, t = '') => `[...document.querySelectorAll(${str(s)})].find((e) => e.checkVisibility() && [e.ariaLabel, e.innerText, e.title].some((x) => (x || '').trim().startsWith(${str(t)})))`
  const at = async (s, t) => { await until(p, spot(s, t), `${s} ${t}`); return p.run(`(() => { const r = ${spot(s, t)}.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`) }
  const mouse = (type, [x, y], o = {}) => p.cdp('Input.dispatchMouseEvent', { type, x, y, ...o })
  const click = async (s, t) => { const xy = await at(s, t); await mouse('mouseMoved', xy, { button: 'none' }); await mouse('mousePressed', xy, { button: 'left', clickCount: 1 }); await mouse('mouseReleased', xy, { button: 'left', clickCount: 1 }); await wait(120) }
  const shot = async (name) => { if (!shots) return; await wait(350); writeFileSync(join(shots, name + '.png'), await p.shot()) }
  const looks = () => p.run(`window.looks.length`)
  const open = async (q, title, { theme = 'dark' } = {}) => {
    await p.size(1366, 820); await p.media({ 'prefers-color-scheme': theme }); await p.open(`?full&still&${q}`)
    await until(p, spot('.nav.task', title), title)
    // What the window asks the engine for, from here on.
    await p.run(() => { window.looks = []; window.heard = (r) => { if (r.cmd === 'git.look') window.looks.push(r.args.task) } })
    const came = `document.querySelector('.title h1')?.innerText.startsWith(${str(title)}) && (document.querySelector('.review .bar') || document.querySelector('.dock'))`
    await click('.nav.task', title); await until(p, came, 'chat or review').catch(async () => { await click('.nav.task', title); await until(p, came, 'chat or review') })
    if (await n('.review .bar')) await click('.review .bar .b', 'Chat')
    await until(p, `document.querySelector('.dock')`, 'the chat')
  }
  const fits = async () => { await until(p, `document.querySelector('.panel .fits')`, 'the lines at the top of Changes'); return p.run(`[...document.querySelectorAll('.panel .fits li')].map((l) => l.innerText.replace(/\\s+/g, ' ').trim())`) }
  const part = async (name, f) => { await f(); assert.deepEqual(p.errors.splice(0), [], name); console.log(`ok  ${name}`) }

  await part('the title: a long name gets shorter, the project and the branch are whole or not there', async () => {
    await open('', 'Upgrade to Vite'); let whole = 0, gone = 0
    for (const w of [1000, 1030, 1100, 1180, 1280, 1366, 1600, 1920]) {
      await p.size(w, 820); await until(p, `document.documentElement.hasAttribute('data-tight') === ${w === 1000}`, `the window took ${w} in`); await wait(80)
      const r = await p.run(() => {
        const l = document.querySelector('.title-l'); l.querySelector('h1').firstChild.data = 'Charge every parent once, however often the app tries it again after a lost connection'
        const seen = [...l.querySelectorAll(':scope > small, .branch, .branch bdi, .branch-c')].filter((e) => e.checkVisibility())
        return { branch: seen.some((e) => e.matches('.branch')), cut: seen.filter((e) => e.scrollWidth > e.clientWidth + 1 && e.clientWidth).map((e) => e.innerText), title: l.querySelector('h1').clientWidth }
      })
      assert.deepEqual(r.cut, [], `nothing cut at ${w}`); assert.ok(r.title >= 100, `the name keeps ${r.title} px at ${w}`); r.branch ? whole++ : gone++
    }
    assert.ok(whole && gone, 'both were seen')
  })

  await part('the title: the branch open in your folder', async () => {
    await open('folder', 'Charge an order only once')
    await until(p, `(document.querySelector('.title .branch')?.innerText ?? '').replace(/\\s+/g, ' ').trim() === 'main'`, 'the title says main'); assert.equal(await p.run(`document.querySelector('.title .branch').dataset.known`), undefined)
    assert.equal(await p.run(`document.querySelector('.title .branch').title`), 'Open in your folder now')
    assert.ok(await looks() >= 1, 'opening the chat asks the engine to look')
    const before = await looks(); await p.run(() => dispatchEvent(new Event('focus'))); assert.equal(await looks(), before + 1, 'and so does the window coming to the front')
    await shot('header-folder-branch')
  })

  await part('the title: no branch open, only a commit', async () => {
    await open('folder&detached', 'Charge an order only once'); await until(p, `document.querySelector('.title .branch')?.innerText.trim()`, 'the line about the branch')
    await until(p, `(document.querySelector('.title .branch')?.innerText ?? '').replace(/\\s+/g, ' ').trim() === 'no branch 4f9c2e1'`, 'the title says no branch 4f9c2e1'); assert.match(await p.run(`document.querySelector('.title .branch').title`), /at commit 4f9c2e1/)
    await shot('header-folder-detached')
  })

  await part('the title: an older engine says nothing, and the title says so', async () => {
    await open('folder&unknown', 'Charge an order only once')
    await until(p, `document.querySelector('.title .branch')?.innerText.trim()`, 'the line about the branch')
    await until(p, `(document.querySelector('.title .branch')?.innerText ?? '').replace(/\\s+/g, ' ').trim() === 'Branch not known yet'`, 'the title says Branch not known yet'); assert.equal(await p.run(`document.querySelector('.title .branch').dataset.known`), 'no')
    assert.ok(await looks() >= 1); await wait(300); assert.equal(await n('.toast, [role=alert]'), 0, 'its no isn’t shown to you')
    await shot('header-folder-unknown')
  })

  await part('the title: not known yet, then known after the look', async () => {
    await open('folder&looking', 'Charge an order only once')
    await until(p, `document.querySelector('.title .branch')?.innerText.trim() === 'main'`, 'the branch after the look')
    await open('looking', 'Upgrade to Vite'); await until(p, `(document.querySelector('.title .branch')?.innerText ?? '').replace(/\\s+/g, ' ').trim() === 'copy of main'`, 'a copy knows its branch without a look')
  })

  await part('Changes: behind says nothing about merging, up to date merges cleanly', async () => {
    await open('', 'Fix double')
    // A clean clash check sends no word, so behind with no clash found can't say it merges.
    assert.deepEqual((await fits()).slice(0, 2), ['3 behind main', 'No clash with your other tasks'])
    assert.match(await p.run(`document.querySelector('.panel .fits li').title`), /main has 3 commits that this copy doesn’t have yet/)
    assert.equal(await p.run(`!!(document.querySelector('.panel .fits').compareDocumentPosition(document.querySelector('.panel .file')) & Node.DOCUMENT_POSITION_FOLLOWING)`), true, 'at the top, above the files')
    await shot('changes-behind-merges')
    await open('uptodate', 'Fix double'); assert.deepEqual((await fits()).slice(0, 2), ['Up to date with main', 'Merges cleanly'])
  })

  await part('Changes: behind while the agent works', async () => {
    await open('behindwork', 'Upgrade to Vite'); assert.deepEqual((await fits()).slice(0, 2), ['2 behind main', 'No clash with your other tasks'])
    await shot('changes-behind-working')
  })

  await part('Changes: would clash', async () => {
    await open('clash', 'Fix double'); assert.deepEqual((await fits()).slice(0, 2), ['3 behind main', 'Would clash. See how'])
    assert.equal(await n('.panel .fits li.warn'), 1); await shot('changes-would-clash')
    await click('.panel .fits button', 'See how'); await until(p, `document.querySelector('.dock')`, 'the chat with the card')
    await open('clash&solved', 'Fix double'); assert.deepEqual((await fits()).slice(0, 2), ['Up to date with main', 'Merges cleanly'])
  })

  await part('Changes: not known yet, then known after the look', async () => {
    await open('unknown', 'Fix double'); assert.deepEqual((await fits()).slice(0, 2), ['Not known yet if main has newer work', 'No clash with your other tasks'])
    await shot('changes-unknown')
    await open('looking', 'Fix double'); await until(p, `document.querySelector('.panel .fits li')?.innerText.trim() === '3 behind main'`, 'known after the look')
  })

  if (shots) for (const theme of ['dark', 'light']) {
    const pre = `${theme}-1366-`
    await open('folder', 'Charge an order only once', { theme }); await shot(pre + 'header-folder')
    await open('folder&detached', 'Charge an order only once', { theme }); await shot(pre + 'header-detached')
    await open('folder&unknown', 'Charge an order only once', { theme }); await shot(pre + 'header-unknown')
    await open('', 'Fix double', { theme }); await shot(pre + 'changes-behind-merges')
    await open('uptodate', 'Fix double', { theme }); await shot(pre + 'changes-up-to-date')
    await open('behindwork', 'Upgrade to Vite', { theme }); await shot(pre + 'changes-behind-working')
    await open('clash', 'Fix double', { theme }); await shot(pre + 'changes-would-clash')
    await open('unknown', 'Fix double', { theme }); await shot(pre + 'changes-unknown')
  }
})
