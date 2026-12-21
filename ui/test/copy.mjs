// Copying an answer: formatted for Word and mail, and as plain text exactly the Markdown it always was.
// The clipboard of the computer isn't touched: what would go on it is kept in the page.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const ANSWER = '### What I did\n\nThe **retry** uses one key, see [the docs](https://docs.dev/a?b=1&c=2).\n\n- first\n- `second`\n\n| Part | Time |\n|---|--:|\n| a | 3 |\n\n<img src=x onerror="window.ran=1"> [now](javascript:window.ran=1) ![pic](https://evil.dev/p.png)'
await withEdge(async (p) => {
  await p.size(1440, 900); await p.open('?full&still')
  await until(p, `document.documentElement.dataset.parts !== undefined && document.querySelector('.nav.task')`, 'the app')
  await p.run(() => {
    window.clips = []
    navigator.clipboard.writeText = async (text) => { clips.push({ text }) }
    navigator.clipboard.write = async ([x]) => { if (window.refuse) throw Error('no'); clips.push({ html: await (await x.getType('text/html')).text(), text: await (await x.getType('text/plain')).text() }) }
    window.check = (html) => {
      const d = new DOMParser().parseFromString(html, 'text/html'), all = [...d.body.querySelectorAll('*')]
      return { tags: [...new Set(all.map((e) => e.localName))].sort(), attributes: [...new Set(all.flatMap((e) => e.getAttributeNames()))], links: [...d.links].map((a) => a.href), text: d.body.textContent }
    }
  })
  const open = async (t) => { await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), t); await until(p, `document.querySelector('.title h1')?.innerText.startsWith('${t}')`, t) }
  const clip = async () => { await until(p, `clips.length`, 'something is copied'); return p.run(() => clips.splice(0).at(-1)) }
  await open('Where do')
  await p.run((a) => savrionDemo.stream('Where do', a, 400, 1), ANSWER)
  await until(p, `[...document.querySelectorAll('[aria-label="Copy the answer"]')].length && document.body.innerText.includes('What I did')`, 'the answer'); await wait(300)
  await p.run(() => [...document.querySelectorAll('[aria-label="Copy the answer"]')].at(-1).click())
  const one = await clip()
  assert.equal(one.text, ANSWER, 'a code editor gets what it always got')
  const seen = await p.run((h) => window.check(h), one.html)
  assert.deepEqual(seen.tags, ['a', 'code', 'h3', 'li', 'p', 'strong', 'table', 'tbody', 'td', 'th', 'thead', 'tr', 'ul'])
  assert.deepEqual(seen.attributes, ['href']); assert.deepEqual(seen.links, ['https://docs.dev/a?b=1&c=2', 'https://evil.dev/p.png'])
  assert.doesNotMatch(seen.text, /###|\*\*/); assert.match(seen.text, /<img src=x onerror="window\.ran=1">/)
  // When the program can't take both, the text still goes. The button is called Copied for a moment.
  await until(p, `!document.querySelector('.foot .copied')`, 'the button is itself again')
  await p.run(() => { window.refuse = true; [...document.querySelectorAll('[aria-label="Copy the answer"]')].at(-1).click() })
  assert.deepEqual(await clip(), { text: ANSWER }); await p.run(() => { window.refuse = false })
  // The right click, and the whole chat with Ctrl A.
  await p.run(() => { const e = [...document.querySelectorAll('.say h3')].at(-1), r = e.getBoundingClientRect(); e.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.x + 5, clientY: r.y + 5 })) })
  await until(p, `[...document.querySelectorAll('.menu .mi')].some((x) => x.innerText.includes('Copy this answer'))`, 'the menu')
  await p.run(() => [...document.querySelectorAll('.menu .mi')].find((x) => x.innerText.includes('Copy this answer')).click())
  assert.deepEqual(await clip(), one)
  await p.run(() => document.querySelector('.box textarea').focus()); await p.key('a', { ctrl: true }); await until(p, `document.querySelector('.scroll.whole')`, 'all of it'); await wait(300)
  const whole = await p.run(() => { const d = new DataTransfer(); document.activeElement.dispatchEvent(new ClipboardEvent('copy', { clipboardData: d, bubbles: true, cancelable: true })); return { html: d.getData('text/html'), text: d.getData('text/plain') } })
  assert.ok(whole.text.startsWith('You:\n') && whole.text.includes(ANSWER)); const all = await p.run((h) => window.check(h), whole.html)
  assert.ok(all.tags.includes('h3') && !all.tags.includes('img')); assert.deepEqual(all.attributes.filter((a) => !['href', 'start'].includes(a)), [])
  assert.equal(await p.run(() => window.ran), undefined)
  assert.deepEqual(p.errors, [])
  console.log('ok   an answer is copied formatted, safe, and as the same plain text')
})
