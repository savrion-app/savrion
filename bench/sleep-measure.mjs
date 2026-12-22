// One round for one version, in the real window: node bench/sleep-measure.mjs <programs> <out.json> <name> [swap]
// Ten chats with a pretend `claude` that is a program of its own get one answer each. Then nobody does anything for 130 seconds, while
// sleep-watch.py looks at the whole process tree. Then every chat gets a second message, half of them typed in 2 seconds and half pasted and
// sent at once: first the two newest, then the oldest first. `swap` types where the other round pastes.
// PRETEND_CLAUDE_START is how long that program needs before it hears anything. It's made up.
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { execFile } from 'node:child_process'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { promisify } from 'node:util'
const [, , bin, out, name, swap] = process.argv, here = import.meta.dirname, CHATS = 10, WAIT = 130
const { flow, shop, sleep, str } = await import('../ui/test/e2e/lib.mjs')
const top = mkdtempSync(join(tmpdir(), 'savrion-sleep-')), claude = join(top, 'claude'), log = join(claude, 'log.txt'), folder = shop(join(top, 'shop'))
mkdirSync(claude); writeFileSync(log, '')
const env = { SAVRION_FAKE_CLAUDE: '1', PRETEND_CLAUDE: claude, PRETEND_CLAUDE_START: process.env.PRETEND_CLAUDE_START ?? '1000' }
const all = existsSync(out) ? JSON.parse(readFileSync(out, 'utf8')) : [], round = { name, swap: !!swap, at: new Date().toISOString(), start_ms: +env.PRETEND_CLAUDE_START, sends: [] }
const said = () => readFileSync(log, 'utf8').trim().split('\n').filter(Boolean).map((l) => { const [at, pid, what, chat, n] = l.trim().split(' '); return { at: +at, pid, what, chat, n: +n } })
const tools = `window.B ??= (() => { const b = { k: 0 }; addEventListener('keydown', (e) => { b.k = e.timeStamp }, true)
  b.drawn = () => new Promise((r) => requestAnimationFrame(() => { const c = new MessageChannel(); c.port1.onmessage = () => r(performance.now()); c.port2.postMessage(0) }))
  b.seen = (w, ms = 60000) => new Promise((r, no) => { const has = () => [...document.querySelectorAll('.md, [data-chat] p')].some((e) => e.textContent.includes(w)); const stop = setTimeout(() => { o.disconnect(); no(Error('never seen: ' + w)) }, ms)
    const o = new MutationObserver(() => { if (has()) { clearTimeout(stop); o.disconnect(); b.drawn().then(r) } }); o.observe(document.body, { subtree: true, childList: true, characterData: true }) })
  return b })(); 1`
const fresh = `(() => { const e = document.querySelector('.start textarea'); return !!e && document.activeElement === e && e.checkVisibility() && !e.value })()`
const done = (t) => t.events().filter((e) => e.type === 'turn.done').length
let chosen
const model = (t) => t.until(`document.querySelector('[aria-label^="Model:"]')?.ariaLabel`, 'the model')
const pick = async (t) => {
  if (chosen && (await model(t)) === chosen) return
  await model(t); await t.click('[aria-label^="Model:"]'); await t.until(`document.querySelector('.menu.models .pk-g')`, 'the models'); await sleep(400)
  // A new task begins with the test agent. Its first model has the same name as that of Claude, and this one is only chosen here.
  await t.key('Escape'); await t.until(`!document.querySelector('.menu.models')`, 'the menu closes'); await t.model('Claude', 'Recording with effort'); await t.until(`!document.querySelector('.menu.models')`, 'the menu closes'); chosen = await model(t)
  if (!chosen.includes('Recording with effort')) throw Error('another model: ' + chosen)
}
const shopAgain = async (t) => {
  if (await t.run(`document.querySelector('button[data-folder]')?.ariaLabel === 'Folder: shop'`)) return
  await t.click('button[data-folder]'); await t.click('.menu .mi', 'shop'); await t.until(`document.querySelector('button[data-folder]')?.ariaLabel === 'Folder: shop'`, 'the folder is chosen')
}
const open = async (t, id) => {
  const row = `document.querySelector('.nav.task[data-key=' + JSON.stringify(${str(id)}) + ']')`
  // The sidebar folds what is older.
  if (!await t.run(`!!${row}`)) { await t.run(`document.querySelector('[data-key^="older:"]')?.click()`); await t.until(`!!${row}`, 'the chat in the list') }
  await t.run(`${row}.click()`); await t.until(`${row}?.classList.contains('on') && !document.querySelector('.start textarea')`, 'the chat')
  // Its first answer has to be there, so that only the new one is waited for.
  await t.until(`[...document.querySelectorAll('.md, [data-chat] p')].some((e) => e.textContent.includes('LEDGERMARK-1'))`, 'its first answer'); await sleep(500)
}

const good = await flow('sleep ' + name, async (t) => {
  await t.main.send('Emulation.setDeviceMetricsOverride', { width: 1600, height: 1000, deviceScaleFactor: 1, mobile: false }); await t.run(tools)
  await t.folder(folder, 'shop'); await pick(t)
  const chats = []
  for (let i = 0; i < CHATS; i++) {
    if (i) { await t.key('n', { ctrl: true }); await t.until(fresh, 'an empty box'); await sleep(200); await shopAgain(t); await pick(t) }
    const n = done(t); await t.say(`Chat number ${i + 1}`); await t.wait(() => done(t) > n, 'an answer', 40_000); await sleep(300)
    const heard = said().filter((l) => l.what === 'message').length; if (heard !== i + 1) throw Error(`the pretend claude heard ${heard} of ${i + 1} messages`)
    chats.push({ id: await t.task(), ended: Date.now() })
  }
  if (new Set(chats.map((c) => c.id)).size !== CHATS) throw Error('not ten chats: ' + str(chats))
  const first = said().filter((l) => l.what === 'message'); if (first.length !== CHATS) throw Error('not ten messages: ' + str(first))
  chats.forEach((c, i) => { c.chat = first[i].chat })
  round.made_s = Math.round((chats.at(-1).ended - chats[0].ended) / 1000)
  const file = join(top, 'watch.json')
  await promisify(execFile)('python', ['-I', join(here, 'sleep-watch.py'), t.w.pid, t.w.engines().join(','), WAIT, file].map(String), { encoding: 'utf8', windowsHide: true })
  round.watch = JSON.parse(readFileSync(file, 'utf8')); const lines = said(), theirs = new Set(first.map((l) => l.pid)); round.ended_after_wait = lines.filter((l) => l.what === 'end' && theirs.has(l.pid)).length
  for (const i of [CHATS - 1, CHATS - 2, ...Array(CHATS - 2).keys()]) {
    const c = chats[i], way = (i % 2 === 0) === !swap ? 'typed' : 'pasted', text = 'how does this go on from here'
    await open(t, c.id); await t.run(`${t.find('textarea')}.focus()`); const before = said().length, n = done(t), idle = Date.now() - c.ended
    const seen = t.run(`B.seen('LEDGERMARK-2')`); seen.catch(() => {})
    if (way === 'typed') { const began = Date.now(); for (let k = 0; k < text.length; k++) { await t.main.type(text[k]); await sleep(Math.max(0, began + (2000 * (k + 1)) / text.length - Date.now())) } } else await t.main.type(text)
    await t.key('Enter')
    const at = await seen, k = await t.run('B.k'), origin = await t.run('performance.timeOrigin'), news = said().slice(before), started = news.find((l) => l.what === 'start'), heard = news.find((l) => l.what === 'message')
    const row = { chat: i + 1, newest: i >= CHATS - 2, way, idle_s: Math.round(idle / 1000), first_word_ms: Math.round(at - k), slept: !!started, start_after_send_ms: started ? Math.round(started.at - origin - k) : null, agent_has_it_ms: heard ? Math.round(heard.at - origin - k) : null, same_chat: heard?.chat === c.chat && heard?.n === 2 && (!started || started.chat === c.chat) }
    round.sends.push(row); console.log(str(row)); await t.wait(() => done(t) > n, 'the turn ends'); await sleep(200)
  }
  if (!round.sends.every((s) => s.same_chat)) throw Error('a chat went on in another chat of the agent')
}, { env, programs: bin, limit: 900 })
round.good = good; round.log = said().map((l) => `${l.at} ${l.pid} ${l.what} ${l.chat ?? ''}`)
all.push(round); writeFileSync(out, JSON.stringify(all)); try { rmSync(top, { recursive: true, force: true }) } catch { /* the machine goes away anyway */ }
process.exit(good ? 0 : 1)
