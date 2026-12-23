// The engine dies: while the agent works, and while a message is on its way. And a 0.1.0 data folder is backed up first.
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { assert, shop, sleep, str } from './lib.mjs'

/// The one engine of this test, by its id. Never another one.
const engine = async (t) => { const [pid, ...more] = await t.wait(() => { const p = t.w.engines(); return p.length ? p : null }, 'its engine'); assert.equal(more.length, 0, 'one engine'); return pid }
const kill = async (t, pid) => { process.kill(pid, 'SIGKILL'); await t.wait(() => !t.w.engines().includes(pid), 'the engine is gone') }

export default [
  ['recovery after the engine is killed', async (t) => {
    const dir = shop(join(t.top, 'shop'))
    await t.folder(dir, 'shop')
    await t.say('fix the total')
    await t.until(`!!document.querySelector('.title h1')`, 'the task')
    const id = await t.task()
    // 1. Killed while the agent works: the chat says so, and it can go on.
    await t.wait(() => t.events().some((e) => e.type === 'step.started'), 'the agent works', 30_000)
    const first = await engine(t); await kill(t, first)
    const stopped = await t.wait(() => t.events().find((e) => e.task === id && e.type === 'turn.stopped'), 'the new engine notes the stop', 30_000)
    assert.match(stopped.data.text ?? '', /engine of Savrion restarted/)
    const second = await engine(t); assert.notEqual(second, first, 'a new engine')
    // A stop is one quiet row above the box. After a restart it says that the engine restarted.
    await t.until(`[...document.querySelectorAll('.halt-r')].some((r) => r.checkVisibility() && /stopped|restarted/.test(r.innerText))`, 'the row after the restart', 20_000)
    await t.until(`!!${t.find('.halt-r button', 'Continue')}`, 'Continue')
    assert.doesNotMatch(t.w.outside(), /doesn't answer/)

    // 2. Killed while a message is on its way: nothing is lost, and Retry sends it once.
    await t.w.pause(second, 'suspend')
    await t.say('append src/cart.js')
    await sleep(800)
    await kill(t, second)
    // First “Not confirmed as sent”; once the new engine shows that the chat never got it, “Couldn’t send”.
    await t.until(`!!document.querySelector('.ns[role=group]')`, 'the card about the message', 30_000)
    await t.until(`document.querySelector('.ns').ariaLabel === 'Not sent' && /Savrion restarted/.test(document.querySelector('.ns').innerText)`, 'it knows that the message did not arrive', 30_000)
    assert.match(await t.run(`document.querySelector('.ns').innerText`), /Retry/)
    assert.ok(!t.events().some((e) => e.type === 'message.user' && e.data.text === 'append src/cart.js'), 'not in the chat yet')
    await t.wait(async () => (await t.w.engines()).length === 1, 'a third engine')
    await sleep(700); await t.click('.ns button', 'Retry')
    await t.wait(() => t.events().some((e) => e.type === 'message.user' && e.data.text === 'append src/cart.js'), 'the message arrived', 30_000)
    await t.until(`!document.querySelector('.ns')`, 'the card is gone')
    await sleep(2000)
    assert.equal(t.events().filter((e) => e.type === 'message.user' && e.data.text === 'append src/cart.js').length, 1, 'sent once')
  }, { env: { SAVRION_FAKE_SPEED: '1' } }],

  ['data of 0.1.0 is backed up before it changes', async (t) => {
    // A chat made the usual way, so the data is real.
    await t.say('hello from the old version')
    await t.wait(() => t.events().some((e) => e.type === 'turn.done'), 'the answer', 40_000)
    const id = await t.task(), ev = t.events().length
    // Now it is as 0.1.0 left it: the window is held, the engine ends, the marker says format 1.
    await t.w.pause(t.w.pid, 'suspend')
    try {
      await kill(t, await engine(t))
      for (const s = Date.now(); ; await sleep(100)) { try { writeFileSync(join(t.data, 'format.json'), str({ format: 1, by: '0.1.0' })); break } catch (e) { if (Date.now() - s > 5000) throw e } }
    } finally { t.w.pause(t.w.pid, 'resume') }
    // The window starts the engine again, and that backs it up first.
    const backup = await t.wait(() => readdirSync(t.top).find((f) => /^data-backup-\d{4}-\d\d-\d\d-\d{6}$/.test(f)), 'the backup folder', 40_000)
    const made = join(t.top, backup)
    await t.wait(() => existsSync(join(made, 'backup.json')), 'its description')
    const about = JSON.parse(readFileSync(join(made, 'backup.json'), 'utf8'))
    assert.equal(about.from, 1); assert.equal(about.to, 2); assert.ok(about.files > 0, str(about))
    assert.equal(JSON.parse(readFileSync(join(made, 'format.json'), 'utf8')).format, 1, 'the backup is the old data')
    assert.ok(existsSync(join(made, 'list.jsonl')) && existsSync(join(made, 'chats')), 'with the list and the chats')
    assert.ok(!existsSync(join(made, 'webview')), 'without what is made again')
    await t.wait(() => { try { return JSON.parse(readFileSync(join(t.data, 'format.json'), 'utf8')).format === 2 } catch { return false } }, 'the data is format 2 now', 30_000)
    assert.ok(!existsSync(join(t.data, 'backing-up.txt')) && !existsSync(join(t.data, 'backup-needed.txt')))
    assert.match(readFileSync(join(t.data, 'engine.log'), 'utf8'), /Backed up \d+ files/)
    assert.doesNotMatch(t.w.outside(), /backup|doesn't answer/i)
    // And the window shows the same chat, still whole.
    assert.ok(t.events().length >= ev)
    await t.until(`!!document.querySelector(${str(`.nav.task[data-key="${id}"]`)})`, 'the old task in the sidebar', 30_000)
    await t.say('and after the update')
    await t.wait(() => t.events().filter((e) => e.type === 'turn.done').length >= 2, 'it answers after the update', 40_000)
  }],
]
