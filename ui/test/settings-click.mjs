// Does what a user does in the settings: own pictures, glass, rules, projects and the pages with numbers. npm run demo first.
import assert from 'node:assert/strict'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { deflateSync } from 'node:zlib'
import { until, wait, withEdge } from './edge.mjs'

/// A picture of one colour with a white half, as PNG.
const crcs = Array.from({ length: 256 }, (_, n) => { for (let k = 0; k < 8; k++) n = n & 1 ? 0xedb88320 ^ (n >>> 1) : n >>> 1; return n >>> 0 })
const part = (t, d) => { const b = Buffer.concat([Buffer.from(t), d]); let c = ~0; for (const x of b) c = crcs[(c ^ x) & 255] ^ (c >>> 8); const n = Buffer.alloc(4), e = Buffer.alloc(4); n.writeUInt32BE(d.length); e.writeUInt32BE(~c >>> 0); return Buffer.concat([n, b, e]) }
const png = (w, h) => { const head = Buffer.alloc(13); head.writeUInt32BE(w, 0); head.writeUInt32BE(h, 4); head[8] = 8; head[9] = 2; const row = Buffer.alloc(1 + w * 3); for (let x = 0; x < w; x++) row.set(x < w / 2 ? [255, 255, 255] : [200, 30, 90], 1 + x * 3); return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), part('IHDR', head), part('IDAT', deflateSync(Buffer.concat(Array(h).fill(row)))), part('IEND', Buffer.alloc(0))]) }
const dir = mkdtempSync(join(tmpdir(), 'savrion-set-')), pic = join(dir, 'a photo.png'), bad = join(dir, 'broken.png')
writeFileSync(pic, png(3000, 1800)); writeFileSync(bad, 'this is no picture')

let n = 0
const did = (t) => { n++; console.log('ok', t) }
try {
  await withEdge(async (p) => {
    const has = (s) => p.run(`!!document.querySelector(${JSON.stringify(s)})`), text = (s) => p.run(`document.querySelector(${JSON.stringify(s)})?.innerText ?? ''`), root = (k) => p.run(`document.documentElement.dataset[${JSON.stringify(k)}] ?? null`)
    const click = async (s, i = 0) => { await until(p, `[...document.querySelectorAll(${JSON.stringify(s)})].at(${i})`, s); await p.run(`[...document.querySelectorAll(${JSON.stringify(s)})].at(${i}).click()`); await wait(120) }
    const named = async (s, t) => { await until(p, `[...document.querySelectorAll(${JSON.stringify(s)})].find((x) => x.innerText.trim().startsWith(${JSON.stringify(t)}))`, t); await p.run(`[...document.querySelectorAll(${JSON.stringify(s)})].find((x) => x.innerText.trim().startsWith(${JSON.stringify(t)})).click()`); await wait(150) }
    const saved = () => p.run('JSON.parse(localStorage.getItem("settings") ?? "{}")')
    const start = async (q = 'full&still') => { await p.open(`?${q}`); await until(p, `document.querySelector('.side') && document.documentElement.dataset.parts !== undefined`, 'start') }
    const settings = async (page) => { await click('.side-b .nav', -1); if (page) await named('.side-l .nav', page); await wait(250) }
    const file = async (i, f) => { const { root } = await p.cdp('DOM.getDocument'), { nodeIds } = await p.cdp('DOM.querySelectorAll', { nodeId: root.nodeId, selector: 'input[type=file]' }); await p.cdp('DOM.setFileInputFiles', { nodeId: nodeIds[i], files: [f] }) }
    await p.size(1440, 900)
    await start(); await settings('Privacy')
    await until(p, () => document.querySelector('.set-in')?.innerText.includes('Leaves this computer'), 'privacy details')
    const privacy = await text('.set-in')
    assert.match(privacy, /when Savrion starts[^.]*contact[^.]*usage limits/i)
    assert.match(privacy, /drafts[\s\S]*unencrypted[\s\S]*\.env/i)
    assert.match(privacy, /sign-in codes[^.]*pass through Savrion/i)
    assert.match(privacy, /passwords or keys[^.]*pass through Savrion/i)
    assert.doesNotMatch(privacy, /Only for a task|Savrion doesn’t read them|Not read/)
    assert.deepEqual(p.errors, [])
    did('privacy covers automatic checks, drafts and sign-in details')
    if (process.argv[2] === 'privacy') return

    await named('.side-l .nav', 'General')
    const sound = '[role="switch"][aria-label="Notification sounds"]'
    const checked = (on) => until(p, `document.querySelector('${sound}')?.getAttribute("aria-checked") === "${on}"`, 'sounds ' + on)
    await until(p, `document.querySelector('${sound}')`, 'sound switch')
    assert.equal(await p.run(`document.querySelector('${sound}').getAttribute("aria-checked")`), 'false', 'sound starts off')
    did('notification sounds start off on a fresh profile')
    await p.run(`document.querySelector('${sound}').focus()`)
    await p.key('Tab')
    const soundFocused = () => p.run(`document.activeElement === document.querySelector('${sound}')`)
    assert.equal(await soundFocused(), false)
    await p.key('Tab', { shift: true })
    assert.equal(await soundFocused(), true)
    await p.key('Enter')
    await checked(true)
    assert.equal(await soundFocused(), true)
    await p.key(' ')
    await checked(false)
    assert.equal(await soundFocused(), true)
    await p.key(' ')
    await checked(true)
    did('Tab, Shift+Tab, Enter and Space keep focus and change both choices')
    await named('.side-l .nav', 'Privacy')
    await named('.side-l .nav', 'General')
    await checked(true)
    await click(sound)
    await checked(false)
    await named('.side-l .nav', 'Privacy')
    await named('.side-l .nav', 'General')
    await checked(false)
    await click(sound)
    await checked(true)
    assert.deepEqual(p.errors, [])
    did('notification sounds follow the switch across settings pages')
    // Two copies of General share a simulated desktop profile, just like separate windows.
    await p.run(() => {
      const peer = document.createElement('iframe')
      peer.id = 'peer'; peer.width = 1200; peer.height = 800; peer.src = '?full&still&keep'
      document.body.append(peer)
    })
    const other = 'document.querySelector("#peer").contentDocument'
    await until(p, `${other}.querySelector('.side-b .nav')`, 'second window')
    await p.run(`if (!${other}.querySelector('aside[aria-label="Settings"]')) [...${other}.querySelectorAll('.side-b .nav')].at(-1).click()`)
    const general = `[...${other}.querySelectorAll('.side-l .nav')].find(x => x.innerText.trim().startsWith('General'))`
    await until(p, general, 'second settings')
    await p.run(`${general}.click()`)
    const peerSwitch = `${other}.querySelector('${sound}')`
    const peerChecked = (on) => until(p, `${peerSwitch}?.getAttribute("aria-checked") === "${on}"`, 'second window sounds ' + on)
    await peerChecked(true)
    await click(sound)
    await checked(false)
    await peerChecked(false)
    await p.run(`${peerSwitch}.click()`)
    await peerChecked(true)
    await checked(true)
    await p.run(() => document.querySelector('#peer').remove())
    did('two open settings pages follow each other when muted and unmuted')
    if (process.argv[2] === 'sounds') {
      const restart = async (value) => {
        await p.open('?full&still&keep', true)
        await until(p, () => document.querySelector('.side') && document.documentElement.dataset.parts !== undefined, 'after restart')
        if (!(await has('aside[aria-label="Settings"]'))) await settings('General')
        else await named('.side-l .nav', 'General')
        await checked(value)
      }
      await restart(true)
      did('the simulated desktop remembers an explicit opt-in after restart')
      const failOnce = async (previous) => {
        await p.run(() => {
          const save = Storage.prototype.setItem
          Storage.prototype.setItem = function (key, value) {
            if (key !== 'demo-notification-sounds') return save.call(this, key, value)
            Storage.prototype.setItem = save
            throw new DOMException('Synthetic save failure', 'QuotaExceededError')
          }
        })
        await p.run(`document.querySelector('${sound}').focus()`)
        await p.key('Enter')
        await until(p, () => document.querySelector('.toast')?.innerText.includes('Couldn’t save notification sounds. Try again.'), 'save failure message')
        await checked(previous)
        assert.equal(await soundFocused(), true)
        await restart(previous)
        await click(sound)
        await checked(!previous)
        await restart(!previous)
      }
      await failOnce(true)
      did('a failed mute keeps the prior choice, then a successful mute persists across restart')
      await failOnce(false)
      did('a failed opt-in stays muted across restart, then retry succeeds')
      assert.deepEqual(p.errors, [])
      return
    }

    await start(); await settings()

    // ---------- the icon in Windows
    const icons = async (n) => { await until(p, `(window.icons?.length ?? 0) >= ${n}`, 'icon ' + n); return p.run('window.icons.length') }
    // One point of the icon of 48 pixels, for a dark (0) or a light (1) taskbar.
    const point = (bar, x, y) => p.run(`(() => { const a = window.icons.at(-1), at = ${bar} * a.length / 2 + 4 * (16 * 16 + 20 * 20 + 24 * 24 + 32 * 32 + ${y} * 48 + ${x}); return [...a.slice(at, at + 4)] })()`)
    const started = await icons(1)
    assert.equal(await p.run('window.icons[0].length'), 2 * 4 * 74192)
    assert.ok((await point(0, 24, 3)).every((c) => c > 240), 'white on a dark taskbar'); assert.ok((await point(1, 24, 3))[0] < 50, 'dark on a light one'); assert.equal((await point(0, 0, 0))[3], 0, 'round corners')
    const old = await point(0, 12, 24)
    await click('.orb', 1); await icons(started + 1); assert.notDeepEqual(await point(0, 12, 24), old, 'the colour you picked')
    await click('[aria-label^="Background of the app icon"]'); await named('[role=menuitemradio]', 'None'); await icons(started + 2)
    assert.equal((await point(0, 4, 4))[3], 0); assert.equal((await saved()).icon, 'none')
    await click('[aria-label^="Background of the app icon"]'); await named('[role=menuitemradio]', 'Automatic'); await icons(started + 3); await click('.orb', 0); await icons(started + 4)
    did('the icon in Windows follows the colour and its background')

    // ---------- glass, the background and the logo
    assert.equal(await root('glass'), '', 'glass is on from the start'); await click('[aria-label^="Planet,"]'); await named('[role=menuitemradio]', 'Also in the sidebar'); await until(p, "document.querySelector('.horizon .planet')", 'the planet in the sidebar'); assert.equal((await saved()).planet, 'both')
    await p.run(`(() => { const i = document.querySelector('.glass-r input'); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, '0'); i.dispatchEvent(new Event('input', { bubbles: true })) })()`); await until(p, 'document.documentElement.dataset.glass === undefined', 'glass off'); assert.ok(!(await p.run("[...document.querySelectorAll('body > canvas')].length")), 'without glass nothing is drawn')
    const slide = (v) => p.run(`(() => { const i = document.querySelector('.glass-r input'); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, '${v}'); i.dispatchEvent(new Event('input', { bubbles: true })) })()`)
    await slide(60); await until(p, 'document.documentElement.dataset.glass !== undefined', 'glass on'); assert.equal((await saved()).glass, 60)
    assert.equal(await p.run("[...document.querySelectorAll('*')].filter((x) => getComputedStyle(x).backdropFilter !== 'none').length"), 0, 'no blur that is drawn again at every scroll')
    did('glass shows at once')
    await slide(0); await until(p, 'document.documentElement.dataset.glass === undefined', 'glass off')
    did('at 0 it is fully off')

    await file(1, pic); await until(p, "JSON.parse(localStorage.settings).back === 'own' && document.documentElement.dataset.glass !== undefined", 'own background')
    const kept = await p.run(`(async () => { const i = new Image(), v = localStorage.getItem('picture'); i.src = JSON.parse(v).data; await i.decode(); return [i.naturalWidth, i.naturalHeight, v.length] })()`)
    assert.ok(kept[0] <= 1280 && kept[1] <= 1280 && kept[2] < 1.5e6, `kept small: ${kept}`)
    did('an own background is made small and kept')
    await file(0, pic); await until(p, "JSON.parse(localStorage.settings).logo", 'own logo'); assert.ok(await has('.side-t .own-logo'))
    did('an own logo is in the sidebar')
    await file(1, bad); await until(p, "document.querySelector('.toast')", 'a message'); assert.equal((await saved()).back, 'own')
    did('a file that is no picture says so and changes nothing')
    await p.open('?full&still&keep', true); await until(p, `document.querySelector('.side') && document.documentElement.dataset.parts !== undefined && document.documentElement.dataset.glass !== undefined`, 'again')
    assert.ok(await has('.side-t .own-logo')); did('background, glass and logo are there after a restart')
    await settings(); await named('header .b', 'Back to default'); await until(p, "document.documentElement.dataset.glass === ''", 'back'); assert.ok(!(await has('.side-t .own-logo')))
    await named('header .b', 'Undo'); await until(p, "document.documentElement.dataset.glass === 'own'", 'undo'); assert.ok(await has('.side-t .own-logo'))
    did('all of it goes back to the default, and back again')

    // ---------- rules
    await start(); await settings('Rules'); await until(p, "document.querySelectorAll('.rule').length === 4", 'rules')
    await named('.rul-h .b', 'Add rule'); await p.type('Answer in Dutch'); await p.key('Enter'); await until(p, "document.querySelectorAll('.rule').length === 5 && !document.querySelector('.rule-e')", 'added')
    did('a new rule with Enter')
    await named('.rul-h .b', 'Add rule'); assert.ok(await p.run("[...document.querySelectorAll('.rule-e .b')].at(-1).matches('[aria-disabled=true], :disabled')"), 'an empty one can’t be added'); await p.key('Escape'); await wait(150); assert.ok(!(await has('.rule-e')) && (await has('.rule')), 'Esc leaves only the new rule')
    did('Esc leaves it')
    await click('.rule .tog', -1); assert.ok(await p.run("[...document.querySelectorAll('.rule')].at(-1).classList.contains('off')")); did('a rule turns off')
    await click('.rule [aria-label^=More]', 0); await named('.mi', 'Change'); await p.type(' and a dot'); await named('.rule-e .b', 'Save'); assert.match(await text('.rule b'), /and a dot$/); did('a rule changes')
    await click('.rule [aria-label^=More]', 0); await named('.mi', 'Delete'); await until(p, "document.querySelectorAll('.rule').length === 4", 'deleted'); await named('.toast .b', 'Undo'); await until(p, "document.querySelectorAll('.rule').length === 5", 'undo'); assert.match(await text('.rule b'), /and a dot$/)
    did('delete and Undo, at the same place')
    await click('.rule .drop .b', 0); await click('.menu .mi', 0); assert.match(await text('.rule .drop .b'), /All projects/); did('a rule counts in other projects')
    await until(p, "document.querySelectorAll('.rul-file').length === 4", 'the rules files of the projects'); assert.match(await text('.rul-pros'), /tidepool[\s\S]*?CLAUDE\.md\s*Claude Code reads it/); assert.match(await text('.rul-pros'), /coach-app[\s\S]*No CLAUDE\.md or AGENTS\.md here/)
    did('the CLAUDE.md and AGENTS.md of each project, with who reads them')
    await click('.rule-t', 0); assert.ok(await has('.rule-e textarea')); await p.key('Escape'); await wait(150); assert.ok(!(await has('.rule-e'))); did('a click on the words changes a rule')
    await start('full&unused&still'); await settings('Rules'); await until(p, "document.querySelector('.rul-ideas')", 'a start'); await named('.rul-ideas button', 'Write commit messages'); assert.equal(await p.run("document.querySelector('.rule-e textarea').value"), 'Write commit messages in English'); await p.key('Enter'); await until(p, "document.querySelectorAll('.rule').length === 1", 'added'); did('no rules yet: one click starts with an example, and you still keep it yourself')
    await start('full&still&rulesfail'); await settings('Rules'); await until(p, "document.querySelector('.rul-bad')", 'can’t be read'); assert.match(await text('.rul-bad'), /locked by another program/); assert.ok(!(await has('.rul-h .b')), 'nothing to add to while it can’t be read'); did('rules that can’t be read say why, with Try again')
    await start('full&still&refuse'); await settings('Rules'); await until(p, "document.querySelector('.rule')", 'rules'); await click('.rule .tog', 0); await until(p, "document.querySelector('.toast')", 'says why'); assert.ok(!(await p.run("document.querySelector('.rule').classList.contains('off')"))); did('what can’t be saved goes back')

    // ---------- a project
    await start(); await settings('tidepool'); await until(p, "document.querySelector('.pro-hero')", 'project'); assert.match(await text('.pro-hero'), /tidepool/)
    await click('[aria-label^="Start with"]'); await named('.menu .mi', 'GPT-6.2 Sol'); assert.match(await text('.own-c'), /Codex, GPT-6.2 Sol/)
    await click('[aria-label^="How much it may decide"]'); await named('.menu .mi', 'Plan first')
    await named('.side > .nav', 'Back'); await wait(200); await click('.side > .nav', 0); await until(p, "document.querySelector('.start')", 'new task')
    // The permission is a shield in the composer now; its name is in the label.
    const box = () => p.run("document.querySelector('.start .box').innerText + document.querySelector('.start').innerText + (document.querySelector('.start [data-shot=pick]')?.getAttribute('aria-label') ?? '')")
    await click('[aria-label^=Folder]'); await named('.menu.projects .mi', 'tidepool'); assert.match(await box(), /GPT-6.2 Sol/); assert.match(await box(), /Plan first/)
    await click('[aria-label^=Folder]'); await named('.menu.projects .mi', 'docs-site'); assert.doesNotMatch(await box(), /Plan first/)
    did('new tasks of one project start with their own agent and mode, and others don’t')
    await settings('tidepool'); await click('[aria-label="Start with: back to general"]'); await click('[aria-label^="How much it may decide: back"]'); assert.equal(await p.run("localStorage.getItem('project-starts')"), null); did('and back to general')
    await named('.pro-page [role=radio]', 'In a copy'); assert.equal(await p.run("JSON.parse(localStorage.getItem('usual'))[Object.keys(JSON.parse(localStorage.getItem('usual')))[0]]"), 'copy'); assert.match(await text('.pro-page .block'), /Each in a copy of its own/); did('where new tasks of a project work')
    assert.match(await text('.pro-page'), /Copies go to[\s\S]*copies of this project/); assert.match(await text('.pro-page'), /GitHub[\s\S]*tide\/tidepool/); did('where copies go, and the Git facts')
    await named('.cmds .b', 'Set up'); await until(p, "document.querySelector('.own-set')", 'checks'); await p.key('Escape'); await wait(200); assert.ok(await has('.pro-hero')); did('the checks open from here')
    await named('.ln .b', 'Open'); await until(p, "document.querySelector('.rules-page')", 'rules'); assert.match(await text('h1'), /Rules for tidepool/); did('its rules')
    await named('.side-l .nav', 'tidepool'); await named('.pro-danger .b', 'Remove…'); await named('.pro-danger .b', 'Remove tidepool'); await until(p, "![...document.querySelectorAll('.side-l .nav')].some((x) => x.innerText.startsWith('tidepool'))", 'removed'); await named('.toast .b', 'Undo'); await until(p, "[...document.querySelectorAll('.side-l .nav')].some((x) => x.innerText.startsWith('tidepool'))", 'back in the list'); did('remove from the list and Undo')

    // ---------- the pages with numbers
    await start('full&still&judged'); await settings('Usage'); await until(p, "document.querySelectorAll('.use-t .tab-r').length > 3", 'usage')
    const first = await text('.use-t .tab-r'); await named('.use-h [role=radio]', 'Models'); assert.notEqual(await text('.use-t .tab-r'), first); await named('.use-h [role=radio]', 'Projects'); await click('.use-h [aria-label^="Days,"]'); await named('.menu .mi', 'Today'); assert.ok((await has('.use-t .tab-r')) || (await has('.nothing-s')))
    await named('.use-h [role=radio]', 'Tokens'); assert.match(await p.run("document.querySelector('.days').getAttribute('aria-label')"), /Claude: the most was [\d.]+K/); did('usage by task, model, project, day and unit')
    await named('.side-l .nav', 'Agents and models'); await until(p, "document.querySelector('[data-into=models]')", 'its line'); await click('[data-into=models]'); await until(p, "document.querySelectorAll('.band').length", 'bands'); assert.match(await text('.mod-verdict'), /No clear winner yet/); assert.match(await text('.mod-t'), /\d+%/); did('models are compared only when there is enough')
    await click('.set-up'); const mine = '[aria-label="Ready to work"] [aria-label^="Model for new tasks"]'; await until(p, `document.querySelector('${mine}')`, 'the choice per agent'); assert.match(await text('[aria-label="Ready to work"]'), /New tasks start with (Claude Code|Codex)/)
    await click(mine); await named('.menu .mi', 'Sonnet 5.5'); await click(mine); await named('.menu .mi', 'Low effort'); assert.equal(await p.run("localStorage.getItem('agent-efforts')"), '{"claude":"low"}'); assert.match(await text(mine), /Sonnet 5\.5 · Low/)
    await click(mine); assert.deepEqual(await p.run("[...document.querySelectorAll('.menu .mi')].map((x) => x.innerText.trim()).filter((x) => x.endsWith('effort'))"), ['Low effort', 'Medium effort', 'High effort'], 'only the efforts of this model'); await p.key('Escape'); await wait(150)
    if (/Claude/.test(await text('[aria-label="Ready to work"] .block-n'))) { await named('.side > .nav', 'Back'); await wait(200); await click('.side > .nav', 0); await until(p, "document.querySelector('.start [aria-label^=\"Model:\"]')", 'new task'); assert.match(await p.run("document.querySelector('.start [aria-label^=\"Model:\"]').getAttribute('aria-label')"), /Sonnet 5\.5, low/i); await settings('Agents and models') }
    did('the model and effort per agent are what new tasks start with')
    await named('.side-l .nav', 'Storage and memory'); await until(p, "document.querySelectorAll('.res .tab-r').length > 3", 'resources'); assert.match(await text('.res'), /Savrion itself/); await click('.res button.tab-r'); await until(p, "document.querySelector('.chat')", 'the chat'); did('a row of Storage and memory opens its task')

    // ---------- the rescued files
    const helds = async (q) => { await start('full&still&' + q); await settings('Storage and memory'); await until(p, "document.querySelector('.helds .helds-p') && document.querySelector('.res-d .val')?.innerText !== '…'", 'rescued'); assert.ok(await p.run("document.querySelector('.set-in > *').matches('.helds')"), 'on top'); await wait(100) }, rows = () => p.run("document.querySelectorAll('li.held').length"), gone = (n) => until(p, `document.querySelectorAll('li.held').length === ${n}`, n + ' left'), toast = () => p.run("[...document.querySelectorAll('.toast')].at(-1)?.innerText ?? ''")
    await helds('x'); assert.equal(await rows(), 3); assert.match(await text('li.held'), /first day\.mov[\s\S]*tidepool\\raw[\s\S]*from\s[\s\S]*(today|yesterday) at/); assert.match(await text('.helds .use-h'), /3 things, 3\.0 GB/); assert.doesNotMatch(await text('.res-d'), /nearly full/)
    await p.run("(() => { const b = document.querySelector('.held-b .b'); b.focus(); b.click(); b.click() })()"); await gone(2); assert.match(await toast(), /is back where it was/); assert.ok(await p.run("document.activeElement === document.querySelector('.held-b .b')"), 'the next row has the focus'); did('Put back, also with a fast second click, and the next one has the focus')
    await click('.held-b .b', 1); await until(p, "document.querySelector('.dialog')", 'asks first'); assert.match(await text('.dialog'), /old exports[\s\S]*896 MB[\s\S]*can’t undo/); assert.equal(await p.run("document.activeElement.innerText.split('\\n')[0]"), 'Keep it'); await p.key('Escape'); await until(p, "!document.querySelector('.dialog') && document.querySelectorAll('li.held').length === 2 && document.querySelector('.helds')", 'Esc keeps it')
    await click('.held-b .b', 1); await named('.dialog .b', 'Delete for good'); await gone(1); assert.match(await toast(), /deleted for good/); assert.match(await text('li.held'), /Clean up the test data/); assert.ok(!(await has('li.held .a')), 'a task that is gone can’t be opened'); did('Delete for good asks once, and Esc keeps it')
    await helds('taken'); await click('.held-b .b'); await until(p, "document.activeElement.matches('.held-n input')", 'another name'); assert.equal(await p.run("document.activeElement.value"), 'first day (2).mov'); assert.equal(await rows(), 3)
    await p.key('Enter'); await until(p, "document.querySelector('.held-n [role=alert]')", 'that one is there too'); await p.key('Escape'); await wait(150); assert.ok(!(await has('.held-n')) && (await has('.helds')), 'Esc leaves it here'); await click('.held-b .b'); await until(p, "document.activeElement.matches('.held-n input')", 'again')
    await p.run("document.activeElement.select()"); await p.type('a:b'); await p.key('Enter'); await until(p, "/can’t have this name/.test(document.querySelector('.held-n [role=alert]')?.innerText)", 'no name'); await p.run("document.activeElement.select()"); await p.type('mine.mov'); await p.key('Enter'); await gone(2); assert.match(await toast(), /“mine\.mov”/); did('never over something: another name, and one that is taken too')
    await helds('gone'); await click('.held-b .b'); await gone(2); assert.match(await toast(), /isn’t kept here anymore/); did('one that is gone meanwhile')
    await helds('stuck'); await click('.held-b .b', 1); await named('.dialog .b', 'Delete for good'); await until(p, "/open in another program/.test(document.querySelector('.toast')?.innerText)", 'says why'); assert.equal(await rows(), 3); did('what can’t be deleted stays')
    await helds('helds&busy'); assert.equal(await rows(), 6); assert.match(await text('.res-d'), /nearly full/); await named('.helds [role=radio]', 'Largest'); assert.match(await text('li.held'), /first day/); const ms = await p.run("new Promise((r) => { const t = performance.now(); document.querySelector('.helds .more-b').click(); requestAnimationFrame(() => setTimeout(() => r(performance.now() - t))) })"); assert.equal(await rows(), 500); assert.ok(ms < 1500, `500 rows took ${ms} ms`); await click('.held-b .b', -2); await gone(499); did(`500 of them, drawn in ${Math.round(ms)} ms, on a disk that is nearly full`)
    await helds('unused&busy'); assert.match(await text('.helds'), /Nothing now/); assert.doesNotMatch(await text('.res-d'), /nearly full/); did('nothing kept')

    // ---------- search
    await start(); await settings(); await p.run("document.querySelector('.side .set-find input').focus()"); await p.type('memory'); await wait(250); assert.match(await text('main'), /What each task takes/); assert.match(await text('h1'), /with “memory”/)
    await p.run("document.querySelector('.side .set-find input').select()"); await p.type('docs-site'); await wait(250); await click('.ln.to'); assert.ok(await has('.pro-hero')); did('search finds pages and projects, and opens them')
    assert.deepEqual(p.errors, [])
  })
  console.log(`${n} passed`)
} finally { rmSync(dir, { recursive: true, force: true }) }
