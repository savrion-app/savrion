// The real window with old data: what the page itself keeps (drafts with pictures and files, own shortcuts, looks) and what a user sees
// of the rest. Old version, this version, the old one again, and this one once more.
//   SAVRION_OLD=<folder with the two programs of the old one> node bench/olddata/window.mjs <folder with those of this version>
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { assert, exe, fact, flow, sleep, str, windows } from '../../ui/test/e2e/lib.mjs'
import { sum } from './lib.mjs'
import { png, shop } from './rich.mjs'

const OLD = process.env.SAVRION_OLD, NEW = process.argv[2], v = process.env.OLD_VERSION ?? 'old', OUT = process.env.E2E_OUT, bad = []
const RED = png(210, 20, 40), BLUE = png(20, 60, 220), NOTE = Buffer.from('Aantekening: crème brûlée 🍮\r\nregel twee\n'), LONG = Array.from({ length: 160 }, (_, i) => `${i} een lange geplakte regel, met é`).join('\n')
const A = 'Een concept met plaatje é 🎨', B = 'Dit wacht in de tweede chat', C = 'Een nieuwe taak die ik nog niet stuurde 日本語', D = 'Geschreven in de nieuwe versie'
const lookFor = async (what, f) => { try { const r = await f(); fact(`${v}: ok ${what}${r ? `: ${r}` : ''}`) } catch (e) { bad.push(what); fact(`${v}: **FAIL ${what}: ${String(e.message).split('\n')[0].slice(0, 400)}**`) } }

const kept = (t) => t.run(() => Object.fromEntries(Array.from({ length: localStorage.length }, (_, i) => localStorage.key(i)).sort().map((k) => [k, localStorage.getItem(k)])))
const box = (t) => t.find('textarea')
/// As Ctrl V with a file on the clipboard.
async function paste(t, name, type, bytes) {
  const had = await t.run(`document.querySelectorAll('.box .chips > *').length`)
  await t.run(`(${((el, name, type, b64) => { const raw = atob(b64), all = new Uint8Array(raw.length); for (let i = 0; i < raw.length; i++) all[i] = raw.charCodeAt(i); const d = new DataTransfer(); d.items.add(new File([all], name, { type })); el.focus(); const e = new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true }); if (!e.clipboardData?.files.length) Object.defineProperty(e, 'clipboardData', { value: d }); el.dispatchEvent(e) }).toString()})(${box(t)}, ${str(name)}, ${str(type)}, ${str(Buffer.from(bytes).toString('base64'))})`)
  await t.until(`document.querySelectorAll('.box .chips > *').length > ${had}`, `${name} in the box`, 20_000); await sleep(500)
}
const settings = async (t, page) => { if (!(await t.run(`!!document.querySelector('.set-page')`))) await t.click('.side-b .nav', 'Settings'); await t.click('.side-l .nav', page); await sleep(500) }
const leave = async (t) => { await t.key('Escape'); await t.until(`!document.querySelector('.set-page')`, 'the settings close') }
const fresh = async (t) => { if (!(await t.run(`!!${t.find('.start textarea')}`))) await t.click('.side .nav', 'New task'); await t.until(`!!${t.find('.start textarea')}`, 'a new chat') }
const open = async (t, id) => { await t.click(`.nav.task[data-key=${str(id)}]`, '', 20_000); await t.until(`document.querySelector('.nav.task.on')?.dataset.key === ${str(id)}`, 'the chat'); await sleep(400) }
/// The chat that the window went to after a first message: none of these.
const went = async (t, not) => { const id = await t.wait(async () => { const id = await t.task(); return id && !not.includes(id) && id }, 'the window goes to the new chat', 30_000); await t.until(`!${t.find('.start textarea')}`, 'the start screen is away'); return id }
const files = async (t, key) => JSON.parse((await kept(t))[`draft:${key}:files`] ?? '[]')
const done = (t, n) => t.wait(() => t.events().filter((e) => e.type === 'turn.done').length >= n, `turn ${n}`, 60_000)
/// New keys for one shortcut, as a user gives them.
async function keys(t, name, key, m) { await t.click('button.sc', name); await t.until(`!!document.querySelector('.sc.ask-k')`, 'it asks for keys'); await t.key(key, m); await t.until(`!document.querySelector('.sc.ask-k')`, 'the new keys', 5000) }
/// What the page kept before and has now. `known`: may differ, and why.
const KNOWN = { seen: 'how far you read', world: 'a copy of the lists for a quick start', 'model-names': 'names of models', skills: 'a copy of the skills', view: 'where you were', recent: 'where you were', rates: 'how fast a plan is used', greeted: 'the welcome', 'startup-asked': 'whether it asked to start with the system' }
function compare(name, was, is) {
  let same = 0
  for (const k of new Set([...Object.keys(was), ...Object.keys(is)])) {
    if (was[k] === is[k]) { same++; continue }
    if (k in KNOWN) { console.log(`     ${k} is another one: ${KNOWN[k]}`); continue }
    const show = (x) => (x === undefined ? 'nothing' : x.slice(0, 300))
    fact(`${v} ${name}: ${k} was ${show(was[k])} and is ${show(is[k])}`); if (was[k] !== undefined) bad.push(`${name}: ${k}`)
  }
  fact(`${v} ${name}: ${same} of ${Object.keys(was).length} things that the page keeps are the same`)
}
const sent = async (t, text, all) => { const e = await t.wait(() => t.events().find((x) => x.type === 'message.user' && x.data.text.includes(text)), 'the message in the chat', 30_000); assert.deepEqual(e.data.files.map((f) => sum(readFileSync(f))), all.map(sum), 'other files'); return `${e.data.files.length} files with it` }

await flow(`old data in the window from ${v}`, async (t) => {
  const dir = shop(join(t.top, 'wïnkel 🎉')); await t.folder(dir, 'wïnkel 🎉')
  // ---------- the old version
  // The page is a moment behind the disk. Without this wait the next words go into the chat that is still opening.
  await t.say('fix the total'); await done(t, 1); const one = await went(t, []); await fresh(t); await t.say('say: Maandag beginnen de lessen.'); await done(t, 2); const two = await went(t, [one])
  await open(t, one); await t.say(A, { send: false }); await paste(t, 'foto é.png', 'image/png', RED); await paste(t, 'aantekening ü.txt', 'text/plain', NOTE)
  await open(t, two); await t.say(B, { send: false }); await paste(t, 'tweede.png', 'image/png', BLUE)
  await fresh(t); await t.say(C, { send: false }); await paste(t, 'nieuw.png', 'image/png', BLUE); await sleep(500)
  await lookFor('a long text that was pasted becomes a file', async () => { const had = await t.run(`document.querySelectorAll('.box .chips > *').length`); await t.run(`(${((el, text) => { const d = new DataTransfer(); d.setData('text/plain', text); d.setData('text', text); el.focus(); const e = new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true }); if (!e.clipboardData?.getData('text')) Object.defineProperty(e, 'clipboardData', { value: d }); el.dispatchEvent(e) }).toString()})(${box(t)}, ${str(LONG)})`); await t.until(`document.querySelectorAll('.box .chips > *').length > ${had}`, 'its chip') })
  await settings(t, 'Appearance'); await t.click('.skin b', 'Light'); await t.until(`document.querySelector('.skin[aria-checked=true]')?.textContent.trim() === 'Light'`, 'the theme')
  await settings(t, 'Shortcuts')
  // These two are standard keys of something new in this version.
  await lookFor('own shortcuts in the old version', async () => { await keys(t, 'Rename the task', 'F', { ctrl: true, shift: true }); await keys(t, 'Find in the chat', 'E', { ctrl: true, shift: true }) })
  await leave(t); await sleep(1000); const before = await kept(t); if (OUT) writeFileSync(join(OUT, `kept-${v}-before.json`), JSON.stringify(before, null, 1)); await t.shot(`${v} 1 before`)
  const newFiles = (await files(t, 'new')).map((f) => readFileSync(f)); assert.ok(newFiles.length >= 1 && before[`draft:${one}:files`], 'the drafts have files')

  // ---------- this version
  const from = Date.now(); await t.w.swap(NEW); await t.sized(); await sleep(1500); const after = await kept(t); compare('after the update', before, after); await t.shot(`${v} 2 after the update`)
  const draft = async (id, text, n) => { if (id) await open(t, id); else await fresh(t); await t.until(`${box(t)}?.value === ${str(text)}`, 'the words', 20_000); await t.until(`document.querySelectorAll('.box .chips > *').length === ${n}`, `${n} files in the box`, 10_000); for (const f of await files(t, id ?? 'new')) assert.ok(existsSync(f), `the file is gone: ${f}`) }
  await lookFor('the drafts stand in the box with their files', async () => { await draft(one, A, 2); await draft(two, B, 1); await draft(null, C, newFiles.length) })
  await lookFor('the theme', async () => assert.equal(await t.run(`(JSON.parse(localStorage.getItem('settings') ?? localStorage.getItem('theme') ?? '{}').theme ?? localStorage.getItem('theme'))`), JSON.parse(before.settings ?? 'null')?.theme ?? before.theme))
  await lookFor('an own shortcut wins from a new standard one', async () => { await open(t, one); await t.run('document.activeElement?.blur()'); await t.key('F', { ctrl: true, shift: true }); await t.until(`[...document.querySelectorAll('input')].some((e) => e.checkVisibility() && e.value.includes('fix the total'))`, 'the box to rename the task', 6000); await t.key('Escape') })
  await lookFor('sends an old draft with its picture and file', async () => { await open(t, one); await t.run(`${box(t)}.focus()`); await t.key('Enter'); const said = await sent(t, A, [RED, NOTE]); await done(t, 3); return said })
  await lookFor('sends the old draft of a new chat', async () => { await fresh(t); await t.run(`${box(t)}.focus()`); await t.key('Enter'); const said = await sent(t, C, newFiles); await done(t, 4); await went(t, [one, two]); return said })
  // Something new to lose: a draft of this version, one of its settings, and keys for one of its shortcuts.
  await open(t, one); await t.say(D, { send: false }); await paste(t, 'later.png', 'image/png', RED); await settings(t, 'Shortcuts'); await lookFor('keys for a new shortcut', () => keys(t, 'Find text in all files', 'G', { ctrl: true, shift: true }))
  await leave(t); await sleep(1000); const mid = await kept(t); if (OUT) writeFileSync(join(OUT, `kept-${v}-middle.json`), JSON.stringify(mid, null, 1)); fact(`${v}: the part with this version took ${Math.round((Date.now() - from) / 1000)} s`)

  // ---------- the old one again
  await t.w.swap(OLD); await t.fix(); await sleep(1500); const again = await kept(t); compare('back in the old version', mid, again); await t.shot(`${v} 3 back in the old one`)
  await lookFor('back: both drafts stand in the box with their files', async () => { await draft(two, B, 1); await draft(one, D, 1) })
  await lookFor('back: the chats have what was said in this version', async () => { await t.until(`document.querySelector('.chat')?.innerText.includes(${str(A)})`, 'the sent draft in the chat', 20_000) })
  await lookFor('back: sends a draft of this version', async () => { await t.run(`${box(t)}.focus()`); await t.key('Enter'); const said = await sent(t, D, [RED]); await done(t, 5); return said })
  await settings(t, 'Appearance'); await t.click('.skin b', 'Dark'); await sleep(500); await leave(t); await sleep(1000); const old = await kept(t)

  // ---------- and this one once more
  await t.w.swap(NEW); await t.sized(); await sleep(1500); compare('after the second update', old, await kept(t)); await t.shot(`${v} 4 after the second update`)
  await lookFor('once more: the draft that was never sent', () => draft(two, B, 1))
  await lookFor('once more: it goes with its picture', async () => { await t.run(`${box(t)}.focus()`); await t.key('Enter'); const said = await sent(t, B, [BLUE]); await done(t, 6); return said })
  const own = (x) => JSON.parse(x.settings ?? '{}').keys ?? {}; fact(`${v}: own keys in this version ${str(own(mid))}, after a visit to the old one where the theme changed ${str(own(old))}`)
  assert.doesNotMatch(t.w.outside(), /doesn't answer|damaged/i); assert.deepEqual(bad, [], 'things to look at')
}, { limit: 900, programs: OLD, old: true, seed: () => (process.platform === 'darwin' ? { SAVRION_DRIVE_STORE: undefined } : {}) })
void windows; void exe
