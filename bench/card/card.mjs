// Only a try-out, never to merge: one start of the real window on Linux, the same steps each time: node bench/card/card.mjs <programs> <out> <way> <round>
// way: `now` (WebKit as it is), `auto` (Savrion finds out by itself), `own` (the person switched it off). Memory, drawing, and pictures of the whole screen.
import { execFileSync, spawnSync } from 'node:child_process'
import { appendFileSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { helpers, shop, sleep, str } from '../../ui/test/e2e/lib.mjs'
import { withWindow } from '../../ui/test/window/kit.mjs'
import { tag } from '../soak/words.mjs'

const [, , programs, out, way, round] = process.argv, here = import.meta.dirname, dir = join(out, `${way}-${round}`), wayland = !!process.env.WAYLAND_DISPLAY; mkdirSync(dir, { recursive: true })
const put = (x) => { const l = str({ way, round: +round, ...x }); console.log(l); appendFileSync(join(out, 'card.jsonl'), l + '\n') }
const var_ = { now: { WEBKIT_DISABLE_DMABUF_RENDERER: '0' }, auto: {}, own: { WEBKIT_DISABLE_DMABUF_RENDERER: '1' } }[way]
const seed = ({ data, top }) => { writeFileSync(join(data, 'agents.json'), str({ own: [{ id: 'soak', name: 'Soak', command: `"${process.execPath}" "${join(here, '../soak/agent.mjs')}" "${join(top, 'agent.txt')}" "${join(top, 'agent-chats')}"`, on: true }] })); writeFileSync(join(top, 'agent.txt'), ''); return var_ }
const page = () => +execFileSync('pgrep', ['-f', 'WebKitWebProcess'], { encoding: 'utf8' }).trim().split('\n')[0]
const memory = (pid) => { const f = Object.fromEntries([...readFileSync(`/proc/${pid}/smaps_rollup`, 'utf8').matchAll(/^(\w+): +(\d+) kB/gm)].map((m) => [m[1], +m[2]])); return { own: Math.round((f.Private_Clean + f.Private_Dirty) / 1024), with_share: Math.round(f.Pss / 1024), all: Math.round(f.Rss / 1024) } }
const busy = (pid) => { const f = readFileSync(`/proc/${pid}/stat`, 'utf8').split(') ')[1].split(' '); return (+f[11] + +f[12]) * 10 }
const picture = (name) => { const r = wayland ? spawnSync('grim', [join(dir, name + '.png')], { encoding: 'utf8' }) : spawnSync('import', ['-window', 'root', join(dir, name + '.png')], { encoding: 'utf8' }); if (r.status !== 0) put({ no_picture: name, why: r.stderr }) }
const t0 = Date.now()
await withWindow(() => '<!doctype html>', async (w) => {
  const t = helpers(w), pid = page(), has = (x) => `[...document.querySelectorAll('[data-chat]')].some((c) => c.innerText.includes(${str(x)}))`
  put({ what: 'started', ms: Date.now() - t0, vars: readFileSync(`/proc/${w.pid}/environ`, 'utf8').split('\0').filter((x) => /^(WEBKIT|LIBGL|GALLIUM|MESA|GDK_BACKEND|WAYLAND)/.test(x)), threads: readdirSync(`/proc/${pid}/task`).length })
  try {
  // What a page can ask of it.
  put({ what: 'page can', ...await t.run(`(() => { const g = (k) => !!document.createElement('canvas').getContext(k); return { webgl: g('webgl'), webgl2: g('webgl2'), blur_behind: CSS.supports('backdrop-filter', 'blur(1px)'), size: [innerWidth, innerHeight, devicePixelRatio] } })()`) })
  await t.run(`(() => { const s = document.createElement('style'); s.textContent = '*, *::before, *::after { animation: none !important; transition: none !important; caret-color: transparent !important }'; s.id = 'still'; document.head.append(s) })()`)
  await sleep(12_000); put({ what: 'at rest, start', ...memory(pid) }); picture('start')
  // A piece with everything that a card draws by itself elsewhere: blur behind, 3D, a mask, blending, a shadow, moving layers.
  await t.run(`(() => { const d = document.createElement('div'); d.id = 'hard'; d.style.cssText = 'position:fixed;inset:0;z-index:99999;background:linear-gradient(90deg,#f33,#3f3,#33f)'; d.innerHTML = '<div style="position:absolute;left:80px;top:80px;width:240px;height:160px;backdrop-filter:blur(18px);background:#fff4;border-radius:24px"></div><p style="position:absolute;left:100px;top:70px;font-size:40px;z-index:-1">behind the glass</p><div style="position:absolute;left:380px;top:80px;width:240px;height:160px;perspective:400px"><div style="width:100%;height:100%;background:#000;transform:rotateY(45deg)"></div></div><div style="position:absolute;left:680px;top:80px;width:240px;height:160px;background:#000;-webkit-mask:linear-gradient(#000,transparent)"></div><div style="position:absolute;left:80px;top:320px;width:240px;height:160px;background:#ff0;mix-blend-mode:difference"></div><div style="position:absolute;left:380px;top:320px;width:240px;height:160px;background:#fff;box-shadow:0 20px 60px #000"></div><div style="position:absolute;left:680px;top:320px;width:240px;height:160px;background:#fff;opacity:.5;will-change:transform;transform:translateX(20px) scale(1.1)"></div>'; document.body.append(d) })()`)
  await sleep(1500); picture('hard'); await t.run(`document.getElementById('hard').remove()`)
  await t.engine('away.set', { waits: true }); const repo = shop(join(w.top, 'shop')); await t.folder(repo, 'shop'); await t.model('Soak', 'Soak one'); await t.mode('Full access'); if (await t.run(`!!document.querySelector('.menu')`)) await t.key('Escape')
  let n = 0
  const label = () => t.run(`document.querySelector('[aria-label^="Model:"]')?.ariaLabel ?? ''`)
  // A new task can begin with another agent or folder than the last one had.
  const ready = async () => {
    if (!(await t.run(`document.querySelector('button[data-folder]')?.ariaLabel === 'Folder: shop'`))) { await t.click('button[data-folder]'); await t.click('.menu .mi', 'shop'); await sleep(200) }
    if (!(await label()).includes('Soak one')) { await t.model('Soak', 'Soak one'); await sleep(200) } if (!(await label()).includes('Setting: Full access')) await t.mode('Full access')
    if (await t.run(`!!document.querySelector('.menu')`)) { await t.key('Escape'); await sleep(200) }
  }
  const ask = async (kind, size) => { await t.key('n', { ctrl: true }); await t.until(`!!document.querySelector('.start textarea')?.checkVisibility()`, 'the start screen'); await sleep(300); await ready(); const text = `${tag(++n)} soak ${kind}${size ? ' ' + size : ''}`; await t.say(text); return n }
  const ends = (k) => t.until(has(`The end of ${tag(k, 'a')}.`), 'the end of ' + tag(k), 120_000)
  for (const [kind, size] of [['visual'], ['stream', 40], ['long', 300], ['visual'], ['steps'], ['long', 200], ['stream', 40], ['file'], ['long', 400]]) await ends(await ask(kind, size))
  await sleep(1500); picture('chat-end')
  put({ what: 'nine chats', ...memory(pid) })
  const during = async (f) => { const b = busy(pid), s = Date.now(), l = (await f()).slice(2).sort((x, y) => x - y), ms = Date.now() - s; return { frames: l.length, middle: Math.round(l[l.length >> 1]), most95: Math.round(l[Math.floor(l.length * .95)]), worst: Math.round(l.at(-1)), page_busy: Math.round(100 * (busy(pid) - b) / ms) } }
  for (let i = 0; i < 3; i++) { put({ what: 'scrolling', ...await during(async () => { await t.run(`(() => { window.drew = null; const c = document.querySelector('[data-chat]'), all = []; let last = performance.now(), n = 0; const go = (now) => { all.push(now - last); last = now; c.scrollTop -= 40; ++n < 240 ? requestAnimationFrame(go) : (window.drew = all) }; requestAnimationFrame(go) })()`); await t.until('!!window.drew', 'the scrolling', 60_000); return t.run('window.drew') }) }); await t.run(`(() => { const c = document.querySelector('[data-chat]'); c.scrollTop = c.scrollHeight })()`); await sleep(400) }
  const keys = []; for (let i = 0; i < 12; i++) { await t.run(`(() => { window.hit = null; document.activeElement?.blur(); document.querySelector('[data-chat]')?.closest('body').querySelector('textarea:not([hidden])')?.focus(); addEventListener('keydown', () => { const s = performance.now(); requestAnimationFrame(() => { const c = new MessageChannel(); c.port1.onmessage = () => { window.hit = performance.now() - s }; c.port2.postMessage(0) }) }, { once: true, capture: true }) })()`); await t.key('a'); await t.until('window.hit !== null', 'the key'); keys.push(Math.round(await t.run('window.hit'))) } put({ what: 'a key, ms', keys: keys.sort((a, b) => a - b), middle: keys[6] }); for (let i = 0; i < 12; i++) await t.key('Backspace')
  // Looking around: the charts, the search with its blur, Settings, Overview.
  await t.key('k', { ctrl: true }); await t.until(`document.activeElement?.matches('.find-h input')`, 'the search'); await sleep(1500); picture('search'); await t.key('Escape'); await sleep(500)
  const rows = await t.run(`[...document.querySelectorAll('.nav.task')].map((e) => e.dataset.key)`), first = rows.at(-1); await t.click(`.nav.task[data-key="${first}"]`); await sleep(1500); picture('charts')
  await t.click('.side > .nav', 'Overview'); await sleep(1500); picture('overview')
  await t.click('.side-b .nav', 'Settings'); await sleep(1500); picture('settings'); await t.key('n', { ctrl: true }); await sleep(800)
  await t.run(`document.getElementById('still').remove()`)
  const k = await ask('stream', 60); await t.until(has(`${tag(k, 'a')} line 4 `), 'the first lines', 60_000)
  put({ what: 'words arriving', ...await during(async () => { await t.run(`(() => { window.drew = []; window.drawing = true; let last = performance.now(); const go = (now) => { window.drew.push(now - last); last = now; if (window.drawing) requestAnimationFrame(go) }; requestAnimationFrame(go) })()`); await sleep(6000); await t.run('window.drawing = false'); return t.run('window.drew') }) })
  await ends(k); const last = await t.run(`[...document.querySelectorAll('.nav.task')].filter((e) => e.checkVisibility()).map((e) => e.dataset.key)`); for (let i = 0; i < 3; i++) for (const r of last) { await t.click(`.nav.task[data-key="${r}"]`); await sleep(500) }
  await sleep(12_000); put({ what: 'at rest, end', ...memory(pid), window: memory(w.pid).own, engine_vars: w.engines().map((e) => readFileSync(`/proc/${e}/environ`, 'utf8').split('\0').filter((x) => /^WEBKIT/.test(x))) })
  const has_ = (id) => { try { return readFileSync(`/proc/${id}/environ`, 'utf8').split('\0').filter((x) => /^WEBKIT_DISABLE/.test(x)) } catch { return 'gone' } }, agents = spawnSync('pgrep', ['-f', 'soak/agent.mjs'], { encoding: 'utf8' }).stdout.trim().split('\n').filter(Boolean)
  put({ what: 'who has the variable', engines: w.engines().map(has_), agents: agents.map(has_) })
  put({ what: 'errors', wrong: await t.main.wrong() })
  } catch (e) { picture('broke'); writeFileSync(join(dir, 'broke.txt'), await t.text().catch(() => 'no page') + '\n\nThe agent:\n' + readFileSync(join(w.top, 'agent.txt'), 'utf8')); throw e }
}, { SAVRION_FAKE_SPEED: '4' }, seed, { programs, lost: (logs) => { for (const f of Object.values(logs)) try { console.log(readFileSync(f, 'utf8').slice(-1500)) } catch { /* none */ } } }).catch((e) => { put({ what: 'BROKE', why: e.message.slice(0, 600) }); process.exitCode = 1 })
