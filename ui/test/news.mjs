// What a task says while Savrion is in front: a quiet message when you can't see the task, and what a screen reader hears.
// Nothing here shows a notification or plays a sound: the page only asks for the sound, and the test counts that.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const shots = process.env.SHOTS
await withEdge(async (p) => {
  await p.size(1440, 900)
  const toasts = () => p.run(() => [...document.querySelectorAll('.toast:not(.leaving)')].map((t) => t.querySelector(':scope > span:not(.toast-m)').innerText))
  const news = (...all) => p.run((all) => {
    for (const [title, kind, first = true] of all) {
      const t = [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(title))
      fromWindow({ is: 'news', news: { task: ids[title] ?? t.dataset.key, title, kind, first } })
    }
  }, all)
  const sounds = () => p.run(() => (window.newsSounds ?? []).splice(0))
  const quiet = async (why) => { await wait(900); assert.deepEqual(await toasts(), [], why); assert.deepEqual(await sounds(), [], why) }
  const says = async (text) => { await until(p, `[...document.querySelectorAll('.toast')].some((t) => t.innerText.includes(${JSON.stringify(text)}))`, text); assert.equal((await toasts()).length, 1) }
  const press = (s) => p.run((s) => [...document.querySelectorAll('.toast .b')].find((b) => b.innerText.startsWith(s) || b.ariaLabel === s).click(), s)
  const open = (title) => p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), title)
  const failed = (title) => p.run((t) => window.failed(t, { kind: 'offline', text: 'No connection.', detail: null }), title)
  const settings = () => p.key(',', { ctrl: true }).then(() => until(p, `document.querySelector('.set-page')`, 'settings'))
  const start = async (q = '') => {
    await p.open('?full&still' + q); await until(p, `document.documentElement.dataset.parts !== undefined && document.querySelector('.nav.task')`, 'the app')
    await p.run(() => { window.ids = Object.fromEntries([...document.querySelectorAll('.nav.task')].map((b) => [b.title, b.dataset.key])); window.newsSounds = [] })
    const all = await p.run(() => Object.keys(ids)), of = (s) => all.find((x) => x.startsWith(s))
    return { asks: of('Keys for old orders'), chat: of('Where do'), other: of('Upgrade to Vite 8') }
  }

  // In the settings there is no sidebar at all.
  let t = await start()
  await settings(); await news([t.asks, 'asked']); await says('asks you something in “Keys for old orders”')
  assert.deepEqual(await sounds(), [['asked']])
  if (shots) for (const theme of ['dark', 'light']) { await p.media({ 'prefers-color-scheme': theme }); await wait(800); writeFileSync(join(shots, `news-${theme}.png`), await p.shot()) }
  assert.equal(await p.run(() => document.querySelector('.toast').getAttribute('aria-live')), 'off', 'it is read out once, by the hidden line')
  await press('Open'); await until(p, `document.querySelector('.title h1')?.innerText.startsWith('Keys for old')`, 'its chat'); assert.deepEqual(await toasts(), [])
  console.log('ok   a question is said in the settings, with Open and its sound')

  // The chat that is open says it itself.
  await news([t.asks, 'asked']); await quiet('the open chat')
  // Another chat is open: a question is said, also with its row in the sidebar. Something finished isn't, as its row says it.
  await open(t.other); await until(p, `document.querySelector('.title h1')?.innerText.startsWith('Upgrade')`, 'another chat')
  await news([t.chat, 'done']); await quiet('a finished chat with its row in view')
  await news([t.asks, 'asked', false]); await says('asks you something'); assert.deepEqual(await sounds(), [], 'told before: no sound')
  // It goes by itself when you open the chat another way.
  await open(t.asks); await until(p, `!document.querySelector('.toast')`, 'gone', 3000)
  console.log('ok   the open chat stays quiet, another one speaks')

  // Without the row in view a finished chat is said.
  await open(t.other); await p.key('b', { ctrl: true }); await until(p, `!document.querySelector('.side')`, 'no sidebar')
  await news([t.chat, 'done']); await says(`answered in “${t.chat}”`); assert.deepEqual(await sounds(), [['done']]); await press('Close')
  await p.key('b', { ctrl: true }); await until(p, `document.querySelector('.side .nav.task')`, 'the sidebar')
  await p.run(() => { document.querySelector('.side .side-l').style.maxHeight = '20px' }); await wait(200)
  await news([t.chat, 'done']); await says(`answered in “${t.chat}”`)
  console.log('ok   a finished chat is said only when its row is hidden or scrolled away')

  // More at once is one message and one sound. A task that was answered in the meantime isn't said.
  t = await start(); await settings(); await failed(t.chat)
  await news([t.asks, 'asked'], [t.chat, 'failed'], [t.other, 'asked']); await says('2 need you'); assert.deepEqual(await sounds(), [['asked', 'failed']])
  await press('Open'); await until(p, `document.querySelector('.ov-need')`, 'the overview'); assert.deepEqual(await toasts(), [])
  await news([t.asks, 'asked']); await quiet('the overview shows the question')
  await settings(); await failed(t.chat); await news([t.chat, 'failed']); await says('failed')
  await p.run(() => fromWindow({ is: 'news', news: { task: 'auto:x', title: 'Nightly tests', kind: 'automation', first: true } })); await says('2 need you')
  console.log('ok   more at once is one message')

  // A normal chat ends as answered, or as done when it changed files in your own folder. A screen reader hears both.
  t = await start()
  const heard = () => p.run(() => document.querySelector('.hidden[aria-live=polite]').textContent), put = (title, state) => p.run((t, s) => savrionDemo.put(t, s), title, state)
  // The page hears changes once per drawn frame, so what comes within one frame is one change.
  const drawn = () => p.run(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(() => r(1), 50)))))
  await drawn(); await put(t.chat, 'working'); await drawn(); await put(t.chat, 'answered'); await until(p, `document.querySelector('.hidden[aria-live=polite]').textContent.includes('answered in ${t.chat}')`, 'answered is read out')
  await put(t.other, 'done'); await until(p, `document.querySelector('.hidden[aria-live=polite]').textContent.includes('finished ${t.other}')`, 'done is read out')
  // Undoing the changes of a finished chat is no answer.
  const last = await heard(); await put(t.other, 'answered'); await wait(300); assert.equal(await heard(), last)
  console.log('ok   a screen reader hears that a normal chat finished')
  // The name of the window, for Alt Tab and the taskbar.
  const named = () => p.run(() => asked.filter((x) => x.do === 'title').at(-1)?.text)
  await open(t.asks); await until(p, `document.title === 'Keys for old orders - Savrion'`, 'the name of the chat'); assert.equal(await named(), 'Keys for old orders - Savrion')
  await settings(); await until(p, `document.title === 'Settings - Savrion'`, 'the settings'); assert.equal(await named(), 'Settings - Savrion')
  console.log('ok   the window is called after what is open')
  assert.deepEqual(p.errors, [])
})
