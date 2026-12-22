// From the version before to this one, with the same data: SAVRION_OLD is a folder with its two programs. Only the programs are
// replaced, as an installer does. The installer and the updater themselves have tests of their own (packaging/).
import { createHash } from 'node:crypto'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { assert, exe, fact, shop, sleep, str } from './lib.mjs'
import { sees } from './things.mjs'

const OLD = process.env.SAVRION_OLD, sum = (f) => createHash('sha256').update(readFileSync(f)).digest('hex')
const AWAKE = '[role=switch][aria-label="Stay awake while an agent works"]', DRAFT = 'An idea that I didn’t send yet', LATER = 'And this is for the first chat'
const settings = async (t, page) => { if (!(await t.run(`!!document.querySelector('.set-page')`))) await t.click('.side-b .nav', 'Settings'); await t.click('.side-l .nav', page); await sleep(400) }
const leave = async (t) => { await t.key('Escape'); await t.until(`!document.querySelector('.set-page')`, 'the settings close') }
const theme = (t) => t.run(`document.querySelector('.skin[aria-checked=true] b')?.textContent.trim()`), box = (t) => `${t.find('textarea')}?.value`
const task = (id) => `.nav.task[data-key=${str(id)}]`

export default [
  ['an update keeps chats, settings and drafts', async (t) => {
    for (const f of ['savrion' + exe, 'savrion-engine' + exe]) assert.notEqual(sum(join(OLD, f)), sum(join(process.argv[2], f)), `${f} is another version`)
    // With the old one: a chat that changed a file, one without a folder, a theme, a setting of the engine, and two drafts.
    const dir = shop(join(t.top, 'shop')), done = (n) => t.wait(() => t.events().filter((e) => e.type === 'turn.done').length >= n, `turn ${n}`, 60_000)
    await t.folder(dir, 'shop'); await t.say('fix the total'); await done(1); const one = await t.task(); assert.ok(one)
    await t.say(LATER, { send: false }); await sleep(600)
    await t.key('n', { ctrl: true }); await t.until(`!!${t.find('.start textarea')}`, 'a new chat'); await t.say('say: The lessons start on Monday.'); await done(2); const two = await t.wait(async () => { const id = await t.task(); return id !== one && id }, 'the second chat')
    await settings(t, 'Appearance'); await t.click('.skin b', 'Light'); await t.until(`document.querySelector('.skin[aria-checked=true] b')?.textContent.trim() === 'Light'`, 'the theme')
    await settings(t, 'General'); const has = await t.run(`!!${t.find(AWAKE)}`); let awake = null
    if (has) { const is = () => t.run(`document.querySelector(${str(AWAKE)}).ariaChecked`), was = await is(); await t.click(AWAKE); awake = await t.wait(async () => { const now = await is(); return now !== was && now }, 'the switch') } else fact('This system has no switch to stay awake, so only the theme stands for the settings')
    await leave(t); await t.key('n', { ctrl: true }); await t.until(`!!${t.find('.start textarea')}`, 'a new chat again'); await t.say(DRAFT, { send: false }); await sleep(1500); assert.equal(await t.run(box(t)), DRAFT)
    const chats = join(t.data, 'chats'), before = new Map(readdirSync(chats).map((c) => [c, readFileSync(join(chats, c, 'events.jsonl'), 'utf8')])), format = readFileSync(join(t.data, 'format.json'), 'utf8'), cart = readFileSync(join(dir, 'src/cart.js'), 'utf8')
    await t.shot('before the update'); assert.deepEqual(await t.main.wrong(), [], 'errors in the old page')

    await t.w.swap(process.argv[2])
    for (const f of ['savrion' + exe, 'savrion-engine' + exe]) assert.equal(sum(join(t.w.bin, f)), sum(join(process.argv[2], f)))
    fact(`format.json before: ${format.trim()}, after: ${readFileSync(join(t.data, 'format.json'), 'utf8').trim()}`)
    // The draft of the new chat, then the chats with every word, then the settings.
    if (!(await t.run(`!!${t.find('.start textarea')}`))) await t.key('n', { ctrl: true })
    await t.until(`${box(t)} === ${str(DRAFT)}`, 'the draft of a new chat', 20_000)
    await t.click(task(one), '', 20_000); await sees(t, 'fix the total', '.chat', 20_000); await t.until(`${box(t)} === ${str(LATER)}`, 'the draft in the chat')
    await t.click(task(two)); await sees(t, 'The lessons start on Monday.', '.chat', 20_000)
    for (const [c, text] of before) assert.ok(readFileSync(join(chats, c, 'events.jsonl'), 'utf8').startsWith(text), `chat ${c} has everything it had`); assert.equal(readFileSync(join(dir, 'src/cart.js'), 'utf8'), cart)
    await settings(t, 'Appearance'); assert.equal(await theme(t), 'Light'); if (has) { await settings(t, 'General'); await t.until(`document.querySelector(${str(AWAKE)})?.ariaChecked === ${str(awake)}`, 'the setting of the engine') }
    // And the old chat goes on.
    await leave(t); await t.click(task(two)); await t.say('append src/cart.js'); await t.wait(() => readFileSync(join(dir, 'src/cart.js'), 'utf8') !== cart || t.events().filter((e) => e.type === 'turn.done').length >= 3, 'the old chat goes on', 60_000)
    assert.doesNotMatch(t.w.outside(), /doesn't answer|damaged/i)
  }, {
    limit: 300, programs: OLD, old: true,
    seed: () => { assert.ok(OLD && existsSync(join(OLD, 'savrion' + exe)), 'SAVRION_OLD names no folder with the version before'); return process.platform === 'darwin' ? { SAVRION_DRIVE_STORE: undefined } : {} },
  }],
]
