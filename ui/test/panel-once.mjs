// The panel that was hidden in one chat opens with one press in another one, also where nothing changed yet. `node test/panel-once.mjs`
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  const press = () => p.key('b', { ctrl: true, alt: true }), panel = () => p.run(() => !!document.querySelector('.panel:not(.leaving)'))
  /// A chat that is ready opens at its review, and the way back leads to the chat.
  const task = async (t) => {
    await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), t)
    await until(p, () => { const r = document.querySelector('.review:not(.leaving)'); if (!r) return !!document.querySelector('.chat .box textarea'); [...r.querySelectorAll('.b')].find((b) => b.innerText.trim() === 'Chat')?.click() }, `the chat ${t}`)
    await until(p, `document.querySelector('.title-l h1')?.innerText.startsWith(${JSON.stringify(t)})`, t); await wait(500)
  }
  await p.size(1440, 900); await p.open('?full&still'); await until(p, `document.querySelector('.nav.task')`, 'the chats')
  await task('Fix double'); await until(p, `document.querySelector('.panel')`, 'the changes'); await press(); await until(p, `!document.querySelector('.panel')`, 'it is hidden')
  await task('Where do we round'); assert.equal(await panel(), false, 'nothing stands beside this chat')
  await press(); await until(p, `document.querySelector('.panel [data-tab=files][aria-selected=true]')`, 'one press shows the files')
  await press(); await until(p, `!document.querySelector('.panel')`, 'and one press hides it'); await wait(300); assert.equal(await panel(), false, 'it stays hidden')
  await task('Fix double'); await press(); await until(p, `document.querySelector('.panel [data-tab=changes][aria-selected=true]')`, 'a chat with changes shows those')
  assert.deepEqual(p.errors, [])
})
console.log('ok  one press for the panel')
