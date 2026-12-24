// Files in the box: what they are, how large, a password, and what can't be read. node test/files.mjs, after npm run demo
import assert from 'node:assert/strict'
import { late, until as waits, wait, withEdge } from './edge.mjs'

const until = (p, js, what) => waits(p, js, what).catch(async (e) => { if (!e.hung) e.message += `. Chips: ${await p.run(`document.querySelector('.box')?.innerText`)}`; throw e })
await withEdge(async (p) => {
  const chips = () => p.run(() => [...document.querySelectorAll('.box .chip')].map((c) => c.innerText.replace(/\s+/g, ' ').trim())), lines = () => p.run(() => document.querySelector('.chip-l')?.innerText.replace(/\s+/g, ' ').trim() ?? '')
  const drop = (...f) => p.run(`dropFiles(${JSON.stringify(f.map((n) => 'C:\\Users\\sam\\Documents\\' + n))})`), chip = (t) => until(p, `[...document.querySelectorAll('.box .chip')].some((c) => c.innerText.replace(/\\s+/g, ' ').includes(${JSON.stringify(t)}))`, t)
  const sent = () => p.run(`heard.sent ?? null`)
  const open = async (restart = false) => {
    // Keep both the browser origin and the demo's saved data only for a restart.
    const t = Date.now(); await p.open(restart ? '?full&still&keep' : '?full&still', restart); await until(p, `document.documentElement.dataset.parts !== undefined`, 'the window'); late(t, 'the load')
    await p.run(`[...document.querySelectorAll('.side .nav, .side button')].find((b) => b.innerText.includes('Where do')).click()`); await until(p, `document.activeElement?.matches('.box textarea')`, 'the box')
    await p.run(`window.heard = (r) => { if (/task.say|task.send|message/.test(r.cmd)) heard.sent = r.args; (heard.all ??= []).push(r) }`)
  }
  await p.size(1440, 900); await open()

  // Every kind says what it is, and what goes along is what an agent can read.
  await drop('Offer.docx', 'Budget.xlsx', 'Pitch.pptx', 'Terms.pdf', 'Orders.csv', 'IMG_2041.HEIC'); await chip('Terms.pdf 2.3 MB · 2 pages')
  assert.deepEqual(await chips(), ['Offer.docx 1.2 MB · 12 pages', 'Budget.xlsx 82 KB · 3 sheets', 'Pitch.pptx 6.4 MB · 18 slides', 'Terms.pdf 2.3 MB · 2 pages', 'Orders.csv 234 KB · 5,120 rows', 'IMG_2041.HEIC 2.1 MB'])
  assert.ok(await p.run(`!!document.querySelector('.box .chip img')`), 'the photo is a picture'); assert.equal(await lines(), '')
  await drop('Offer.docx'); await wait(200); assert.equal((await chips()).length, 6, 'the same file again takes its own place')
  await p.type('Read these'); await p.key('Enter'); await until(p, `heard.sent`, 'the message'); const files = (await sent()).files
  assert.equal(files.filter((f) => /\\files\\L\d+\\Offer\.docx\.md$/.test(f)).length, 1); assert.ok(files.some((f) => f.endsWith('\\IMG_2041.jpg')) && files.includes('C:\\Users\\sam\\Documents\\Orders.csv') && !files.some((f) => /HEIC$/.test(f)))
  await until(p, `[...document.querySelectorAll('.bubble .chip')].some((c) => c.innerText.trim() === 'Offer.docx')`, 'the name you know in the chat')

  // A password: asked in the chip, sent once, kept in no draft.
  await open(); await drop('Locked.pdf'); await chip('Locked.pdf Locked'); assert.match(await lines(), /uses it once/)
  assert.ok(await p.run(`document.activeElement.matches('.box textarea')`), 'you keep typing where you were')
  await p.run(`document.querySelector('.chip-p input').focus()`); await p.type('wrong one'); await p.key('Enter'); await until(p, `document.querySelector('.chip-l').innerText.includes('isn’t the password')`, 'the no')
  assert.ok(await p.run(`document.activeElement.matches('.chip-p input') && document.activeElement.value === ''`)); await p.type('geheim 12'); await wait(500)
  assert.ok(!(await p.run(`JSON.stringify({ ...localStorage }) + document.querySelector('.box').innerText`)).includes('geheim')); await p.key('Enter'); await chip('Locked.pdf 2.3 MB · 2 pages')
  assert.equal(await lines(), ''); await wait(500); assert.ok(!(await p.run(`JSON.stringify({ ...localStorage })`)).includes('geheim'))

  // What can't be read says so, and a draft knows it again after a restart.
  const fresh = async () => { await p.run(`[...document.querySelectorAll('.side button')].find((b) => b.innerText.startsWith('New task')).click()`); await until(p, `!!document.querySelector('.start .box textarea')`, 'a new task') }
  const longRead = () => until(p, `document.querySelector('.chip-l')?.innerText.includes('Very long.')`, 'the spreadsheet warning')
  await fresh(); await drop('Old.doc', 'Long.xlsx'); await chip('Old.doc Can’t be read'); await longRead(); assert.match(await lines(), /^Old\.doc Can’t be read: .* Long\.xlsx Very long\./); await wait(600)
  await open(true); await fresh(); await chip('Old.doc Can’t be read'); await longRead()
  assert.match(await lines(), /^Old\.doc Can’t be read: .* Long\.xlsx Very long\./)
  await p.run(`document.querySelector('[aria-label="Remove Old.doc"]').click()`); await wait(100); assert.ok(!(await lines()).includes('Old.doc'))

  // Enter waits for a file that is still read. When that one has a password, you see it before the message goes.
  await open(); await p.run(`document.querySelectorAll('.box .chip-x').forEach((b) => b.click())`); await wait(100); await drop('slow.docx'); await chip('slow.docx Reading'); await p.type('And this'); await p.key('Enter'); await wait(200); assert.equal(await sent(), null)
  await until(p, `heard.sent`, 'the message after reading'); assert.match((await sent()).files.at(-1), /slow\.docx\.md$/)
  await open(); await drop('slow locked.pdf'); await chip('Reading'); await p.type('What does it say?'); await p.key('Enter'); await chip('slow locked.pdf Locked'); await until(p, `document.activeElement.matches('.chip-p input')`, 'the password is next')
  assert.equal(await sent(), null); assert.equal(await p.run(`document.querySelector('.box textarea').value`), 'What does it say?')
  assert.deepEqual(p.errors, [])

  // A small window with large text: a file in your message is never wider than the message, also when it can't be loaded.
  await p.size(1440, 900); await p.open('?full&still&pictures'); await until(p, `[...document.querySelectorAll('.nav.task')].some((b) => b.innerText.trim().startsWith('A picture for'))`, 'the task')
  await p.run(`[...document.querySelectorAll('.nav.task')].find((b) => b.innerText.trim().startsWith('A picture for')).click()`); await until(p, `!!document.querySelector('[data-chat] .me .chip small')`, 'the picture that is gone')
  await p.size(480, 400); await p.run(() => { const s = document.createElement('style'); s.textContent = ':root { font-size: 12.5% !important }'; document.head.append(s); dispatchEvent(new Event('resize')) }); await wait(500)
  await p.run(`document.querySelector('.scroll').scrollTop = 0`); await until(p, `document.querySelectorAll('[data-chat] .me .chip').length === 3`, 'the message in view')
  assert.deepEqual(await p.run(() => { const end = document.querySelector('[data-chat] .me .bubble').getBoundingClientRect().right; return [...document.querySelectorAll('[data-chat] .me :is(.chip, .chip small)')].filter((e) => e.getBoundingClientRect().right > end).map((e) => e.innerText) }), [], 'inside your message')
})
console.log('Files are right')
