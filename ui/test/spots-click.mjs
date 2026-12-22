// Where a task runs: another computer, a Linux in WSL, the cloud. npm run demo first. With a folder behind it: pictures.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until as untilOf, wait, withEdge } from './edge.mjs'

const until = (p, is, what) => untilOf(p, `!!(${is})`, what)
const shots = process.argv[2]
if (shots) mkdirSync(shots, { recursive: true })
await withEdge(async (p) => {
  const snap = async (name) => { if (!shots) return; for (const scheme of ['dark', 'light']) { await p.cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }] }); await wait(700); const { data } = await p.cdp('Page.captureScreenshot', { format: 'png' }); writeFileSync(join(shots, `${name}-${scheme}.png`), Buffer.from(data, 'base64')) } }
  const text = (s = 'body') => p.run((s) => document.querySelector(s)?.innerText ?? '', s), sees = (re) => until(p, `(${re}).test(document.body.innerText)`, String(re))
  const press = async (s) => { await until(p, `document.querySelector(${JSON.stringify(s)})`, s); await p.run((s) => document.querySelector(s).click(), s); await wait(150) }
  // The first menu comes from a file of its own, so it can be a moment later.
  const where = async () => { await press('.where .pick'); await until(p, `document.querySelector('.menu.works')`, 'the menu') }
  const named = async (s, t) => { await until(p, `[...document.querySelectorAll(${JSON.stringify(s)})].some((b) => b.innerText.trim().startsWith(${JSON.stringify(t)}))`, t); await p.run((s, t) => [...document.querySelectorAll(s)].find((b) => b.innerText.trim().startsWith(t)).click(), s, t); await wait(150) }
  const box = async (q) => { await p.open(`?full&still&${q}`); await until(p, `document.querySelector('.start .box textarea')`, 'the new task box') }
  const settings = async () => { await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click()); await named('.side-l .nav', 'Agents and models'); await until(p, `document.querySelector('[data-into=computers]')`, 'Other computers'); await p.run(() => document.querySelector('[data-into=computers]').click()); await wait(250) }
  const did = (t) => console.log('ok', t)
  const item = '.menu [role^=menuitem]'
  await p.size(1440, 900)

  // `copies` also chooses a folder, and that stays chosen for what comes after it.
  await box('copies')
  await where()
  const plain = await text('.menu.works')
  assert.match(plain, /In the folder itself/); assert.match(plain, /Add a computer/); assert.doesNotMatch(plain, /cloud|Studio/i)
  await snap('menu-plain')
  await named(item, 'Add a computer'); await sees(/Your other computers/); await sees(/None yet/)
  did('with only this computer there is no label that leads nowhere, and the way to add one')

  await named('.set-page button', 'Add a computer')
  await p.run(() => document.querySelector('.agent-add input').focus()); await p.type('-oProxyCommand=x'); await p.key('Enter')
  await sees(/isn’t an address/)
  await snap('add-wrong')
  did('a name that could be an option is refused in words')

  for (const how of ['new_key', 'other_key', 'wants_key', 'no_name', 'no_answer', 'no_shell']) {
    await box(`computers&spot=${how}`); await settings()
    await press('[data-computer="ssh:me@studio"] .btn, [data-computer="ssh:me@studio"] button')
    await until(p, `document.querySelector('[data-computer="ssh:me@studio"] .bad')`, how)
    assert.equal(await p.run(() => !!document.querySelector('.spot-c')), ['new_key', 'other_key', 'wants_key'].includes(how), how)
    if (how === 'new_key') await snap('computers-new-key')
  }
  did('every reason has words, and a command only where it helps')

  await box('computers'); await settings(); await sees(/Ubuntu/); await snap('computers')
  await box('computers')
  await p.run(() => { window.heard = (r) => { if (r.cmd === 'task.start_at' || r.cmd === 'task.start') window.started = r } })
  await where(); await snap('menu-computers'); await named(item, 'Studio')
  await sees(/no Undo here/); await sees(/shop/)
  await press('[data-folder]'); await named(item, 'Another folder'); await until(p, `document.querySelector('.spot-l .nav')`, 'folders'); await snap('folders-there')
  await named('.dialog .btn, .dialog button', 'Use this folder')
  await press('.box textarea'); await p.type('Tidy it'); await p.key('Enter')
  await until(p, 'window.started', 'the call')
  const call = await p.run(() => window.started)
  assert.equal(call.cmd, 'task.start_at'); assert.equal(call.args.on, 'ssh:me@studio'); assert.equal(call.args.folder, '/home/me/work/shop')
  await sees(/Connecting to Studio|Studio · shop/)
  did('a task starts there, with the folder there')

  await box('spottask')
  for (const [t, re] of [['Tidy the photo', /Studio · shop/], ['Write tests', /Cloud · shop/], ['Speed up', /was lost/]]) { await named('.nav.task', t); await sees(re); await snap(`task-${t.split(' ')[0].toLowerCase()}`) }
  did('a chat that runs elsewhere says so')

  await box('codexcloud&copies'); await where(); assert.doesNotMatch(await text('.menu.works'), /cloud/i)
  did('the cloud is only there for an agent that has it')

  await p.size(620, 760); await box('computers'); await where(); await named(item, 'A build machine')
  assert.equal(await p.run(() => document.documentElement.scrollWidth <= innerWidth), true); await snap('narrow')
  did('a long name fits in a narrow window')
})
