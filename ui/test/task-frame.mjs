// What stands around a chat: the branch and Open in editor in the title, and Done when, Does it fit, Browser and Commit in the
// panel. With SHOTS=<folder> it also saves pictures of every state, dark and light, wide and narrow.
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
  const click = async (s, t, times = 1) => { const xy = await at(s, t); await mouse('mouseMoved', xy, { button: 'none' }); for (let k = 1; k <= times; k++) { await mouse('mousePressed', xy, { button: 'left', clickCount: k }); await mouse('mouseReleased', xy, { button: 'left', clickCount: k }) } await wait(120) }
  const hover = async (s, t) => { await mouse('mouseMoved', await at(s, t), { button: 'none' }); await wait(200) }
  const shot = async (name) => { if (!shots) return; await wait(350); writeFileSync(join(shots, name + '.png'), await p.shot()) }
  const open = async (q, title, { w = 1366, h = 820, theme = 'dark' } = {}) => {
    await p.size(w, h); await p.media({ 'prefers-color-scheme': theme }); await p.open(`?full&still&${q}`)
    await until(p, spot('.nav.task', title), title)
    // A finished task opens in Review: its chat is one click away. A click while the demo still starts can be lost: once more then.
    const came = `document.querySelector('.title h1')?.innerText.startsWith(${str(title)}) && (document.querySelector('.review .bar') || document.querySelector('.dock'))`
    await click('.nav.task', title); await until(p, came, 'chat or review').catch(async () => { await click('.nav.task', title); await until(p, came, 'chat or review') })
    if (await n('.review .bar')) { await click('.review .bar .b', 'Chat') }
    await until(p, `document.querySelector('.dock')`, 'the chat')
    await p.run(() => { window.edited = []; window.shown = [] })
    // The changes come a moment after the chat.
    if (w > 1100) await until(p, `!document.querySelector('.panel-s .ghost') && (document.querySelector('.panel-s .file-h') || !document.querySelector('.panel-s'))`, 'the changes')
  }
  const part = async (name, f) => { await f(); assert.deepEqual(p.errors.splice(0), [], name); console.log(`ok  ${name}`) }

  await part('branch and Open in editor', async () => {
    await open('donewhen', 'Upgrade to Vite')
    assert.equal(await text('.title .branch'), 'copy of main', 'a copy says where it comes from')
    // Fast double click: opens once, and the second press doesn't leave two menus.
    await click('.title .editor-b', '', 2); await wait(300)
    assert.ok(await n('.menu.editor-m') <= 1, 'one menu at most')
    if (!(await n('.menu.editor-m'))) await click('.title .editor-b')
    await until(p, `document.querySelector('.menu.editor-m')`, 'the menu')
    await sees('Changed files, in VS Code', '.menu.editor-m'); await sees('Show in Explorer', '.menu.editor-m')
    await shot('panel-editor-menu')
    await p.key('ArrowDown'); await p.key('Enter'); await wait(150)
    const ed = await p.run('window.edited'); assert.equal(ed.length, 1, 'Enter opens a file'); assert.ok(ed[0].task && ed[0].path && !ed[0].own, 'in the editor, a file of the task')
    await click('.title .editor-b'); await until(p, `document.querySelector('.menu.editor-m')`, 'again'); await click('.menu.editor-m .mi', 'Show in Explorer')
    assert.equal((await p.run('window.shown')).length, 1, 'Explorer at the copy')
    await click('.title .editor-b'); await until(p, `document.querySelector('.menu.editor-m')`, 'again'); await p.key('Escape'); await until(p, `!document.querySelector('.menu.editor-m')`, 'Esc closes')
    assert.equal(await p.run(`document.activeElement?.classList.contains('editor-b')`), true, 'focus goes back to the button')
  })

  await part('Done when and Does it fit', async () => {
    await until(p, `document.querySelector('.panel .dw')`, 'Done when')
    assert.match(await text('.dw-h'), /Done when 2 of 4 steps/)
    assert.equal(await n('.dw-bar i.done'), 2)
    await click('.dw-h'); await sees('A build is faster', '.dw'); await sees('Steps of Claude', '.dw'); assert.equal(await n('.dw-g li'), 4)
    await shot('panel-done-when-open')
    await p.run(() => document.querySelector('.dw-h').focus()); await p.key('Enter'); await until(p, `!document.querySelector('.dw-g')`, 'the keyboard folds it')
    // How much changed stands above the files, with Read the changes, not on a line of its own under the tabs.
    await sees('4 files changed', '.sum-r'); assert.equal(await n('.panel-h .pm'), 0); assert.equal(await n('.sum-r [aria-label="Read the changes"]'), 1)
    await sees('Up to date with main', '.fits'); await sees('Merges cleanly', '.fits'); await sees('No clash with your other tasks', '.fits')
    const tabs = await p.run(`[...document.querySelectorAll('.panel .tabs [role=tab]')].map((t) => t.dataset.tab)`)
    assert.deepEqual(tabs, ['changes', 'files', 'web', 'term'], 'Browser for every task in a folder, before Terminal')
    await hover('.title .editor-b'); await shot('panel-working')
    await click('[data-tab=web]'); await sees('Type an address above', '.web-n'); await shot('panel-browser-empty')
    await click('.web-n .b', 'Ask Claude'); assert.match(await p.run(`document.querySelector('.box textarea')?.value ?? ''`), /Start the website/)
  })

  await part('clashes', async () => {
    await open('pair', 'Upgrade to Vite')
    await until(p, `document.querySelector('.fits')`, 'the lines'); await sees('Clashes with Fix double', '.fits')
    await shot('panel-clash-tasks')
    await click('.fits button', 'Fix double'); await until(p, `document.querySelector('.title h1')?.innerText.startsWith('Fix double')`, 'the other task')
    await open('clash', 'Fix double'); await sees('Would clash. See how', '.fits'); await shot('panel-clash-main')
  })

  await part('your own folder: commit', async () => {
    await open('folder', 'Charge an order only once')
    await until(p, `document.querySelector('.panel .bar-s')`, 'the bar'); assert.equal(await text('.panel .bar-s'), 'Nothing of this is committed yet')
    assert.equal(await text('.title .branch'), 'main', 'the branch open in the folder, as the engine says')
    await shot('panel-folder-uncommitted')
    await click('.panel .bar .b', 'Commit'); await until(p, `document.querySelector('.fold-d.commit textarea')`, 'the commit'); await wait(150); await p.key('Enter', { ctrl: true })
    await until(p, `/Committed on main/.test(document.querySelector('.panel .bar-s')?.innerText ?? '')`, 'committed')
    await until(p, `document.querySelector('.title .branch')?.innerText === 'main'`, 'the branch at the commit')
    await shot('panel-folder-committed')
  })

  await part('narrow and empty', async () => {
    await open('donewhen', 'Upgrade to Vite', { w: 900 })
    // It comes with the changed files, and those come a moment after the chat.
    await until(p, `document.querySelector('.title .editor-b')`, 'Open in editor')
    assert.equal(await p.run(`document.querySelector('.title .editor-b')?.innerText.trim()`), '', 'only the icon')
    assert.equal(await p.run(`document.querySelector('.title .branch')?.checkVisibility() ?? false`), false, 'no room for the branch')
    await open('', 'Where do we round', {})
    assert.equal(await n('.dw'), 0, 'nothing without a plan or steps')
  })

  await part('nothing changed: Open in editor is in the three dots, and how many need you', async () => {
    assert.equal(await n('.title .editor-b'), 0, 'no button while there is nothing to open')
    const many = await text('.ov-count'), next = `document.querySelector('.title .next')`; await until(p, next, 'how many need you')
    assert.equal(await p.run(`${next}.innerText.trim()`), `${many} need you`, 'the same number as next to Overview')
    const said = await p.run(`${next}.ariaLabel`); assert.ok(said.startsWith(`${many} need you`), said)
    assert.match(said, /Next that needs you, Ctrl J$/); assert.equal(await p.run(`${next}.title`), 'Next that needs you, Ctrl J')
    await click('.title .b', 'More for this task'); await click('.menu .mi', 'Open in'); await click('.menu .mi', 'Editor')
    await until(p, `document.querySelector('.menu.editor-m')`, 'the menu'); await sees('Nothing changed yet', '.menu.editor-m'); await sees('Show in Explorer', '.menu.editor-m'); await wait(150)
    assert.equal(await n('.menu:not(.leaving)'), 1, 'one menu at a time'); await p.key('Escape'); await until(p, `!document.querySelector('.menu.editor-m')`, 'Esc closes')
    assert.equal(await p.run(`document.activeElement?.ariaLabel`), 'More for this task', 'focus goes back to the three dots')
    // The key, also with the other menu open.
    await p.key('e', { ctrl: true, shift: true }); await until(p, `document.querySelector('.menu.editor-m')`, 'by its key'); await p.key('Escape'); await until(p, `!document.querySelector('.menu.editor-m')`, 'closed')
    await click('.title .b', 'More for this task'); await p.key('e', { ctrl: true, shift: true }); await until(p, `document.querySelector('.menu.editor-m')`, 'by its key again'); await wait(150); assert.equal(await n('.menu:not(.leaving)'), 1, 'the other one closed'); await p.key('Escape')
    await click('.title .next'); await until(p, `!document.querySelector('.title h1')?.innerText.startsWith('Where do we round')`, 'the next one')
    await open('donewhen', 'Upgrade to Vite'); await p.key('e', { ctrl: true, shift: true }); await sees('Changed files, in VS Code', '.menu.editor-m'); await p.key('Escape')
    await click('.title .b', 'More for this task'); await until(p, `document.querySelector('.menu')`, 'the three dots'); assert.ok(!(await text('.menu')).includes('Open in editor'), 'not twice'); await click('.menu .mi', 'Open in'); assert.ok(!/^Editor/m.test(await text('.menu')), 'not twice, also one step further'); await p.key('Escape'); await p.key('Escape')
  })

  if (shots) for (const theme of ['dark', 'light']) for (const w of [1366, 900]) {
    const pre = `panel-${theme}-${w}-`
    await open('donewhen', 'Upgrade to Vite', { w, theme }); await wait(300); await shot(pre + 'working')
    if (w > 1000) {
      await click('.dw-h'); await shot(pre + 'done-when-open'); await click('.title .editor-b'); await until(p, `document.querySelector('.menu.editor-m')`, 'menu'); await shot(pre + 'editor-menu'); await p.key('Escape')
      await click('[data-tab=web]'); await sees('Type an address above', '.web-n'); await hover('.web-n .b', 'Ask Claude'); await shot(pre + 'browser-empty')
    }
    await open('folder', 'Charge an order only once', { w, theme }); await shot(pre + 'folder-commit')
    await open('pair', 'Upgrade to Vite', { w, theme }); await shot(pre + 'clash')
    await open('clash', 'Fix double', { w, theme }); await shot(pre + 'clash-main')
  }
})
