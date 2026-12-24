// Draws every screen at every size and measures the real page. Fails with the screen, the size and the element.
// node test/sizes.mjs review   only does the screens with that word (several with |), and ... review 200% only with that text too (=dark only the one with exactly that name). --shots <folder> also saves pictures.
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const all = [[480, 400], [800, 600], [1024, 768], [1280, 720], [1366, 768], [1536, 960], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160], [1080, 1920]]
const few = [[480, 400], [1366, 768], [1536, 960]]
const ways = [
  { name: 'dark', sizes: all, scheme: 'dark' }, { name: 'light', sizes: all, scheme: 'light' },
  ...[1.25, 1.5, 2, 3].map((dpr) => ({ name: `scaling ${dpr * 100}%`, sizes: few, dpr })),
  { name: 'text 200%', sizes: all, text: true }, { name: 'longer words', sizes: all, words: true, scheme: 'light' }, { name: 'long names', sizes: all, long: true },
  { name: 'high contrast', sizes: all, forced: true }, { name: 'text 200%, long names', sizes: all, text: true, long: true },
  // The sidebar on the right: everything that leans on a side leans the other way.
  { name: 'sidebar right', sizes: all, scheme: 'dark', right: true }, { name: 'sidebar right, light', sizes: all, scheme: 'light', right: true }, { name: 'sidebar right, text 200%', sizes: all, text: true, right: true },
]
const click = (s, n = 0) => `[...document.querySelectorAll(${JSON.stringify(s)})].at(${n}).click()`
const press = (key) => `(document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent('keydown', { key: '${key}', ctrlKey: true, bubbles: true, cancelable: true }))`
/// A chat next to the open one, through its menu. Too narrow for two: then the line in the menu is off, and one stays.
const besides = (t) => `(() => { const b = [...document.querySelectorAll('.nav.task')].find((x) => x.title.startsWith(${JSON.stringify(t)})); b.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 120, clientY: 200 })); setTimeout(() => [...document.querySelectorAll('.menu .mi')].find((x) => x.innerText.startsWith('Open beside'))?.click(), 150) })()`
const task = (t) => `(() => { const b = [...document.querySelectorAll('.nav.task')].find((x) => x.title.startsWith(${JSON.stringify(t)})); b.click() })()`
const open = (n) => click('.side > .nav', n), needs = (t) => `[...document.querySelectorAll('.ov-line')].find((x) => x.textContent.includes(${JSON.stringify(t)}))?.click()`
/// With large text the sidebar of the settings is folded away.
const inSide = (s) => `(() => { if (!document.querySelector('.side-l')) document.querySelector('.show-side').click(); setTimeout(() => ${s}, 120) })()`
// The Storage and memory screen and the rescued files finish loading separately.
const inHeld = { until: `document.querySelector('.helds .helds-p')`, then: `document.querySelector('.helds').scrollIntoView()` }
const page = (n) => inSide(`document.querySelectorAll('.side-l .nav')[${n}].click()`), pageOf = (t) => inSide(`[...document.querySelectorAll('.side-l .nav')].find((x) => x.innerText.trim().startsWith(${JSON.stringify(t)})).click()`), find = inSide(`document.querySelector('.side .set-find input').focus()`)
/// A task that is ready opens in Review. From there to the chat, and then to a part of the panel.
const inTab = (t) => [300, click('.review .bar .b'), 500, click(`[data-tab=${t}]`), 500, { each: "if (innerWidth < 1100 && !document.querySelector('.panel .tabs')) document.querySelector('[aria-label*=\"the changes, Ctrl\"]')?.click()" }]
// A list can appear before the requested row. Wait for the actual control and for the result of its action.
const ready = (s) => ({ until: `document.querySelector(${JSON.stringify(s)})` })
const pick = (s, t) => {
  const button = `[...document.querySelectorAll(${JSON.stringify(s)})].find((b) => b.innerText.trim().startsWith(${JSON.stringify(t)}))`
  return { until: button, then: `${button}.click()` }
}
const mic = '.box-r .mic .b'
const subs = click('.subs-l .line'), sub = (t) => pick('.sa-h', t)
const commit = [task('Charge an order'), pick('.done-l .b', 'Commit'), ready('.commit textarea')]
// The long migration command must ask every time. Check that, then open the menu for an eligible edit in the same project.
const allow = '.acts [aria-label="Allow from now on"]'
const allowFromNow = [task('Try the mig'), { longOnly: true, until: "document.querySelector('.card')?.innerText.includes('This one asks every time')",
  then: `if (document.querySelector('${allow}')) throw Error('A long command must ask every time'); ${task('Change the rules')}` },
  click(allow + ':not([aria-disabled=true])'), ready('.from-now .mi')]
// With long names every file is called something else. Then the first one will do.
const row = (t) => `([...document.querySelectorAll('.tr')].find((x) => x.innerText.trim().startsWith(${JSON.stringify(t)})) ?? document.querySelector('.tr:not(.dir)')).click()`
const inTide = [click('[aria-label^=Folder]'), 200, "[...document.querySelectorAll('.menu .mi')].find((b) => b.innerText.startsWith('tidepool')).click()", 100]
const addMenu = [click('[aria-label^=Folder]'), 200, "[...document.querySelectorAll('.mi')].at(-1).click()", 300], addFolder = [...addMenu, click('.add-p .b.pri'), 300]
const cloneIt = [ready('.first-g input'), "document.querySelector('.first-g input').focus()", { text: 'tide/app' }, 100, click('.first-g .b'), ready('.more-g .acts')]
const focusBox = "document.querySelector('.box textarea').focus()", savedPrompts = "localStorage.setItem('prompts', JSON.stringify([{ id: '1', name: 'Review my text', text: 'Read this as a new reader would.\\nSay what is unclear.' }, { id: '2', name: 'Donaudampfschifffahrtsgesellschaftskapitaensmuetzenabzeichen and more', text: 'Write the tests first.' }]))"
const glass = "(() => { const i = document.querySelector('.glass-r input'); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, '60'); i.dispatchEvent(new Event('input', { bubbles: true })) })()"
const begin = ["document.querySelector('.box textarea').focus()", { text: 'Build a page for orders' }, "document.querySelector('.box textarea').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))"]
// How much the agent may decide is the last row of the model menu, and opens as a page of its own.
const settingMenu = [click('.box [data-shot=pick]'), 200, click('.mode-r')]
const inCard = (t) => `[...document.querySelectorAll('.card .acts .b, .halt-a .b')].find((b) => b.innerText.startsWith(${JSON.stringify(t)})).click()`
const toMe = [task('Fix double'), 300, click('.review .bar .b'), 500, click('.me [aria-label^="Go back to this message"]')]
const atLimit = [task('Fix double'), 300, click('.review .bar .b'), 500, "window.failed('Fix double', { kind: 'plan_limit', text: 'Your Claude plan is used up', detail: null })", 500]
const earlier = [ready('.r-line .info .info-b'), `(() => { const e = document.querySelector('.r-line .info .info-b').closest('.info'), r = e.getBoundingClientRect(); e.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.x + 12, clientY: r.y + 8 })) })()`,
  // The longer-words mode extends each word, including “Earlier”.
  pick('.menu .mi', 'Earlier'), ready('.go-k li')]
const ghRow = (t) => `[...document.querySelectorAll('.ov-line')].find((x) => x.textContent.includes(${JSON.stringify(t)}))?.click()`
/// The same as the button in Review, which isn't there in a very small window.
const toGitHub = "(() => { const b = [...document.querySelectorAll('.review .bar .b')].find((x) => /^(Pull|Push)/.test(x.innerText)); if (b) b.click(); else { document.querySelector('.title-r .drop .b').click(); setTimeout(() => [...document.querySelectorAll('.mi')].find((x) => /pull|push/i.test(x.innerText)).click(), 150) } })()"
const rich = `window.answered('Upgrade to Vite 8', ${JSON.stringify(String.raw`It costs $5 and $10. With $x = \frac{-b \pm \sqrt{b^2-4ac}}{2a}$.

$$\int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2} + a_1 + a_2 + a_3 + a_4 + a_5 + a_6 + a_7 + a_8 + a_9 + a_{10} + a_{11} + a_{12}$$

| Plan | What it has in it | Price |
|:--|--|--:|
| Small<br>team | a-very-long-name-that-does-not-break-anywhere-at-all | $1,200 |

See 'src\cart.js'.`.replace(/'/g, '\x60'))})`
// Screen: query, then what to do. `each` is done again at every size, for what only exists in small windows.
const screens = {
  // Chats from other programs, and Later.
  'first start, chats found': ['empty&old', 600], 'first start, choose chats': ['empty&old', 600, click('.hello .b', 1), 300], 'first start, looking for chats': ['empty&old&oldslow&still', 700], 'settings, bring chats over': ['full&old', press(','), 400, pageOf('General'), 300, click('[data-into=old]'), 500], 'settings, no chats to bring': ['full&oldbad', press(','), 400, pageOf('General'), 300, click('[data-into=old]'), 500],
  ...Object.fromEntries([['/^Open\\w* in/', 'open in'], ['/^Copy\\w* or/', 'copy or save']].map(([t, n]) => [`a menu, ${n}`, ['full&still', inSide(`(() => { const t = document.querySelectorAll('.nav.task')[2]; t.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 120, clientY: 200 })) })()`), 400, `[...document.querySelectorAll('.menu .mi')].find((x) => ${t}.test(x.innerText.trim())).click()`, 300]])),
  'a menu with pin and put away': ['full&later', inSide("(() => { const t = document.querySelectorAll('.nav.task')[2]; t?.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 120, clientY: 200 })) })()"), 400], 'put away until': ['full&later', inSide("(() => { const t = document.querySelectorAll('.nav.task')[2]; t?.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 120, clientY: 200 })) })()"), 400, "[...document.querySelectorAll('.mi')].find((x) => x.innerText.startsWith('Put away'))?.click()", 400], 'put away until a day': ['full&later', inSide("(() => { const t = document.querySelectorAll('.nav.task')[2]; t?.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 120, clientY: 200 })) })()"), 400, "[...document.querySelectorAll('.mi')].find((x) => x.innerText.startsWith('Put away'))?.click()", 400, "[...document.querySelectorAll('.later-w')].find((x) => x.innerText.startsWith('Until a day'))?.click()", 300],
  'Later': ['full&later', inSide("[...document.querySelectorAll('.side-l .nav')].find((x) => x.innerText.trim().startsWith('Later'))?.click()"), 500], 'a chat in the archive': ['full&later', inSide("[...document.querySelectorAll('.side-l .nav')].find((x) => x.innerText.trim().startsWith('Later'))?.click()"), 500, "[...document.querySelectorAll('.later-n')].at(-1).click()", 500], 'search in chats': ['full&later', press('k'), 300, { text: 'time' }, 500],
  // Going back to a message, earlier versions, another agent, and a pause at a limit.
  'go back to a message': ['full&backodd&still', ...toMe, 500], 'you went back': ['full&still', ...toMe, 500, click('.goback .acts .pri'), 700], 'earlier versions of a chat': ['full&still', ...toMe, click('.goback .acts .pri:not([aria-disabled=true])'), ...earlier],
  'hand over to another agent': ['full&still', ...atLimit, inCard('Hand'), 700], 'a limit, it goes on by itself': ['full&still', ...atLimit, inCard('Go on when'), 500],
  // What this computer lacks.
  'new task without Git': ['full&nogit'], 'first start without Git and an agent': ['empty&nogit&slowagent'], 'a project without Git': ['full&nogit', ...addFolder], 'trust a folder': ['full&untrusted', ...addFolder], 'work that waits': ['full&slowgit'], 'clone that isn’t whole': ['full&lacks&nolfs&speed=8', ...addMenu, ...cloneIt],
  'first start': ['empty'], 'first start without an agent': ['empty&noagent'], 'first start, signed out': ['empty&signedout'],
  'first start, clone refused': ['empty', click('[data-folder]'), ready('.menu.projects .mi'), click('.menu.projects .mi', -1), 300, click('.first-g .b')], 'first start, cloning': ['empty&still', click('[data-folder]'), ready('.menu.projects .mi'), click('.menu.projects .mi', -1), ready('.first-g input'), "(() => { const i = document.querySelector('.first-g input'); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, 'https://github.com/a-very-long-owner-name/and-an-even-longer-repository-name.git'); i.dispatchEvent(new Event('input', { bubbles: true })) })()", click('.first-g .b'), 400],
  'first start, from nothing': ['empty', click('[data-folder]'), ready('.menu.projects .mi'), click('.menu.projects .mi', -1), 300, click('.first-r .b', -1)], 'first start, from nothing refused': ['empty', click('[data-folder]'), ready('.menu.projects .mi'), click('.menu.projects .mi', -1), 300, click('.first-r .b', -1), click('.first-a .b', -1)],
  'add a project': ['full', click('[aria-label^=Folder]'), 200, "[...document.querySelectorAll('.mi')].at(-1).click()"], 'add a project, from nothing': ['full', click('[aria-label^=Folder]'), 200, "[...document.querySelectorAll('.mi')].at(-1).click()", click('.add-p .first-r .b', -1)],
  'a move that waits, in its chat': ['full&forecast', open(2), 400, "[...document.querySelectorAll('.ov-hold .b')].find((x) => x.innerText.startsWith('Move at'))?.click()", 500, "[...document.querySelectorAll('.ov-n')].find((x) => x.textContent.includes('Rewrite')).click()"],
  'plan without its own parts': ['full&bareplan', task('Pause a sub')], 'overview, wait until': ['full', open(2), 200, click('.ov-hold .drop .b')], 'waiting messages, held': ['full', open(2), 200, click('.ov-hold .b', 1), 400, "[...document.querySelectorAll('.ov-n')].find((x) => x.textContent.includes('Rewrite')).click()"],
  'new task': ['full'], 'new task in a folder': ['full&copies'], 'new task, where it works': ['full&copies', click('.where .pick')],
  // Work in your own folder, and chats without one.
  'done in your folder': ['full&folder', task('Charge an order')], 'done, a copy that isn’t there': ['full&folder&own', task('Make the pages'), 300, click('.info button'), 300], 'done, what can be yours': ['full&folder&own', task('Make the pages'), 300, "[...document.querySelectorAll('.done-l .b')].find((b) => b.innerText.startsWith('Undo')).click()", 600], 'keeping a copy': ['full&folder&own', task('Sort the pictures'), 300], 'done, what Undo leaves': ['full&folder', task('Charge an order'), 300, click('.done-l .b'), 600], 'done, commit': ['full&folder', ...commit], 'new task, sign in first': ['empty&signedout&still', "document.querySelector('.box textarea').focus()", 100, "(() => { const i = document.querySelector('.box textarea'); Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(i, 'make me a page'); i.dispatchEvent(new Event('input', { bubbles: true })) })()", 200, "document.querySelector('.box .b.go, .box button[aria-label^=Send]').click()", 700], 'done, commit without a name': ['full&folder&noname', ...commit, click('.commit .acts .b.pri:last-child:not([aria-disabled=true])'), ready('.com-w')],
  'chat without a folder': ['full&folder', task('Autumn')], 'chat without a folder, give it one': ['full&folder', task('Autumn'), 300, click('.title .place .b'), 300], 'project menu': ['full', click('[aria-label^=Folder]')], 'setting menu': ['full', ...settingMenu], 'setting menu, automatic': ['full', ...settingMenu, 200, click('.mode', 1), 200, ...settingMenu],
  'model menu': ['full', task('Fix broken'), click('[aria-label^=Model]')],
  // Work that doesn't fit together anymore.
  'clash with main': ['full&clash&manyfiles', task('Fix double'), 900, click('.card .acts .b', -1)], 'clash with main, say how': ['full&clash', task('Fix double'), 900, click('.card .acts .b', 1)], 'clash with main, left': ['full&clash&left', task('Fix double'), 600], 'clash with main, solved': ['full&clash&solved', task('Fix double'), 600], 'clash on a pull request, solved': ['full&clash&solved&onpull', task('Fix double'), 600],
  // What goes on after the turn.
  'a website that goes on': ['full&runs', task('Fix double'), 600, click('.review .bar .b'), 300], 'a website that isn’t running': ['full&runs&why', task('Fix double'), 600, click('.review .bar .b'), 300], 'a website, only its address': ['full&runs&named', task('Fix double'), 600, click('.review .bar .b'), 300], 'four programs that go on': ['full&runs&several', task('Fix double'), 600, click('.review .bar .b'), 600, click('.runs .line'), 200], 'review, with a website': ['full&runs', task('Fix double'), 600], 'settings, resources with a website': ['full&runs&several', click('.side-b .nav', -1), pageOf('Storage'), 700],
  // The browser tab, with a pretend page above everything.
  'browser': ['full&site', task('Fix double'), 600, ...inTab('web'), 300], 'browser, its menu': ['full&site', task('Fix double'), 600, ...inTab('web'), 300, click('.web-h .drop .b', -1), 300], 'browser, it asks': ['full&site&asks&saves&leaves', task('Fix double'), 600, ...inTab('web'), 500],
  'browser, not running': ['full&site&down&why', task('Fix double'), 600, ...inTab('web'), 300], 'browser, a note': ['full&site', task('Fix double'), 600, ...inTab('web'), 300, click('.web-h > .b', -1), 500, "(() => { const e = document.querySelector('.web-p'), r = e.getBoundingClientRect(); e.setPointerCapture = () => {}; for (const t of ['pointerdown', 'pointerup']) e.dispatchEvent(new PointerEvent(t, { bubbles: true, button: 0, pointerId: 1, clientX: r.x + 60, clientY: r.y + 30 })) })()", 300],
  'the agent used the page': ['full&agentpage', task('Look at the cart'), 600], 'the agent used the page, details': ['full&agentpage', task('Look at the cart'), 600, click('.acts .b', -1), 300],
  'the agent read your terminal': ['full&agentterm', task('Look why the'), 600], 'the agent read your terminal, details': ['full&agentterm', task('Look why the'), 600, click('.acts .b', -1), 300],
  'two tasks clash': ['full&pair', open(2), 600], 'two tasks clash, answered': ['full&pair&picked', open(2), 600], 'new work clashes in your folder': ['full&newclash', inSide(`document.querySelector('.side-l h2 [aria-label^="More for"]').click()`), 300, "document.querySelectorAll('.menu .mi')[3].click()", 400],
  'question': ['full', task('Keys for old')], 'question, second part': ['full', task('Keys for old'), 700, click('.answer')], 'question with two answers': ['full', task('Show canc')], 'question with two answers, details': ['full', task('Show canc'), click('.acts .b', -1)], 'plan with details': ['full', task('Pause a sub'), click('.acts .b', -1)],
  'question, nobody there': ['full&away', task('Clean up the exp'), 700], 'permission, allow from now on': ['full', ...allowFromNow], 'settings, permissions': ['full', click('.side-b .nav', -1), pageOf('Permissions'), 400], 'settings, no permissions yet': ['full&norules', click('.side-b .nav', -1), pageOf('Permissions'), 400],
  'permission': ['full', task('Try the mig')], 'permission with details': ['full', task('Change the rules'), click('.acts .b', -1)], 'permission with a long command': ['odd', task('Try the mig')], 'plan': ['full', task('Pause a sub')],
  'chat, what Claude says it does': ['full&notes', task('Upgrade to Vite')], 'form of a tool': ['full&form', task('Report the broken')], 'form of a tool, a page': ['full&form&page', task('Report the broken')],
  'permission, several files': ['full&edits', task('Make a small')], 'permission, several files, one outside': ['full&edits&far', task('Make a small')], 'permission, several files, details': ['full&edits&far', task('Make a small'), click('.card .acts .b', -1)], 'steps in plain words': ['full&edits', task('Make a small'), 200, click('.sum[aria-expanded=false]')],
  'permission, edit outside': ['odd', task('Change the rules')], 'signed out': ['full&signedout'],
  // When something breaks, and what stands in an answer.
  'formulas and a table': ['full', task('Upgrade'), 200, rich, 500], 'copy a table': ['full', task('Upgrade'), 200, rich, 500, click('.table-c', -1)],
  'broken, the sidebar': ['full', "window.breaks = 'side'; window.dispatchEvent(new Event('resize'))"], 'broken, the screen': ['full', "window.breaks = 'screen'", click('.nav.task')], 'broken, settings': ['full', "window.breaks = 'settings'", click('.side-b .nav', -1)],
  'signing in': ['empty&signedout', 900, click('.fr-a .b.pri'), 200], 'model menu, signed out': ['full&signedout', click('[aria-label^=Model]')],
  'a new version': ['full&newversion', 300], 'a new version, what is new': ['full&newversion', 300, click('.nav.upd'), 300], 'a new version waits': ['full&newversion&busywork', 300, click('.nav.upd'), 200, click('.upd-d .b.pri'), 300], 'a new version that ends something': ['full&newversion&serves', 300, click('.nav.upd'), 300, click('.upd-d .b.pri'), 300], 'settings, updates': ['full&noinstall', click('.side-b .nav', -1), pageOf('General'), 400],
  'send feedback': ['full&repo', `[...document.querySelectorAll(".side .nav, .side button")].find((b) => b.innerText.startsWith("Settings")).click()`, 400, `document.querySelectorAll(".feed-l")[0].click()`, 300, `document.querySelectorAll(".feed-k label")[1].click()`, 200],
  'files in the box': ['full', task('Where do'), `dropFiles(['Offer for the garden of the neighbours, third version.docx', 'Budget.xlsx', 'Locked terms.pdf', 'Old letter.doc', 'IMG_2041.HEIC', 'Long list.xlsx'].map((n) => 'C:\\\\Users\\\\sam\\\\' + n))`, 300],
  'pasted picture and text': ['full', task('Where do'), `(() => { const d = new DataTransfer(); d.items.add(new File([Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAoAAAAKCAYAAACNMs+9AAAAFUlEQVR42mNk+M9Qz0AEYBxVSF+FAAhKDveksOjmAAAAAElFTkSuQmCC'), (c) => c.charCodeAt(0))], 'a-rather-long-screenshot-name-of-the-login-page.png', { type: 'image/png' })); d.setData('text/plain', 'line\\n'.repeat(50)); document.querySelector('.box textarea').dispatchEvent(new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true })) })()`, 300], 'picture open': ['full', task('Where do'), `(() => { const d = new DataTransfer(); d.items.add(new File([Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAoAAAAKCAYAAACNMs+9AAAAFUlEQVR42mNk+M9Qz0AEYBxVSF+FAAhKDveksOjmAAAAAElFTkSuQmCC'), (c) => c.charCodeAt(0))], 'a-rather-long-screenshot-name-of-the-login-page.png', { type: 'image/png' })); d.setData('text/plain', 'line\\n'.repeat(50)); document.querySelector('.box textarea').dispatchEvent(new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true })) })()`, 300, click('.box .chip-m')],
  'pictures in a chat': ['full&pictures', task('A picture for')], 'picture viewer': ['full&pictures', task('A picture for'), "document.querySelector('[data-chat]').scrollTop = 0", 300, click('.pic-t', -1)],
  'chat, still loading': ['full', "window.holdChats = true", task('Where do'), ready('.ghosts'), 500],
  'waiting messages': ['full', task('Upgrade')], 'waiting message, editing': ['full', task('Upgrade'), click('.q [aria-label=Edit]')], 'answer, undo': ['full', task('Show canc'), 700, click('.card .answer, .card .acts .b')],
  'working': ['full', task('Upgrade')], 'working, with text': ['full', task('Upgrade'), 'type'], 'stopped': ['full', task('Rewrite')], 'stopped, undo': ['full', task('Rewrite'), pick('.halt-a .b', 'Undo')], 'failed': ['full', task('Fix broken'), pick('.halt-a .b', 'Details')], 'answered': ['full', task('Where do')],
  'ready': ['full', task('Fix double'), click('.bar .b')], 'ready, steps open': ['full', task('Fix double'), click('.bar .b'), click('.sum', -1), click('.work-in button.line[aria-expanded]', -1)], 'changes open': ['full', task('Keys for old'), click('.file-h')],
  'review': ['full', task('Fix double')], 'review with a comment': ['full', task('Fix double'), click('.num', 3), 'type'], 'merging': ['full', task('Fix double'), click('.review-l header .b'), click('.review .bar .b', -1)],
  'merged': ['full', task('Faster')], 'merging, from the chat': ['full', task('Fix double'), click('.bar .b'), 600, click('.b.to-main')],
  'merged, in the chat': ['full', task('Fix double'), click('.bar .b'), 600, click('.b.to-main'), 300, click('.macts .b', -1), 1200],
  'task menu': ['full', task('Fix double'), click('.title-r .drop .b')], 'rename': ['full', task('Fix double'), click('.title-r .drop .b'), click('.mi')], 'delete': ['full', task('Fix double'), click('.title-r .drop .b'), click('.mi', -1)],
  'settings, look': ['full', click('.side-b .nav', -1)], 'settings, own colour': ['full', click('.side-b .nav', -1), click('.orb', -1)], 'settings, text and layout': ['full', click('.side-b .nav', -1), click('[role=tab]', -1)], 'settings, font menu': ['full', click('.side-b .nav', -1), click('[role=tab]', -1), click('[aria-label^="Font of the chat"]')],
  // More than one account, limits that you set, and what a project brings.
  'settings, accounts': ['full&accounts', click('.side-b .nav', -1), pageOf('Agents'), 500, click('[data-account=acc-work] .drop .b'), 150, click('.menu .mi', 1), 200], 'settings, add an account': ['full&accounts', click('.side-b .nav', -1), pageOf('Agents'), 500, click('.acc > .b', 0), 150, click('.acc-c input', 1), 100],
  'settings, limits': ['full&accounts&caps', click('.side-b .nav', -1), pageOf('Usage'), 500, "document.querySelector('[aria-label=\"Your limits\"]').scrollIntoView()"], 'settings, change a limit': ['full&caps', click('.side-b .nav', -1), pageOf('Usage'), 500, click('[data-cap=cap2] .cap-x .b'), 200, "document.querySelector('.cap-f').scrollIntoView()"],
  'model menu, accounts': ['full&accounts', click('[aria-label^=Model]')], 'go on with another account': ['full&accounts', task('Where do'), 300, click('[aria-label^=Model]'), 200, click('.acc-o[aria-checked=false]'), 600], 'a limit of yours': ['full&capped', task('Fix double'), 500],
  'what a project brings, asked': ['full&brings', ...inTide, 400], 'what a project brings': ['full&brings', ...inTide, 400, click('.bro-a .b'), 400],
  // OpenCode, and agents you add yourself.
  'plugins': ['full&plugbad', click('.side-plugins'), 900], 'plugins, keys': ['full&connected&noprice', click('.side-plugins'), 900], 'plugins, a key in trouble': ['full&connecttrouble', click('.side-plugins'), 900], 'plugins, an app with a key': ['full&connected&noprice', click('.side-plugins'), 900, click('[data-service=openrouter] .pl-open'), 300], 'plugins, add a key': ['full', click('.side-plugins'), 900, click('.sv > .b'), ready('.cn-k input'), 200], 'plugins, one of them': ['full&plugbad', click('.side-plugins'), 900, ready('[data-key="plugin:frontend-design"] .pl-open'), click('[data-key="plugin:frontend-design"] .pl-open'), 300], 'plugins, many': ['full&manyplugs', click('.side-plugins'), 900],
  'plugins, add from a link': ['full&plugnames', click('.side-plugins'), 900, click('.pl-addb'), ready('#pl-text'), { text: 'npx -y @upstash/context7@latest' }, "document.querySelector('.pl-add .b.pri').click()", 250, "[...document.querySelectorAll('.pl-l [role=radio]')].at(-1).click()", 150], 'plugins, none': ['full&noplugs', click('.side-plugins'), 900],
  'settings, more agents': ['full&opencode&ownagent&ownbad', click('.side-b .nav', -1), pageOf('Agents'), 400], 'settings, no OpenCode': ['full&noopencode', click('.side-b .nav', -1), pageOf('Agents'), 400],
  'settings, add an agent': ['full', click('.side-b .nav', -1), pageOf('Agents'), click('.agent-choice .b'), ready('form.agent-add input'), 200], 'model menu, more agents': ['full&opencode&ownagent&ownbad', click('[aria-label^=Model]')],
  'settings, shortcuts': ['full', click('.side-b .nav', -1), pageOf('Shortcuts'), 250], 'settings, new keys': ['full', click('.side-b .nav', -1), pageOf('Shortcuts'), 250, click('button.sc', 3)], 'settings, agents': ['full', click('.side-b .nav', -1), pageOf('Agents'), 250], 'settings, an agent not ready': ['full&signedout', click('.side-b .nav', -1), pageOf('Agents'), 250],
  'update an agent': ['full&oldagent', click('.side-b .nav', -1), pageOf('Agents'), 300, click('.agent-more .b', -1), 300],
  'new task, a key beside the plan': ['full&key'], 'new task, only a key': ['full&keyonly'], 'new task, an old agent': ['full&oldagent'], 'settings, agents with a key': ['full&key&oldagent', click('.side-b .nav', -1), pageOf('Agents'), 300],
  'shortcuts': ['full', "document.body.dispatchEvent(new KeyboardEvent('keydown', { key: '/', ctrlKey: true, bubbles: true }))"],
  'settings, search': ['full', click('.side-b .nav', -1), find, 250, { text: 'window' }], 'settings, search without a result': ['full', click('.side-b .nav', -1), find, 250, { text: 'Donaudampfschifffahrtsgesellschaft and more words than fit' }],
  'review, checks open': ['full', task('Fix double'), 300, click('.checks > .nav')], 'question with pictures': ['full&answerpics', task('Show canc')], 'question with text previews': ['full&answerpreview', task('Show canc')],
  'settings, black': ['full', click('.side-b .nav', -1), click('.skin', 3)], 'settings, paper': ['full', click('.side-b .nav', -1), click('.skin', 7)], 'settings, glass': ['full', click('.side-b .nav', -1), glass, 500], 'settings, background menu': ['full', click('.side-b .nav', -1), glass, 300, click('.pics .drop .b', -1)], 'overview on glass': ['full', click('.side-b .nav', -1), glass, 300, click('.side > .nav'), 300, open(2), 300],
  'settings, how each model did': ['full&judged', click('.side-b .nav', -1), pageOf('Agents'), 300, click('[data-into=models]'), 400], 'settings, model and effort': ['full', click('.side-b .nav', -1), pageOf('Agents'), 400, click('[aria-label^="Model for new tasks"]'), 200], 'settings, other computers': ['full&computers', click('.side-b .nav', -1), pageOf('Agents'), 300, click('[data-into=computers]'), 400], 'settings, help and support': ['full', click('.side-b .nav', -1), pageOf('General'), 300, click('[data-into=support]'), 400], 'settings, rules': ['full', click('.side-b .nav', -1), pageOf('Rules'), 400], 'settings, change a rule': ['full', click('.side-b .nav', -1), pageOf('Rules'), 400, click('.rule [aria-label^=More]'), 150, click('.mi')], 'settings, no rules': ['full&unused', click('.side-b .nav', -1), pageOf('Rules'), 400],
  'settings, general': ['full', click('.side-b .nav', -1), pageOf('General'), 300], 'automation, starts with Windows?': ['full&autos&noboot', open(3), 200, click('[data-auto=au5] .tog'), 300],
  'settings, usage': ['full', click('.side-b .nav', -1), pageOf('Usage'), 400], 'settings, usage that runs out': ['full&forecast', click('.side-b .nav', -1), pageOf('Usage'), 400], 'settings, resources': ['full', click('.side-b .nav', -1), pageOf('Storage'), 400], 'settings, resources almost full': ['full&busy', click('.side-b .nav', -1), pageOf('Storage'), 400], 'settings, kept after a delete': ['full&taken', click('.side-b .nav', -1), pageOf('Storage'), inHeld, click('.held-b .b'), 300], 'settings, 500 kept things on a full disk': ['full&helds&busy', click('.side-b .nav', -1), pageOf('Storage'), inHeld, click('.helds .more-b'), { until: `document.querySelectorAll('.helds .held').length === 500` }], 'settings, long names of kept things': ['full&helds&long&taken', click('.side-b .nav', -1), pageOf('Storage'), inHeld, click('.held-b .b'), 300], 'settings, delete for good?': ['full&long', click('.side-b .nav', -1), pageOf('Storage'), inHeld, click('.held-b .b', 1), 300], 'settings, nothing kept': ['full&unused', click('.side-b .nav', -1), pageOf('Storage'), inHeld], 'settings, privacy': ['full', click('.side-b .nav', -1), pageOf('Privacy'), 400],
  'settings, a project': ['full&ownchecks', click('.side-b .nav', -1), pageOf('tidepool'), 400], 'settings, rules of a project': ['full', click('.side-b .nav', -1), pageOf('tidepool'), 400, click('.ln .end-b'), 300], 'settings, search in every page': ['full', click('.side-b .nav', -1), find, 250, { text: 'tas' }, 300],
  'settings, high contrast, round corners': ['full', click('.side-b .nav', -1), click('[role=tab]', -1), click('[aria-label=Contrast] [role=radio]', 2), click('[aria-label=Corners] [role=radio]', 2)],
  'review on paper': ['full', click('.side-b .nav', -1), click('.skin', 7), click('.side > .nav'), task('Fix double')], 'review on black, high contrast': ['full', click('.side-b .nav', -1), click('.skin', 3), click('[role=tab]', -1), click('[aria-label=Contrast] [role=radio]', 2), click('.side > .nav'), task('Fix double')],
  'review, a check failed': ['full&failcheck', task('Fix double')],
  // What gets a new copy ready: the question, the steps, one that failed, and the list of the project.
  'getting ready, the question': ['full&copies&getready', ...begin, 1500], 'getting ready, a script changed': ['full&copies&newscript', ...begin, 1500], 'getting ready, code of someone else': ['full&copies&theirs', ...begin, 1500],
  'getting ready, steps': ['full&copies&slowready', ...begin, 2500], 'getting ready, failed': ['full&copies&badready&speed=4', ...begin, 4500], 'getting ready, the list': ['full&copies&getready', ...begin, pick('.card .acts .b', 'Change'), ready('.setup-c input')],
  'getting ready, the list after a change': ['full&copies&newscript', ...begin, pick('.card .acts .b', 'Change'), ready('.setup-c input')],
  // The user's own checks: the first time, the list in its window, running, and how they went in the chat.
  'review, set up checks': ['full', task('Fix double'), 300, click('.own-first .b'), 300], 'review, your checks': ['full&ownchecks', task('Fix double'), 300, click('.checks > .nav')],
  'review, your checks running': ['full&slowchecks', task('Fix double'), 300, "[...document.querySelectorAll('.review .bar .b')].find((b) => b.innerText === 'Run checks')?.click()", 600],
  'chat, your checks': ['full&ownchecks', task('Fix double'), 300, "[...document.querySelectorAll('.review .bar .b')].find((b) => b.innerText === 'Run checks')?.click()", 3600, "[...document.querySelectorAll('.review .bar .b')].find((b) => b.innerText === 'Chat')?.click()", 400], 'clock in the title bar': ['full', click('.side-b .nav', -1), click('[role=tab]', -1), click('[aria-label="Clock in the title bar"] [role=radio]', 1)],
  'overview': ['full', open(2)], 'overview, a question': ['full', open(2), 200, click('.ov-line', 1)], 'overview, a long command': ['odd', open(2), 200, needs('Try the mig')], 'overview, something ready': ['full', open(2), 200, needs('Fix double')],
  'overview, own answer': ['full', open(2), 200, needs('Keys for old'), 100, click('.ov-acts .b.gho')], 'overview, filter': ['full', open(2), click('.ov-filter .b')], 'overview, one project': ['full', open(2), click('.ov-filter .b'), click('.mi', 2)], 'overview, menu': ['full', open(2), 200, click('.ov-dots')], 'overview, merged': ['full', open(2), click('.ov-fold')], 'overview, calm': ['full&calm', open(2)], 'overview, calm, merged': ['full&calm', open(2), click('.ov-fold')],
  // Speaking a message. The bars need a real press, so speak.mjs measures those.
  'speaking, the first time': ['full', task('Upgrade'), ready(mic), click(mic), ready('.dct-c')], 'speaking, a new task': ['full', ready(mic), click(mic), ready('.dct-c')],
  'speaking, downloading': ['full&dct=slow', task('Upgrade'), ready(mic), click(mic), ready('.dct-c [data-first]'), click('.dct-c [data-first]'), ready('.dct-g')],
  'speaking, no permission': ['full&speech&dct=denied', task('Upgrade'), ready(mic), click(mic), ready('.dct-c [data-first]'), click('.dct-c [data-first]'), ready('.dct-bad')],
  // What opens from the message box.
  'box, files of a chat': ['full&folder', task('Autumn'), focusBox, { text: '@' }, 300], 'box, no folder': ['full', focusBox, { text: '@' }, 300],
  'box, files': ['full', task('Upgrade'), focusBox, { text: 'Look at @c' }, 300], 'box, files of a new task': ['full', ...inTide, focusBox, { text: '@' }, 300], 'box, no file found': ['full', ...inTide, focusBox, { text: '@zzzDonaudampfschifffahrtsgesellschaft' }, 300],
  'box, the plus': ['full&copies', task('Upgrade'), click('[data-plus]'), 300], 'box, prompts and skills': ['full&copies', savedPrompts, task('Upgrade'), click('[data-plus]'), 300, click('.pmt-i', -1), 300], 'box, everything': ['full', task('Upgrade'), focusBox, { text: '/' }, 300], 'box, commands of a new task': ['full', ...inTide, focusBox, { text: '/' }, 300], 'box, one command': ['full', task('Upgrade'), focusBox, { text: '/re' }, 300],
  'box, issues': ['full', task('Upgrade'), focusBox, { text: 'Does this also solve #3' }, 600],
  'box, send later': ['full', task('Upgrade'), focusBox, { text: '/later' }, 200, click('.pmt-i'), 200], 'box, waits': ['full', task('Upgrade'), focusBox, { text: '/later' }, 200, click('.pmt-i'), 200, click('.pmt-hold .mi'), 200],
  'box, memory': ['full', task('Upgrade'), focusBox, { text: '/memory' }, 200, click('.pmt-i'), 200, ready('.pmt-mem')], 'box, your prompts': ['full', savedPrompts, focusBox, { text: '/your' }, 200, click('.pmt-i'), 200], 'box, no prompts': ['full', focusBox, { text: '/your' }, 200, click('.pmt-i'), 200],
  'pull requests': ['full', open(2), click('.views button', 1), 400], 'pull requests, merged': ['full', open(2), click('.views button', 1), 400, click('.ov-fold'), 200], 'pull requests, offline': ['full&ghoffline', open(2), click('.views button', 1), 400], 'pull requests, none': ['full&ghempty', open(2), click('.views button', 1), 400],
  'connect GitHub': ['full&ghout', open(2), click('.views button', 1), 400, click('.gh-none .b'), 200], 'connect GitHub, the code': ['full&ghout', open(2), click('.views button', 1), 400, click('.gh-none .b'), 200, click('.gh-c .pri'), 400], 'get the GitHub program': ['full&ghmissing', open(2), click('.views button', 1), 400, click('.gh-none .b'), 200],
  'issues': ['full', open(2), click('.views button', 2), 500], 'issue, open': ['full', open(2), click('.views button', 2), 500, click('.is-l'), 400], 'issues, no internet yet': ['full&ghnever', open(2), click('.views button', 2), 400], 'new issue': ['full', open(2), click('.views button', 2), 400, click('.title-r .b'), 200],
  'pull request, a check failed': ['full', open(2), click('.views button', 1), 400, click('.ov-need.open .ov-n'), 700], 'pull request of a colleague': ['full', open(2), click('.views button', 1), 400, ghRow('Give back'), 200, click('.ov-need.open .ov-n'), 700], 'pull request, your answer': ['full', open(2), click('.views button', 1), 400, ghRow('Give back'), 200, click('.ov-need.open .ov-n'), 700, click('.sect .num', 5), 200, { text: 'Why not here?' }, click('.bar .b', -1), 300],
  'pull request, its log': ['full', open(2), click('.views button', 1), 400, click('.ov-need.open .ov-n'), 700, click('.gh-fail .b', 1), 400], 'pull request, fix a check': ['full', open(2), click('.views button', 1), 400, click('.ov-need.open .ov-acts .b'), 400, click('.gh-q-h'), 200],
  'to a pull request, from your folder': ['full&folder', task('Charge an order'), pick('.panel .bar .b:not([aria-disabled=true])', 'Pull'), ready('.gh-send .gh-steps')],
  'to a pull request': ['full&ghform', task('Fix double'), 400, toGitHub, 600], 'to a pull request, someone pushed first': ['full&ghtheirs', task('Fix double'), 400, toGitHub, 600, click('.gh-send > .bar .b', -1), 1200], 'to a pull request, an update': ['full&ghdone&ghtheirs', task('Fix double'), 400, toGitHub, 600, click('.gh-send > .bar .b', -1), 1200],
  'offline, a chat': ['full&offline', task('Upgrade'), 500], 'offline, overview': ['full&offline', open(2), 300], 'offline, pull requests': ['full&offline', open(2), click('.views button', 1), 400], 'offline, issues': ['full&offline', open(2), click('.views button', 2), 400], 'offline, issues never read': ['full&offline&ghnever', open(2), click('.views button', 2), 400],
  'new here, overview without an agent': ['empty&noagent', open(2), 300], 'new here, pull requests': ['empty', open(2), click('.views button', 1), 400], 'new here, issues': ['empty', open(2), click('.views button', 2), 400], 'new here, more': ['full&justone', click('.side-more'), 300],
  'new here, agents and models': ['full&justone&justclaude', click('.side-b .nav', -1), pageOf('Agents'), 400], 'new here, general': ['empty', click('.side-b .nav', -1), pageOf('General'), 300], 'new here, usage': ['empty', click('.side-b .nav', -1), pageOf('Usage'), 400],
  'new here, a project': ['full&justone&infolder', click('.side-b .nav', -1), pageOf('tidepool'), 400], 'new here, review without GitHub': ['full&ghnone', task('Fix double'), 300], 'new here, one plan runs out': ['full&justone', open(2), 300],
  'automations': ['full&autos', open(3), 300], 'automations, none yet': ['full', open(3)], 'automations, menu': ['full&autos', open(3), 300, click('.au-dots', 1)], 'automations, a run open': ['full&autos', open(3), 300, click('button.au-r')],
  'automation, new': ['full&autos', open(3), pick('.title-r .b', 'New'), ready('.au-i .b')],
  'automation, from an idea': ['full&autos', open(3), pick('.title-r .b', 'New'), pick('.au-i:nth-of-type(3) .b', 'Use'), ready('.au-e .au-nm')],
  'automation, a command looks first': ['full&autos', open(3), 200, click('[data-auto=au1] .au-name'), 300, click('.au-x .b'), 600],
  'automation, its runs': ['full&autos', open(3), 200, click('[data-auto=au2] .au-name'), 300, click('.au-p .au-h')], 'automation, when it starts': ['full&autos', open(3), 200, click('[data-auto=au2] .au-name'), 300, click('.au-s .pick')], 'automation, often': ['full&autos', open(3), 200, click('[data-auto=au1] .au-name'), 300, click('.au-s .pick')],
  'automations, a comment waits': ['full&autos&hub', open(3), 300, click('button.au-r', 1), 200], 'automation, from GitHub': ['full&autos&hub', open(3), 200, click('[data-auto=au6] .au-name'), 300], 'automation, GitHub and everybody': ['full&autos&hub', open(3), 200, click('[data-auto=au6] .au-name'), 300, click('.au-s .pick'), 100, click('.au-pop .seg:last-child button', 1)],
  'settings, general, stay awake': ['full', click('.side-b .nav', -1), pageOf('General'), 300, click('[aria-label="Stay awake while an agent works"]'), 200],
  'automation, files': ['full&autos', open(3), 200, click('[data-auto=au4] .au-name'), 300, click('.au-s .pick')], 'automation, limit': ['full&autos', open(3), 200, click('[data-auto=au3] .au-name'), 300, click('[aria-label^="Limit:"]')], 'overview, an automation failed': ['full&autos', open(2), 300],
  'search': ['full', open(1)], 'search, with a word': ['full', open(1), 200, { text: 'migration' }], 'search, a long command': ['odd', open(1), 200, { text: 'migration' }], 'search, nothing found': ['full', open(1), 200, { text: 'zzz Donaudampfschifffahrtsgesellschaft' }],
  // A chat in its own window, and chats next to each other where there is room.
  'own window': ['full&still&chat=t131'], 'own window, a question': ['full&still&chat=t94', 700], 'own window, its menu': ['full&still&chat=t131', click('[aria-label="More for this task"]'), 200],
  'own window, its task': ['full&still&chat=t131', click('[aria-label="More for this task"]'), 200, click('.menu .mi', 5), 200], 'own window, copy or save': ['full&still&chat=t131', click('[aria-label="More for this task"]'), 200, click('.menu .mi', 5), 200, "[...document.querySelectorAll('.menu .mi')].find((x) => /^Copy\\w* or/.test(x.innerText.trim())).click()", 200], 'own window, the panel': ['full&still&chat=t113', 400, { each: "!!document.querySelector('.panel') || document.querySelector('[aria-label*=\"the changes, Ctrl\"]')?.click()" }],
  'next to each other': ['full&still', task('Upgrade'), 300, besides('Keys for old'), 500], 'next to each other, the panel': ['full&still', task('Upgrade'), 300, besides('Fix double'), 500, { each: "!!document.querySelector('.panel') || document.querySelector('.col.on [aria-label*=\"the changes, Ctrl\"]')?.click()" }],
  'sidebar over the chat': ['full', task('Try the mig'), { each: "document.querySelector('.show-side')?.click()" }], 'changes over the chat': ['full', task('Keys for old'), { each: "if (innerWidth < 1100) document.querySelector('[aria-label*=\"the changes, Ctrl\"]')?.click()" }],
  // The Files and Terminal tabs. In a small window they lie over the chat, so they open again at every size.
  'tabs, files': ['full', task('Fix double'), ...inTab('files')], 'tabs, a file': ['full', task('Fix double'), ...inTab('files'), row('retry.ts'), 500],
  'tabs, a page': ['full', task('Fix double'), ...inTab('files'), row('README.md'), 500], 'tabs, a picture': ['full', task('Fix double'), ...inTab('files'), row('docs'), 300, row('start-night.png'), 500],
  'tabs, files that changed': ['full', task('Fix double'), ...inTab('files'), click('.ft .seg button')], 'tabs, nothing found': ['full', task('Fix double'), ...inTab('files'), 600, "document.querySelector('.ft-f input').focus()", { text: 'zzzDonaudampfschifffahrt' }, 400],
  'tabs, no terminal yet': ['full', task('Fix double'), ...inTab('term')], 'tabs, a terminal': ['full', task('Fix double'), ...inTab('term'), click('.sh-none .b'), 600, { text: 'pnpm lint\r' }, 500],
  'tabs, two terminals': ['full', task('Fix double'), ...inTab('term'), click('.sh-none .b'), 600, "document.querySelector('.sh-b').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, clientX: 900, clientY: 300 }))", 500, "[...document.querySelectorAll('.menu .mi')].find((x) => x.textContent.includes('Split')).click()", 600],
  'tabs, commands of the agent': ['full', task('Fix double'), ...inTab('term'), click('.sh-a'), 300],
  // The subagents of a task. In a small window they lie over the chat.
  'subagents, the line': ['full&subagents', task('Dark mode')], 'subagents': ['full&subagents', task('Dark mode'), 300, subs], 'subagents, one open': ['full&subagents', task('Dark mode'), 300, subs, 500, sub('Week')], 'subagents, a failed one': ['full&subagents', task('Dark mode'), 300, subs, 500, sub('Pictures')],
  'subagents, fifty': ['full&fifty', task('Split'), 300, subs, 400], 'subagents, all finished ones': ['full&fifty', task('Split'), 300, subs, 400, "[...document.querySelectorAll('.sa-g')].at(-1)?.click()"], 'subagents, nothing found': ['full&fifty', task('Split'), 300, subs, ready('.sa-q input'), "document.querySelector('.sa-q input').focus()", { text: 'zzzDonaudampfschifffahrt' }, ready('.sa-all .sa-none'), 200],
  'subagents, one asks': ['full&subagents&subask', task('Dark mode')], 'subagents, after the answer': ['full&subagents&background', task('Dark mode')], 'subagents, its chat': ['full&subagents', task('Dark mode'), subs, sub('Week'), click('.sa-o .acts .b'), ready('.sv-h')],
  'subagents, none yet': ['full', task('Upgrade'), 200, "document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true }))", 300, { text: 'Subagents' }, 200, "document.querySelector('.hit')?.click()", 400],
}

// The hour never decides what is found. A time gets its date in front when it falls on another day ("Dec 24, 12:10 AM"), so late in the
// evening what still comes is longer, and early in the morning what was. Here every time is on another day, at every hour, so each screen is
// measured with its longest text. These are measured with the times of today as well, because other words stand there then.
const todayToo = ['waiting messages, held', 'new task', 'overview', 'overview, merged', 'overview, calm, merged', 'overview, wait until', 'pull requests', 'pull requests, merged', 'automations', 'settings, usage']
for (const x of todayToo) if (!screens[x]) throw new Error(`No screen is called ${x}`)
/// Runs in the page before anything else: the clock starts at 22:40, or at 14:40 for today, and then goes on.
const clock = (today) => `if (window === top) { const Real = Date, ahead = new Real(2026, 11, 23, ${today ? 14 : 22}, 40) - Real.now(); let n = 0
  window.Date = class Date extends Real {
    constructor(...a) { if (a.length) super(...a); else super(Real.now() + ahead) }
    static now() { return Real.now() + ahead }
    ${today ? '' : 'toDateString() { return `${super.toDateString()} ${n++}` } // never the same day as another'}
  } }`

/// Runs in the page. Gives back what is wrong, in words.
function measure({ roomy, low }) {
  const out = new Set(), W = innerWidth, H = innerHeight
  const name = (e) => { const c = typeof e.className === 'string' ? e.className : ''; return `${e.tagName.toLowerCase()}${c && '.' + c.trim().split(/\s+/).join('.')} "${(e.getAttribute('aria-label') || e.textContent || '').trim().slice(0, 40)}"` }
  const seen = (e) => e.checkVisibility({ opacityProperty: true, visibilityProperty: true })
  // These may scroll sideways on their own: code keeps its lines.
  const sideways = '.fp-s:not(.page), .sh-l, .file-d, .code, .codebox pre, .tablebox, .math-b, .out, .raw'
  const layer = (e) => e.closest('.menu, .pmt, .dialog, .side.over, .panel.over, .sheet, .toast, .own, .latest, .scrim, .sect > header') ?? document.body
  /// The part of an element that isn't cut off by what it stands in. `free`: whether a scroll can bring the rest into view.
  const clip = (e) => {
    let r = e.getBoundingClientRect(), b = { l: r.left, t: r.top, r: r.right, b: r.bottom }, fx = false, fy = false, dots = false
    const fixed = (x) => getComputedStyle(x).position === 'fixed'
    for (let p = e; !fixed(p) && (p = p.parentElement) && p !== document.body;) {
      const s = getComputedStyle(p); if (s.overflowX === 'visible' && s.overflowY === 'visible') continue
      const q = p.getBoundingClientRect()
      if (s.overflowY === 'auto' || s.overflowY === 'scroll') fy = true
      if (p.matches(sideways)) fx = true
      if (s.textOverflow === 'ellipsis' && p.closest('[title]')) dots = true
      b = { l: Math.max(b.l, q.left), t: Math.max(b.t, q.top), r: Math.min(b.r, q.right), b: Math.min(b.b, q.bottom) }
    }
    return { r, b, fx: fx || dots, fy }
  }
  const els = [...document.querySelectorAll('#root *')].filter((e) => !e.closest('[aria-hidden=true], svg, .hidden') && seen(e))
  const controls = els.filter((e) => e.matches('button, a[href], input, textarea, [role=slider]'))

  if (document.documentElement.scrollWidth > W || document.body.scrollWidth > W) out.add('the page scrolls sideways')
  for (const e of els) {
    const s = getComputedStyle(e), r = e.getBoundingClientRect()
    if (!r.width || !r.height) continue
    const text = [...e.childNodes].some((n) => n.nodeType === 3 && n.nodeValue.trim())
    if (text || controls.includes(e)) {
      const c = clip(e)
      if ((c.b.r > W + 1 || c.b.l < -1 || (!c.fx && (r.right > W + 1 || r.left < -1))) && !(c.fx)) out.add(`outside the window: ${name(e)}`)
      if (!c.fy && (r.bottom > H + 1 || r.top < -1)) out.add(`outside the window, above or below: ${name(e)}`)
      if (!c.fx && c.b.r > c.b.l && c.b.b > c.b.t && (c.b.r < r.right - 1.5 || c.b.l > r.left + 1.5)) out.add(`cut off at the side: ${name(e)}`)
      if (!c.fy && !e.closest('.out.live') && (c.b.b < r.bottom - 1.5 || c.b.t > r.top + 1.5)) out.add(`cut off above or below: ${name(e)}`)
    }
    if ((s.overflowY === 'auto' || s.overflowY === 'scroll') && e.scrollWidth > e.clientWidth + 1 && !e.matches(sideways) && e.tagName !== 'TEXTAREA') out.add(`scrolls sideways: ${name(e)}`)
    if (text && e.scrollWidth > e.clientWidth + 1 && s.display !== 'inline' && e.tagName !== 'TEXTAREA' && e.tagName !== 'INPUT') {
      if (s.overflowX === 'visible') { if (!e.closest(sideways)) out.add(`words stick out of their place: ${name(e)}`) }
      else if (s.overflowX === 'hidden' && (s.textOverflow !== 'ellipsis' || !e.closest('[title]')) && !e.closest('.out.live')) out.add(`cut off without dots and a title: ${name(e)}`)
    }
    if (text && e.scrollHeight > e.clientHeight + 3 && (s.overflowY === 'hidden') && s.display !== 'inline' && !e.closest('.out.live') && !(s.webkitLineClamp !== 'none' && e.closest('[title]'))) out.add(`cut off below: ${name(e)}`)
  }
  for (const e of controls) {
    const { r, b } = clip(e)
    // Not for links and file names inside a sentence, and line numbers, which also have the key C. An address in the middle of an error
    // or of what a command said is such a link too (linked.tsx): it has other words around it, and its line keeps its height.
    const amid = e.tagName === 'A' && getComputedStyle(e).display === 'inline' && [...e.parentElement.childNodes].some((n) => n.nodeType === 3 && n.nodeValue.trim())
    if ((r.width < 23.5 || r.height < 23.5) && !amid && !e.matches('.md a, .md .path, .num, .md .todo input')) out.add(`smaller than 24 x 24 (${Math.round(r.width)} x ${Math.round(r.height)}): ${name(e)}`)
    if (b.r - b.l < 8 || b.b - b.t < 8) continue
    // A link that wraps is one box per line. What lies between those boxes isn't under it.
    const parts = [...e.getClientRects()].map((q) => ({ l: Math.max(q.left, b.l), t: Math.max(q.top, b.t), r: Math.min(q.right, b.r), b: Math.min(q.bottom, b.b) })).filter((q) => q.r - q.l >= 8 && q.b - q.t >= 8)
    over: for (const q of parts.length > 1 ? parts : [b]) for (const [x, y] of [[(q.l + q.r) / 2, (q.t + q.b) / 2], [q.l + 3, q.t + 3], [q.r - 3, q.b - 3], [q.l + 3, q.b - 3], [q.r - 3, q.t + 3]]) {
      const h = document.elementFromPoint(x, y), o = h?.closest('button, a[href], input, textarea, [role=slider]')
      if (o && o !== e && !o.contains(e) && !e.contains(o) && layer(o) === layer(e)) { out.add(`overlaps: ${name(e)} and ${name(o)}`); break over }
    }
  }
  const whole = (e, what) => { const { r, b, fy } = clip(e); if (low && fy) return; if (r.top < -1 || r.left < -1 || r.bottom > H + 1 || r.right > W + 1 || b.b < r.bottom - 1.5 || b.t > r.top + 1.5) out.add(`not fully in view: ${what}${fy ? ' (it scrolls)' : ''}`) }
  // In the smallest window text at 200% leaves room for about five lines. There it's enough that you can scroll to it.
  const box = document.querySelector('.box textarea'); if (box) whole(box.closest('.box'), 'the message box')
  const card = document.querySelector('.card')
  if (card) {
    whole(card, 'the question')
    const t = card.querySelector('h2').getBoundingClientRect(), hit = document.elementFromPoint(t.x + 8, t.y + 8); if (!low && hit && !card.contains(hit) && layer(hit) === layer(card)) out.add('something lies over the question')
    // Before a task starts the answers stand in the card, and its two quiet buttons may come after a scroll.
    const own = card.closest('.setup-q') ? card.querySelectorAll('.answers .answer') : []
    for (const a of own.length ? own : card.querySelectorAll('.card > .acts .b')) whole(a, 'an answer')
    // In a small window the middle may scroll. In a normal one everything has to be there at once.
    const m = card.querySelector('.card-b'); if (roomy && m.scrollHeight > m.clientHeight + 1) out.add('the question scrolls, but there is room')
  }
  const chat = document.querySelector('[data-chat]'); if (chat && roomy && chat.clientHeight < 120) out.add('hardly anything is left of the chat')
  return [...out]
}

/// Every word gets 40% longer, as in German. Also what appears later.
function longer() {
  const done = new WeakMap(), more = (s) => s.replace(/\p{L}{3,}/gu, (w) => w + 'enlichkeitung'.slice(0, Math.ceil(w.length * 0.4)))
  const go = (n) => { if (n.nodeType === 3) { if (done.get(n) !== n.nodeValue && !n.parentElement?.closest('textarea')) { n.nodeValue = more(n.nodeValue); done.set(n, n.nodeValue) } } else if (!/SCRIPT|STYLE/.test(n.tagName)) for (const c of n.childNodes) go(c) }
  go(document.getElementById('root'))
  new MutationObserver((l) => { for (const m of l) { go(m.target); for (const n of m.addedNodes) go(n) } }).observe(document.getElementById('root'), { childList: true, subtree: true, characterData: true })
}

const args = process.argv.slice(2), at = args.indexOf('--shots'), folder = at >= 0 ? args.splice(at, 2)[1] : null, [only, way] = args
// GitHub numbers jobs from zero. Keep all sizes and themes together for each screen.
const shard = process.env.SAVRION_SIZE_SHARD ?? '0/1'
const [index, total] = shard.split('/').map(Number)
const entries = Object.entries(screens)
if (!/^\d+\/\d+$/.test(shard) || index >= total || total > entries.length) throw new Error(`Invalid size shard: ${shard}`)
const selected = entries.filter((_, i) => i % total === index)
if (folder) mkdirSync(folder, { recursive: true })
const found = new Map()
let n = 0
const began = Date.now()
await withEdge(async (p) => {
  // American times are the longest ("Dec 21, 10:52 PM"), and this way every computer finds the same.
  await p.locale('en-US')
  let kept
  const setClock = async (today = false) => {
    if (kept?.today === today) return
    if (kept) await p.cdp('Page.removeScriptToEvaluateOnNewDocument', { identifier: kept.identifier })
    kept = { today, ...await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: clock(today) }) }
  }
  for (const [screen, [query, ...todo]] of selected) {
    if (total > 1) console.log(screen)
    if (only && !only.split('|').some((o) => screen.includes(o))) continue
    for (const w of todayToo.includes(screen) ? [...ways, ...ways.map((x) => ({ ...x, name: `${x.name}, times of today`, today: true }))] : ways) try {
      if (way && (way[0] === '=' ? w.name !== way.slice(1) : !w.name.includes(way))) continue
      await p.media({ 'prefers-color-scheme': w.scheme ?? 'dark', 'forced-colors': w.forced ? 'active' : 'none', 'prefers-reduced-motion': 'reduce' })
      const load = async () => {
        // The incomplete-clone screen needs the transfer to finish. First-start cloning measures progress.
        const still = new URLSearchParams(query).has('lacks') ? '' : '&still'
        await p.open(`?${query}${still}${w.long ? '&long' : ''}`)
        await until(p, `document.querySelector(${JSON.stringify(query.startsWith('empty') ? '.start h1, .hello h1' : query.includes('chat=') ? '.title h1' : '.side')})`, screen)
        await until(p, `document.documentElement.dataset.parts !== undefined`, 'the other screens')
      }
      await setClock(w.today)
      // Set the side before startup. Reloading a throwaway page can cancel pending imports.
      await p.size(1440, 900, w.dpr ?? 1)
      if (w.right) {
        const { identifier } = await p.cdp('Page.addScriptToEvaluateOnNewDocument', {
          source: `if (window === top && location.hostname === '127.0.0.1') localStorage.setItem('settings', JSON.stringify({ sidebar: 'right' }))`,
        })
        try {
          await load()
          await until(p, `document.documentElement.dataset.side === 'right'`, 'right sidebar')
        } finally { await p.cdp('Page.removeScriptToEvaluateOnNewDocument', { identifier }) }
      } else await load()
      const large = () => p.run(() => { const s = document.createElement('style'); s.textContent = ':root { font-size: 12.5% !important }'; document.head.append(s); dispatchEvent(new Event('resize')) })
      if (w.words) await p.run(longer)
      for (const x of todo) {
        if (typeof x === 'number') { await wait(x); continue }
        if (x === 'type') { await p.type('What happens when the order does not exist? It would be null here.'); continue }
        if (x.text) { await p.type(x.text); continue }
        if (x.each) continue
        if (x.until) {
          if (x.longOnly && !w.long) continue
          await until(p, x.until, `${screen}: ${x.until}`)
          if (x.then) await p.run(x.then)
          continue
        }
        const s = /querySelectorAll\(("(?:[^"\\]|\\.)*")\)/.exec(x); if (s) await until(p, `document.querySelector(${s[1]})`, `${screen}: ${s[1]}`)
        await p.run(x); await wait(60)
      }
      if (w.text) await large()
      await wait(150)
      for (const [W, H] of w.sizes) {
        await p.size(W, H, w.dpr ?? 1)
        await p.run(() => new Promise((r) => { dispatchEvent(new Event('resize')); requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(r, 30))) }))
        for (const x of todo) if (x.each) { await p.run(x.each); await wait(60) }
        n++
        const small = w.text ? 2 : 1
        for (const bad of await p.run(measure, { roomy: H / small >= 700 && W / small >= 760, low: H / small < 340 })) { const k = `${screen}: ${bad}`; found.set(k, [...(found.get(k) ?? []), `${W}x${H} ${w.name}`]) }
        if (folder && (w.name === 'dark' || w.name === 'light' || w.name.startsWith('text') || w.right)) writeFileSync(join(folder, `${screen.replace(/\W+/g, '-')} ${W}x${H} ${w.name.replace(/\W+/g, '-')}.png`), await p.shot())
        if (todo.some((x) => x.each)) { await p.key('Escape'); await wait(40) }
      }
      if (process.stdout.isTTY) process.stdout.write(`\r${screen}, ${w.name}                    `)
      if (screen.startsWith('broken, ')) p.errors.splice(0, p.errors.length, ...p.errors.filter((e) => !/^Error: \w+ broke/.test(e)))
    } catch (e) { found.set(`${screen}: ${e.message}`, [...(found.get(`${screen}: ${e.message}`) ?? []), w.name]) }
    finally {
      // A load timeout can leave a rejected import behind. Report it before opening the next size.
      if (p.errors.length) {
        const assets = await p.failedAssets().catch(() => [])
        for (const error of new Set(p.errors.splice(0))) {
          const k = `${screen}: an error, ${error.slice(0, 200)}${assets.length ? ' (' + assets.join(', ') + ')' : ''}`
          found.set(k, [...(found.get(k) ?? []), w.name])
        }
      }
    }
  }
})
for (const [k, l] of found) console.log(`${k}\n    ${l.length > 6 ? `${l.slice(0, 6).join(', ')} and ${l.length - 6} more` : l.join(', ')}`)
console.log(`${n} combinations in ${Math.round((Date.now() - began) / 1000)} s, ${found.size} things wrong`)
process.exitCode = found.size ? 1 : 0
