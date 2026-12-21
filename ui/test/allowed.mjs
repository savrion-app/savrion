// How much an agent may decide: what it starts with, the line about it, and what you allow from now on. npm run demo first.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

let n = 0
const did = (t) => { n++; console.log('ok', t) }
await withEdge(async (p) => {
  const all = (s) => `[...document.querySelectorAll(${JSON.stringify(s)})]`, text = (s) => p.run(`document.querySelector(${JSON.stringify(s)})?.innerText ?? ''`), many = (s) => p.run(`${all(s)}.map((x) => x.innerText.replace(/\\s+/g, ' ').trim())`)
  const click = async (s, i = 0) => { await until(p, `${all(s)}.at(${i})`, s); await p.run(`${all(s)}.at(${i}).click()`); await wait(150) }
  const named = async (s, t) => { const f = `${all(s)}.find((x) => (x.title || x.innerText).trim().startsWith(${JSON.stringify(t)}))`; await until(p, f, `${s} ${t}`); await p.run(`${f}.click()`); await wait(150) }
  const start = async (q) => { await p.open(`?${q}`); await until(p, `document.querySelector('.side, .start') && document.documentElement.dataset.parts !== undefined`, 'start') }
  const fresh = async (q) => { await start(q); await p.run('localStorage.clear()'); await p.open(`?${q}`, true); await until(p, `document.querySelector('.side, .start') && document.documentElement.dataset.parts !== undefined`, 'start') }
  // One button in the box for model, effort and permission: its name ends with the permission, and its menu has a row that opens the four.
  const setting = () => p.run(`document.querySelector('.box [data-shot=pick]').getAttribute('aria-label').split('Setting: ')[1]`), modes = async () => { await click('.box [data-shot=pick]'); await click('.mode-r') }, permissions = async () => { await click('.side-b .nav', -1); await named('.side-l .nav', 'Permissions'); await until(p, `document.querySelector('.set-in.permissions .set-more')`, 'the page') }
  await p.size(480, 400)
  await fresh('empty&signedout&nogit')
  await until(p, `document.querySelector('.first-r.warn, .fr-a') && document.querySelector('.box .perm')`, 'first start')
  assert.ok(await p.run(() => {
    const b = document.querySelector('.box .pick.full .perm'), r = b?.getBoundingClientRect()
    return !!r && r.height > 0 && r.top >= 0 && r.bottom <= innerHeight && b.closest('.pick').getAttribute('aria-label').endsWith('Setting: Full access')
  }), 'Full access is visible in the box at minimum size before sending')
  did('Full access shows in the box (its amber shield) in a small window, even with setup help')
  await p.size(1440, 900)

  // ---------- the first start: one control, the one in the box, Full access chosen. What it means is in the menu, not in a line over the box.
  await fresh('empty')
  await until(p, `document.querySelector('.box .perm')`, 'the box'); assert.equal(await p.run(`document.querySelectorAll('.start [role=radiogroup]').length`), 0, 'one permission control: the one in the box')
  assert.equal(await setting(), 'Full access'); assert.ok(await p.run(`!!document.querySelector('.box .pick.full')`), 'the amber shield'); assert.equal(await text('.mode-l'), '')
  await click('[data-shot=pick]'); assert.match(await text('.mode-r'), /Full access\s*Agents run anything without asking/)
  await click('.mode-r'); await named('.mode', 'Ask me'); assert.equal(await setting(), 'Ask me'); assert.ok(!(await p.run(`!!document.querySelector('.box .pick.full')`)), 'only Full access has an amber shield')
  await click('[data-shot=pick]'); assert.match(await text('.mode-r'), /before every edit/); await p.key('Escape')
  await p.open('?full&keep', true); await until(p, `document.querySelector('.box [data-shot=pick]')`, 'the box'); assert.equal(await setting(), 'Ask me'); assert.equal(await text('.mode-l'), '')
  did('the first start has one control, in the box, its menu says what it means, and it counts for the first task')

  // ---------- someone who was past the first start: nothing over the box, the shield opens the choice
  await fresh('full'); assert.equal(await setting(), 'Full access'); assert.equal(await text('.mode-l'), '')
  assert.ok(await p.run(`document.activeElement === document.querySelector('.box textarea')`), 'you can type at once'); await p.type('Fix it'); assert.equal(await p.run(`document.querySelector('.box textarea').value`), 'Fix it')
  await modes(); assert.deepEqual(await p.run(`${all('.mode b')}.map((b) => b.innerText)`), ['Full access', 'Automatic', 'Ask me', 'Plan first']); assert.ok(!(await p.run(`document.querySelector('.modes [disabled], .modes [aria-disabled=true]')`)), 'nothing is locked')
  assert.match(await text('.modes'), /Works without asking/)
  await named('.mode', 'Automatic'); assert.equal(await setting(), 'Automatic')
  await modes(); assert.match(await text('.modes'), /a good guard, but not a wall/); await p.key('Escape')
  await p.open('?full&keep', true); await until(p, `document.querySelector('.box [data-shot=pick]')`, 'the box'); assert.equal(await setting(), 'Automatic'); did('the shield opens the choice, and the last choice stays')

  // ---------- a question: once is the first answer, from now on is behind the arrow
  await fresh('full&norules'); await named('.nav.task', 'Try the mig'); await wait(700)
  assert.deepEqual((await many('.card > .acts .b')).filter((x) => /Allow|Decline/.test(x)).map((x) => x.replace(/ ?Alt.*/, '')), ['Allow once', 'Decline'])
  await click('.acts [aria-label="Allow from now on"]'); assert.deepEqual(await p.run(`${all('.from-now .mi')}.map((x) => x.innerText.split('\\n')[0])`), ['Always allow in this task', 'Always allow in tidepool'])
  assert.match(await text('.from-now'), /Only exactly this command/); await named('.from-now .mi', 'Always allow in this task'); await until(p, `!document.querySelector('.card')`, 'answered')
  await permissions(); assert.equal((await many('.allow')).length, 1); assert.match((await many('.allow'))[0], /^pnpm db migrate .* not used yet/); assert.match(await text(".allow-g h3"), /Only in\s+Try the migration/)
  did('allowed in this task, and it stands in the list')
  await click('.allow .b'); await until(p, `!document.querySelector('.allow')`, 'gone'); assert.match(await text('.toast'), /ask before this command again/); await named('.toast .b, .toast button', 'Undo'); await until(p, `document.querySelector('.allow')`, 'back'); did('removed, and back with Undo')

  // Alt 2 is no, also now that there are more answers. A key never allows for later.
  await fresh('full&norules'); await named('.nav.task', 'Try the mig'); await wait(700); await p.key('2', { alt: true }); await until(p, `!document.querySelector('.card')`, 'answered'); assert.match(await p.run('document.body.innerText'), /Decline: pnpm db/)
  await permissions(); assert.equal((await many('.allow')).length, 0); did('the second key says no')
  await fresh('full&norules'); await click('.side > .nav', 2); await until(p, `document.querySelector('.ov-line')`, 'the overview'); await p.run(`${all('.ov-line')}.find((x) => x.textContent.includes('Try the mig')).click()`); await wait(900)
  assert.deepEqual((await many('.ov-acts .pick2')).map((x) => x.replace(/ ?\d$/, '')), ['Allow once', 'Decline']); await click('.ov-acts [aria-label="Allow from now on"]'); assert.equal((await many('.from-now .mi')).length, 2); await p.key('Escape'); did('the overview has the same answers')

  // ---------- what went by itself says so in the chat, quietly
  await fresh('full'); await named('.nav.task', 'Try the mig'); await until(p, `document.querySelector('.sum')`, 'the steps'); if (!(await text('.line-f'))) await click('.sum', -1); assert.match(await text('.line-f'), /Allowed before/); did('a step that you allowed before says so')

  // ---------- Full access goes on without you
  await fresh('full&away'); await named('.nav.task', 'Clean up the exp'); await until(p, `document.querySelector('.away')`, 'the countdown'); await wait(500)
  const row = (t) => p.run(`${all('.info')}.find((x) => x.innerText.includes(${JSON.stringify(t)}))?.innerText`)
  assert.match(await row('Moved to a safe place'), /2 files and folders, 32\.4 GB/); assert.match(await row('Left for you'), /raw\/third day\.mov/); assert.match(await row('You were away'), /Keep the old export too\?/)
  await named('.info .change', 'Change'); assert.equal(await p.run(`document.querySelector('.box textarea').value`), 'About “Keep the old export too?”, I choose: ')
  await named('.info .b', 'Put back'); await until(p, `${all('.toast')}.some((x) => x.innerText.includes('2 are back'))`, 'put back'); assert.equal(await p.run(`${all('.info .b')}.filter((x) => x.innerText.includes('Put back')).length`), 0); did('what was moved away, what is left for you and what the agent chose are in the chat')
  assert.match(await text('.away'), /decides this itself in \d+ seconds|1 minute/); await named('.away .b', 'Wait for me'); await until(p, `!document.querySelector('.away')`, 'it waits'); assert.ok(await p.run(`!!document.querySelector('.card .answer, .card .pick2')`)); did('Wait for me stops the countdown and the question stays')
  await fresh('full&away'); await named('.nav.task', 'Clean up the exp'); await until(p, `document.querySelector('.away')`, 'the countdown'); await p.key('ArrowDown'); await until(p, `!document.querySelector('.away')`, 'a key stops it'); did('a key stops it too')
  await permissions(); await until(p, `document.querySelector('[role=switch][aria-label^="Go on"]')`, 'the switch'); assert.equal(await p.run(`document.querySelector('[role=switch][aria-label^="Go on"]').ariaChecked`), 'true'); await click('[role=switch][aria-label^="Go on"]'); await wait(150); assert.equal(await p.run(`document.querySelector('[role=switch][aria-label^="Go on"]').ariaChecked`), 'false'); did('and it can be turned off')

  // ---------- the default on the page
  await fresh('full'); await permissions(); await named('.set-in [role=radio]', 'Ask me'); await p.open('?full&keep', true); await until(p, `document.querySelector('.box [data-shot=pick]')`, 'the box'); assert.equal(await setting(), 'Ask me'); did('the page changes what new tasks begin with')
  await modes(); await named('[role=menuitemradio]', 'Plan first'); if (!await p.run(`!!document.querySelector('[aria-label="Folder: tidepool"]')`)) { await click('[aria-label^="Folder:"]'); await named('.menu .mi', 'tidepool') } assert.equal(await setting(), 'Plan first')
  await p.run(`document.querySelector('.box textarea').focus()`); await p.type('Pause a subscription'); await p.key('Enter'); await until(p, `[...document.querySelectorAll('.card button')].some((b) => b.innerText.startsWith('Start'))`, 'the plan', 20000)
  await wait(1200); await named('.card button', 'Start'); await until(p, `document.querySelector('.box [data-shot=pick]')?.getAttribute('aria-label').endsWith('Setting: Ask me')`, 'Ask me again'); did('an approved plan goes on with what you chose before Plan first')
  assert.deepEqual(p.errors, [])
})
console.log(`${n} went well`)
