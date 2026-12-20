// Before and after pictures for the calm redesign: the main screens and every Settings page, dark and light, 1366 and 900 wide.
// Headless Edge with the demo; nothing opens on the screen. One screen that fails is logged and the rest go on.
// SAVRION_DEMO=<demo build> OUT=<folder> TAG=<before|after> [ONLY=<substring>] node ui/test/calm-shots.mjs
// Saves <TAG>-<theme>-<width>-<screen>.png, for example before-dark-1366-03-composer-menu.png.
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const out = process.env.OUT ?? join(import.meta.dirname, '../node_modules/.calm-shots'), tag = process.env.TAG ?? 'after', only = process.env.ONLY
const themes = (process.env.THEMES ?? 'dark,light').split(','), sizes = [[1366, 820], [900, 700]].filter(([w]) => !process.env.WIDTHS || process.env.WIDTHS.split(',').includes(String(w)))
const J = JSON.stringify
mkdirSync(out, { recursive: true })

// ---- Selectors a redesign may change. Each is a list: the first one that is on the page wins. Add a `data-shot` mark in the
// new design to pin one down.
const SEL = {
  // The button in the composer that opens the model and effort menu.
  pick: ['[data-shot=pick]', '.box button[aria-label^="Model"]', '.box .pick[aria-haspopup=dialog]', 'button.model[aria-haspopup]'],
  // That menu once it is open.
  pickMenu: ['[data-shot=pick-menu]', '.menu.models', '[role=dialog][aria-label="Model and effort"]'],
  // The button in the chat title that shows the side panel; Ctrl+Alt+B does the same.
  panelButton: ['[data-shot=panel]', 'button[aria-label^="Show the changes"]'],
  // The Changes tab of the side panel.
  changesTab: ['[data-shot=changes]', '.panel [data-tab=changes]', '[role=tab][data-tab=changes]'],
  // The page list of Settings (the main sidebar also has a .side-l, so it is scoped to the Settings sidebar), and the page itself.
  settingsNav: ['[data-shot=settings-nav] .nav', 'aside[aria-label=Settings] nav[aria-label=Pages] .nav', 'aside[aria-label=Settings] .side-l .nav'],
  settingsPage: ['[data-shot=settings-page]', '.set-page'],
  // A nav entry that leaves Settings (Plugins) opens its own screen: what scrolls there.
  otherPage: ['main .scroll', 'main'],
}
const first = (list) => `(${J(list)}.map((s) => [...document.querySelectorAll(s)].find((e) => e.offsetParent || e.getClientRects().length)).find(Boolean))`

await withEdge(async (p) => {
  const saved = [], failed = []
  const mouse = (type, x, y, more = {}) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1, ...more })
  const click = async ([x, y]) => { await mouse('mouseMoved', x, y, { button: 'none' }); await mouse('mousePressed', x, y); await mouse('mouseReleased', x, y); await wait(150) }
  const away = () => mouse('mouseMoved', 2, 2, { button: 'none' })
  const at = (expr, what) => p.run(`(() => { const e = ${expr}; if (!e) return null; e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.x + Math.min(r.width / 2, 60), r.y + r.height / 2] })()`).then((xy) => { if (!xy) throw new Error('Not there: ' + what); return xy })
  const bySel = (list) => at(first(list), list[list.length - 1])
  const byText = (sel, t) => at(`[...document.querySelectorAll(${J(sel)})].find((x) => x.offsetParent && (x.title || x.innerText).trim().startsWith(${J(t)}))`, t)
  const there = (list, what, ms) => until(p, first(list), what ?? list.join(' | '), ms)
  const settle = () => wait(400)
  let theme, w, h
  const save = async (screen, keepMouse) => {
    if (!keepMouse) await away()
    await settle()
    const name = `${tag}-${theme}-${w}-${screen}.png`
    writeFileSync(join(out, name), await p.shot()); saved.push(name)
  }
  const open = async (q) => {
    await p.size(w, h); await p.media({ 'prefers-color-scheme': theme, 'prefers-reduced-motion': 'reduce' })
    await p.open(q); await until(p, () => document.querySelector('.side .nav'), 'the app'); await settle()
  }
  const newTask = async () => { await click(await byText('.side .nav', 'New task')); await until(p, () => document.querySelector('.start .box textarea'), 'the new task'); await settle() }
  const task = async (t) => { await until(p, `[...document.querySelectorAll('.nav.task')].some((x) => x.title.startsWith(${J(t)}) || x.innerText.includes(${J(t)}))`, 'task ' + t); await click(await at(`[...document.querySelectorAll('.nav.task')].find((x) => x.title.startsWith(${J(t)}) || x.innerText.includes(${J(t)}))`, t)); await settle() }
  /// A task that is ready opens in Review; this goes to its chat.
  const toChat = async () => { await until(p, () => { const r = document.querySelector('.review:not(.leaving)'); if (!r) return !!document.querySelector('.chat .box textarea'); [...r.querySelectorAll('.b')].find((b) => b.innerText.trim() === 'Chat')?.click() }, 'the chat'); await settle() }
  const toSettings = async () => {
    await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1)?.click())
    try { await there(SEL.settingsNav, 'the settings', 5000) } catch { await p.key(',', { ctrl: true }); await there(SEL.settingsNav, 'the settings') }
    await there(SEL.settingsPage, 'the settings page')
  }

  const screens = {
    '01-new-task': async () => { await open('?full&still'); await newTask(); await save('01-new-task') },
    '02-chat-working': async () => {
      await open('?full&still'); await task('Upgrade to Vite 8')
      await until(p, () => document.querySelector('.chat .box textarea'), 'the chat')
      await save('02-chat-working')
    },
    '03-composer-menu': async () => {
      await open('?full&still'); await newTask()
      await click(await bySel(SEL.pick)); await there(SEL.pickMenu, 'the model menu')
      await save('03-composer-menu', true)
    },
    '04-chat-panel': async () => {
      await open('?full&still'); await task('Fix double charge'); await toChat()
      if (!(await p.run(`!!${first(SEL.changesTab)}`))) {
        const b = await p.run(`!!${first(SEL.panelButton)}`)
        if (b) await click(await bySel(SEL.panelButton)); else await p.key('b', { ctrl: true, alt: true })
      }
      await there(SEL.changesTab, 'the side panel')
      await click(await bySel(SEL.changesTab))
      await until(p, () => { const x = document.querySelector('.panel'); return x && !x.querySelector('.ghost[aria-label=Loading]') && x.innerText.trim().length > 40 }, 'the changes')
      await save('04-chat-panel')
    },
    '05-review': async () => {
      await open('?full&still&site&seen'); await task('Fix double charge'); await until(p, () => document.querySelector('.review .num'), 'review')
      // Three comments in two files, as in review-shots.mjs.
      for (const [i, text] of [[3, 'Why is the old call still here? This would charge twice.'], [6, 'Keep the key in one place, not two.']]) {
        await click(await at(`[...document.querySelectorAll('.review .num')].filter((x) => x.offsetParent)[${i}]`, 'line ' + i)); await until(p, () => document.querySelector('.review textarea'), 'comment field'); await p.type(text); await p.key('Enter'); await wait(150)
      }
      await p.key('j'); await wait(400)
      await click(await at(`[...document.querySelectorAll('.review .sect:nth-of-type(2) .num, .review .sect + .sect .num')].filter((x) => x.offsetParent)[2]`, 'second file'))
      await until(p, () => document.querySelector('.review textarea'), 'comment field'); await p.type('Does this survive a restart of the server?'); await p.key('Enter'); await wait(150)
      await p.run(() => document.activeElement?.blur())
      await save('05-review')
    },
    '10-settings': async () => {
      // Every entry in the Settings nav: the pages above "Projects", then the first project. Plugins opens its own screen;
      // it is shot too, then Settings is opened again for the next page.
      await open('?full&still'); await toSettings()
      const navs = `[...document.querySelectorAll(${J(SEL.settingsNav.join(', '))})].filter((x) => x.offsetParent && !x.hasAttribute('aria-expanded') && !x.classList.contains('feed-l'))`
      const label = `((x) => (x.querySelector('span')?.innerText ?? x.innerText).trim())`
      const pages = await p.run(`(() => { const all = ${navs}, h = document.querySelector('.nav-h'); const before = all.filter((x) => !h || (x.compareDocumentPosition(h) & Node.DOCUMENT_POSITION_FOLLOWING)); const after = all.filter((x) => !before.includes(x)); return [...before.map((x) => [${label}(x), '']), ...after.slice(0, 1).map((x) => [${label}(x), 'project'])] })()`)
      if (!pages.length) throw new Error('No pages in the Settings nav')
      for (const [name, kind] of pages) {
        const slug = kind || name.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '')
        const screen = `10-settings-${slug}`
        if (only && !screen.includes(only) && !'10-settings'.includes(only)) continue
        try {
          if (!(await p.run(`!!${first(SEL.settingsNav)}`))) await toSettings()
          await p.run(`${navs}.find((x) => ${label}(x) === ${J(name)}).click()`)
          await until(p, `(() => { const s = ${first(SEL.settingsPage)}; if (s) return s.innerText.trim().length > 20 && !s.querySelector('[role=status]')?.textContent?.startsWith('Loading') && !s.querySelector('.wait-s, .ghost[aria-label=Loading]'); const m = ${first(SEL.otherPage)}; return !${first(SEL.settingsNav)} && m && m.innerText.trim().length > 40 && !m.querySelector('.ghost[aria-label=Loading]') })()`, name)
          await wait(500)
          const scroller = `(${first(SEL.settingsPage)} ?? [...document.querySelectorAll('main *')].find((e) => e.scrollHeight > e.clientHeight + 20 && /auto|scroll/.test(getComputedStyle(e).overflowY)) ?? ${first(SEL.otherPage)})`
          await p.run(`${scroller}.scrollTo(0, 0)`)
          await save(screen)
          if (await p.run(`(() => { const s = ${scroller}; if (s.scrollHeight <= s.clientHeight + 20) return false; s.scrollTop = s.scrollHeight; return true })()`)) await save(screen + '-scrolled')
        } catch (e) { failed.push(`${theme}-${w} ${screen}: ${e.message}`); console.error(`FAILED ${theme}-${w} ${screen}: ${e.message}`) }
      }
    },
  }

  for (theme of themes) for ([w, h] of sizes) for (const [k, f] of Object.entries(screens)) {
    if (only && !k.includes(only) && !(k === '10-settings' && only.startsWith('10-settings'))) continue
    try { await f() } catch (e) { failed.push(`${theme}-${w} ${k}: ${e.message}`); console.error(`FAILED ${theme}-${w} ${k}: ${e.message}`) }
  }
  console.log(`\n${saved.length} pictures in ${out}`)
  for (const s of saved) console.log('  ' + s)
  if (failed.length) { console.log(`${failed.length} failed:`); for (const f of failed) console.log('  ' + f) }
  if (p.errors.length) console.log('Page errors:', p.errors.slice(0, 5))
})
