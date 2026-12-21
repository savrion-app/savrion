// An upgrade first copies the chats. The window says so and how far it is, and then it is the normal app again. The page once
// crashed when this began in a window that was already drawn. With the demo, headless: SAVRION_DEMO=<demo build> node test/backup-screen.mjs
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  await p.size(1280, 800)
  const crashed = () => p.run(() => /can’t be shown|can't be shown/.test(document.body.innerText))
  const seen = () => p.run(() => {
    const b = document.querySelector('[data-backup]'), bar = b?.querySelector('[role=progressbar]')
    return b && { title: b.querySelector('h1').innerText, detail: b.querySelector('small').innerText, now: bar.getAttribute('aria-valuenow'), wide: bar.firstElementChild.style.width, others: document.querySelectorAll('.box textarea, .side').length }
  })
  const backup = async (what) => {
    const say = (on, done) => p.run((b) => window.fromBackup(b), { on, done })
    await say(true, null)
    await until(p, 'document.querySelector("[data-backup]")', `the backup screen, ${what}`)
    assert.deepEqual(await seen(), { title: 'Making a backup of your chats', detail: 'Counting your files', now: null, wide: '4%', others: 0 })
    for (const [done, percent] of [[[1, 4], 25], [[3, 4], 75], [[4, 4], 100]]) {
      await say(true, done)
      await until(p, `document.querySelector('[data-backup] small')?.innerText === '${percent}%'`, `${percent}%, ${what}`)
      assert.deepEqual(await seen(), { title: 'Making a backup of your chats', detail: `${percent}%`, now: String(percent), wide: `${percent}%`, others: 0 })
    }
    assert.equal(await crashed(), false)
    await say(false, null)
    await until(p, '!document.querySelector("[data-backup]")', `the backup screen goes, ${what}`)
  }

  // A window that has nothing kept yet: it was empty when the backup began.
  await p.open('?full&still&backup')
  await until(p, 'window.fromBackup && document.querySelector(".first-app")', 'the empty window')
  await backup('from an empty window')
  await until(p, 'document.querySelector(".start .box textarea") && document.querySelector(".nav.task")', 'the normal app')
  await p.run(() => document.querySelector('.start .box textarea').focus())
  await p.type('Works again')
  assert.equal(await p.run(() => document.querySelector('.start .box textarea').value), 'Works again')
  await p.run(() => document.querySelector('.nav.task[title^=Upgrade]').click())
  await until(p, 'document.querySelector(".chat [data-chat]")', 'a chat')
  await until(p, `localStorage.view?.includes('"chat"') && localStorage.world?.includes(JSON.parse(localStorage.view).task)`, 'the list and the chat are kept')

  // A window that already shows the chats it kept, as in a real upgrade.
  await p.open('?full&still&backup&keep', true)
  await until(p, 'window.fromBackup && document.querySelector(".nav.task") && document.querySelector(".title-l h1")', 'the kept window')
  await backup('from a window with chats')
  await until(p, 'document.querySelector(".nav.task") && document.querySelector(".chat [data-chat]") && document.querySelector(".chat .box textarea")', 'the chat again')
  assert.equal(await crashed(), false)
  assert.deepEqual(p.errors, [])
  console.log('ok  The backup screen shows how far it is, and then the normal app comes back.')
})
