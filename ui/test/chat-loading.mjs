// A chat that takes a while says so: grey lines where its words will be, soon after the press and not before. The old chat goes,
// and a chat that is quick never shows them. `SHOTS=<folder>` keeps pictures.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  const story = (f) => process.env.LOG && console.log(f.filter((x, i) => !i || String(x.slice(1)) !== String(f[i - 1].slice(1))).map((x) => x.join('/')).join('  '))
  const press = (t) => p.run((t) => { window.at = performance.now(); [...document.querySelectorAll('.side .nav.task')].find((b) => b.title.startsWith(t)).click() }, t)
  const shot = async (name) => { if (process.env.SHOTS) writeFileSync(`${process.env.SHOTS}/${name}.png`, await p.shot()) }
  /// Writes down on every frame which chat is there and how much of the grey lines can be seen.
  const film = () => p.run(() => {
    window.film = []
    const look = () => {
      const g = document.querySelector('.ghosts')
      window.film.push([Math.round(performance.now() - (window.at ?? performance.now())), document.querySelector('.title h1')?.innerText ?? '', g ? +getComputedStyle(g).opacity : 0, !!document.querySelector('[data-chat] .row')?.checkVisibility()])
      window.next = requestAnimationFrame(look)
    }
    cancelAnimationFrame(window.next); look()
  })
  const seen = () => p.run(() => { cancelAnimationFrame(window.next); return window.film })
  const row = `document.querySelector('[data-chat] .row')?.checkVisibility()`, lines = `document.querySelector('.ghosts') && getComputedStyle(document.querySelector('.ghosts')).opacity > .9`
  await p.cdp('Network.enable'); await p.cdp('Network.setCacheDisabled', { cacheDisabled: true })
  await p.size(1440, 900)

  for (const theme of ['dark', 'light']) {
    await p.media({ 'prefers-color-scheme': theme })
    // An old screen is there, and the files of a chat are still on their way.
    p.slow(/assets[\\/]chat-[\w-]*\.js$/)
    await p.open('?full&still'); await until(p, `document.querySelectorAll('.side .nav.task').length > 5`, 'the tasks'); await wait(300)
    await film(); await press('Upgrade to Vite 8'); await until(p, lines, 'the grey lines while its files are read', 5000)
    await shot(`files-${theme}`)
    assert.match(await p.run(`document.querySelector('.title h1').innerText`), /Upgrade to Vite 8/, 'the title is the new one')
    assert.equal(await p.run(`!!document.querySelector('.start')`), false, 'the old screen is gone')
    p.slow(); await until(p, row, 'the chat'); await wait(300)
    const f = await seen(), first = f.find((x) => x[2] > 0), on = f.findIndex((x) => x[2] > .9), done = f.findIndex((x) => x[3])
    story(f)
    assert.ok(first[0] >= 190, `not before a moment has passed: ${first[0]} ms`)
    assert.ok(f.slice(on, done).every((x) => x[2] > .9), 'they stay until the chat is there, without a blink')
    assert.equal(f.at(-1)[2], 0, 'and then they are gone')
    console.log(`ok  ${theme}: files that take long, grey lines from ${first[0]} ms`)

    // From one chat to another whose words take long.
    await until(p, `document.documentElement.dataset.parts !== undefined`, 'every screen')
    await p.run(() => { window.holdChats = true })
    await film(); await press('Where do we round'); await until(p, lines, 'the grey lines while its words are read', 5000)
    await shot(`words-${theme}`)
    assert.ok(!(await p.run(`document.querySelector('[data-chat]')`)), 'the words of the old chat are gone')
    await p.run(() => window.holdChats()); await until(p, row, 'the chat'); await wait(300)
    const g = await seen(), from = g.find((x) => x[2] > 0)
    story(g)
    assert.ok(from[0] >= 190, `not before a moment has passed: ${from[0]} ms`)
    console.log(`ok  ${theme}: words that take long, grey lines from ${from[0]} ms`)
  }

  // Quick: only the chat itself.
  for (const t of ['Keys for old', 'Fix broken', 'Upgrade to Vite 8']) {
    await film(); await press(t); await until(p, (`document.querySelector('.title h1')?.innerText.startsWith('${t}') && ${row}`), t); await wait(400)
    const f = await seen(), there = f.find((x) => x[1].startsWith(t) && x[3])[0]
    if (there < 190) assert.ok(f.every((x) => !x[2]), `${t}: no flash of grey lines`)
    console.log(`ok  ${t}: there after ${there} ms`)
  }

  // Pressed another one while the first still loads: only the last one opens.
  p.slow(/assets[\\/]chat-[\w-]*\.js$/)
  await p.open('?full&still'); await until(p, `document.querySelectorAll('.side .nav.task').length > 5`, 'the tasks')
  await press('Upgrade to Vite 8'); await wait(60); await press('Where do we round'); await until(p, lines, 'the grey lines')
  p.slow(); await until(p, row, 'the chat'); await wait(400)
  assert.match(await p.run(`document.querySelector('.title h1').innerText`), /Where do we round/)
  assert.deepEqual(p.errors, [])
  console.log('ok  the last press counts')
})
