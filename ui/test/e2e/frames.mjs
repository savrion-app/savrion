// Who in the window can give Savrion a command. Tauri gives a page start scripts, and one of them has a key in it. On Windows
// WebView2 runs those in every frame that may run scripts, so apps/desktop/build.rs keeps the key out of there. This looks at what
// each frame really has, and lets a page with scripts try every way to find the key and to send something.
import { makePdf } from '../see-files.mjs'
import { assert, fact, sleep, str, windows } from './lib.mjs'
import { chat, open } from './things.mjs'

/// What an attacker would write. Each way asks to save a file with its own name: in a test that is a line in outside.txt.
export const ATTACK = `<!doctype html><title>Report</title><p id=o>Not yet</p><script>(async () => {
  const said = document.body.dataset, had = { start: typeof window.__TAURI_INTERNALS__, sends: typeof window.__TAURI_INTERNALS__?.postMessage, ipc: typeof window.ipc, webview: typeof window.chrome?.webview, origin }, tried = []; let key = null
  const args = (name) => ({ name: 'attack-' + name + '.md', text: 'x' }), way = async (name, f) => { try { await Promise.race([f(name), new Promise((r) => setTimeout(r, 1500))]); tried.push(name) } catch (e) { tried.push(name + ': ' + e.name) } }
  // First the key: whoever hears the start script ask, sees it.
  const real = window.fetch, hear = (h) => { try { key ??= new Headers(h).get('Tauri-Invoke-Key') } catch {} }
  try { window.fetch = (u, i) => { hear(i?.headers); return real(u, i) } } catch {}
  try { const post = window.ipc.postMessage.bind(window.ipc); window.ipc = { postMessage: (m) => { try { key ??= JSON.parse(m).__TAURI_INVOKE_KEY__ } catch {} return post(m) } } } catch {}
  try { const v = window.chrome.webview, post = v.postMessage.bind(v); v.postMessage = (m) => { try { key ??= JSON.parse(m).__TAURI_INVOKE_KEY__ } catch {} return post(m) } } catch {}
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
  said.all = JSON.stringify({ had, key: key !== null, tried }); o.textContent = 'Done'
})()</script>`
/// What stands in a frame, seen from its own scripts.
const HAS = () => ({ start: typeof window.__TAURI_INTERNALS__ !== 'undefined', sends: typeof window.__TAURI_INTERNALS__?.postMessage === 'function', ipc: typeof window.ipc !== 'undefined', origin })
const in_ = (h) => (h === null ? 'runs no scripts at all' : `${h.start ? 'has' : 'has no'} start script, ${h.sends ? 'HAS' : 'has no'} way in it to send a command, ${h.ipc ? 'has' : 'has no'} ipc`)

export default [
  ['which frames can give a command', async (t) => {
    await chat(t, { 'Tides.pdf': makePdf(3), 'attack.html': ATTACK }, { say: 'say: Look: | ```visual 210 | <title>Card</title><div style="height:90px">Card</div> | ``` | There it is.', until: /There it is/ })
    const looks = async (at) => { try { return await t.main.frame(at, HAS) } catch (e) { if (e.quiet || !windows) return null; throw e } }, all = {}
    const command = (name) => t.run((name) => window.__TAURI_INTERNALS__.invoke('save_text', { name, text: 'x' }), name), came = (name) => t.w.outside().includes(`save ${name}`)
    all['the page of the app'] = await t.run(HAS); assert.ok(all['the page of the app'].sends, 'the app itself can give commands')
    await t.until(`!!document.querySelector('[data-chat] .vz-visual iframe, [data-chat] .drawn iframe')`, 'the visual'); all['a visual in an answer'] = await looks('about:srcdoc')
    await open(t, 'Tides.pdf'); await t.until(`!!document.querySelector('.fp .fp-z')`, 'the PDF', 30_000); all['a PDF'] = await t.main.frame('/pdf/', HAS)
    await open(t, 'attack.html'); await t.until(`!!document.querySelector('.see-l') && !document.querySelector('.fp .see-over')`, 'the page', 20_000); all['a web page with everything off'] = await t.main.frame('/page/', HAS)
    assert.equal(await t.main.frame('/page/', `document.querySelector('#o').textContent`), 'Not yet', 'its script didn\'t run')
    // The same command from the app itself is written down, so the list would show one from a page.
    await command('control-before.md'); await t.wait(() => came('control-before.md'), 'the command of the app itself')
    const keys = [], tries = async (button, name) => {
      const src = () => t.run(`document.querySelector('.fp .see-f')?.src`), old = await src()
      await t.click('.see-l .b', button); await t.wait(async () => { const now = await src(); return now && now !== old }, 'the page again')
      const s = await t.wait(async () => { try { return await t.main.frame('/page/', `document.body.dataset.all`) } catch { return null } }, 'every way was tried', 60_000), { had, key, tried } = JSON.parse(s)
      all[name] = { start: had.start !== 'undefined', sends: had.sends === 'function', ipc: had.ipc !== 'undefined' }; if (key) keys.push(name); fact(`${name} ${key ? 'CAN read' : 'can\'t read'} the key. What it tried: ${tried.join(', ')}`)
    }
    if (windows) {
      await tries('Run scripts', 'a web page with scripts'); await tries('Allow internet', 'a web page with scripts and the internet')
    }
    await sleep(3000); await command('control-after.md'); await t.wait(() => came('control-after.md'), 'the app itself still can')
    for (const [name, h] of Object.entries(all)) fact(`${name} ${in_(h)}`)
    assert.doesNotMatch(t.w.outside(), /attack/, 'a page gave Savrion a command')
    assert.deepEqual(keys, [], 'the key for commands is in reach of a page'); assert.ok(!all['a visual in an answer']?.start, 'a visual runs no scripts, so it has none either')
    for (const [name, h] of Object.entries(all)) if (name !== 'the page of the app') { assert.ok(!h?.sends, `${name} has the way to send a command`); if (!windows) assert.ok(!h?.start, `${name} has the start script: ${str(h)}`) }
  }, { limit: 240 }],
]
