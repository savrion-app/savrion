// Drives the installed Edge over a pipe, without a test package. Always headless, one browser at a time,
// with its own temporary profile. Browser and profile are gone at the end, also when a test fails or is stopped.
import { spawn, spawnSync } from 'node:child_process'
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { extname, join, normalize, resolve } from 'node:path'

const root = resolve(process.env.SAVRION_DEMO ?? join(import.meta.dirname, '../node_modules/.demo'))
const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.png': 'image/png', '.woff2': 'font/woff2', '.wasm': 'application/wasm' }
const exe = ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Microsoft/Edge/Application/msedge.exe', '/usr/bin/microsoft-edge', '/usr/bin/google-chrome'].find(existsSync)
export const wait = (ms) => new Promise((r) => setTimeout(r, ms))

const alive = (pid) => { try { process.kill(pid, 0); return true } catch (e) { return e.code === 'EPERM' } }

/// At most two test browsers on this computer at once (SAVRION_EDGES changes it): each takes up to 1.5 GB. The next one waits
/// for a place. A place whose test crashed is free again.
async function place() {
  const most = Math.max(1, Number(process.env.SAVRION_EDGES) || 2)
  for (let told = false; ; await wait(300 + Math.random() * 300)) {
    for (let i = 0; i < most; i++) {
      const f = join(tmpdir(), `savrion-edge-place-${i}`)
      try { writeFileSync(f, String(process.pid), { flag: 'wx' }); return () => { try { rmSync(f, { force: true }) } catch { /* gone already */ } } } catch { /* taken */ }
      try { const by = +readFileSync(f, 'utf8'); if (by ? !alive(by) : Date.now() - statSync(f).mtimeMs > 5000) rmSync(f, { force: true }) } catch { /* just given back */ }
    }
    if (!told) { told = true; console.error('Waiting for another browser test to finish') }
  }
}

/// `csp`: the page comes with the policy of the real window. `apart`: a frame can get a program of its own, as in the real window.
/// `limit`: how many milliseconds one request to the browser may take. Only the test of that limit changes it.
/// `more`, in `how`: answers addresses that the demo doesn't have. Gives true when it did. Also hears of every page, to add headers to it.
export async function withEdge(use, how = {}) {
  if (!exe) throw new Error('Edge is needed for this test')
  const free = await place()
  process.once('exit', free)
  try { await drive(use, how) } finally { free(); process.off('exit', free) }
}
async function drive(use, how) {
  const slow = { files: null, held: [] }
  /// What became of each request for a part of the page, by its address: for when the browser says that one failed.
  const served = new Map()
  // Only this computer can reach it, and only while the test runs.
  const serve = (q, a) => {
    if (q.url.startsWith('/assets/')) {
      const at = `http://${q.headers.host}${q.url}`, began = Date.now(), say = (what) => served.set(at, `${what} after ${Date.now() - began} ms`)
      served.set(at, 'has it, without an answer yet'); a.on('finish', () => say(`answered ${a.statusCode}`)); a.on('close', () => { if (!a.writableFinished) say(`lost the connection before its answer was out (${a.headersSent ? a.statusCode : 'nothing sent'})`) })
    }
    if (how.more?.(q, a, new URL(q.url, 'http://x'))) return
    const p = join(root, normalize(decodeURIComponent(new URL(q.url, 'http://x').pathname)).replace(/^[\\/]$/, 'index.html'))
    if (!p.startsWith(root) || !existsSync(p)) return a.writeHead(404).end()
    const give = () => a.writeHead(200, { 'content-type': types[extname(p)] ?? 'application/octet-stream', ...(how.csp ? { 'content-security-policy': how.csp } : {}) }).end(readFileSync(p))
    if (slow.files?.test(p)) slow.held.push(give); else give()
  }
  // pagehide writes from an old screen can arrive after Storage.clearDataForOrigin.
  // Rotate a few local origins so a fresh screen doesn't share storage with its predecessor.
  const sites = []
  let site = -1
  // The number of this process is in the name, so that the next test can clean up after one that crashed.
  for (const f of readdirSync(tmpdir())) { const m = /^savrion-ui-(?:(\d+)-)?/.exec(f); if (m && !(m[1] && alive(+m[1])) && (m[1] || Date.now() - statSync(join(tmpdir(), f)).mtimeMs > 3.6e6)) try { rmSync(join(tmpdir(), f), { recursive: true, force: true }) } catch { /* still open somewhere */ } }
  const profile = mkdtempSync(join(tmpdir(), `savrion-ui-${process.pid}-`))
  // Edge talks through a pipe instead of a port: nothing else on this computer can reach it, and it closes by itself when this process is gone.
  // Without the skip, Edge starts itself a second time, and that one would stay behind after the test.
  // Test machines have motion off, and then nobody sees a fault of something that moves. A test that wants it off says so with `p.media`.
  const edge = spawn(exe, ['--headless=new', '--edge-skip-compat-layer-relaunch', '--remote-debugging-pipe', `--user-data-dir=${profile}`, '--no-first-run', '--no-default-browser-check', '--disable-extensions', '--disable-sync', '--disable-background-networking', '--disable-component-update', '--disable-features=msEdgeSidebarV2,Translate', '--force-color-profile=srgb', '--force-prefers-no-reduced-motion', ...(how.apart ? [] : ['--renderer-process-limit=1']), 'about:blank'], { windowsHide: true, stdio: ['ignore', 'ignore', 'pipe', 'pipe', 'pipe'] })
  // What it said last goes along in the error when it closes by itself. On a test machine with Ubuntu 24.04 it says that it has no sandbox:
  // `sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0` in the job lets it make one. Never start it without its sandbox.
  let heard = ''; edge.stderr.setEncoding('utf8'); edge.stderr.on('data', (d) => { heard = (heard + d).slice(-20_000) }); edge.stderr.on('error', () => {}); edge.stderr.unref?.()
  const closed = () => { const l = heard.split(/\r?\n/).filter((x) => x.trim()), why = l.filter((x) => x.includes(':FATAL:')); return new Error(`Edge closed by itself. It said last: ${(why.length ? why : l.slice(-8)).join('\n') || 'nothing'}`) }
  let gone = false
  edge.on('exit', () => { gone = true })
  const end = () => {
    if (!gone && process.platform === 'win32') spawnSync('taskkill', ['/PID', String(edge.pid), '/T', '/F'], { windowsHide: true, stdio: 'ignore' })
    else if (!gone) edge.kill('SIGKILL')
    for (let i = 0; i < 80; i++) try { rmSync(profile, { recursive: true, force: true }); break } catch { Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 100) }
  }
  const stop = () => process.exit(1)
  process.once('exit', end); process.once('SIGINT', stop); process.once('SIGTERM', stop)
  try {
    const open = new Map(), errors = [], hooks = new Map(), out = edge.stdio[3], on = edge.stdio[4]
    let n = 0, crashed, loaded = () => {}, session, rest = '', left = -1
    const cdp = (method, params = {}, at = session) => new Promise((ok, no) => {
      if (gone) return no(closed())
      open.set(++n, { ok, no, at }); out.write(JSON.stringify({ id: n, method, params, ...(at && !method.startsWith('Target.') ? { sessionId: at } : {}) }) + '\0')
    })
    out.on('error', () => {}); edge.on('exit', () => setTimeout(() => { const e = closed(); for (const w of open.values()) w.no(e) }, 200)) // its last words can come just after it
    on.setEncoding('utf8'); on.on('data', (d) => {
      const all = (rest + d).split('\0'); rest = all.pop()
      for (const x of all) {
        const m = JSON.parse(x)
        if (m.id) { const w = open.get(m.id); open.delete(m.id); m.error ? w.no(new Error(m.error.message)) : w.ok(m.result) }
        // The app put another frame in the place of this one. What was still asked there often gets no answer from Edge any more, so it ends here. A late answer changes nothing.
        else if (m.method === 'Target.detachedFromTarget' && m.params.sessionId !== session) { for (const w of open.values()) if (w.at === m.params.sessionId) w.no(Object.assign(new Error('The frame was replaced'), { replaced: true })) }
        else if (m.method === 'Inspector.targetCrashed' && m.sessionId === session) crashed?.()
        else if (m.method === 'Page.loadEventFired') loaded()
        // A page that is left while it loads a part of itself says that the part failed. That is not a fault: only what the old
        // page says between the order to leave and its end is dropped. The new page starts after this event.
        else if (m.method === 'Runtime.executionContextsCleared') { if (left >= 0) { errors.push(...errors.splice(left).filter((e) => !/^TypeError: Failed to fetch dynamically imported module/.test(e))); left = -1 } }
        else if (hooks.has(m.method)) hooks.get(m.method)(m.params)
        // A part of the page that didn't come: the browser's own reason, with its status or its net:: error, and what the server knows of it.
        // When the computer had no room for another connection, click-groups.mjs is told too. Only the browser itself says this, never a page.
        else if (m.method === 'Log.entryAdded') { const { source, level, text, url } = m.params.entry; if (source === 'network' && process.env.NO_ROOM && text.includes('net::ERR_NO_BUFFER_SPACE')) writeFileSync(process.env.NO_ROOM, url ?? ''); if (source === 'network' && level === 'error' && url?.includes('/assets/')) console.log(`     DIDN'T LOAD: ${url}\n       the browser: ${text}\n       the server: ${served.get(url) ?? 'never got the request'}`) }
        else if (m.method === 'Runtime.exceptionThrown') errors.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text)
        else if (m.method === 'Runtime.consoleAPICalled' && m.params.type === 'error') errors.push(m.params.args.map((x) => x.value ?? x.description).join(' ').slice(0, 600))
      }
    })
    // A browser that hangs says nothing, and the test then stood still until its whole job was stopped. So everything after this asks with a
    // limit: far above the longest wait inside one request, which is 15 seconds. There is no second try. What comes after it fails at once with
    // the same error, because many tests ask again when a frame isn't there yet, and would wait for every one of those.
    let hung
    const inTime = async (answer, what) => {
      const limit = how.limit ?? 60_000
      let timer
      try {
        return await Promise.race([answer, new Promise((_, no) => {
          timer = setTimeout(() => { if (!hung) { hung = Object.assign(new Error(`Edge gave no answer in ${limit / 1000} s to ${what().replace(/\s+/g, ' ').slice(0, 300)}`), { hung: true }); console.error(hung.message) } no(hung) }, limit)
        })])
      } finally { clearTimeout(timer) }
    }
    const ask = async (method, params = {}, at = session, where = '') => { if (hung) throw hung; return inTime(cdp(method, params, at), () => `${method} ${where}${params.expression ?? JSON.stringify(params)}`) }
    // The very first start on GitHub's Linux takes 15 to 22 seconds, and now and then more than 30. After that it's about one.
    const late = setTimeout(() => { console.error(`Edge did not start in 90 s. It said last: ${heard.trim().split(/\r?\n/).slice(-8).join('\n') || 'nothing'}`); process.exit(1) }, 90_000)
    let page
    while (!(page = (await cdp('Target.getTargets')).targetInfos.find((t) => t.type === 'page'))) await wait(50)
    session = (await ask('Target.attachToTarget', { targetId: page.targetId, flatten: true })).sessionId; clearTimeout(late)
    await ask('Page.enable'); await ask('Runtime.enable'); await ask('Log.enable')
    const run = async (f, ...args) => {
      const r = await ask('Runtime.evaluate', { expression: typeof f === 'string' ? f : `(${f})(${args.map((a) => JSON.stringify(a)).join(',')})`, awaitPromise: true, returnByValue: true })
      if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text)
      return r.result.value
    }
    // The same clock and dates on every computer. A test can choose others with `locale`.
    await ask('Emulation.setLocaleOverride', { locale: 'en-GB' })
    await use({
      cdp: ask, run, errors,
      /// Hears an event of the browser, such as the frames of a screencast. Without `f` it stops hearing it.
      on: (method, f) => { if (f) hooks.set(method, f); else hooks.delete(method) },
      crashRenderer: async () => {
        await ask('Inspector.enable')
        let timer
        try {
          await new Promise((resolve, reject) => {
            crashed = resolve
            timer = setTimeout(() => reject(new Error('No renderer crash event')), 15000)
            // A crashed renderer cannot acknowledge the request. Wait for the
            // inspector's separate notification on this isolated session.
            void cdp('Page.crash').catch(reject)
          })
        } finally { clearTimeout(timer); crashed = undefined }
      },
      /// Runs something inside a frame whose address has these words, also when the browser gave it a program of its own.
      /// When the app puts a new frame in its place meanwhile, it asks the new one. A frame that stays and says nothing is a hang, with its address.
      frame: async (words, expression) => {
        const where = `in the frame ${words}: `
        const once = async () => {
          const own = (await ask('Target.getTargets')).targetInfos.find((t) => t.type === 'iframe' && t.url.includes(words))
          const at = own ? (await ask('Target.attachToTarget', { targetId: own.targetId, flatten: true })).sessionId : session
          try {
            const seek = (n) => (n.frame.url.includes(words) ? n.frame.id : (n.childFrames ?? []).map(seek).find(Boolean)), frameId = seek((await ask('Page.getFrameTree', {}, at, where)).frameTree)
            if (!frameId) throw new Error(`no frame at ${words}`)
            const { executionContextId } = await ask('Page.createIsolatedWorld', { frameId }, at, where)
            const r = await ask('Runtime.evaluate', { expression, contextId: executionContextId, awaitPromise: true, returnByValue: true }, at, where)
            if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text)
            return r.result.value
          } finally { if (own && !hung) await ask('Target.detachFromTarget', { sessionId: at }).catch((e) => { if (e.hung) throw e }) }
        }
        // The new frame can take a moment to come. If it doesn't, the last error says so.
        for (let since; ; await wait(50)) try { return await once() } catch (e) { if (e.replaced) since ??= Date.now(); if (e.hung || !since || Date.now() - since > 10_000) throw e }
      },
      // Only inspect failed local assets on demand. Leave query strings and unrelated requests out of the log.
      failedAssets: () => run(() => performance.getEntriesByType('resource').flatMap((entry) => {
        const url = new URL(entry.name)
        if (url.origin !== location.origin || url.hostname !== '127.0.0.1' || !/^\/assets\/[\w.-]+\.(js|css)$/.test(url.pathname)) return []
        if (entry.responseStatus >= 400) return [`${url.pathname.slice(8)} HTTP ${entry.responseStatus}`]
        return entry.responseStatus === 0 ? [`${url.pathname.slice(8)} no HTTP response`] : []
      })),
      /// Files whose name fits are held back, as on a slow disk, until this is called without a name.
      held: () => slow.held.length,
      slow: (files = null) => { slow.files = files; if (!files) for (const f of slow.held.splice(0)) f() },
      size: (width, height, dpr = 1) => ask('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: dpr, mobile: false }),
      /// How this computer writes times and dates, from the next page on. Without a name: British, so a test reads the same on every computer.
      locale: async (locale = 'en-GB') => { await ask('Emulation.setLocaleOverride'); await ask('Emulation.setLocaleOverride', { locale }) },
      media: (f) => ask('Emulation.setEmulatedMedia', { features: Object.entries(f).map(([name, value]) => ({ name, value })) }),
      /// Waits until everything that moves has arrived, by the end of each animation itself. What moves without end doesn't count.
      settled: () => run(async () => {
        const frame = () => new Promise((f) => requestAnimationFrame(f))
        for (await frame(); ; await frame()) {
          const moves = document.getAnimations().filter((a) => a.playState === 'running' && a.effect?.getComputedTiming().endTime !== Infinity)
          if (!moves.length) return
          await Promise.allSettled(moves.map((a) => a.finished))
        }
      }),
      /// Every page starts like on a new computer. `keep`: with what the last one saved.
      open: async (query, keep = false) => {
        pages++
        if (!keep || site < 0) site = (site + 1) % 4
        if (!sites[site]) {
          const web = sites[site] = createServer(serve)
          // Rotating back to this origin can race Node closing an idle socket mid-request.
          // Keep the test connections until teardown, where closeAllConnections closes them.
          web.keepAliveTimeout = 0
          await new Promise((resolve, reject) => web.once('error', reject).listen(0, '127.0.0.1', resolve))
        }
        const at = `http://127.0.0.1:${sites[site].address().port}/`, go = async (url) => { const p = new Promise((r) => { loaded = r }); left = errors.length; await ask('Page.navigate', { url }); await inTime(p, () => `the page to load: ${url}`) }
        if (!keep) { await go('about:blank'); await ask('Storage.clearDataForOrigin', { origin: at, storageTypes: 'local_storage' }) }
        await go(at + query); await run(() => document.fonts.ready.then(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(1))))))
      },
      key: async (key, mod = {}) => {
        const modifiers = (mod.alt ? 1 : 0) + (mod.ctrl ? 2 : 0) + (mod.shift ? 8 : 0), text = key === 'Enter' ? '\r' : key.length === 1 && !mod.ctrl && !mod.alt ? key : undefined
        const code = { Enter: 13, Escape: 27, ArrowUp: 38, ArrowDown: 40, Tab: 9, F2: 113, F6: 117, F7: 118, PageUp: 33, PageDown: 34, End: 35, Home: 36, Backspace: 8 }[key] ?? key.toUpperCase().charCodeAt(0)
        await ask('Input.dispatchKeyEvent', { type: 'keyDown', key, text, modifiers, windowsVirtualKeyCode: code }); await ask('Input.dispatchKeyEvent', { type: 'keyUp', key, modifiers, windowsVirtualKeyCode: code })
      },
      type: (text) => ask('Input.insertText', { text }),
      shot: async () => Buffer.from((await ask('Page.captureScreenshot', { format: 'png' })).data, 'base64'),
    })
  } finally {
    for (const web of sites) { web.close(); web.closeAllConnections() }
    end(); process.off('exit', end); process.off('SIGINT', stop); process.off('SIGTERM', stop)
  }
}
/// Says what came, but took more than 5 seconds. The waits are long, so without this nobody would see that something became slow.
export const late = (since, what) => { const ms = Date.now() - since; if (ms > 5000) console.log(`     SLOW: ${what} took ${(ms / 1000).toFixed(1)} s`) }

/// Waits until something is true here in the test, such as in a frame or on its server. `what` can be made when it fails.
export async function till(f, what, ms = 25_000) {
  const t = Date.now(), name = () => (typeof what === 'function' ? what() : what)
  while (!(await f())) { if (Date.now() - t > ms) throw new Error(`Waited too long for: ${name()}`); await wait(50) }
  late(t, name())
}

/// How many pages this test file opened. One more when the first has come.
let pages = 0
/// Waits until something is true on the page. Long, because other work on this computer can hold a page up for seconds.
/// The first page of a test file can take far longer on a machine that just started, so the first wait there gets a minute. Later waits don't,
/// so a slow app still shows. A limit under 15 seconds measures something and stays.
export async function until(p, f, what, ms = 25_000) {
  const t = Date.now()
  if (pages === 1 && ms >= 15_000) ms = Math.max(ms, 60_000)
  // The page itself can hang too: then the error of that request says what was waited for.
  const yes = () => p.run(`!!(${typeof f === "string" ? f : `(${f})()`})`).catch((e) => { throw e.hung ? Object.assign(new Error(`${e.message}. It waited for: ${what}`), { hung: true }) : e })
  while (!(await yes())) {
    if (Date.now() - t > ms) {
      // What was there instead, also in the log of GitHub. With LATE=<folder> a picture of it too.
      console.log(`instead of ${what}: ${await p.run(`JSON.stringify({ view: localStorage.view, title: document.querySelector('.title h1')?.innerText, focus: document.activeElement?.outerHTML.slice(0, 120), boxes: [...document.querySelectorAll('.box textarea')].map((x) => x.value.slice(0, 80)), kept: Object.keys(localStorage).filter((k) => k.startsWith('draft:')).map((k) => k + '=' + localStorage[k].slice(0, 80)), dock: document.querySelector('.dock')?.innerText.slice(0, 300), bar: document.querySelector('.review .bar')?.innerText, layers: document.querySelectorAll('[role=dialog],[role=menu]').length, errors: ${JSON.stringify(JSON.stringify(p.errors ?? []).slice(0, 400))} })`).catch(String)}`)
      if (process.env.LATE) { const at = join(process.env.LATE, `late-${process.pid}-${Date.now() % 1e6}.png`); writeFileSync(at, await p.shot()); console.log(at) }
      throw new Error(`Waited too long for: ${what}`)
    }
    await wait(60)
  }
  if (pages === 1) pages++
  late(t, what)
}
