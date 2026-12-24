// Getting a new copy ready: nothing happens before a yes to exactly what is on the screen, and nothing of it ever blocks the chat.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], failed = []
await withEdge(async (p) => {
  const text = () => p.run(() => document.body.innerText), has = (t) => `document.body.innerText.includes(${JSON.stringify(t)})`
  const by = (s, t) => p.run((s, t) => { const b = [...document.querySelectorAll(s)].find((x) => x.innerText.startsWith(t) || x.getAttribute('aria-label')?.startsWith(t)); if (!b) throw new Error(`no ${t}`); b.click() }, s, t)
  const steps = () => p.run(() => document.querySelector('.ready')?.innerText ?? '')
  const start = async (q, words = 'Build a page for orders') => { await p.open('?' + q); await until(p, `document.querySelector('.box textarea')`, 'the box'); await p.run(() => document.querySelector('.box textarea').focus()); await p.type(words); await p.key('Enter') }
  const test = async (name, f) => { if (only && !name.includes(only)) return; await p.size(1440, 900); p.errors.length = 0; try { await f(); assert.deepEqual(p.errors, []); console.log('ok   ' + name) } catch (e) { failed.push(name); console.log(`NOT  ${name}: ${e.message}`, p.errors.slice(0, 2).map((x) => x.slice(0, 400))) } }

  await test('the first task asks, shows every command and file, and begins only after a yes', async () => {
    await start('full&copies&getready'); await until(p, has('May Savrion get this copy of'), 'the question'); await until(p, `document.querySelector('.ready')`, 'the steps above it')
    const t = await text(); for (const x of ['npm ci', 'cargo fetch', '.env', 'packages/api/.env.local', '7 values', 'also passwords and keys', 'with your rights']) assert.ok(t.includes(x), x)
    assert.ok(!t.includes('Installing packages'), 'nothing runs yet')
    // Your own message stands above it, once.
    assert.equal(await p.run(() => document.querySelectorAll('.bubble').length), 1); assert.ok(await p.run(() => document.querySelector('.bubble').getBoundingClientRect().top < document.querySelector('.ready').getBoundingClientRect().top))
    // The agent's logo is on the line of the words next to it.
    const off = await p.run(() => { const mid = (e) => { const r = e.getBoundingClientRect(); return r.top + r.height / 2 }, row = document.querySelector('.r-ready'); return Math.abs(mid(row.querySelector('.turn-a')) - mid(row.querySelector('.sum b'))) }); assert.ok(off < 3, `the logo is ${off} px off`)
    // A key that was still on its way from typing is not a yes.
    await wait(700); await p.key('1', { alt: true }); await p.key('1', { alt: true }); await until(p, has('Installing packages'), 'the steps')
    assert.match(await steps(), /Getting the task ready[\s\S]*Copied the code[\s\S]*Copied 2 files[\s\S]*Installing packages[\s\S]*starts on your message/)
    await until(p, has('I’ll first look at how'), 'the agent', 15000); assert.match(await steps(), /Got the task ready/); assert.equal(await p.run(() => [...document.querySelectorAll('.bubble')].filter((b) => b.innerText === 'Build a page for orders').length), 1)
    assert.ok(await p.run(() => document.querySelector('.bubble').getBoundingClientRect().top < document.querySelector('.ready').getBoundingClientRect().top), 'still above it')
  })
  await test('a task in your own folder never asks and gets nothing ready', async () => {
    await p.open('?full&getready'); await until(p, `document.querySelector('[aria-label^="Folder:"]')`, 'the box'); await p.run(() => document.querySelector('[aria-label^="Folder:"]').click()); await until(p, `document.querySelector('.menu.projects')`, 'the folders')
    await by('.menu .mi', 'tidepool'); await until(p, `document.querySelector('.where')?.innerText.includes('In the folder itself')`, 'in the folder'); await p.type('Build a page'); await p.key('Enter'); await until(p, `document.querySelector('.chat .bubble')`, 'the chat'); await wait(1500); const t = await text()
    assert.ok(!/May Savrion get|Getting the task ready|npm ci/.test(t), t.slice(0, 300)); assert.equal(await p.run(() => document.querySelectorAll('.ready, .setup-w').length), 0)
  })
  await test('start without it: no step runs', async () => {
    await start('full&copies&getready'); await until(p, has('Start without it'), 'the question'); await wait(700); await by('.answer', 'Start without it'); await until(p, has('I’ll first look at how'), 'the agent', 10000)
    assert.ok(!/Install|npm ci/.test(await steps()))
  })
  await test('Stop ends one step, and a second click on it does nothing to the next', async () => {
    await start('full&copies&slowready'); await until(p, has('Installing packages'), 'the step'); await wait(300)
    await p.run(() => { const b = document.querySelector('.ready-r > .b'); b.click(); b.click() }); await until(p, has('you stopped it'), 'stopped'); await until(p, `document.querySelectorAll('.ready-i.run').length === 1`, 'the next step runs')
    await by('.ready-r > .b', 'Stop'); await until(p, has('I’ll first look at how'), 'the agent starts anyway', 10000)
    assert.match(await steps(), /Didn’t get all of it ready/)
  })
  await test('a failed step shows its output, blocks nothing, and can be tried again', async () => {
    await start('full&copies&badready&speed=4'); await until(p, has('Couldn’t install the packages'), 'failed', 10000); await until(p, has('I’ll first look at how'), 'the agent', 10000)
    assert.match(await steps(), /ENOTFOUND[\s\S]*The task goes on without it, and Claude knows/)
    await by('.ready .more', 'Show all'); await until(p, has('npm verbose cli'), 'all of the output')
    await by('.ready-a .b', 'Try again'); await until(p, has('Tries again when Claude is done'), 'it waits for the agent'); await by('.ready-a .b', 'Don’t'); await until(p, `${has('The task goes on without it')}`, 'taken back')
    // Also while the agent waits for an answer: its turn isn't over then.
    await until(p, `document.querySelector('.card .answer')`, 'its question'); await by('.ready-a .b', 'Try again'); await until(p, has('Tries again when Claude is done'), 'it waits for the agent and your answer')
  })
  await test('a script that changed is shown whole and asks again; code of someone else never counts for all tasks', async () => {
    await start('full&copies&newscript'); await until(p, has('has changed. Run it?'), 'asks again'); assert.match(await text(), /scripts\/setup\.sh[\s\S]*pnpm db migrate --env test[\s\S]*node scripts\/make-types\.js/)
    await start('full&copies&theirs'); await until(p, has('pull request #218 of someone else'), 'asks'); const t = await text(); assert.ok(!t.includes('Yes, for every new copy') && !t.includes('Never for this project'))
  })
  await test('the list: from the page of the project, changed with the keyboard, and only saved on Save', async () => {
    await p.open('?full&copies')
    const projectMenu = '.side h2 [aria-label="More for tidepool"][aria-haspopup=menu]'
    await until(p, "document.querySelector(" + JSON.stringify(projectMenu) + ")", 'the tidepool project menu')
    await p.run(s => document.querySelector(s).click(), projectMenu)
    await until(p, () => document.querySelector('.menu .mi'), 'the project actions')
    await by('.mi', 'Project settings'); const line = `[...document.querySelectorAll('.pro-page *')].filter((x) => x.innerText?.startsWith('Getting copies ready') && x.querySelector('.b')).at(-1)?.querySelector('.b')`; await until(p, line, 'its line on the page')
    await p.run(`${line}.click()`); await until(p, `document.querySelectorAll('.setup-c input').length === 2`, 'the list'); const t = await text()
    assert.match(t, /Git leaves these out/); assert.match(t, /The agent can read everything in these files/); assert.match(t, /uv isn’t on this computer/); assert.match(t, /Show 2 other files/)
    // The second command goes up with the arrow.
    await p.run(() => document.querySelectorAll('.setup-c .grab')[1].focus()); await p.key('ArrowUp'); await wait(100); assert.deepEqual(await p.run(() => [...document.querySelectorAll('.setup-c input')].map((i) => i.value)), ['cargo fetch', 'npm ci'])
    await by('.setup .check', 'packages/'); await by('.setup .acts .b', 'Allow for new copies'); await until(p, `!document.querySelector('.setup-d')`, 'closed')
    await p.key('n', { ctrl: true }); await until(p, `document.querySelector('.start .box textarea') && document.querySelector('[aria-label="Folder: tidepool"]')`, 'a new task in this project')
    await p.run(() => document.querySelector('.box textarea').focus()); await p.type('Build it'); await p.key('Enter'); await until(p, has('Copied .env'), 'it runs without asking'); assert.ok(!(await steps()).includes('.env.local'))
    await until(p, has('cargo fetch'), 'in your order')
  })
  await test('Change the list in the question: what you save is the answer', async () => {
    await start('full&copies&getready'); await until(p, has('Change the list'), 'the question'); await by('.card .acts .b', 'Change the list'); await until(p, `document.querySelectorAll('.setup-c input').length === 2`, 'the list')
    await by('.setup-c .b', 'Remove cargo fetch'); await by('.setup .acts .b', 'Allow for new copies'); await until(p, has('Installing packages'), 'it goes on'); await until(p, has('I’ll first look at how'), 'the agent', 10000); assert.ok(!(await steps()).includes('cargo fetch'))
  })
})
if (failed.length) { console.error(`${failed.length} failed`); process.exit(1) }
