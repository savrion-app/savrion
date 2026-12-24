// Changing a file inside Savrion and the branches of a repository, with the real disk and the real Git.
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { assert, helpers, shop, sleep, str, windows } from './lib.mjs'
import { cdp } from '../window/kit.mjs'
import { answered, chat, open, sees, words } from './things.mjs'

const git = (dir, ...a) => execFileSync('git', ['-C', dir, ...a], { encoding: 'utf8', windowsHide: true, env: { ...process.env, GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: join(dir, '..', 'none') } }).trim()
const CONTENT = `[...document.querySelectorAll('.ed .cm-line')].map((e) => e.innerText.replace(/\\n$/, '')).join('\\n')`

export default [
  ['change a file and save it, with a clash', async (t) => {
    const was = 'First line\r\nSecond line\r\n', dir = await chat(t, { 'notes.txt': was }), file = join(dir, 'notes.txt'), disk = () => readFileSync(file, 'utf8')
    const holds = (s) => t.until(`${CONTENT}.includes(${str(s)})`, `“${s}” in the editor`, 20_000), start = async () => { await t.click('.ed .cm-line'); await t.key('Home') }
    await open(t, 'notes.txt'); await t.click('.fp .b', 'Change this file'); await t.until(`!!document.querySelector('.ed .cm-content')`, 'the editor', 20_000); await holds('Second line')
    // Typed and saved with the key: only what was typed is new, and the line endings stay.
    await start(); await t.main.type('Mine. '); await sees(t, 'Not saved', '.fp header'); assert.equal(disk(), was, 'nothing is written before you save')
    await t.key('s', { ctrl: true }); await sees(t, 'Saved', '.fp header'); await t.wait(() => disk() !== was, 'the file on the disk'); const mine = disk(); assert.equal(mine.replace('Mine. ', ''), was); assert.match(mine, /Mine\. /)
    // Another program changes it while there is text of yours that isn't saved: nothing is written over before you choose.
    await start(); await t.main.type('More. '); await sees(t, 'Not saved', '.fp header'); const theirs = 'Written by another program\r\n' + was; writeFileSync(file, theirs)
    await sees(t, 'changed while you were writing', '.ed-c', 20_000); assert.equal(disk(), theirs); await t.key('s', { ctrl: true }); await new Promise((r) => setTimeout(r, 1000)); assert.equal(disk(), theirs, 'a key saves nothing over it')
    await t.click('.ed-c .b', 'Compare them'); await sees(t, 'Written by another program', '.ed .fp-s'); await sees(t, 'More.', '.ed .fp-s'); await t.click('.ed-c .b', 'Back to my text')
    await t.click('.ed-c .b', 'Keep my text'); await t.wait(() => /More\. /.test(disk()), 'yours is on the disk'); assert.doesNotMatch(disk(), /another program/); await t.until(`!document.querySelector('.ed-c')`, 'the choice is made')
    // And the other way: theirs is taken, and the disk stays as it is.
    await start(); await t.main.type('Third. '); await sees(t, 'Not saved', '.fp header'); const next = 'Once more by another program\r\n'; writeFileSync(file, next)
    await sees(t, 'changed while you were writing', '.ed-c', 20_000); await t.click('.ed-c .b', 'Take the other'); await holds('Once more by another program'); assert.equal(disk(), next)
  }, { limit: 180 }],

  // Two real windows, so only where the test can reach the second one. The words are never saved, only kept.
  ...(windows ? [['text of a file that goes on in a window of its own', async (t) => {
    const was = 'First line\n', dir = await chat(t, { 'notes.txt': was }), file = join(dir, 'notes.txt'), id = await t.task(); assert.ok(id)
    const port = () => +readFileSync(join(t.data, 'webview/EBWebView/DevToolsActivePort'), 'utf8').split('\n')[0], own = (p) => p.url.includes('?chat=' + id)
    const there = async () => (await (await fetch(`http://127.0.0.1:${port()}/json`)).json()).some((p) => p.type === 'page' && own(p))
    const holds = (w, s) => w.until(`${CONTENT}.includes(${str(s)})`, `“${s}” in the editor`, 20_000)
    // With text that isn't saved the file opens to change it, else there is a button for that.
    const kept = (w, text) => w.wait(() => w.run(`new Promise((yes) => { const r = indexedDB.open('unsaved', 1); r.onsuccess = () => { const q = r.result.transaction('drafts').objectStore('drafts').getAll(); q.onsuccess = () => { r.result.close(); yes(q.result.some((d) => d.text.includes(${str(text)}))) } } })`), `“${text}” is kept`)
    const change = async (w, comes = true) => {
      const editor = `!!document.querySelector('.ed .cm-content')`, button = `!!${w.find('.fp .b', 'Change this file')}`
      // One that opens by itself takes the keys, so it comes before the search for the file.
      if (comes) await w.until(editor, 'the editor by itself', 3000).catch(() => {})
      if (!(await w.run(editor))) { await open(w, 'notes.txt'); await w.until(`${editor} || ${button}`, 'the file', 20_000); if (!(await w.run(editor))) await w.click('.fp .b', 'Change this file') }
      await w.until(editor, 'the editor', 20_000)
    }
    const write = async (w, text) => { await w.click('.ed .cm-line'); await w.key('End'); await w.main.type(text); await holds(w, text); await sees(w, 'Not saved', '.fp header'); await kept(w, text) }
    const box = (w) => w.run(`document.querySelector('.box textarea').focus()`)
    const out = async () => {
      await box(t); await t.key('n', { ctrl: true, shift: true })
      let page; for (let i = 0; ; i++) { page = await cdp(port, own); if (await Promise.race([page.run('1').catch(() => 0), sleep(1500).then(() => 0)])) break; page.close(); if (i === 5) throw new Error('its own window gives no answer') }
      await page.send('Emulation.setFocusEmulationEnabled', { enabled: true }); await page.send('Emulation.setDeviceMetricsOverride', { width: 1360, height: 860, deviceScaleFactor: 0, mobile: false }); await page.until(`!!document.querySelector('.box textarea')`, 'the box in its own window', 40_000)
      const w = helpers({ main: page, data: t.data, top: t.top }); await change(w); return w
    }
    // Back as the button does it: in the text of a file that key is one of the editor. The window can close before it answers to that.
    const home = async (w) => {
      await Promise.race([w.run(`window.__TAURI_INTERNALS__.invoke('windows', { what: { do: 'leave', then: 'open' } })`).catch(() => {}), sleep(1500)]); await t.wait(async () => !(await there()), 'the window is gone'); assert.deepEqual(await w.main.wrong(), []); w.main.close()
      await t.until(`document.querySelector('.nav.task.on')?.dataset.key === ${str(id)}`, 'the chat is back'); await change(t)
    }
    await change(t, false); await write(t, ' One.')
    let second = await out(); await holds(second, 'First line One.'); await write(second, ' Two.'); await box(second); await home(second); await holds(t, 'First line One. Two.')
    // The last words before it goes, without a moment to keep them.
    second = await out(); await holds(second, 'First line One. Two.'); await second.click('.ed .cm-line'); await second.key('End'); await second.main.type(' Last.'); await home(second); await holds(t, 'First line One. Two. Last.')
    // What is typed now comes after it, and is what the file gets.
    await write(t, ' Three.'); assert.equal(readFileSync(file, 'utf8'), was); await t.key('s', { ctrl: true }); await t.wait(() => readFileSync(file, 'utf8') === 'First line One. Two. Last. Three.\n', 'every word is on the disk')
  }, { limit: 240 }]] : []),

  ['switch branches', async (t) => {
    const dir = shop(join(t.top, 'shop')); git(dir, 'checkout', '-q', '-b', 'other'); writeFileSync(join(dir, 'only-here.txt'), 'On the other branch\n'); writeFileSync(join(dir, 'src/cart.js'), '// Of the other branch\n'); git(dir, 'add', '-A'); git(dir, 'commit', '-q', '-m', 'A file'); git(dir, 'checkout', '-q', 'main')
    await t.folder(dir, 'shop'); await t.say('say: Ready.'); await answered(t, /Ready\./, 1)
    const now = () => git(dir, 'rev-parse', '--abbrev-ref', 'HEAD'), said = (name) => t.until(`[...document.querySelectorAll('[data-pick-branch]')].some((e) => e.checkVisibility() && e.innerText.trim() === ${str(name)})`, `the line says ${name}`, 20_000)
    const menu = async () => { await t.click('[data-pick-branch]'); await t.until(`!!document.querySelector('.menu.br [role=option]')`, 'the branches', 20_000) }
    await said('main'); await menu(); await t.click('.menu.br [role=option]', 'other'); await t.wait(() => now() === 'other', 'Git is on the other branch'); await said('other'); assert.ok(existsSync(join(dir, 'only-here.txt')))
    // A new one, with a change that isn't committed: it comes along.
    writeFileSync(join(dir, 'half.txt'), 'Not committed\n'); await menu(); await t.main.type('a new idea'); await t.click('.menu.br .mi', 'New branch a-new-idea'); await t.wait(() => now() === 'a-new-idea', 'Git is on the new branch'); await said('a-new-idea'); assert.equal(readFileSync(join(dir, 'half.txt'), 'utf8'), 'Not committed\n')
    // One that would write over what isn't committed is refused, with the reason, and nothing changes.
    git(dir, 'add', 'half.txt'); git(dir, 'commit', '-q', '-m', 'Half'); const cart = join(dir, 'src/cart.js'); writeFileSync(cart, '// Changed and not committed\n'); await menu(); await t.click('.menu.br [role=option]', 'main'); await t.until(`!!document.querySelector('.menu.br [role=alert]')`, 'why not', 20_000)
    assert.match(await words(t, '.menu.br [role=alert]'), /would write over changes/); assert.equal(now(), 'a-new-idea'); assert.equal(readFileSync(cart, 'utf8'), '// Changed and not committed\n'); await t.key('Escape')
    assert.equal(git(dir, 'fsck', '--no-dangling'), '', 'the repository is whole')
  }, { limit: 150 }],
]
