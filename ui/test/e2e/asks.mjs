// Ask me: a question for every step, answered yes and no. And an agent that can't be made to ask is never sent a message.
import { chmodSync, copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { assert, exe, shop, sleep, str } from './lib.mjs'

const card = (title) => `[...document.querySelectorAll('section.card h2')].find((h) => h.checkVisibility() && h.innerText.startsWith(${str(title)}))`
/// The pretend agent that speaks ACP, next to savrion or in its examples folder.
const acp = () => [join(process.argv[2], 'pretend-acp' + exe), join(process.argv[2], 'examples/pretend-acp' + exe)].find(existsSync)

export default [
  ['approval under Ask me, accept and deny', async (t) => {
    const dir = shop(join(t.top, 'shop')), before = readFileSync(join(dir, 'src/cart.js'), 'utf8')
    await t.folder(dir, 'shop')
    await t.mode('Ask me')
    await t.say('fix the total')
    // First the command: allowed once.
    await t.until(card('Run this command?'), 'the question about npm test', 30_000)
    await sleep(800) // Clicks right after a card appears are ignored on purpose.
    await t.click('section.card .acts button', 'Allow once')
    await t.wait(() => t.events().some((e) => e.type === 'step.done' && e.data.step.title === 'npm test' && e.data.ok), 'npm test ran', 30_000)
    // Then the change of a file: declined, and every later question too.
    let declined = 0
    while (!t.events().some((e) => e.type === 'turn.done')) {
      const shown = await t.run(`!!${card('')}`)
      if (shown && !(await t.run(`!!${card('You stopped')}`))) { await sleep(800); await t.click('section.card .acts button', 'Decline'); declined++; await t.wait(async () => !(await t.run(`!!${card('')}`)) || t.events().some((e) => e.type === 'turn.done'), 'the card goes', 10_000).catch(() => {}) }
      else await sleep(100)
      if (declined > 6) throw new Error('more questions than the recording has')
    }
    const ev = t.events(), answered = ev.filter((e) => e.type === 'question.answered')
    assert.ok(declined >= 1)
    assert.deepEqual(answered[0].data.given[0].answers, ['allow'])
    assert.ok(answered.slice(1).every((a) => a.data.given[0].answers[0] === 'deny'), str(answered.map((a) => a.data.given)))
    assert.ok(ev.some((e) => e.type === 'step.done' && e.data.ok === false && /declined/.test(e.data.output ?? '')), 'the agent heard no')
    assert.equal(readFileSync(join(dir, 'src/cart.js'), 'utf8'), before, 'the declined change is not in the file')
  }],

  ['ACP agent that refuses an asking mode is not sent anything', async (t) => {
    await t.until(`!!document.querySelector('[aria-label^="Model:"]')`, 'the model choice')
    // Its models come once it started; the menu can open before that, so it is tried for up to half a minute.
    for (let i = 0; ; i++) {
      await t.click('[aria-label^="Model:"]')
      try { await t.click('.menu.models [role=option]', 'Small one', 4000); break } catch (e) { if (i === 6) throw e; await t.key('Escape'); await sleep(1000) }
    }
    await t.until(`document.querySelector('[aria-label^="Model:"]')?.ariaLabel.includes('Small one')`, 'the pretend ACP agent is chosen')
    await t.key('Escape'); await t.until(`!document.querySelector('.menu.models')`, 'the menu closes') // It stays open for the effort.
    await t.mode('Ask me')
    await t.say('echo hello')
    // A failed task is one quiet row above the box, named by what went wrong.
    await t.until(`[...document.querySelectorAll('.halt-r')].some((r) => r.checkVisibility() && (r.ariaLabel ?? '').startsWith('Pretend can') && r.innerText.includes("didn't send your message"))`, 'the refusal', 30_000)
    // The task failed with that reason, and the message waits in the queue: it is not in the chat.
    await t.wait(() => /can't be set to ask before each step/.test(readFileSync(join(t.data, 'list.jsonl'), 'utf8')), 'the task failed with the reason')
    // One message waits: the folded queue counts it, or the stop row says it is read first.
    await t.until(`document.body.innerText.includes('1 queued message') || [...document.querySelectorAll('.halt-r')].some((r) => r.innerText.includes('reads your waiting message first'))`, 'the message waits')
    const ev = t.events()
    assert.ok(!ev.some((e) => e.type === 'message.user' || e.type === 'message.agent' || e.type.startsWith('step.')), 'nothing was sent or ran: ' + str(ev.map((e) => e.type)))
    // It keeps its own record of what it was told: no message arrived.
    assert.ok(!existsSync(join(t.top, 'acp-chats')) || !/hello/.test(JSON.stringify(readdirAll(join(t.top, 'acp-chats')))), 'the agent never got the message')
    // With Full access the same agent works, so the refusal was about the mode alone.
    await t.mode('Full access'); await sleep(300)
    await t.say('echo again')
    await t.wait(() => t.events().some((e) => e.type === 'message.agent' && /again/.test(e.data.text)), 'it answers with Full access', 30_000)
  }, {
    seed: ({ top }) => {
      const from = acp(), to = join(top, 'acp/pretend-acp' + exe); assert.ok(from, 'pretend-acp is next to savrion (cargo build --release -p agents --example pretend-acp)')
      mkdirSync(join(top, 'acp')); copyFileSync(from, to); chmodSync(to, 0o755); mkdirSync(join(top, 'acp-chats'))
      writeFileSync(join(top, 'data/agents.json'), str({ own: [{ id: 'pretend', name: 'Pretend', command: `"${to}" --stubborn --chats "${join(top, 'acp-chats')}"`, on: true }] }))
    },
  }],
]

function readdirAll(dir) {
  return readdirSync(dir).map((f) => { const p = join(dir, f); return statSync(p).isDirectory() ? readdirAll(p) : readFileSync(p, 'utf8') })
}
