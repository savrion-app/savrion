// What every end-to-end flow shares: the real window and engine off screen, each flow with a fresh SAVRION_DATA.
// See README.md. A flow is `flow(name, async (t) => { ... }, options)`; a failure keeps a picture of the window and its logs.
import assert from 'node:assert/strict'
import { appendFileSync, copyFileSync, cpSync, existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { execFileSync } from 'node:child_process'
import { join } from 'node:path'
import { exe, hosted, screen, sleep, windows, withWindow } from '../window/kit.mjs'

export { assert, exe, hosted, sleep, windows }
export const root = join(import.meta.dirname, '../../..')
export const str = JSON.stringify
const OUT = process.env.E2E_OUT ?? join(import.meta.dirname, 'out')

/// A folder with a git repository of the small shop that the pretend agent knows, with one commit.
export function shop(where, { git = true } = {}) {
  cpSync(join(root, 'fixtures/shop'), where, { recursive: true })
  if (git) {
    const g = (...a) => execFileSync('git', ['-C', where, ...a], { windowsHide: true, stdio: 'pipe', env: { ...process.env, GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: join(where, '..', 'none') } })
    g('init', '-q', '-b', 'main'); g('config', 'user.name', 'Test'); g('config', 'user.email', 'test@example.invalid'); g('config', 'core.autocrlf', 'false')
    g('add', '-A'); g('commit', '-q', '-m', 'The shop')
  }
  return where
}

/// A name that Windows takes for a file.
const fileName = (name) => name.replace(/[\\/:*?"<>|]/g, '-')
/// What a run found out without being right or wrong, also on the page of the run at GitHub.
export function fact(text) {
  console.log(`     ${text}`)
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `- ${process.platform}: ${text}\n`)
}

/// How a flow ended, on the page of the run at GitHub.
export function told(name, good, seconds) {
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `- ${good ? 'ok' : '**failed**'} on ${process.platform}: ${name} (${seconds} s)\n`)
}

/// Runs one flow in a fresh window. With `E2E_KEEP=1` a good one leaves its picture and text too, to look at. `env` adds to its surroundings, `seed({ data, top, bin })` runs before it starts, `limit` is
/// how many seconds it may take, `programs` is another folder to begin with, and `old` says that those are a released version, whose page may have the wrong size.
export async function flow(name, body, { env = {}, seed, web, limit = 300, programs, old = false } = {}) {
  const started = Date.now(), out = (end) => { mkdirSync(OUT, { recursive: true }); return join(OUT, fileName(name) + end) }
  /// What the window, its engine and its test seams wrote, also when there never was a page.
  const keep = (logs) => { for (const [f, from] of Object.entries(logs)) try { copyFileSync(from, out(`.${f}`)) } catch { /* it wrote nothing */ } }
  try {
    await withWindow(web ?? (() => '<!doctype html><h1>Nothing here</h1>'), async (w) => {
      const t = helpers(w); let clock
      /// The window as it is now: the page, its text, and on Mac and Linux the whole screen. Gives what couldn't be made.
      const look = async () => {
        const missed = [], tries = async (f) => { try { await f() } catch (e) { missed.push(e.message.split('\n')[0]) } }
        await tries(() => w.shot(out('.png')))
        await tries(async () => writeFileSync(out('.txt'), `${await t.main.run('document.body.innerText')}\n\nErrors in the page:\n${(await t.main.wrong()).join('\n') || 'none'}`))
        await tries(() => w.screen(out('.screen.png')))
        return missed
      }
      try {
        await Promise.race([
          (async () => { if (old) await t.fix(); else await t.sized(); await body(t); assert.deepEqual(await t.main.wrong(), [], 'errors in the page') })(),
          new Promise((_, no) => { clock = setTimeout(() => no(new Error(`It took longer than its ${limit} seconds`)), limit * 1000) }),
        ])
      } catch (e) {
        const missed = await look()
        e.message += `\n  picture of the window: ${out('.png')}${missed.length ? `\n  (missing: ${missed.join('; ')})` : ''}`
        keep(w.logs)
        throw e
      } finally { clearTimeout(clock) }
      // A moment later, so the picture shows the page at rest and not a screen on its way out. What still shows an old one then is stuck.
      if (process.env.E2E_KEEP === '1') await sleep(1500)
      if (process.env.E2E_KEEP === '1') for (const m of await look()) console.log(`     Not kept: ${m}`)
    }, { SAVRION_FAKE_SPEED: '20', ...env }, seed, { programs, lost: (logs) => { keep(logs); if (!windows) try { mkdirSync(OUT, { recursive: true }); screen(out('.screen.png')) } catch { /* then only the words */ } } })
    const took = ((Date.now() - started) / 1000).toFixed(1)
    console.log(`ok   ${name} (${took} s)`); told(name, true, took)
    return true
  } catch (e) {
    console.log(`FAIL ${name}: ${e.stack?.includes(e.message) ? e.stack : `${e.message}\n${e.stack}`}`)
    told(name, false, ((Date.now() - started) / 1000).toFixed(1)); process.exitCode = 1
    return false
  }
}

/// What a flow can do in a window. `w`: its page as `main`, its `data` and its `top` folder.
export function helpers(w) {
  const t = {
    w, get main() { return w.main }, data: w.data, top: w.top,
    run: (...a) => w.main.run(...a),
    until: (f, what, ms) => w.main.until(f, what, ms),
    /// Every event of every chat on disk, in order of each chat.
    events: () => { const dir = join(w.data, 'chats'); return existsSync(dir) ? readdirSync(dir).flatMap((c) => { try { return readFileSync(join(dir, c, 'events.jsonl'), 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l)) } catch { return [] } }) : [] },
    /// Waits for a condition on the disk (or anything else in node).
    wait: async (f, what, ms = 20_000) => { for (const s = Date.now(); ; await sleep(50)) { const v = await f(); if (v) return v; if (Date.now() - s > ms) throw new Error('Waited too long for: ' + what) } },
    /// What list.jsonl says last about each task and project, by id.
    list: () => {
      const all = new Map(), walk = (x) => { if (!x || typeof x !== 'object') return; if (typeof x.id === 'string' && ('agent' in x || 'folder' in x)) all.set(x.id, { ...all.get(x.id), ...x }); else Object.values(x).forEach(walk) }
      try { for (const l of readFileSync(join(w.data, 'list.jsonl'), 'utf8').split('\n').filter(Boolean)) walk(JSON.parse(l)) } catch { /* none yet */ }
      return all
    },
    /// The first visible element for a selector whose label, text or title starts with `text`. A title can say more than the button does.
    find: (s, text = '') => `[...document.querySelectorAll(${str(s)})].find((e) => e.checkVisibility() && [e.ariaLabel, e.innerText, e.title].some((x) => (x ?? '').trim().startsWith(${str(text)})))`,
    /// A real click of the mouse in the middle of it.
    click: async (s, text = '', ms) => {
      await w.main.until(`!!${t.find(s, text)}`, `${s} “${text}”`, ms)
      // Where it is once it stays there: the start screen moves while the agents come in.
      const where = `(() => { const e = ${t.find(s, text)}; if (!e) return null; e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(), x = r.x + r.width / 2, y = r.y + r.height / 2; return e.contains(document.elementFromPoint(x, y)) ? [x, y] : null })()`
      let at = null
      for (let last = '', n = 0; n < 50; n++, await sleep(60)) { const now = await w.main.run(where); if (now && str(now) === last) { at = now; break } last = str(now) }
      if (!at) throw new Error(`${s} “${text}” doesn't stay in one place, or something covers it`)
      await w.main.mouse(...at)
    },
    key: (key, m) => w.main.key(key, m),
    /// Types into the visible box (the start or the chat) and sends it with Enter.
    say: async (text, { send = true } = {}) => {
      await w.main.until(`!!${t.find('textarea')}`, 'the box'); await w.main.run(`${t.find('textarea')}.focus()`)
      await w.main.type(text); if (send) await t.key('Enter')
    },
    /// A command straight to the engine, over the same bridge that the page uses (for what only a native dialog does).
    engine: (cmd, args) => w.main.run(`window.__TAURI_INTERNALS__.invoke('send', { m: JSON.stringify({ id: ${900_000 + Math.floor(Math.random() * 90_000)}, cmd: ${str(cmd)}, args: ${str(args)} }) })`),
    /// Adds the folder as a project (the folder picker is a native dialog) and chooses it on the start screen.
    folder: async (dir, name) => {
      await t.engine('project.add', { folder: dir })
      await t.click('button[data-folder]'); await t.click('.menu .mi', name)
      await t.until(`document.querySelector('button[data-folder]')?.ariaLabel === ${str('Folder: ' + name)}`, 'the folder is chosen')
    },
    /// "Ask me", "Full access", ... One menu has the model, the effort and, a step further, the setting.
    mode: async (name) => {
      await t.click('[aria-label^="Model:"]'); await t.click('.menu.models button.mode-r'); await t.click('.menu.modes button.mode', name)
      await t.until(`!!document.querySelector(${str(`[aria-label$=". Setting: ${name}"]`)})`, 'the setting ' + name)
    },
    /// Chooses a model of one agent in the composer's model menu, by the heading of that agent.
    model: async (agent, model) => {
      for (let i = 0; i < 5 && !(await w.main.run(`!!document.querySelector('.menu.models')`)); i++) { await t.click('[aria-label^="Model:"]'); await sleep(200) }
      const at = await t.until(`(() => { for (const g of document.querySelectorAll('.menu.models .pk-g')) { if (!(g.getAttribute('aria-label') ?? '').includes(${str(agent)})) continue; for (const e of g.querySelectorAll('[role=option]')) if (e.querySelector('b')?.innerText === ${str(model)}) { e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] } } })()`, `${model} of ${agent}`)
      await w.main.mouse(...at); await sleep(150)
      if (await w.main.run(`!!document.querySelector('.menu.models')`)) await t.key('Escape') // It stays open for the effort.
    },
    /// The open task, from the sidebar.
    task: () => w.main.run(`document.querySelector('.nav.task.on')?.dataset.key`),
    text: () => w.main.run('document.body.innerText'),
    /// 0.1.1 draws its page 9 times too large in WebKit. Puts that right from outside, for a test of something else, and says so.
    fix: async () => {
      try { await t.sized() } catch (e) {
        fact(`The old version can't be used as it is: ${e.message}. This test corrects that page from outside`)
        await w.main.run(() => { const s = document.createElement('style'); s.textContent = ':root { font-size: 1px !important }'; document.head.append(s) }); await sleep(500); await t.sized()
      }
    },
    /// The page has the size it is drawn for. In WebKit it was once 9 times too large, with every word of it still there.
    sized: async () => {
      const [rem, side, wide] = await w.main.run(`(() => { const e = document.createElement('i'); e.style.cssText = 'position:absolute;width:100rem'; document.body.append(e); const r = e.getBoundingClientRect().width; e.remove(); return [r / 100, document.querySelector('.side')?.getBoundingClientRect().width ?? 0, innerWidth] })()`)
      assert.ok(rem > 0.8 && rem < 1.6 && side < wide * 0.7, `the page has the wrong size: 1rem is ${rem} px, and the sidebar ${side} of ${wide} px`)
    },
    shot: async (name) => { mkdirSync(OUT, { recursive: true }); await w.shot(join(OUT, fileName(name) + '.png')) },
  }
  return t
}
