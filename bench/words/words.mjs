// Only a try-out, never to merge: node bench/words/words.mjs <programs> <out> <name> <starts for each box>
// The real app on Linux, unchanged. Real keys in the message box or the file editor, and the page itself closes the window (which is Quit
// where no panel shows icons) 20, 100 or 180 ms after the last letter arrived. Then Savrion starts again and the words are looked for.
import { spawnSync } from 'node:child_process'
import { appendFileSync, mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { helpers, sleep, str } from '../../ui/test/e2e/lib.mjs'
import { chat, open } from '../../ui/test/e2e/things.mjs'
import { withWindow } from '../../ui/test/window/kit.mjs'

const [, , programs, out, name, each] = process.argv, dir = join(out, name), N = +each; mkdirSync(dir, { recursive: true })
const put = (x) => { const l = str({ name, ...x }); console.log(l); appendFileSync(join(out, 'words.jsonl'), l + '\n') }
const BOX = `[...document.querySelectorAll('.chat .box textarea')].find((e) => e.checkVisibility())`, ED = `document.querySelector('.ed .cm-content')`, LAST = `[...document.querySelectorAll('.nav.task')].find((e) => e.checkVisibility())`
const kept = `new Promise((yes) => { const r = indexedDB.open('unsaved', 1); r.onupgradeneeded = () => r.result.createObjectStore('drafts'); r.onerror = () => yes('ERROR'); r.onsuccess = () => { const a = r.result.transaction('drafts').objectStore('drafts').getAll(); a.onsuccess = () => { r.result.close(); yes(a.result.map((d) => d.text).join('|')) } } })`
const lost = { box: 0, file: 0 }, tried = { box: 0, file: 0 }, wrong = [], ends = []
await withWindow(() => '<!doctype html>', async (w) => {
  const t = helpers(w), alive = () => { try { process.kill(w.pid, 0); return !/^State:\s+Z/m.test(spawnSync('cat', [`/proc/${w.pid}/status`], { encoding: 'utf8' }).stdout) } catch { return false } }
  await chat(t, { 'words.md': 'The first line\n' })
  const editor = async () => {
    if (await t.run(`!!${ED}`)) return
    if (await t.run(`document.querySelector('.fp')?.dataset.path !== 'words.md'`)) await open(t, 'words.md')
    for (let i = 0; i < 30 && !(await t.run(`!!${ED}`)); i++) { if (await t.run(`!!${t.find('.fp .b', 'Change this file')}`)) await t.click('.fp .b', 'Change this file'); await sleep(200) }
    await t.until(`!!${ED}`, 'the editor')
  }
  try {
    for (let i = 0; i < 2 * N; i++) {
      const where = i % 2 ? 'file' : 'box', word = `w${String(i).padStart(3, '0')}z`, after = [20, 100, 180][Math.floor(i / 2) % 3]
      if (!(await t.run(`!!(${BOX})`))) { await t.until(`!!(${LAST})`, 'the chat in the list', 40_000); await t.run(`(${LAST}).click()`); await t.until(`!!(${BOX})`, 'the chat', 40_000) }
      await editor(); await sleep(700)
      await t.run(where === 'box' ? `(() => { const b = ${BOX}; b.focus(); b.setSelectionRange(b.value.length, b.value.length) })()` : `${ED}.focus()`)
      if (where === 'file') await t.key('End', { ctrl: true })
      // What stands in the box itself, when the last letter is there. Then Quit, without anything of the test in between.
      await t.run(`(() => { const has = () => ${where === 'box' ? `(${BOX})?.value` : `[...document.querySelectorAll('.ed .cm-line')].map((e) => e.innerText).join('\\n')`}?.includes(${str(word)}); let on = true; const see = () => { if (!on) return; if (!has()) return void setTimeout(see, 1); on = false; setTimeout(() => void window.__TAURI_INTERNALS__.invoke('plugin:window|close', { label: 'main' }), ${after}) }; see() })()`)
      for (const c of ' ' + word) await t.key(c).catch(() => {}) // The last answers can stay away: the window goes.
      const s = Date.now(); while (alive() && Date.now() - s < 15_000) await sleep(5)
      if (alive()) { wrong.push([i, where, 'did not quit']); put({ i, where, after, wrong: 'did not quit' }); spawnSync('import', ['-window', 'root', join(dir, `stays-${i}.png`)]); if (wrong.length > 4) throw new Error('Quit does not work here'); process.kill(w.pid, 9); await sleep(500) }
      else ends.push(Date.now() - s)
      await w.again(); await t.until(`!!document.querySelector('textarea')`, 'the page after the new start', 40_000)
      const have = where === 'box' ? await t.run(`Object.entries(localStorage).filter(([k]) => /^draft:/.test(k)).map(([, v]) => v).join('|')`) : await t.run(kept)
      tried[where]++; const ok = have.includes(word); if (!ok) lost[where]++
      put({ i, where, after, word, kept: ok, ...(!ok && { has: have.slice(-160) }), gone: ends.at(-1) })
      // The person sees it too, not only the database: looked at every tenth time.
      if (ok && i % 10 < 2) { if (!(await t.run(`!!(${BOX})`))) { await t.run(`(${LAST}).click()`); await t.until(`!!(${BOX})`, 'the chat', 40_000) } if (where === 'file') await editor(); await t.until(where === 'box' ? `(${BOX}).value.includes(${str(word)})` : `${ED}.innerText.includes(${str(word)})`, `${word} on the screen`, 10_000) }
    }
  } catch (e) { put({ broke: e.message.slice(0, 500) }); try { await w.shot(join(dir, 'broke.png')); writeFileSync(join(dir, 'broke.txt'), await t.text()) } catch { /* no page */ } spawnSync('import', ['-window', 'root', join(dir, 'broke-screen.png')]); process.exitCode = 1 }
}, { SAVRION_POS: undefined }, undefined, { programs })
ends.sort((a, b) => a - b); console.log(`RESULT ${name}: message box lost ${lost.box} of ${tried.box}, file lost ${lost.file} of ${tried.file}, starts that went wrong ${str(wrong)}, from the last key to gone ${ends[0]} to ${ends.at(-1)} ms`)
