// A question on the side, another agent that looks at the changes, and a picture that costs money at a service. The services are
// made up and on this computer. The key is made up too, but it stands in the real key store of this system, and is gone at the end.
import { spawn, spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, readdirSync, readFileSync, realpathSync } from 'node:fs'
import { join } from 'node:path'
import { createInterface } from 'node:readline'
import { assert, exe, sleep, windows } from './lib.mjs'
import { ready } from './review.mjs'
import { card, chat, sees, words } from './things.mjs'

/// The name under which this test's key stands in the store: it can never be a key of a user.
const named = (data) => `Savrion test ${createHash('sha256').update(windows ? data : realpathSync(data)).digest('hex').slice(0, 12)}: OpenAI`
/// Whether it's there, and taking it out. Never prints what is kept.
const store = (name, what) => {
  const [program, args] = windows ? ['cmdkey', what === 'has' ? ['/list'] : [`/delete:${name}`]]
    : process.platform === 'darwin' ? ['security', [what === 'has' ? 'find-generic-password' : 'delete-generic-password', '-s', name]] : ['secret-tool', [what === 'has' ? 'lookup' : 'clear', 'entry', name]]
  const r = spawnSync(program, args, { encoding: 'utf8', windowsHide: true, timeout: 20_000 }); if (r.error) throw new Error(`${program}: ${r.error.message}`)
  return windows ? r.stdout.includes(name) : r.status === 0
}
let services = null
/// crates/connect/examples/pretend-services.rs, until this ends.
async function pretend() {
  const program = [join(process.argv[2], 'pretend-services' + exe), join(process.argv[2], 'examples/pretend-services' + exe)].find(existsSync); assert.ok(program, 'pretend-services is next to savrion (cargo build --release -p connect --example pretend-services)')
  const child = spawn(program, [], { stdio: ['pipe', 'pipe', 'inherit'], windowsHide: true }), heard = [], lines = createInterface({ input: child.stdout })
  const first = await new Promise((ok, no) => { child.once('error', no); child.once('exit', () => no(new Error('the pretend services ended'))); lines.once('line', (l) => ok(JSON.parse(l))) }); lines.on('line', (l) => heard.push(JSON.parse(l)))
  services = { ...first, pictures: () => heard.filter((h) => h.path.includes('/images/')), stop: () => child.kill() }; return { SAVRION_FAKE_SERVICES: String(first.port) }
}
const holds = (dir, word) => readdirSync(dir, { withFileTypes: true }).flatMap((e) => { const p = join(dir, e.name); if (e.isDirectory()) return e.name === 'webview' ? [] : holds(p, word); try { return readFileSync(p).includes(word) ? [p] : [] } catch { return [] } })
const connections = async (t) => { await t.click('.side-b .nav', 'Settings'); await t.click('.side-l .nav', 'Connections'); await t.until(`!!document.querySelector('[data-service="openai"]')`, 'the services', 20_000) }

export default [
  ['a question on the side', async (t) => {
    const dir = await chat(t), said = () => t.events().filter((e) => e.type === 'message.user').length, before = said()
    const ask = async (text, n) => { await t.until(`document.activeElement?.closest('.as-b')`, 'you can type'); await t.main.type(text); await t.key('Enter'); await t.until(`document.querySelectorAll('.as-f').length === ${n}`, `answer ${n}`, 40_000) }
    await t.say('/btw', { send: false }); await t.click('#pmt [role=option]', 'Ask on the side'); await t.until(`!!document.querySelector('.as-all')`, 'the questions on the side'); await ask('what do you know?', 1)
    assert.match(await words(t, '.as-a'), /I know: .*Ready/, 'it knows the chat'); assert.equal(said(), before, 'the chat doesn\'t hear of it')
    // It changes nothing, also when the agent would.
    await ask('append on-the-side.js', 2); assert.ok(!existsSync(join(dir, 'on-the-side.js'))); assert.equal(said(), before)
    await t.click('.as-f .b', 'Put it in the chat'); await sees(t, 'Asked on the side', '.box-f'); assert.equal(said(), before, 'you send it yourself')
  }, { limit: 150 }],

  ['another agent looks at the changes', async (t) => {
    const { copy } = await ready(t), was = readFileSync(join(copy, 'src/cart.js'), 'utf8')
    await t.click('button.b.pri', 'Read the changes'); await t.click('.ai-r .b', 'Get a second opinion'); await t.click('.ai-who .mi', 'Claude')
    await t.until(`!!document.querySelector('.ai-f')`, 'what it found', 60_000); await sees(t, 'An empty cart gives a wrong total.', '.ai-f'); await sees(t, 'Claude', '.ai-r'); assert.equal(readFileSync(join(copy, 'src/cart.js'), 'utf8'), was, 'it changed nothing')
    // Nothing goes back to the first agent before a click.
    const said = () => t.events().filter((e) => e.type === 'message.user').length, n = said(); await t.click('.ai-f .b', 'Fix this'); await t.wait(() => said() === n + 1, 'it goes to the first agent'); assert.match(t.events().filter((e) => e.type === 'message.user').at(-1).data.text, /^Claude looked at your changes[\s\S]*An empty cart/)
  }, { limit: 180 }],

  ['a paid request asks first', async (t) => {
    const name = named(t.data)
    try {
      assert.equal(store(name, 'has'), false, 'no key yet')
      // The key goes from the page to the store of the system, and nowhere else.
      await connections(t); await t.click('[data-service="openai"] .b', 'Add OpenAI'); await t.click('.cn-k input[type=password]'); await t.main.type(services.key); await t.key('Enter')
      await sees(t, 'Ready', '[data-service="openai"]', 30_000); assert.equal(store(name, 'has'), true, 'it stands in the store of the system')
      assert.equal(await t.run((k) => document.documentElement.outerHTML.includes(k) || JSON.stringify({ ...localStorage, ...sessionStorage }).includes(k), services.key), false, 'the page keeps it nowhere'); assert.deepEqual(holds(t.data, services.key), [], 'nor does a file of Savrion')
      // Under Ask me: first the question with what it costs, and before the yes the service hears nothing.
      await t.key('Escape'); await t.until(`!!${t.find('.start textarea')}`, 'the start screen'); await t.mode('Ask me'); await t.say('make: {"prompt":"a fox"}'); await t.until(card('Make this?'), 'the question', 40_000)
      await sees(t, 'costs money', 'section.card'); await sleep(1500); assert.equal(services.pictures().length, 0, 'nothing was asked before the yes')
      await t.click('section.card .acts button', 'Allow once'); await t.until(`(() => { const i = document.querySelector('.mk-img img'); return !!i && i.complete && i.naturalWidth > 0 })()`, 'the picture', 40_000)
      assert.equal(services.pictures().length, 1); assert.ok(services.pictures()[0].with_key, 'with the key'); assert.match(JSON.stringify(services.pictures()[0].body), /a fox/)
      // And after a no it hears nothing at all.
      await t.wait(() => t.events().some((e) => e.type === 'turn.done'), 'the end of the turn', 40_000); await t.say('make: {"prompt":"a boat"}'); await t.until(card('Make this?'), 'the question again', 40_000); await sleep(1000); await t.click('section.card .acts button', 'Decline')
      await t.wait(() => t.events().some((e) => e.type === 'question.answered' && e.data.given[0].answers[0] === 'deny'), 'the no'); await sleep(2000); assert.equal(services.pictures().length, 1, 'a no costs nothing')
      await connections(t); if (!(await t.run(`!!${t.find('[data-service="openai"] .b', 'Remove')}`))) await t.click('[data-service="openai"] .cn-l')
      await t.click('[data-service="openai"] .b', 'Remove'); await t.click('[data-service="openai"] .b', 'Remove OpenAI'); await t.wait(() => !store(name, 'has'), 'it is out of the store')
    } finally { services?.stop(); if (store(name, 'has')) { store(name, 'remove'); assert.equal(store(name, 'has'), false, 'the made-up key is gone') } }
  }, { seed: pretend, limit: 240 }],
]
