// A new version of Savrion: one quiet line, what is new, and never in the middle of work. node test/updates.mjs, after npm run demo
import assert from 'node:assert/strict'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { late, until, wait, withEdge } from './edge.mjs'

// The version this copy is, from the one place it stands, as the build reads it.
const V = /^version = "([^"]+)"/m.exec(readFileSync(new URL('../../Cargo.toml', import.meta.url), 'utf8'))[1].replaceAll('.', '\\.')
const SHOTS = process.env.SHOTS; if (SHOTS) mkdirSync(SHOTS, { recursive: true })
await withEdge(async (p) => {
  const load = async (q) => {
    const t = Date.now(); await p.open(q)
    // The box can appear well before the last background import. A separate chat skips the update lookup.
    const state = () => ({
      parts: document.documentElement.dataset.parts !== undefined,
      box: !!document.querySelector('.box textarea'),
      updates: typeof window.askTyped === 'function' && (new URLSearchParams(location.search).has('chat') || !!window.updatesAsked?.some((w) => w.do === 'state')),
    })
    try {
      await until(p, `Object.values((${state})()).every(Boolean)`, 'the update window'); late(t, `the load of ${q}`)
    } catch (e) {
      throw new Error(`${e.message} (${q}): ${JSON.stringify(await p.run(state))}, errors: ${JSON.stringify(p.errors)}`)
    }
    assert.deepEqual(p.errors, [])
  }
  // What comes where you just pressed rests for 0.6 seconds, see second-press.mjs.
  const rests = /Restart|Fine|Don’t/
  const click = async (s, t = '') => { if (s === '.upd-d .b' && rests.test(t)) await wait(650); await p.run(`[...document.querySelectorAll(${JSON.stringify(s)})].find((b) => b.innerText.includes(${JSON.stringify(t)}) || b.ariaLabel === ${JSON.stringify(t)}).click()`); await wait(150) }
  const text = (s) => p.run(`document.querySelector(${JSON.stringify(s)})?.innerText ?? null`), asked = () => p.run(`updatesAsked.filter((w) => w.do !== 'state' && w.do !== 'typed')`)
  const shot = async (n) => { if (SHOTS) writeFileSync(join(SHOTS, n + '.png'), await p.shot()) }
  const general = async () => { await click('.side button', 'Settings'); await wait(200); await click('.set-n button, .side button', 'General'); await until(p, `document.querySelector('[aria-label=Updates]')`, 'the updates') }
  await p.size(1440, 900)

  // Nothing to say: no line, and without a place to look no buttons either.
  await load('?full&still'); assert.equal(await text('.upd'), null); await general(); assert.match(await text('[aria-label=Updates]'), new RegExp(`Savrion ${V}`)); assert.equal(await p.run(`document.querySelectorAll('[aria-label=Updates] button').length`), 0); assert.match(await text('[aria-label=Updates]'), /doesn’t look for new versions/); assert.doesNotMatch(await text('[aria-label=Updates]'), /installed/)

  // One is ready. It says so in one line, and nothing opens by itself.
  await load('?full&still&newversion'); await until(p, `document.querySelector('.nav.upd')`, 'the line'); assert.match(await text('.upd'), /Restart to update\s+Savrion 0\.2\.0 is ready/); assert.equal(await text('[role=dialog]'), null); await shot('line')
  await click('.upd'); assert.match(await text('.upd-d'), new RegExp(`Savrion 0\\.2\\.0 is ready[\\s\\S]*You have ${V}[\\s\\S]*Demo note[\\s\\S]*Your chats stay`)); await shot('new')
  // The release notes open on GitHub, and the dialog stays.
  await click('.upd-d .b', 'Release notes'); assert.deepEqual(await p.run(`window.opened`), ['https://github.com/savrion-app/savrion/releases/tag/v0.2.0']); assert.ok(await text('.upd-d')); await p.size(480, 700); await wait(200); assert.match(await text('.upd-d'), /Restart when/, 'it stays when the sidebar folds away'); await shot('new-480'); await p.size(1440, 900)
  await p.key('Escape'); await until(p, `!document.querySelector('[role=dialog]')`, 'the end of the window'); assert.deepEqual(await asked(), [])
  // Closing the dialog and restoring the wide sidebar are separate updates.
  await until(p, `document.querySelector('.nav.upd')`, 'the update line after widening the window')
  await click('.upd'); await wait(650); await p.run(`(() => { const b = [...document.querySelectorAll('.upd-d .b')].find((b) => b.innerText.includes('Restart')); b.click(); b.click() })()`); await wait(150); assert.equal(await text('.upd-d .acts'), null, 'nothing to click while it restarts'); assert.deepEqual(await asked(), [{ do: 'install', anyway: false }], 'a second click does nothing'); assert.match(await text('.upd-d'), /installs 0\.2\.0 and opens again/)

  // A task works: it waits, says for what, and can be told not to.
  await load('?full&still&newversion&busywork'); await until(p, `document.querySelector('.nav.upd')`, 'the line'); await click('.upd'); assert.match(await text('.upd-d .acts'), /Restart when agents finish/); await click('.upd-d .b', 'Restart'); assert.match(await text('.upd-d'), /isn’t done yet/); await shot('waits')
  await click('.upd-d .b', 'Fine'); assert.match(await text('.upd'), /Waiting to restart\s+Until “/); await click('.upd'); await click('.upd-d .b', 'Don’t restart'); assert.equal((await asked()).at(-1).do, 'cancel'); await p.key('Escape'); await until(p, `/Restart to update/.test(document.querySelector('.upd').innerText) && !document.querySelector('.upd-d')`, 'the line as it was')

  // A website that an agent started would end: that is asked first.
  await load('?full&still&newversion&serves'); await until(p, `document.querySelector('.nav.upd')`, 'the line'); await click('.upd'); await click('.upd-d .b', 'Restart'); assert.match(await text('.upd-d'), /This ends “localhost:5173”/); await click('.upd-d .b', 'Later'); assert.equal((await asked()).at(-1).do, 'cancel')
  await click('.upd'); await click('.upd-d .b', 'Restart'); await click('.upd-d .b', 'Restart anyway'); assert.deepEqual((await asked()).at(-1), { do: 'install', anyway: true })

  // This version came just now. Once looked at, the line is gone.
  await load('?full&still&updated'); await until(p, `document.querySelector('.nav.upd')`, 'the line'); assert.match(await text('.upd'), /Savrion is now 0\.2\.0/); await click('.upd'); await click('.upd-d .b', 'Close'); await until(p, `!document.querySelector('.upd')`, 'the end of the line'); assert.deepEqual(await asked(), [{ do: 'seen' }])

  // Settings: look now, what came of it, and off.
  await load('?full&still&looks'); assert.equal(await text('.upd'), null); await general(); await click('[aria-label=Updates] .b', 'Check now'); await until(p, `/40%/.test(document.querySelector('[aria-label=Updates]').innerText)`, 'how far it is'); await until(p, `/0\\.2\\.0 is ready/.test(document.querySelector('[aria-label=Updates]').innerText)`, 'the new one'); await shot('settings'); await click('[aria-label=Updates] .b', 'What is new'); assert.match(await text('.upd-d'), /Demo note/); await p.key('Escape'); await until(p, `!document.querySelector('[role=dialog]')`, 'the end of the window'); assert.match(await text('main, .set-in'), /Look for new versions/)
  await click('[role=switch]', 'Look for new versions'); assert.deepEqual((await asked()).at(-1), { do: 'on', on: false })
  await p.size(480, 800); await wait(250); assert.equal(await p.run(`document.documentElement.scrollWidth > innerWidth`), false); await shot('settings-480'); await p.size(1440, 900)
  // A failed preference write keeps checks off here and offers a retry without toggling back on.
  await load('?full&still&looks&unsavedupdate'); await general()
  const status = () => text('[aria-label=Updates] [role=status]')
  assert.match(await status(), /No newer version was found at the last check/, 'a check time alone cannot establish that the copy is current')
  assert.match(await text('[aria-label=Updates] .upd-meta'), /^Last checked .+/)
  assert.match(await text('.set-general'), /install when you quit or when Savrion is idle in the tray/)
  // A .deb and a copy that can't replace itself say their own way to install.
  await p.run(`updatesTo({ admin: true }), 0`); await until(p, `/You install it with the Restart button/.test(document.querySelector('.set-general').innerText)`, 'the words of a .deb')
  assert.doesNotMatch(await text('.set-general'), /idle in the tray/)
  await p.run(`updatesTo({ admin: false, manual: true }), 0`); await until(p, `/Savrion only tells you, and you install it yourself/.test(document.querySelector('.set-general').innerText)`, 'the words of an .rpm')
  await p.run(`updatesTo({ manual: false }), 0`); await until(p, `/idle in the tray/.test(document.querySelector('.set-general').innerText)`, 'the words of the other copies')
  await click('[role=switch]', 'Look for new versions')
  const switchOn = () => p.run(`document.querySelector('[aria-label="Look for new versions"]').getAttribute('aria-checked')`)
  assert.equal(await switchOn(), 'false')
  assert.equal(await status(), 'Automatic updates are off.', 'a previous check cannot hide the off state')
  assert.match(await text('[aria-label=Updates] [role=alert]'), /couldn’t save/i)
  await click('[aria-label=Updates] .b', 'Retry')
  assert.deepEqual(await asked(), [{ do: 'on', on: false }, { do: 'on', on: false }])
  assert.equal(await switchOn(), 'false')
  assert.equal(await text('[aria-label=Updates] [role=alert]'), null)
  assert.equal(await status(), 'Automatic updates are off.', 'retrying the preference leaves checks off')
  // Offline is a calm note with one way on, and never comes to the sidebar.
  await load('?full&still&looks&nonet'); await general(); await click('[aria-label=Updates] .b', 'Check now'); await until(p, `/no connection/.test(document.querySelector('[aria-label=Updates]').innerText)`, 'why not')
  assert.equal(await p.run(`document.querySelector('[aria-label=Updates] .upd-why').getAttribute('role')`), 'status', 'being offline is not an alarm')
  assert.equal(await text('.upd'), null)
  await click('[aria-label=Updates] .upd-why .b', 'Try again'); assert.equal((await asked()).at(-1).do, 'look')
  // A download Savrion was asked for shows in the sidebar, with how far it is.
  await load('?full&still&looks'); await general(); await p.run(`(() => { const b = [...document.querySelectorAll('[aria-label=Updates] .b')].find((b) => b.innerText === 'Check now'); b.click(); b.click() })()`); await wait(150)
  assert.equal((await asked()).filter((w) => w.do === 'look').length, 1, 'a second click while it looks does nothing')
  await until(p, `document.querySelector('[aria-label=Updates] [role=progressbar]')`, 'the bar')
  await until(p, `/0\\.2\\.0 is ready/.test(document.querySelector('[aria-label=Updates]').innerText)`, 'the new one')
  // A failed install says so in the sidebar, once. Its one step tries the install again.
  await load('?full&still&noinstall'); await until(p, `document.querySelector('.nav.upd')`, 'the line'); assert.match(await text('.upd'), new RegExp(`didn’t install\\s+You still have ${V}`))
  await click('.upd'); assert.match(await text('.upd-d [role=alert]'), /Nothing on this computer changed/); assert.match(await text('.upd-d h2'), /0\.2\.0 didn’t install/); await shot('failed')
  await p.key('Escape'); await until(p, `!document.querySelector('.upd-d')`, 'the end of the window'); await until(p, `/Restart to update/.test(document.querySelector('.nav.upd')?.innerText)`, 'the plain line after it was seen')
  await general(); assert.match(await text('[aria-label=Updates] [role=alert]'), /didn’t install/, 'Settings still says it'); await click('[aria-label=Updates] .upd-why .b', 'Try again'); assert.deepEqual((await asked()).at(-1), { do: 'install', anyway: false })
  // Without the download, the safe step is to look again.
  await load('?full&still&upd=gone'); await general(); await click('[aria-label=Updates] .upd-why .b', 'Check again'); assert.equal((await asked()).at(-1).do, 'look')
  // A broken download on an automatic check is calm, stays in Settings, and offers to download again.
  await load('?full&still&upd=broken'); assert.equal(await text('.upd'), null); await general(); assert.equal(await p.run(`document.querySelector('[aria-label=Updates] .upd-why').getAttribute('role')`), 'status'); assert.match(await text('[aria-label=Updates]'), /Download again/)
  // A copy that wasn't installed says why, and where an installed one comes from.
  await load('?full&still&upd=cant'); await general(); assert.match(await text('[aria-label=Updates]'), /wasn’t installed/); assert.deepEqual(await p.run(`[...document.querySelectorAll('[aria-label=Updates] .b')].map((b) => b.innerText)`), ['Get the installer'])
  await click('[aria-label=Updates] .b', 'Get the installer'); assert.deepEqual(await p.run(`window.opened`), ['https://github.com/savrion-app/savrion/releases/latest']); assert.deepEqual(await asked(), [])
  // A window from before `kind` can't tell this from a build of its own: no link.
  await load('?full&still&upd=cant&oldkind'); await general(); assert.match(await text('[aria-label=Updates]'), /wasn’t installed/); assert.equal(await p.run(`document.querySelectorAll('[aria-label=Updates] .b').length`), 0)
  // The words alone still tell a failed install apart.
  await load('?full&still&noinstall&oldkind'); await until(p, `document.querySelector('.nav.upd')`, 'the line'); assert.match(await text('.upd'), new RegExp(`didn’t install\\s+You still have ${V}`))

  // The window asks whether something is typed, before it goes on by itself.
  await load('?full&still&newversion'); await until(p, `document.querySelector('.nav.upd')`, 'the line'); await p.run(`Object.keys(localStorage).filter((k) => k.startsWith('draft:')).forEach((k) => localStorage.removeItem(k))`); const typed = async () => { await p.run(`askTyped()`); await wait(100); return p.run(`updatesAsked.filter((w) => w.do === 'typed').at(-1)`) }
  assert.deepEqual(await typed(), { do: 'typed', any: false, now: false }); await p.run(`document.querySelector('textarea').focus()`); await p.type('half a thought'); await wait(700); assert.equal((await typed()).any, true); assert.equal((await typed()).now, true)
  // A separate chat has no update controls, but must still answer the restart check.
  const chat = await p.run(`document.querySelector('.nav.task').dataset.key`)
  await load(`?full&still&newversion&chat=${chat}`)
  await until(p, `document.querySelector('.box textarea')`, 'the separate chat')
  assert.equal(await text('.upd'), null)
  await p.run(`document.querySelector('.box textarea').focus()`)
  await p.type('keep this window open')
  assert.equal((await typed())?.now, true)
  await p.run(`document.hasFocus = () => false`)
  assert.equal((await typed())?.now, true, 'switching windows does not clear recent input')
  await p.run(`askTyped(85)`)
  assert.equal(await p.run(`updatesAsked.at(-1).probe`), 85, 'the answer belongs to this check')
  assert.deepEqual(p.errors, [])
})
console.log('Updates are right')
