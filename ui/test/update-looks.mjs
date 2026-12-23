// Every update state, in dark and light, wide and narrow: nothing spills out, nothing errs, the words fit.
// node test/update-looks.mjs, after npm run demo. SHOTS=<folder>: pictures of each.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const SHOTS = process.env.SHOTS; if (SHOTS) mkdirSync(SHOTS, { recursive: true })
// What each state shows: the top of Settings, General, and what opens from the sidebar (or null: nothing opens).
const states = {
  unknown: { says: /Not checked yet/, dialog: null },
  current: { says: /No newer version/, dialog: null },
  off: { says: /Automatic updates are off/, dialog: null },
  looking: { says: /Asking GitHub/, dialog: null },
  getting: { says: /62%/, dialog: null },
  ready: { q: 'newversion', says: /0\.2\.0 is ready/, dialog: /Restart when agents finish/ },
  waiting: { says: /Restarts by itself/, dialog: /isn’t done yet/ },
  installing: { says: /restarting/, dialog: /opens again/ },
  installed: { q: 'updated', says: /Updated since your last start/, dialog: /Savrion is now 0\.2\.0/ },
  failed: { says: /didn’t install/, dialog: /didn’t install[\s\S]*Try again/ },
  gone: { says: /didn’t install[\s\S]*Check again/, dialog: /Check again/ },
  drafts: { says: /draft hasn’t been saved/, dialog: /didn’t restart/ },
  offline: { says: /Couldn’t check[\s\S]*Try again/, dialog: null },
  pending: { says: /isn’t out yet/, dialog: null },
  broken: { says: /stopped halfway[\s\S]*Download again/, dialog: null },
  unsigned: { says: /thrown away[\s\S]*Check again/, dialog: null },
  room: { says: /disk is full/, dialog: null },
  cant: { says: /wasn’t installed/, dialog: null },
  long: { says: /0\.12\.0-beta\.3/, dialog: /likeavery/ },
}
const only = process.env.ONLY?.split(',')
await withEdge(async (p) => {
  const shot = async (n, clip) => { if (SHOTS) writeFileSync(join(SHOTS, n + '.png'), Buffer.from((await p.cdp('Page.captureScreenshot', { format: 'png', ...(clip ? { clip: { ...clip, scale: 1 } } : {}) })).data, 'base64')) }
  const wide = async (w) => { await p.size(w, w > 600 ? 900 : 760); await until(p, `innerWidth === ${w}`, 'the width') }
  // A loaded computer can draw the new width later than a fixed wait: measure only once the page stands still for two frames.
  // The orb turns and the bar moves by themselves, so they don't count.
  const still = async (at) => {
    const t = Date.now(), place = `JSON.stringify([...document.querySelectorAll(${JSON.stringify(at)})].map((e) => { const b = e.getBoundingClientRect(); return [b.left, b.right, b.top, b.bottom] }))`
    while (!(await p.run(`new Promise((y) => { const a = ${place}; requestAnimationFrame(() => requestAnimationFrame(() => y(a === ${place}))) })`))) {
      if (Date.now() - t > 25_000) throw new Error(`Waited too long for: a still page at ${at}`)
      await wait(60)
    }
  }
  const shade = '[aria-label=Updates], [aria-label=Updates] *:not(.upd-orb, .upd-orb *, .upd-bar *)'
  for (const theme of ['dark', 'light']) {
    await p.media({ 'prefers-color-scheme': theme })
    for (const [name, s] of Object.entries(states)) {
      if (only && !only.includes(name)) continue
      const q = `?full&still&${s.q ?? `upd=${name}`}`
      await wide(1440)
      await p.open(q)
      await until(p, `document.querySelector('.box textarea') && window.updatesAsked?.some((x) => x.do === 'state')`, 'the app')
      await wait(350)
      const line = await p.run(`document.querySelector('.nav.upd')?.innerText ?? null`)
      if (theme === 'dark') console.log(name.padEnd(10), '|', line?.replace(/\n/g, ' / ') ?? '(no line)')
      const r = await p.run(`(() => { const b = document.querySelector('.side-b').getBoundingClientRect(); return { x: 0, y: Math.max(0, b.top - 12), width: b.width + 1, height: b.height + 12 } })()`)
      await shot(`${name}-sidebar-${theme}`, r)
      // Settings, General.
      await p.run(`[...document.querySelectorAll('.side button')].find((b) => b.innerText.includes('Settings')).click()`)
      await until(p, `document.querySelector('.set-page')`, 'settings')
      await p.run(`[...document.querySelectorAll('.set-n button, .side button, .side-l .nav')].find((b) => b.innerText.trim() === 'General')?.click()`)
      await until(p, `document.querySelector('[aria-label=Updates]')`, `the updates of ${name}`)
      for (const w of [1440, 480]) {
        await wide(w); await wait(450); await still(shade)
        const top = await p.run(`document.querySelector('[aria-label=Updates]').innerText`)
        assert.match(top, s.says, `${name} at ${w}: ${top}`)
        assert.equal(await p.run(`document.documentElement.scrollWidth > innerWidth`), false, `${name} spills sideways at ${w}`)
        assert.equal(await p.run(`[...document.querySelectorAll('[aria-label=Updates] *:not(.upd-bar *)')].some((e) => e.getBoundingClientRect().right > document.querySelector('[aria-label=Updates]').getBoundingClientRect().right + 1)`), false, `${name} goes past its shade at ${w}`)
        await shot(`${name}-settings-${theme}-${w}`)
        assert.deepEqual(p.errors, [], name)
      }
      if (s.dialog) {
        await wide(1440); await p.open(q)
        await until(p, `document.querySelector('.nav.upd')`, `the line of ${name}`)
        await p.run(`document.querySelector('.nav.upd').click()`)
        await until(p, `document.querySelector('.upd-d')`, `the dialog of ${name}`)
        await wait(450)
        assert.match(await p.run(`document.querySelector('.upd-d').innerText`), s.dialog, `${name} dialog`)
        await shot(`${name}-dialog-${theme}-1440`)
        await wide(480); await wait(300); await still('.upd-d, .upd-d *:not(.upd-orb, .upd-orb *, .upd-bar *)')
        assert.equal(await p.run(`document.querySelector('.upd-d').scrollWidth <= document.querySelector('.upd-d').clientWidth + 1`), true, `${name} dialog spills sideways`)
        await shot(`${name}-dialog-${theme}-480`)
        await wide(1440); await wait(200)
        await p.key('Escape'); await wait(200)
      }
      assert.deepEqual(p.errors, [], name)
    }
    // A download somebody asked for: the sidebar shows how far it is, and the dialog says nothing changes yet.
    if (!only || only.includes('asked')) {
      await wide(1440); await p.open('?full&still&looks&slowget')
      await until(p, `document.querySelector('.box textarea') && window.updatesAsked?.some((x) => x.do === 'state')`, 'the app')
      await p.run(`[...document.querySelectorAll('.side button')].find((b) => b.innerText.includes('Settings')).click()`)
      await until(p, `document.querySelector('.set-page')`, 'settings')
      await p.run(`[...document.querySelectorAll('.side-l .nav')].find((b) => b.innerText.trim() === 'General')?.click()`)
      await until(p, `document.querySelector('[aria-label=Updates] .b')`, 'check now')
      await p.run(`[...document.querySelectorAll('[aria-label=Updates] .b')].find((b) => b.innerText === 'Check now').click()`)
      await until(p, `/62%/.test(document.querySelector('[aria-label=Updates]').innerText)`, 'the download')
      await p.run(`[...document.querySelectorAll('.side-l .nav, .side button')].find((b) => b.innerText.trim().startsWith('Back')).click()`)
      await until(p, `/Downloading the new version/.test(document.querySelector('.nav.upd')?.innerText)`, 'the download in the sidebar')
      await wait(400)
      if (theme === 'dark') console.log('asked'.padEnd(10), '|', (await p.run(`document.querySelector('.nav.upd').innerText`)).replace(/\n/g, ' / '))
      const r = await p.run(`(() => { const b = document.querySelector('.side-b').getBoundingClientRect(); return { x: 0, y: Math.max(0, b.top - 12), width: b.width + 1, height: b.height + 12 } })()`)
      await shot(`asked-sidebar-${theme}`, r)
      await p.run(`document.querySelector('.nav.upd').click()`)
      await until(p, `document.querySelector('.upd-d [role=progressbar]')`, 'the download dialog'); await wait(400)
      assert.match(await p.run(`document.querySelector('.upd-d').innerText`), /Nothing changes until you restart or quit/)
      await p.run(`updatesTo({ admin: true }), 0`)
      await until(p, `/Nothing changes until you install it with the Restart button/.test(document.querySelector('.upd-d').innerText)`, 'the words of a .deb')
      await p.run(`updatesTo({ admin: false }), 0`)
      await shot(`asked-dialog-${theme}-1440`)
      await wide(480); await wait(300); await shot(`asked-dialog-${theme}-480`)
      assert.deepEqual(p.errors, [], 'asked')
    }
  }
})
console.log('Update looks are right')
