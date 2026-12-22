const text200 = Array.from({ length: 200 }, (_, i) => `[2026-12-22 13:0${i % 10}:12] ERROR line ${i}: Cannot read properties of undefined (reading 'x') at step (snake.html:${i})`).join('\n')
const paste = (p, t) => p.run((t) => { const e = document.querySelector('.box textarea'); e.focus(); const d = new DataTransfer(); d.setData('text/plain', t); if (e.dispatchEvent(new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true }))) document.execCommand('insertText', false, t) }, t)
export const walks = {
  async first({ open, shot, click, box, p }) {
    await open('?empty&noagent'); await shot('nothing-installed'); await click('=Other agents'); await shot('other-agents'); await p.key('Escape'); await box('make a snake game'); await p.key('Enter'); await shot('sent-without-agent')
    await open('?empty&claudeout&justclaude'); await shot('signed-out'); await open('?empty&real'); await shot('ready')
  },
  async fresh({ open, shot, click, box, p, wait }) {
    await open(); await shot('start'); await click('[data-shot=pick]'); await shot('model-menu'); await p.key('Escape')
    await click('=No folder').catch(() => {}); await shot('folder-menu'); await p.key('Escape'); await p.key('Escape')
    await click('=New task'); await box('/'); await shot('slash'); await p.key('Escape'); await p.key('Backspace'); await box('@'); await shot('at'); await p.key('Escape'); await p.key('Backspace')
    await click('.box [aria-haspopup]'); await shot('plus'); await p.key('Escape')
    await p.run(() => window.dropFiles(['C:\\Users\\sam\\Desktop\\Schermafbeelding 2026-12-22 om 13.04.11 (kopie).png', 'C:\\Users\\sam\\Documents\\notes.docx'])); await shot('files'); await paste(p, text200); await shot('paste-200')
    await p.key('Enter'); await wait(300); await shot('sent')
    await wait(1500); await shot('after-2s'); await wait(4000); await shot('after-6s')
  },
  async talk({ open, shot, click, box, p, wait, until }) {
    await open(); await box('hey can you make me a website for my dog his name is rex'); await p.key('Enter'); await wait(150); await shot('sent-150ms'); await wait(900); await shot('starting'); await wait(1200); await shot('working')
    await box('and also a cat'); await p.key('Enter'); await shot('second-queued'); await click('.waits [aria-label*=Cancel], .waits [title*=Cancel]'); await shot('cancelled'); await wait(5000); await shot('later')
  },
  async queue({ open, shot, click, chat, box, p, wait }) {
    await open('?full'); await chat('Upgrade to Vite 8'); await wait(500); await chat('Upgrade to Vite 8'); await shot('working'); await box('and also a cat'); await p.key('Enter'); await wait(300); await shot('queued')
    await click('.q-acts ~ [aria-label=Cancel], [aria-label=Cancel]'); await shot('cancelled'); await click('.box .send'); await shot('after-stop')
    await click('.box [class*=ring], .box .full').catch(() => {}); await shot('context'); await p.key('Escape'); await click('.box [aria-label^=Model]'); await shot('shield'); await p.key('Escape')
  },
  async sidebar({ open, shot, click, chat, p, wait, box }) {
    await open(); await chat('make a snake game'); await shot('done-chat'); await click('[aria-label*="emory"], .box .full, .box [class*=ring]').catch(() => {}); await shot('memory'); await p.key('Escape')
    await chat('make it faster'); await shot('failed'); await click('=Details').catch(() => {}); await shot('failed-details')
    await chat('d', 0); await shot('chat-d'); await chat('hi', 1); await shot('chat-hi'); await chat('can you see my screen or not because i want that you look at it and tell me whats wrong with my wifi'); await shot('stopped-long')
    await click('.title [aria-label^="More"]'); await shot('chat-menu'); await p.key('Escape'); await chat('hiiiiii', 0, 'right'); await shot('right-click'); await click('=Rename'); await shot('rename'); await p.key('Escape')
    await chat('hiiiiii', 0, 'right'); await click('=Pin'); await shot('pinned'); await chat('d', 0, 'right'); await click('=Archive'); await shot('archived'); await chat('hi', 0, 'right'); await click('=Delete'); await shot('deleted'); await click('=Undo').catch(() => {}); await shot('undo')
    await click('=More'); await shot('more'); await p.key('Escape'); await p.key('k', { ctrl: true }); await shot('search'); await p.type('hi'); await shot('search-hi'); await p.key('Escape'); await p.key('Escape')
  },
  async screens({ open, shot, click, chat, p, wait }) {
    await open(); await click('=Overview'); await shot('overview'); await click('=Automations'); await shot('automations'); await click('.au-x-l button, .fresh button, main [class*=ex] button').catch(() => {}); await wait(500); await shot('automation-edit')
    await click('=Plugins'); await shot('plugins'); await click('[aria-label^=Back]'); await shot('back'); await click('[aria-label^=Forward]'); await shot('forward')
    await chat('make a snake game'); await wait(400); if (!(await p.run(() => !!document.querySelector('[data-tab]')))) await click('[data-shot=panel]'); await wait(400); await shot('panel'); console.log(await p.run(() => [...document.querySelectorAll('[data-tab]')].map((b) => b.dataset.tab).join(' ')))
    for (const t of ['changes', 'files', 'web', 'term']) if (await p.run((t) => !!document.querySelector(`[data-tab=${t}]`), t)) { await click(`[data-tab=${t}]`); await wait(500); await shot('tab-' + t) }
  },
  async auto({ open, shot, click, box, p, wait }) {
    await open(); await click('=Automations'); await click('=Use this', 7); await wait(500); await shot('edit'); await click('=Switch on'); await wait(500); await shot('saved'); await click('=Automations'); await shot('list')
    await click('=New task'); await box('something i did not send'); await wait(600); await open('?real', true); await shot('opened-again')
  },
  async probe({ open, shot, chat, box, p, wait }) {
    await open('?full'); await chat('Upgrade to Vite 8'); await wait(600); await box('and also a cat'); await p.key('Enter')
    for (const t of [300, 600, 1500, 3000]) { await wait(t); console.log(t, await p.run(() => [...document.querySelectorAll('.waits')].map((w) => [w.innerText.slice(0, 24).replace(/\n/g, ' '), w.className, w.matches(':hover'), w.contains(document.activeElement), getComputedStyle(w.querySelector('.q-when') ?? w).opacity, getComputedStyle(w.querySelector('.q-acts') ?? w).opacity].join(' / ')).join('\n'))) }
    await shot('queued')
  },
  async infolder({ open, shot, click, box, p, wait }) {
    await open(); await click('=No folder'); await wait(300); await click('=dsfgdsfg', -1); await wait(400); await shot('folder-chosen'); await box('make the snake blue\nand put my name on top\nand it has to work on my phone too'); await shot('three-lines'); await p.key('Enter'); await wait(700); await shot('sent'); await wait(5000); await shot('answer')
    await click('.box [aria-label^=Model]'); await wait(200); await click('=Full access').catch(() => click('=Automatic')); await shot('shield-menu'); await p.key('Escape'); await p.key('Escape')
  },
  async title({ open, shot, chat, p }) {
    await open(); await chat('can you see my screen or not because i want that you look at it and tell me whats wrong with my wifi'); await shot('long-title'); await p.size(1000, 700, 1.25); await shot('narrow')
  },
  async day({ open, shot, click, chat, wait }) {
    await open(); await shot('start'); await chat('make a snake game'); await wait(400); await chat('make a snake game'); await shot('chat'); await chat('make it faster'); await shot('failed'); await click('=Overview'); await shot('overview'); await click('=Automations'); await shot('automations'); await click('=Settings'); await shot('settings')
  },
  async review({ open, shot, click, chat, p, wait }) {
    await open('?real&realgit'); await chat('make a snake game'); await wait(400); await shot('review'); await click('=Review').catch(() => {}); await wait(500); await shot('review-open'); await click('=Overview'); await shot('overview'); await p.run(() => { document.querySelector('.ov-line')?.setAttribute('data-w', '') }); await click('[data-w]').catch(() => {}); await shot('overview-row')
    await open('?full'); await chat('Show cancelled lessons'); await shot('question'); await chat('Try the migration'); await shot('permission'); await chat('Pause a subscription'); await shot('plan')
  },
}
