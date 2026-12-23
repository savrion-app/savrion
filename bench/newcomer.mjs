// The first hour of somebody new, on a machine of GitHub that is thrown away: the real installer, the real window on the screen,
// and nothing of the developer's machine that Savrion can find. No sign-in, and no message that reaches a model.
//   node bench/newcomer.mjs <setup.exe, .deb or .dmg> <folder for the pictures> [chapter ...]     chapters: see CHAPTERS below
// It looks and writes down. A step that can't be done is written down too, with a picture, and the walk goes on, so a good end
// says nothing about Savrion: walk.md does. Outside the page: newcomer-windows.mjs and newcomer-unix.mjs.
// Never on a computer of somebody: it changes PATH, hides Git and removes Savrion's chats.
import { appendFileSync, cpSync, existsSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs'
import { basename, join, resolve } from 'node:path'
import { helpers } from '../ui/test/e2e/lib.mjs'
import { hosted, sleep, withWindow } from '../ui/test/window/kit.mjs'

if (!hosted) throw new Error('Only on a machine of GitHub: this changes PATH, hides Git and removes chats')
const sys = await import(process.platform === 'win32' ? './newcomer-windows.mjs' : './newcomer-unix.mjs')
const setup = resolve(process.argv[2]), out = resolve(process.argv[3]), wanted = process.argv.slice(4), str = JSON.stringify, notes = join(out, 'walk.md')
mkdirSync(out, { recursive: true })

// ---------- looking
let at = 0, main, t
const say = (text) => { console.log(text); appendFileSync(notes, `${text}\n\n`) }
const named = (name, end) => join(out, `${String(++at).padStart(2, '0')}-${name.replace(/[^\w-]+/g, '-')}${end}`)
/// The whole screen, as the person sees it.
const screen = (name) => { const f = named(name, '.png'); try { sys.screen(f); say(`Picture of the screen: ${basename(f)}`) } catch (e) { say(`No picture of the screen: ${e.message.split('\n')[0]}`) } }
const wait = async (f, what, ms = 20_000) => { for (const s = Date.now(); ; await sleep(250)) { const v = await f(); if (v) return v; if (Date.now() - s > ms) throw new Error('Waited too long for: ' + what) } }
/// The window of Savrion, with its words beside it.
async function look(name) {
  await sleep(900); const f = named(name, '.png'); let words = ''
  try { await sys.shot(f) } catch (e) { say(`No picture of the window: ${e.message.split('\n')[0]}`) }
  try { words = await main.run('document.body.innerText'); writeFileSync(f.replace(/png$/, 'txt'), words) } catch (e) { say(`No words of the window: ${e.message.split('\n')[0]}`) }
  say(`Picture: ${basename(f)}`); return words
}
/// One thing the person does. When it can't be done that is what we came for.
async function step(what, f) { try { await f(); console.log(`     did: ${what}`); return true } catch (e) { say(`**Not possible:** ${what}. ${e.message.split('\n').slice(0, 2).join(' ')}`); screen('stuck-' + what.slice(0, 40)); return false } }
const since = (from) => `${((Date.now() - from) / 1000).toFixed(1)} s`
const use = (page) => { main = page; t = helpers({ main, data: sys.data, top: out }) }
const w = { say, screen, gone: () => { main?.close(); main = undefined } }
const seen = async (what, ms = 30_000) => { await wait(() => sys.browser().length, 'the browser', ms); await sleep(12_000); screen(what); say(`In the browser: ${sys.browser().map((x) => `“${x}”`).join(', ')}`) }
/// Back to Savrion with a click on its window, as from another program.
async function comeBack() { await sys.leave?.(); const front = await sys.front(), has = await main.run('document.hasFocus()'); if (!front || !has) { say(`The system didn’t give Savrion the front (${front}, ${has}), so the page is told that it has it`); await main.run(`void dispatchEvent(new Event('focus'))`) } }
/// Where the agents of the lines on the screen stand: install, signin, silent, ready or nothing.
const stand = () => main.run(`[...document.querySelectorAll('.fr-a[data-stand]')].filter((e) => e.checkVisibility()).map((e) => e.dataset.agent + ' ' + e.dataset.stand + ': ' + e.innerText.replace(/\\s+/g, ' ')).join(' | ')`)
const box = () => main.until(`document.querySelector('textarea')`, 'a box to type in', 60_000)
async function opened() { if (main) return; if (!existsSync(sys.exe)) return install(); use(await sys.start()); await box() }
/// A new task, from wherever the person is.
async function fresh() {
  await t.key('Escape'); await sleep(300)
  if (await main.run(`!document.querySelector('.start textarea')`)) await t.click('button.nav', 'New task').catch(async () => { await t.key('Escape'); await sleep(500); await t.click('button.nav', 'New task') })
  await main.until(`document.querySelector('.start textarea')`, 'the start screen')
}
async function settings() { if (await main.run(`!document.querySelector('.set-in, .settings')`)) { await t.key('Escape'); await t.click('button.nav', 'Settings'); await sleep(800) } await t.click('button', 'Agents and models'); await sleep(1500) }
async function typed(name, command) { const from = Date.now(); say(`In a terminal: \`${command}\``); const said = await sys.terminal(w, name, command, join(out, `${name}.log`)); say(`It took ${since(from)} and said:\n\n\`\`\`\n${said.slice(-25).join('\n')}\n\`\`\``) }

// ---------- the chapters, in the order of the hour

async function install() {
  const from = Date.now(); use(await sys.install(w, setup)); await box(); say(`The start screen was there after ${since(from)}, with all the pages of setup.`)
  screen('first-seen'); await sleep(4000); await look('start-screen')
}
async function image() { await sys.image?.(w, process.env.SAVRION_IMAGE) }

async function nothing() {
  await opened(); say(`The line above the box: ${await stand()}`)
  await step('open Other agents', async () => { await t.click('.fr-x .fr-o', 'Other agents'); await main.until(`document.querySelector('.fr-d')`, 'the window'); await look('other-agents') })
  await step('read What each needs', async () => { await t.click('.fr-d .acts button', 'What each needs'); await main.until(`document.querySelector('.cmp-d')`, 'the table'); await look('what-each-needs'); await t.key('Escape'); await sleep(400) })
  await step('close Other agents', async () => { await t.key('Escape'); await main.until(`!document.querySelector('.fr-d')`, 'it closes') })
  await step('open the model menu', async () => { await t.click('[aria-label^="Model:"]'); await look('model-menu'); await t.key('Escape') })
  await step('look at Settings, Agents and models', async () => { await settings(); await look('settings-agents') })
  await step('go back to a new task', fresh)
  await step('choose an example', async () => { await t.click('.fr-ex button', 'Make a to-do list'); await look('example-in-the-box') })
  await step('send it with no agent', async () => { await main.run(`document.querySelector('.start textarea').focus()`); await t.key('Enter'); await main.until(`document.querySelector('.dock .fr-a, .dock .fr')`, 'the waiting chat'); await look('sent-without-an-agent'); say(`The waiting chat says: ${await stand()}`) })
}

/// Get it, for one of the two: the page that opens, coming back too early, the maker's own installer, and coming back.
async function get(kind, label, name) {
  await opened(); const mine = () => stand().then((s) => s.split(' | ').find((x) => x.startsWith(kind + ' ')) ?? '')
  const others = async () => { if (kind === 'codex' && !(await main.run(`!!document.querySelector('.fr-d')`))) await t.click('.fr-o', 'Other agents'); if (kind === 'codex') await main.until(`document.querySelector('.fr-d')`, 'the window') }
  await step(`find ${name}`, others); say(`Before: ${await mine()}`)
  await step(`press ${label}`, async () => { await t.click('.fr-a button', label); await seen(`${kind}-guide`) })
  await step('come back too early', async () => { await comeBack(); await sleep(6000); await look(`${kind}-back-too-early`); say(`Then: ${await mine()}`) })
  sys.noBrowser(); await step(`install ${name} as its guide says`, () => typed(`${kind}-install`, sys.commands[kind]))
  await step('come back after the install', async () => {
    const from = Date.now(); await comeBack()
    // Nobody waits longer than this without pressing something.
    const now = await wait(async () => { const s = await mine(); return s && !s.startsWith(kind + ' install') && s }, `${name} is found`, 60_000).catch(async () => { await look(`${kind}-not-found`); await t.click('button', 'Check again').catch(() => {}); return `still ${await mine()}` })
    say(`${since(from)} after coming back: ${now}`); await sleep(2500); await look(`${kind}-found-not-signed-in`)
  })
  if (kind === 'codex') await step('close Other agents', async () => { await t.key('Escape'); await main.until(`!document.querySelector('.fr-d')`, 'it closes') })
  // Here the person signs in. This walk only looks at the page that opens and at what Savrion says meanwhile, and cancels. Nothing is typed.
  if (kind === 'claude') await step('look at the sign-in, and cancel it', async () => {
    await t.click('.fr-a button', 'Sign in to Claude'); await sleep(4000); await look('claude-sign-in-waits'); await seen('claude-sign-in-page'); sys.noBrowser()
    await comeBack(); await t.click('.fr-a button', 'Cancel'); await main.until(`[...document.querySelectorAll('.fr-a button')].some((b) => b.innerText.includes('Sign in to Claude'))`, 'as before'); await look('claude-sign-in-cancelled')
  })
}
const claude = () => get('claude', 'Get Claude Code', 'Claude Code'), codex = () => get('codex', 'Get Codex', 'Codex')

/// Folders as people have them. Each is chosen in the window of the system itself.
async function folders() {
  await opened()
  const put = (dir, files) => { mkdirSync(dir, { recursive: true }); for (const [f, text] of Object.entries(files)) writeFileSync(join(dir, f), text); return dir }, page = { 'index.html': '<!doctype html><h1>My shop</h1>\n', 'notes.txt': 'Milk\nBread\n' }
  const cloud = process.platform === 'darwin' ? 'Library/Mobile Documents/com~apple~CloudDocs/Tuin plan' : 'OneDrive - Privé/Documents/Tuin plan'
  const list = [['plain', put(join(sys.docs, 'My website'), page)], ['empty', put(join(sys.docs, 'Empty'), {})], ['accents', put(join(sys.docs, 'Projet été à Zoë & co'), page)], ['cloud', put(join(sys.home, cloud), page)], ['huge', put(join(sys.docs, 'Photos and more'), page)]]
  for (let d = 0; d < 150; d++) { const f = join(list[4][1], `${d} album`); mkdirSync(f, { recursive: true }); for (let n = 0; n < 200; n++) writeFileSync(join(f, `photo ${n}.jpg`), 'x'.repeat(2000)) }
  let hand = true
  const choose = async (dir, name) => {
    if (hand) {
      await t.click('button[data-folder]'); if (name === 'plain') await look('folder-menu')
      await t.click('.menu .mi', 'Choose a folder')
      try { return await sys.pickFolder(w, dir, name === 'plain') } catch (e) { say(`The folder can’t be chosen by hand here: ${e.message.split('\n')[0]} From now on it goes straight to the engine.`); hand = false; sys.noDialog?.(); await sleep(1500) }
    }
    await t.engine('project.add', { folder: dir }); await sleep(2500); if (await main.run(`!!document.querySelector('.dialog')`)) return
    await t.click('button[data-folder]'); await t.click('.menu .mi', basename(dir))
  }
  const done = (dir) => `document.querySelector('button[data-folder]')?.ariaLabel === ${str('Folder: ' + basename(dir))} && !document.querySelector('.dialog')`, has = (words) => main.run(`[...document.querySelectorAll('.dialog button')].some((b) => b.innerText.includes(${str(words)}))`).catch(() => false)
  await step('go to a new task', fresh)
  await step('choose a normal folder while there is no Git', async () => { await choose(list[0][1], 'plain'); await sleep(4000); await look('folder-without-git') })
  if (await has('Get Git')) {
    await step('press Get Git', async () => { await t.click('.dialog button', 'Get Git'); await seen('git-page') }); sys.noBrowser()
    await step('install Git', () => sys.getGit(w))
    const goOn = async (name) => { await comeBack(); const from = Date.now(), ok = await main.until(`[...document.querySelectorAll('.dialog button')].some((b) => b.innerText.includes('Go on')) || !document.querySelector('.dialog')`, 'Savrion sees Git', 25_000).then(() => true, () => false); say(`Git: ${ok ? 'seen' : 'NOT seen'} after ${since(from)}`); await look(name); if (await has('Go on')) { await t.click('.dialog button', 'Go on'); await sleep(3000); await look('folder-after-git') } return ok }
    let good = false; await step('come back and go on', async () => { good = await goOn('git-is-here') })
    // Not a mistake of the person: what their system brings is too old for Savrion.
    if (!good && sys.newerGit) await step('get a newer Git somewhere else', async () => { await t.click('.dialog button', 'Check again').catch(() => {}); await sleep(1500); await look('git-too-old'); await sys.newerGit(w); await goOn('newer-git-is-here') })
  }
  for (const [name, dir] of list) await step(`open the folder “${basename(dir)}”`, async () => {
    await fresh(); const from = Date.now(); if (!(await main.run(done(dir)))) await choose(dir, name === 'plain' ? 'again' : name)
    const ok = await main.until(done(dir), 'the folder is chosen', 60_000).then(() => true, () => false)
    say(`${name}: ${ok ? 'chosen' : 'NOT chosen'} after ${since(from)}`); await sleep(2000); await look(`folder-${name}`)
    if (name === 'plain' || name === 'empty') say(`In the folder now: ${readdirSync(dir).join(', ') || 'nothing'}`)
  })
  await step('see the ways to add a project', async () => { await fresh(); await t.click('button[data-folder]'); await look('folder-menu-full'); await t.click('.menu .mi', 'Clone from GitHub'); await main.until(`document.querySelector('.add-p')`, 'the window'); await look('add-a-project'); await t.click('.add-p button', 'New folder'); await look('start-from-nothing'); await t.key('Escape'); await sleep(300); await t.key('Escape') })
}

const tree = (dir) => { let n = 0, b = 0; const walk = (d) => { for (const e of readdirSync(d, { withFileTypes: true })) { const f = join(d, e.name); if (e.isDirectory()) walk(f); else { n++; try { b += statSync(f).size } catch { /* gone */ } } } }; try { walk(dir) } catch { /* gone */ } return `${n} files, ${(b / 1e6).toFixed(1)} MB` }
/// The cross, opening again, and removing Savrion with the usual answers.
async function close() {
  await opened()
  await step('type something and close the window with the cross', async () => { await fresh(); await main.run(`document.querySelector('.start textarea').select()`); await main.type('Half a thought that I want to keep'); await sleep(1200); await look('before-closing'); await sys.cross(t); await sleep(3500); screen('after-the-cross'); say(`Still running: ${sys.running() || 'nothing'}`) })
  await step('open it again from the menu', async () => { const from = Date.now(); if (!sys.running().split(', ').includes('savrion')) w.gone(); use(await sys.start(main)); await box(); say(`Back after ${since(from)}`); await look('opened-again'); say(`In the box: ${await main.run(`document.querySelector('textarea')?.value`)}`) })
  await step('remove it while it is open', async () => {
    say(`Before: ${tree(sys.data)} of data, ${tree(sys.programs)} of program`); await sys.remove(w); await sleep(3000); screen('removed')
    say(`After: ${existsSync(sys.programs) ? tree(sys.programs) + ' of program left' : 'no program left'}, ${existsSync(sys.data) ? `${tree(sys.data)} of data left in ${sys.data}: ${readdirSync(sys.data).join(', ')}` : 'no data left'}. Also there: ${sys.leftovers().filter(([, f]) => f && existsSync(f)).map(([n]) => n).join(', ') || 'nothing else'}`)
  })
}

/// Other ways in which people have the agents. Settings says what Savrion sees of each.
async function places() {
  await opened(); let n = 0
  const agents = async () => (await main.run(`[...document.querySelectorAll('.agent')].map((e) => e.innerText.replace(/\\s+/g, ' ')).join('\\n')`)).split('\n').filter((l) => /^(Claude Code|Codex)/.test(l)).join(' | ')
  const again = async () => { await settings(); await t.click('button', 'Check again'); await sleep(12_000); return agents() }
  const all = sys.places(); await step('look with no agent there', async () => say(`Without agents: ${await again()}`))
  for (const [name, before, command, away] of all) await step(`have the agents through ${name}`, async () => {
    n++; say(`### ${name}`); before(); await typed(`place-${n}`, command); say(`Savrion says: ${await again()}`); await look(`place-${name}`)
    await fresh(); await sleep(1500); say(`On the start screen: ${await stand() || 'no line, so ready'}`); await look(`place-${name}-start`)
    await sys.terminal(w, `place-${n}-away`, away.typed, join(out, `place-${n}-away.log`)); away.undo(); say(`Taken away again: ${await again()}`)
  })
}

/// No internet at all, while an agent is there and one isn't. The way out is really gone, and comes back by itself.
async function offline() {
  await opened(); await step('go to a new task', fresh); sys.cut(100); const from = Date.now()
  await sleep(6000); say(`After ${since(from)} without internet the page says it’s ${await main.run('navigator.onLine') ? 'online' : 'offline'}`); await look('no-internet-start')
  await step('send a message without internet', async () => { await main.run(`document.querySelector('.start textarea').focus()`); await main.type('Make a page with a clock'); await t.key('Enter'); await sleep(5000); await look('no-internet-sent') })
  await step('press a button that opens a guide', async () => { await t.click('.fr-a button', 'Get '); await wait(() => sys.browser().length, 'the browser', 15_000); await sleep(7000); screen('no-internet-guide') }); sys.noBrowser()
  await step('check again', async () => { await comeBack(); await sleep(8000); await look('no-internet-later'); say(`After ${since(from)}: ${await stand()}; ${await main.run('navigator.onLine') ? 'online' : 'offline'}`) })
  await wait(async () => { if (sys.online) return sys.online(); try { await fetch('https://github.com', { signal: AbortSignal.timeout(4000) }); return true } catch { return false } }, 'the internet comes back', 180_000); say(`The internet was back after ${since(from)}`)
  await sleep(8000); await look('internet-is-back'); say(`Then: ${await stand()}`)
}
/// Internet that drops while an agent that is signed in works. Nobody is signed in here, so this has the pretend agent, off the
/// data of the person, and its own word for "no internet". What a real agent says then isn't tried.
async function drops() {
  const mine = main; await withWindow(() => '<!doctype html>', async (x) => {
    main = x.main; t = helpers(x); const pretend = join(x.data, 'pretend-offline'), own = async (name) => { await sleep(1200); const f = named(name, '.png'); await x.shot(f); writeFileSync(f.replace(/png$/, 'txt'), await main.run('document.body.innerText')); say(`Picture: ${basename(f)}`) }
    const off = async (on) => { if (on) writeFileSync(pretend, ''); else (await import('node:fs')).rmSync(pretend, { force: true }); await main.run((v) => { Object.defineProperty(navigator, 'onLine', { configurable: true, get: () => v }); dispatchEvent(new Event(v ? 'online' : 'offline')) }, !on) }
    await step('send while there is internet', async () => { await t.say('long'); await main.until(`document.querySelector('.title h1')`, 'the chat'); await sleep(1500); await own('pretend-works') })
    await step('lose the internet while it works', async () => { await off(true); await own('pretend-internet-drops') })
    await step('send the next one', async () => { await t.say('say and then this'); await sleep(4000); await own('pretend-next-waits') })
    await step('start another one without internet', async () => { await t.click('button.nav', 'New task'); await main.until(`document.querySelector('.start textarea')`, 'the start'); await own('pretend-start-offline'); await t.say('say hello'); await sleep(4000); await own('pretend-new-waits') })
    await step('get the internet back', async () => { await off(false); await sleep(9000); await own('pretend-internet-is-back') })
  }, { SAVRION_FAKE_SPEED: '1' }, undefined, { programs: process.env.SAVRION_PLAIN ?? sys.programs })
  main = mine; if (main) use(main)
}

const CHAPTERS = { image, install, nothing, claude, codex, folders, offline, drops, close, places }, usual = ['image', 'install', 'nothing', 'claude', 'codex', 'folders', 'close']
writeFileSync(notes, `# The first hour of somebody new, on ${sys.name}\n\n`)
try {
  say(`The computer is clean. Still found by a new terminal: ${sys.clean().join(', ') || 'nothing of git, node, npm, claude and codex'}`)
  for (const name of wanted.length ? wanted : usual) {
    if (!CHAPTERS[name]) throw new Error('No chapter ' + name)
    appendFileSync(notes, `## ${name}\n\n`); const from = Date.now(); await step(`the chapter ${name}`, CHAPTERS[name]); say(`(${name}: ${since(from)})`)
    for (const e of (await main?.wrong().catch(() => [])) ?? []) say(`Error in the page: ${e.split('\n')[0]}`)
  }
} finally {
  try { for (const f of readdirSync(sys.data)) if (/\.(log|txt)$/.test(f)) cpSync(join(sys.data, f), join(out, f)) } catch { /* it wrote nothing */ }
  sys.restore()
}
if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, readFileSync(notes, 'utf8'))
process.exit(0)
