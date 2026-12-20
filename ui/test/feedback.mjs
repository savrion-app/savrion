// Feedback opens a prefilled GitHub draft. Only the user publishes it.
import assert from 'node:assert/strict'
import { wait, withEdge } from './edge.mjs'

const until = async (p, js, what) => { for (let i = 0; i < 100; i++) { if (await p.run(`!!(${js})`)) return; await wait(50) } throw new Error(`${what} never came`) }
const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=='
await withEdge(async (p) => {
  const load = async (q) => { await p.open(q); await until(p, `document.documentElement.dataset.parts !== undefined`, 'the window') }
  const click = async (s, t) => { await p.run(`[...document.querySelectorAll(${JSON.stringify(s)})].find((b) => b.innerText.includes(${JSON.stringify(t)}) || b.ariaLabel === ${JSON.stringify(t)}).click()`); await wait(120) }
  const settings = () => click('.side button', 'Settings'), find = async (t) => { await p.key('k', { ctrl: true }); await wait(300); await p.type(t); await wait(300); return p.run(`document.querySelector('[role=dialog]')?.innerText ?? document.body.innerText`) }
  await p.size(1440, 900)

  // Without an address nothing offers it.
  await load('?full&still'); await settings(); await wait(300); assert.equal(await p.run(`document.querySelectorAll('.feed-l').length`), 0); await p.key('Escape'); await wait(200)
  assert.ok(!(await find('feedback')).includes('Send feedback'))

  await load('?full&still&repo'); assert.ok((await find('report a problem')).includes('Send feedback')); await click('[role=dialog] [role=option]', 'Send feedback'); await until(p, `document.querySelector('.feed-k')`, 'the window from Ctrl K')
  await p.key('Escape'); await wait(200); await settings(); await until(p, `document.querySelector('.feed-l')`, 'the line in Settings'); await click('.feed-l', 'Send')
  await until(p, `document.querySelector('.feed-a input')?.value`, 'the versions'); const about = await p.run(`document.querySelector('.feed-a input').value`); assert.match(about, /^Savrion \d+\.\d+\.\d+, Windows/)
  // Nothing happens without a title, and nothing is filled in that you can't see.
  const all = () => p.run(`[...document.querySelectorAll('.feed input:not([type=radio]):not([type=file]), .feed textarea')].map((x) => x.value)`); assert.deepEqual(await all(), ['', '', about])
  await click('.feed .b', 'Open on GitHub'); assert.equal(await p.run(`(window.opened ?? []).length`), 0)
  await p.run(`window.copies = []; navigator.clipboard.writeText = async (t) => { copies.push(t) }; navigator.clipboard.write = async (x) => { copies.push(new Uint8Array(await (await x[0].getType('image/png')).arrayBuffer()).length) }`)
  await click('.feed-k label', 'I have an idea'); await p.run(`document.querySelector('.feed > div > .feed-t').focus()`); await p.type('A map & more'); await p.run(`document.querySelector('.feed textarea').focus()`); await p.type('So I can see\n#1 at once')
  await p.run(`document.querySelector('.feed textarea').dispatchEvent((() => { const d = new DataTransfer(); d.items.add(new File([Uint8Array.from(atob('${PNG}'), (c) => c.charCodeAt(0))], 'C of sam.png', { type: 'image/png' })); return new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true }) })())`)
  await until(p, `document.querySelector('.feed-p img')`, 'the picture')
  // Closed and opened again, it's still there.
  await p.key('Escape'); await wait(200); await click('.feed-l', 'Send'); await until(p, `document.querySelector('.feed-p img')`, 'what you wrote')
  const notice = await p.run(() => document.querySelector('.feed-n').innerText)
  assert.match(notice, /Opening the link sends your title and any text in the link to GitHub/)
  assert.match(notice, /Long text and pictures use the clipboard/)
  assert.match(notice, /Select Create on GitHub to make the issue public/)
  assert.equal(await p.run(() => (window.opened ?? []).length), 0, 'review before opening GitHub')
  await click('.feed .b', 'Open on GitHub')
  const url = new URL((await p.run(`window.opened`)).at(-1)); assert.equal(url.origin + url.pathname, 'https://github.com/savrion-example/savrion/issues/new')
  assert.deepEqual([...url.searchParams], [['title', 'A map & more'], ['body', `So I can see\n#1 at once\n\n${about}`]]); assert.ok((await p.run(`copies`))[0] > 50)
  const followUp = () => p.run(() => document.querySelector('.feed').innerText)
  assert.match(await followUp(), /Only selecting Create on GitHub publishes the issue[\s\S]*Ctrl V to add your picture/)
  assert.doesNotMatch(await followUp(), /nothing is sent/i)

  // Too long for a link: the text goes by the clipboard, all of it.
  await click('.feed .b', 'Back'); await p.run(`document.querySelector('.feed textarea').focus()`); await p.type('é'.repeat(1500)); await click('.feed .b', 'Open on GitHub')
  const long = new URL((await p.run(`window.opened`)).at(-1)); assert.ok(long.href.length < 2000); assert.equal(long.searchParams.get('body'), ''); const copy = (await p.run(`copies`)).at(-1); assert.ok(copy.includes('é'.repeat(1500)) && copy.endsWith(about))
  assert.equal(long.searchParams.get('title'), 'A map & more')
  assert.match(await followUp(), /Only selecting Create on GitHub publishes the issue[\s\S]*too long for a link/)
  assert.equal(await p.run(() => window.opened.length), 2, 'one draft per explicit click')
  await click('.feed .b', 'Copy the picture'); assert.equal(typeof (await p.run(`copies`)).at(-1), 'number'); await click('.feed .b', 'Done'); await click('.feed-l', 'Send'); assert.deepEqual((await all()).slice(0, 2), ['', ''])
  assert.ok(!/sam|tidepool/i.test(url.href + long.href)); assert.deepEqual(p.errors, [])
})
console.log('Feedback is right')
