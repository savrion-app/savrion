// Which objects stay in the page after chats were opened and closed again: node bench/grow/demo.mjs <folder of the demo> <out folder>. Edge without a window.
import { spawn, spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { extname, join } from 'node:path'
import { line, MB, objects, parts } from './tools.mjs'

const [root, out, q = '?many&still'] = process.argv.slice(2), str = JSON.stringify, sleep = (ms) => new Promise((r) => setTimeout(r, ms)); mkdirSync(out, { recursive: true })
const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.png': 'image/png', '.woff2': 'font/woff2', '.wasm': 'application/wasm' }
const serve = createServer((r, a) => { const u = new URL(r.url, 'http://x').pathname, f = join(root, u === '/' ? 'index.html' : u); if (!existsSync(f)) return a.writeHead(404).end(); a.writeHead(200, { 'content-type': types[extname(f)] ?? 'application/octet-stream' }).end(readFileSync(f)) })
await new Promise((r) => serve.listen(0, '127.0.0.1', r))
const exe = ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Microsoft/Edge/Application/msedge.exe'].find(existsSync), profile = mkdtempSync(join(tmpdir(), 'savrion-grow-'))
const edge = spawn(exe, ['--headless=new', '--edge-skip-compat-layer-relaunch', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--no-first-run', '--disable-extensions', '--disable-sync', '--disable-background-networking', '--disable-component-update', '--window-size=1400,900', 'about:blank'], { windowsHide: true, stdio: 'ignore' })
const end = () => { spawnSync('taskkill', ['/PID', String(edge.pid), '/T', '/F'], { windowsHide: true, stdio: 'ignore' }) }; process.once('exit', end)
try {
  const f = join(profile, 'DevToolsActivePort'); while (!existsSync(f) || !readFileSync(f, 'utf8')) await sleep(100)
  const port = readFileSync(f, 'utf8').split('\n')[0], get = async (x) => (await fetch(`http://127.0.0.1:${port}/json${x}`)).json(), b = await line((await get('/version')).webSocketDebuggerUrl), p = await line((await get('')).find((x) => x.type === 'page').webSocketDebuggerUrl)
  const run = async (x) => { const r = await p.send('Runtime.evaluate', { expression: x, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(str(r.exceptionDetails).slice(0, 400)); return r.result.value }
  await p.send('Performance.enable'); await p.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'no-preference' }] }); await p.send('Page.navigate', { url: `http://127.0.0.1:${serve.address().port}/${q}` }); await sleep(6000)
  const measure = async (name) => { await sleep(3000); for (let i = 0; i < 3; i++) await p.send('HeapProfiler.collectGarbage'); await sleep(1500); const m = Object.fromEntries((await p.send('Performance.getMetrics')).metrics.map((m) => [m.name, m.value])), d = (await parts(b)).programs.filter((x) => x.is === 'Renderer').sort((x, y) => y.whole - x.whole)[0]; console.log(name, str({ heap: MB(m.JSHeapUsedSize), nodes: m.Nodes, listeners: m.JSEventListeners, documents: m.Documents, program: d?.totals ?? d?.whole })); console.log('   ', str(Object.fromEntries(Object.entries(d?.list ?? {}).filter(([k, v]) => !k.includes('/') || v > 2)))) }
  const n = await run(`document.querySelectorAll('.nav.task').length`), home = () => run(`[...document.querySelectorAll('.side > .nav, .side .nav')].find((b) => /New task/.test(b.innerText)).click()`), open = async (from, to) => { for (let i = from; i < Math.min(to, n); i++) { await run(`document.querySelectorAll('.nav.task')[${i}]?.click()`); await sleep(600); await run(`(() => { const c = document.querySelector('[data-chat]'); if (c) c.scrollTop = 0 })()`); await sleep(300) } await home() }
  console.log('chats in the sidebar', n); await home(); await measure('start'); await objects(p, join(out, 'demo-start.json'))
  await open(0, 10); await measure('ten chats opened, closed'); await objects(p, join(out, 'demo-ten.json')); await open(0, 10); await open(0, 10); await measure('the same ten twice more'); await objects(p, join(out, 'demo-again.json'))
  for (let i = 0; i < 6; i++) await open(0, 10); await measure('the same ten six times more'); await open(10, 40); await measure('thirty others'); await objects(p, join(out, 'demo-end.json'))
} finally { end(); serve.close(); for (let i = 0; i < 20; i++) try { rmSync(profile, { recursive: true, force: true }); break } catch { await sleep(200) } }
process.exit(0)
