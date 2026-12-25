// Only on this test branch, on a machine of GitHub that is thrown away: the released 0.1.2 for Windows, installed as a user does, finds
// 0.2.0 on GitHub with Check now, installs it after a click, and a fresh 0.2.0 finds nothing newer. No list, key or address of a test.
import assert from 'node:assert/strict'
import { execFileSync, spawn, spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { cdp, hosted, sleep, windows } from '../ui/test/window/kit.mjs'
assert.ok(hosted && windows, 'This installs Savrion for real, so it only runs on a machine of GitHub')
const [older, newer] = process.argv.slice(2, 4).map((f) => resolve(f)), home = process.env.LOCALAPPDATA, dir = join(home, 'Programs/Savrion'), data = join(home, 'Savrion'), web = join(process.env.RUNNER_TEMP, 'webview'), OUT = resolve('out'); mkdirSync(OUT, { recursive: true })
assert.ok(!existsSync(dir) && !existsSync(data))
const until = async (f, what, ms = 60_000) => { for (const t = Date.now(); ; await sleep(200)) { const v = await f(); if (v) return v; if (Date.now() - t > ms) throw new Error('Waited too long for: ' + what) } }
const step = async (name, f) => { const t = Date.now(); await f(); console.log(`ok ${name} (${((Date.now() - t) / 1000).toFixed(1)} s)`) }
const runs = () => execFileSync('tasklist', ['/fo', 'csv', '/nh'], { encoding: 'utf8' }).split('\n').map((l) => /^"(savrion[^"]*)","(\d+)"/i.exec(l)).filter(Boolean).map((m) => ({ name: m[1], pid: Number(m[2]) }))
const end = async () => { page?.close(); page = null; await until(() => { for (const r of runs()) spawnSync('taskkill', ['/f', '/pid', String(r.pid)]); return !runs().length }, 'all of it is gone'); await sleep(1000) }
const setup = (file) => { const r = spawnSync(file, ['/S'], { stdio: 'ignore', timeout: 180_000 }); assert.equal(r.status, 0, `${file} ended with ${r.status}`) }
const listed = () => /DisplayVersion\s+REG_SZ\s+(\S+)/.exec(spawnSync('reg', ['query', 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall', '/s', '/f', 'Savrion', '/d'], { encoding: 'utf8' }).stdout + spawnSync('powershell', ['-NoProfile', '-Command', "Get-ItemProperty HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\* | Where-Object DisplayName -eq 'Savrion' | ForEach-Object { 'DisplayVersion REG_SZ ' + $_.DisplayVersion }"], { encoding: 'utf8' }).stdout)?.[1]
const sums = () => Object.fromEntries(readdirSync(dir).filter((f) => f !== 'uninstall.exe').sort().map((f) => [f, createHash('sha256').update(readFileSync(join(dir, f))).digest('hex')]))
let page = null; const port = join(web, 'EBWebView/DevToolsActivePort')
const env = { ...process.env, WEBVIEW2_USER_DATA_FOLDER: web, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0 --disable-background-networking' }
const see = async (ms = 60_000) => { await until(async () => { try { page = await cdp(() => Number(readFileSync(port, 'utf8').split('\n')[0]), (t) => /^https?:\/\/tauri\.localhost\//.test(t.url)); return true } catch { return false } }, 'the page', ms); await page.until(`document.querySelector('textarea') && !!window.__TAURI_INTERNALS__?.invoke`, 'the window', 40_000) }
const open = async () => { rmSync(port, { force: true }); spawn(join(dir, 'savrion.exe'), ['--fake'], { stdio: 'ignore', detached: true, env }).unref(); await see() }
const state = () => page.run(() => window.__TAURI_INTERNALS__.invoke('updates', { what: { do: 'state' } }))
const click = async (s, t = '') => { const f = `[...document.querySelectorAll(${JSON.stringify(s)})].find((b) => b.checkVisibility() && b.innerText.includes(${JSON.stringify(t)}))`; await page.until(f, `${s} ${t}`, 30_000); await page.run(`${f}.click()`) }
const shot = async (n) => { try { writeFileSync(join(OUT, `windows ${n}.png`), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).result.data, 'base64')) } catch { /* no page */ } }
const checkNow = async () => {
  await until(async () => !(await state()).doing, 'it is free', 180_000); await click('.nav', 'Settings'); await click('.side-l .nav', 'General'); await page.until(`document.querySelector('.set-version')`, 'Settings, General'); await sleep(1000)
  const by = !(await state()).ready; if (by) { await click('.set-version button', 'Check now'); await sleep(500) }
  const s = await until(async () => { const x = await state(); return !x.doing && x.looked && x }, 'the answer of GitHub', 180_000); await sleep(700)
  const words = (await page.run(`document.querySelector('.set-version').innerText`)).replace(/\s+/g, ' '); console.log(`     ${by ? 'Check now' : 'By itself'}: ${words}`); return { s, words }
}
const chats = () => new Map(existsSync(join(data, 'chats')) ? readdirSync(join(data, 'chats')).map((c) => [c, readFileSync(join(data, 'chats', c, 'events.jsonl'), 'utf8')]) : [])
try {
  await step('the released 0.1.2 is installed', async () => { setup(older); assert.equal(listed(), '0.1.2') })
  await open(); const old = sums(); let had
  await step('it makes a chat', async () => {
    assert.equal((await state()).version, '0.1.2'); await page.until(`document.querySelector('.box textarea')`, 'the box'); await page.run(`document.querySelector('.box textarea').focus()`); await page.send('Input.insertText', { text: 'hello there' })
    for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: 'Enter', windowsVirtualKeyCode: 13, text: type === 'keyDown' ? '\r' : undefined })
    await until(() => [...chats().values()].some((c) => c.includes('"turn.done"')), 'the answer', 90_000); had = chats()
  })
  await step('0.1.2 finds 0.2.0 on GitHub, signed with the real key', async () => { const { s } = await checkNow(); await shot('1 found'); assert.equal(s.problem, null, JSON.stringify(s)); assert.equal(s.ready?.version, '0.2.0', JSON.stringify(s)); await click('.nav', 'Back') })
  await step('0.1.2 becomes 0.2.0 after a click, and opens again by itself', async () => {
    const was = runs().find((r) => r.name === 'savrion.exe').pid; if (!await page.run(`!!document.querySelector('.upd-d')`)) await click('.nav.upd'); await sleep(1000); await click('.upd-d .acts .b', 'Restart')
    await until(() => !runs().some((r) => r.pid === was), 'the old window goes', 120_000); page.close(); page = null; await until(() => runs().some((r) => r.name === 'savrion.exe' && r.pid !== was) && JSON.stringify(sums()) !== JSON.stringify(old), 'Savrion opens again by itself', 180_000)
    await see(120_000); const s = await state(); assert.equal(s.version, '0.2.0'); assert.equal(s.problem, null, JSON.stringify(s)); assert.equal(s.done?.version, '0.2.0'); assert.equal(listed(), '0.2.0'); await shot('2 opened by itself')
    for (const [c, text] of had) assert.ok(chats().get(c)?.startsWith(text), `chat ${c} has everything it had`); await page.until(`document.querySelector('.nav.task')`, 'the chat in the sidebar')
  })
  const after = sums(); await end()
  await step('it can be removed, and a fresh 0.2.0 is the same program', async () => {
    spawnSync(join(dir, 'uninstall.exe'), ['/S']); await until(() => !existsSync(join(dir, 'savrion.exe')), 'the programs are gone'); await sleep(3000); rmSync(data, { recursive: true, force: true }); rmSync(web, { recursive: true, force: true })
    setup(newer); assert.deepEqual(sums(), after); assert.equal(listed(), '0.2.0')
  })
  await open(); await step('a fresh 0.2.0 finds nothing newer', async () => { const { s, words } = await checkNow(); await shot('3 fresh'); assert.equal(s.version, '0.2.0'); assert.equal(s.ready, null); assert.equal(s.problem, null, JSON.stringify(s)); assert.match(words, /No newer version was found at the last check\./) })
  await end(); console.log('The real update from 0.1.2 to 0.2.0 on Windows went well')
} catch (e) { await shot('failed'); console.log(e.stack, runs()); process.exitCode = 1; await end().catch(() => {}) }
process.exit()
