// First start, a new task with a folder, a streamed answer, Stop, and two agents working at the same time.
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { assert, shop, sleep, str } from './lib.mjs'

export default [
  ['first start', async (t) => {
    await t.until(`document.querySelector('.start h1')?.innerText === 'What do you want to work on?'`, 'the start screen')
    assert.ok(await t.run(`!!document.querySelector('.start .box textarea[aria-label="New chat"]')`), 'a box for the first chat')
    assert.ok(await t.run(`!document.querySelector('.title h1') && !document.querySelector('.nav.task')`), 'no task yet')
    // The pretend agent is there and ready, the folder choice too.
    await t.until(`[...document.querySelectorAll('.fr')].length > 0`, 'the agents')
    assert.ok(await t.run(`!!document.querySelector('button[data-folder]')`))
    // A fresh folder needs no backup, and gets the current format.
    assert.equal(JSON.parse(readFileSync(join(t.data, 'format.json'), 'utf8')).format, 2)
    assert.deepEqual(readdirSync(t.top).filter((f) => f.startsWith('data-backup')), [])
    assert.ok(existsSync(join(t.data, 'engine.address')))
    assert.doesNotMatch(t.w.outside(), /doesn't answer|backup/i)
    // A chat without a folder answers too.
    await t.say('hello there')
    await t.wait(() => t.events().some((e) => e.type === 'turn.done'), 'the first answer', 40_000)
    await t.until(`!!document.querySelector('.title h1') && !!document.querySelector('.nav.task.on')`, 'the chat is open')
  }],

  ['new task with a folder, streamed', async (t) => {
    const dir = shop(join(t.top, 'shop'))
    await t.folder(dir, 'shop')
    await t.until(`document.querySelector('.start textarea')?.placeholder.includes('shop')`, 'the box names the folder')
    await t.say('fix the total')
    await t.until(`!!document.querySelector('.title h1')`, 'the task opens')
    const id = await t.task(); assert.ok(id)
    // While it writes, the same answer gets longer on the screen before the turn is done.
    const seen = []
    for (const s = Date.now(); Date.now() - s < 30_000 && !t.events().some((e) => e.type === 'turn.done'); await sleep(60)) {
      const n = await t.run(`[...document.querySelectorAll('.md')].map((e) => e.innerText.length).join(',')`)
      if (n && n !== seen.at(-1)) seen.push(n)
    }
    assert.ok(seen.length >= 3, 'the answer came in parts: ' + str(seen))
    const ev = t.events().filter((e) => e.task === id)
    assert.equal(ev.find((e) => e.type === 'message.user')?.data.text, 'fix the total')
    assert.ok(ev.some((e) => e.type === 'turn.done'), 'the turn ended')
    assert.ok(ev.filter((e) => e.type === 'message.agent').length >= 2)
    // It works in the folder itself: the change is there.
    assert.match(readFileSync(join(dir, 'src/cart.js'), 'utf8'), /item\.price \* item\.quantity/)
    // The last thing it said is on the screen in full.
    const last = ev.filter((e) => e.type === 'message.agent').at(-1).data.text
    await t.until(`document.body.innerText.includes(${str(last.split('\n')[0].slice(0, 40))})`, 'the last answer')
  }, { env: { SAVRION_FAKE_SPEED: '3' } }],

  ['stop', async (t) => {
    const dir = shop(join(t.top, 'shop'))
    await t.folder(dir, 'shop')
    await t.say('fix the total')
    await t.wait(() => t.events().some((e) => e.type === 'step.started'), 'the agent works', 30_000)
    await t.click('button.send.stop[aria-label="Stop"]')
    await t.wait(() => t.events().some((e) => e.type === 'turn.stopped'), 'the turn stopped')
    // A stop is one quiet row above the box, named by what happened.
    await t.until(`[...document.querySelectorAll('.halt-r')].some((r) => r.checkVisibility() && (r.ariaLabel ?? '').startsWith('You stopped'))`, 'the row says so')
    await t.until(`!!${t.find('.halt-r button', 'Continue')}`, 'it can go on')
    // Nothing more happens after Stop.
    const n = t.events().length; await sleep(2500)
    assert.equal(t.events().length, n, 'nothing after the stop: ' + str(t.events().slice(n).map((e) => e.type)))
    assert.ok(!t.events().some((e) => e.type === 'turn.done'))
    assert.doesNotMatch(readFileSync(join(dir, 'src/cart.js'), 'utf8'), /item\.price \* item\.quantity/, 'the edit never came')
    // Continue goes on where it was.
    await sleep(700); await t.click('.halt-r button', 'Continue')
    await t.wait(() => t.events().some((e) => e.type === 'turn.done'), 'it finished after Continue', 60_000)
  }, { env: { SAVRION_FAKE_SPEED: '1' } }],

  // Savrion has no single message to two agents; this is the nearest: two tasks with two agents, at the same time.
  ['two agents at once', async (t) => {
    const start = async (agent, text) => {
      await t.key('n', { ctrl: true }); await t.until(`!document.querySelector('.title h1') && !!document.querySelector('.start textarea')`, 'a new task')
      await t.model(agent, 'Recording'); await t.say(text)
      await t.until(`!!document.querySelector('.title h1') && document.querySelector('.title h1').innerText.length > 0`, 'the task'); return t.task()
    }
    const a = await start('Test agent', 'hello from the first'), b = await start('Claude', 'hello from the second')
    assert.notEqual(a, b)
    const kinds = t.list(); assert.equal(kinds.get(a)?.agent, 'fake', str(kinds.get(a))); assert.equal(kinds.get(b)?.agent, 'claude', 'the second has the other agent')
    await t.wait(() => t.events().some((e) => e.task === b && e.type === 'turn.started'), 'the second works')
    assert.ok(!t.events().some((e) => e.task === a && e.type === 'turn.done'), 'while the first still works')
    const ev = await t.wait(() => { const ev = t.events(); return [a, b].every((x) => ev.some((e) => e.task === x && e.type === 'turn.done')) && ev }, 'both answered', 60_000)
    for (const x of [a, b]) assert.equal(new Set(ev.filter((e) => e.task === x).map((e) => e.chat)).size, 1, 'each task in its own chat')
    assert.notEqual(ev.find((e) => e.task === a).chat, ev.find((e) => e.task === b).chat)
    // The sidebar lists both, and each chat shows its own message.
    await t.until(`document.querySelectorAll('.nav.task').length === 2`, 'both in the sidebar')
    await t.run(`document.querySelector(${str(`.nav.task[data-key="${a}"]`)}).click()`)
    await t.until(`document.querySelector('.nav.task.on')?.dataset.key === ${str(a)} && [...document.querySelectorAll('.r-me, .bubble')].some((e) => e.innerText.includes('hello from the first'))`, 'the first chat')
    assert.ok(!(await t.run(`[...document.querySelectorAll('.r-me, .bubble')].some((e) => e.innerText.includes('hello from the second'))`)), 'without the other one')
  }, { env: { SAVRION_FAKE_SPEED: '1' } }],
]
