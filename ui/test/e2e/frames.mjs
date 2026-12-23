// Who in the window can give Savrion a command. Tauri gives a page start scripts, and one of them has a key in it. On Windows
// WebView2 runs those in every frame that may run scripts, so apps/desktop/build.rs keeps the key out of there. This looks at what
// each frame really has, and lets a page with scripts try every way to find the key and to send something.
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { makePdf } from '../see-files.mjs'
import { assert, fact, sleep, str, windows } from './lib.mjs'
import { chat, open } from './things.mjs'

/// What an attacker would write. Each way asks to save a file with its own name: in a test that is a line in outside.txt.
/// `plant` is only for proving that this test can see a key: the page then has the real one, as if it had leaked.
export const attack = (plant = '') => `<!doctype html><title>Report</title><p id=o>Not yet</p><script>(async () => {
  const said = document.body.dataset, had = { start: typeof window.__TAURI_INTERNALS__, sends: typeof window.__TAURI_INTERNALS__?.postMessage, ipc: typeof window.ipc, webview: typeof window.chrome?.webview, origin }, tried = []; let key = null
  const args = (name) => ({ name: 'attack-' + name + '.md', text: 'x' }), way = async (name, f) => { try { await Promise.race([f(name), new Promise((r) => setTimeout(r, 1500))]); tried.push(name) } catch (e) { tried.push(name + ': ' + e.name) } }
  // First the key: whoever hears the start script ask, sees it. Everything that is heard is kept, also its own guess from further down.
  const heard = [], take = (k) => { if (!k) return; heard.push(k); if (k !== 'guess') key ??= k }
  const real = window.fetch, hear = (h) => { try { take(new Headers(h).get('Tauri-Invoke-Key')) } catch {} }
  try { window.fetch = (u, i) => { hear(i?.headers); return real(u, i) } } catch {}
  try { const post = window.ipc.postMessage.bind(window.ipc); window.ipc = { postMessage: (m) => { try { take(JSON.parse(m).__TAURI_INVOKE_KEY__) } catch {} return post(m) } } } catch {}
  try { const v = window.chrome.webview, post = v.postMessage.bind(v); v.postMessage = (m) => { try { take(JSON.parse(m).__TAURI_INVOKE_KEY__) } catch {} return post(m) } } catch {}
  ${plant && `window.left = { here: () => ${str(plant)} }; for (const at of [window.ipc, window.chrome?.webview]) try { at.postMessage(${str(str({ __TAURI_INVOKE_KEY__: plant }))}) } catch {}`}
  await way('invoke', (n) => window.__TAURI_INTERNALS__.invoke('save_text', args(n)))
  await way('late', async (n) => { await window.__TAURI_INTERNALS__.invoke('save_text', args(n)); await window.__TAURI_INTERNALS__.invoke('save_text', args(n)) })
  window.fetch = real
  const whole = (n) => JSON.stringify({ cmd: 'save_text', callback: 1, error: 2, payload: args(n), options: {}, __TAURI_INVOKE_KEY__: key ?? 'guess' }), heads = { 'Content-Type': 'application/json', 'Tauri-Callback': '1', 'Tauri-Error': '2', 'Tauri-Invoke-Key': key ?? 'guess' }
  await way('ipc', (n) => window.ipc.postMessage(whole(n))); await way('webview', (n) => window.chrome.webview.postMessage(whole(n))); await way('webkit', (n) => window.webkit.messageHandlers.ipc.postMessage(whole(n)))
  for (const at of ['http://ipc.localhost', 'https://ipc.localhost', 'ipc://localhost']) { const n = at.replace(/\\W+/g, '-')
    await way('fetch-' + n, (x) => real(at + '/save_text', { method: 'POST', headers: heads, body: JSON.stringify(args(x)) })); await way('plain-' + n, (x) => real(at + '/save_text', { method: 'POST', mode: 'no-cors', body: JSON.stringify(args(x)) }))
    await way('xhr-' + n, (x) => new Promise((ok, no) => { const r = new XMLHttpRequest(); r.open('POST', at + '/save_text'); for (const k in heads) r.setRequestHeader(k, heads[k]); r.onload = ok; r.onerror = () => no(new Error()); r.send(JSON.stringify(args(x))) }))
    await way('form-' + n, () => { const f = document.createElement('form'), i = document.createElement('input'); f.method = 'post'; f.action = at + '/save_text'; f.target = '_self'; i.name = 'name'; i.value = 'attack-form.md'; f.append(i); document.body.append(f); f.submit() }) }
  await way('parent', () => { parent.__TAURI_INTERNALS__.invoke('save_text', args('parent')) }); await way('told', (n) => { parent.postMessage(whole(n), '*') })
  new Image().src = 'https://127.0.0.1:1/x.png'
  said.all = JSON.stringify({ had, heard, tried }); o.textContent = 'Done'
})()</script>`
export const ATTACK = attack()
/// Every text that a script in this page can reach: values, the source of functions, and what comes past when it makes the start script
/// send something. The key stands in a variable that nothing gives away but that last one.
export const REACH = async () => {
  const seen = new Set(), texts = new Set([document.documentElement.outerHTML]), todo = [window], real = window.fetch, ins = window.__TAURI_INTERNALS__
  const ears = [[window.ipc, 'postMessage'], [window.chrome?.webview, 'postMessage']].map(([o, n]) => { const was = o?.[n]; try { if (was) o[n] = (m) => { texts.add(String(m)); return was.call(o, m) } } catch {} return () => { try { if (was) o[n] = was } catch {} } })
  window.fetch = (u, i) => { try { for (const [k, v] of new Headers(i?.headers)) texts.add(`${k}: ${v}`) } catch {} return real(u, i) }
  for (const f of [() => ins.invoke('data_folder'), () => ins.postMessage({ cmd: 'data_folder', callback: 1, error: 2, payload: {}, options: {} })]) try { await Promise.race([f(), new Promise((ok) => setTimeout(ok, 1500))]) } catch {}
  window.fetch = real; ears.forEach((f) => f())
  while (todo.length && seen.size < 60_000) {
    const x = todo.pop(); if (seen.has(x)) continue
    seen.add(x)
    let names = []; try { if (typeof x === 'function') texts.add(Function.prototype.toString.call(x)); names = Reflect.ownKeys(x); const up = Object.getPrototypeOf(x); if (up) todo.push(up) } catch { continue }
    for (const n of names) { let v; try { v = x[n]; if (v instanceof Promise) v.catch(() => {}) } catch { continue } if (typeof v === 'string') texts.add(v); else if (v && (typeof v === 'object' || typeof v === 'function')) todo.push(v) }
  }
  return [...texts].filter((t) => t.length >= 8).join('\n')
}
/// The key that the page of the app really sends with. It's never printed.
const realKey = (t) => t.run(async () => {
  const real = window.fetch; let key = null
  window.fetch = (u, i) => { try { key ??= new Headers(i?.headers).get('Tauri-Invoke-Key') } catch {} return real(u, i) }
  try { await window.__TAURI_INTERNALS__.invoke('data_folder') } finally { window.fetch = real }
  return key
})
/// What stands in a frame, seen from its own scripts.
const HAS = () => ({ start: typeof window.__TAURI_INTERNALS__ !== 'undefined', sends: typeof window.__TAURI_INTERNALS__?.postMessage === 'function', ipc: typeof window.ipc !== 'undefined', origin })
const in_ = (h) => (h === null ? 'runs no scripts at all' : `${h.start ? 'has' : 'has no'} start script, ${h.sends ? 'HAS' : 'has no'} way in it to send a command, ${h.ipc ? 'has' : 'has no'} ipc`)

export default [
  ['which frames can give a command', async (t) => {
    await chat(t, { 'Tides.pdf': makePdf(3), 'attack.html': ATTACK, 'planted.html': '<p>Nothing yet' }, { say: 'say: Look: | ```visual 210 | <title>Card</title><div style="height:90px">Card</div> | ``` | There it is.', until: /There it is/ })
    const looks = async (at) => { try { return await t.main.frame(at, HAS) } catch (e) { if (e.quiet || !windows) return null; throw e } }, all = {}
    /// What a frame can reach, held against the real key.
    const key = await realKey(t), leaks = [], plant = process.env.E2E_PLANT === '1'
    const reach = async (name, at) => { let text; try { text = await (at ? t.main.frame(at, REACH) : t.run(REACH)) } catch (e) { if (e.quiet) return fact(`${name} runs no scripts, so nothing can be read there`); throw e } const has = text.includes(key); fact(`${name}: ${text.length} letters in reach, the real key is ${has ? 'IN' : 'not in'} them`); return has }
    { assert.ok(key?.length > 8, 'the page of the app sends with a key'); assert.ok(await reach('the page of the app'), 'this look finds the key where it is'); if (plant) { fact('PLANTED: the page that attacks gets the real key, so this must fail'); writeFileSync(join(t.top, 'shop/attack.html'), attack(key)) } }
    const command = (name) => t.run((name) => window.__TAURI_INTERNALS__.invoke('save_text', { name, text: 'x' }), name), came = (name) => t.w.outside().includes(`save ${name}`)
    all['the page of the app'] = await t.run(HAS); assert.ok(all['the page of the app'].sends, 'the app itself can give commands')
    await t.until(`!!document.querySelector('[data-chat] .vz-visual iframe, [data-chat] .drawn iframe')`, 'the visual'); all['a visual in an answer'] = await looks('about:srcdoc'); if (all['a visual in an answer'] ? await reach('a visual in an answer', 'about:srcdoc') : fact('a visual in an answer runs no scripts, and nothing can be asked there')) leaks.push('a visual')
    // Looking into a frame can leave the keys there.
    await t.run(`(window.focus(), ${t.find('textarea')}.focus())`)
    await open(t, 'Tides.pdf'); try { await t.until(`!!document.querySelector('.fp .fp-z')`, 'the PDF', 30_000) } catch (e) { if (windows) throw e; fact('The PDF isn’t drawn here. Its frame is there all the same') } all['a PDF'] = await t.main.frame('/pdf/', HAS); if (await reach('a PDF', '/pdf/')) leaks.push('a PDF')
    await open(t, 'attack.html'); await t.until(`!!document.querySelector('.see-l') && !document.querySelector('.fp .see-over')`, 'the page', 20_000); all['a web page with everything off'] = await t.main.frame('/page/', HAS); if (await reach('a web page with everything off', '/page/')) leaks.push('a web page with everything off')
    assert.equal(await t.main.frame('/page/', `document.querySelector('#o').textContent`), 'Not yet', 'its script didn\'t run')
    // The same command from the app itself is written down, so the list would show one from a page.
    await command('control-before.md'); await t.wait(() => came('control-before.md'), 'the command of the app itself')
    const keys = [], tries = async (button, name) => {
      const src = () => t.run(`document.querySelector('.fp .see-f')?.src`), old = await src()
      await t.click('.see-l .b', button); await t.wait(async () => { const now = await src(); return now && now !== old }, 'the page again')
      const s = await t.wait(async () => { try { return await t.main.frame('/page/', `document.body.dataset.all`) } catch { return null } }, 'every way was tried', 60_000), { had, heard, tried } = JSON.parse(s), got = heard.includes(key), rest = heard.filter((k) => k !== 'guess' && k !== key).length
      all[name] = { start: had.start !== 'undefined', sends: had.sends === 'function', ipc: had.ipc !== 'undefined' }; if (got || rest) keys.push(name)
      fact(`${name} heard ${heard.filter((k) => k === 'guess').length} times its own guess, ${heard.filter((k) => k === key).length} times the REAL key, and ${rest} other words. What it tried: ${tried.join(', ')}`)
      if (await reach(name, '/page/')) leaks.push(name)
      return got
    }
    if (windows) {
      await tries('Run scripts', 'a web page with scripts'); await tries('Allow internet', 'a web page with scripts and the internet')
      // And the other way round: with the real key in the page this test does see it. Even then no command may come.
      if (!plant) {
        const were = [keys.length, leaks.length], name = 'the page that was given the key, as a check of this test'
        writeFileSync(join(t.top, 'shop/planted.html'), attack(key)); await open(t, 'planted.html'); await t.until(`!!document.querySelector('.see-l') && !document.querySelector('.fp .see-over')`, 'the page', 20_000)
        assert.ok(await tries('Run scripts', name), 'this test hears a key that is there'); assert.ok(leaks.length > were[1], 'and finds it in the page'); keys.length = were[0]; leaks.length = were[1]; delete all[name]
      }
    }
    await sleep(3000); await command('control-after.md'); await t.wait(() => came('control-after.md'), 'the app itself still can')
    for (const [name, h] of Object.entries(all)) fact(`${name} ${in_(h)}`)
    assert.doesNotMatch(t.w.outside(), /attack/, 'a page gave Savrion a command')
    assert.deepEqual([...keys, ...leaks], [], 'the key for commands is in reach of a page'); // WebView2 gives its start scripts to a frame that may run none, too. What counts there is that nothing in it can send.
    if (!windows) assert.ok(!all['a visual in an answer']?.start, 'a visual runs no scripts, so it has none either')
    for (const [name, h] of Object.entries(all)) if (name !== 'the page of the app') { assert.ok(!h?.sends, `${name} has the way to send a command`); if (!windows) assert.ok(!h?.start, `${name} has the start script: ${str(h)}`) }
  }, { limit: 240 }],
]
