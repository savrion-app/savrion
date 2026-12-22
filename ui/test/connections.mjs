// Connections: adding a service with a key, what belongs to it, a picture and speech in the chat, and that nothing of it is
// there without a connection. `npm run demo` first. With a folder behind it: pictures, dark and light.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const shots = process.argv[2]
if (shots) mkdirSync(shots, { recursive: true })
await withEdge(async (p) => {
  const text = (s) => p.run((s) => document.querySelector(s)?.innerText ?? '', s), there = (s, what = s) => until(p, `!!document.querySelector(${JSON.stringify(s)})`, what)
  const press = (s) => p.run((s) => document.querySelector(s).click(), s), sees = (re) => until(p, `(${re}).test(document.body.innerText)`, String(re))
  const named = (s, t) => p.run((s, t) => { const b = [...document.querySelectorAll(s)].find((b) => b.innerText.trim().startsWith(t)); if (!b) throw Error(`no ${t}`); b.click() }, s, t)
  const snap = async (name, also = []) => { if (!shots) return; for (const scheme of ['dark', 'light']) { await p.cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }, ...also] }); await wait(300); writeFileSync(join(shots, `${name}-${scheme}.png`), await p.shot()) } await p.cdp('Emulation.setEmulatedMedia', { features: [] }) }
  const page = async (q) => { await p.open(`?full&still&${q}`); await there('.side-b .nav'); await named('.side-b .nav', 'Settings'); await there('.set-page'); await named('.side-l .nav', 'Connections'); await there('.cn-r', 'the services') }
  const row = (s) => `[data-service="${s}"]`
  await p.size(1440, 900)

  // Nothing added yet.
  await page('x=1'); await snap('page-empty')
  assert.equal(await p.run(() => document.querySelectorAll('.cn-r').length), 3)
  assert.equal(await p.run(() => document.querySelectorAll('.cn-r svg.cn-logo path').length), 3, 'each with its own mark')
  assert.equal(await p.run(() => [...document.querySelectorAll('.cn-r .b')].map((b) => b.innerText.trim()).join()), 'Add,Add,Add')
  console.log('ok three services, one line each, one Add')

  // A wrong key says so and stays; a right one is out of the page at once.
  await press(`${row('openai')} .b`); await there('.cn-k input[type=password]', 'the key'); await wait(80)
  assert.ok(await p.run(() => document.activeElement?.matches('.cn-k input')), 'ready to paste'); await snap('add-key')
  assert.match(await text('.cn-k'), /Windows Credential Manager[\s\S]*api\.openai\.com/)
  await p.key('Enter'); await sees('/Paste your key first/')
  await p.type('made-up-wrong-key'); await p.key('Enter'); await sees('/doesn’t accept this key/'); await snap('wrong-key')
  assert.ok(await p.run(() => document.activeElement?.matches('.cn-k input')), 'back in the box')
  await p.run(() => { document.querySelector('.cn-k input').value = '' }); await p.type('made-up-test-key-0123456789'); await p.key('Enter')
  await until(p, `document.querySelector('${row('openai')} .cn-l[aria-expanded=true]')`, 'its choices')
  assert.match(await text(row('openai')), /Ready/)
  assert.equal(await p.run(() => document.documentElement.outerHTML.includes('made-up-test-key') || JSON.stringify({ ...localStorage, ...sessionStorage }).includes('made-up-test-key')), false, 'the key stays nowhere in the page')
  console.log('ok a key is added, and stays nowhere in the page')

  // Everything of a service under its line.
  await page('connected'); await snap('page')
  assert.match(await text('.cn'), /12\.50 left on this key[\s\S]*27,500 credits left[\s\S]*Pictures are made with/)
  await press(`${row('openrouter')} .cn-l`); await there(`${row('openrouter')} .cn-o`); await wait(200); await snap('openrouter')
  assert.match(await text(row('openrouter')), /OpenCode, Codex[\s\S]*\$3\.40 of \$20\.00/)
  await named(`${row('openrouter')} .drop > .b`, '8 models'); await there('.cn-pl .mi'); await snap('models')
  await p.type('llama'); await until(p, `document.querySelectorAll('.cn-pl .mi').length === 1`, 'the search'); await press('.cn-pl .mi'); await p.key('Escape'); await sees('/9 models/')
  await press(`${row('elevenlabs')} .cn-l`); await named(`${row('elevenlabs')} .drop > .b`, 'Alice'); await there('.cn-pl .mi'); await snap('voices')
  await named('.cn-pl .mi', 'George'); await until(p, `/George/.test(document.querySelector('${row('elevenlabs')}').innerText)`, 'the voice')
  await p.run((s) => { document.querySelector(s).focus() }, `${row('elevenlabs')} .cn-lim input`); await p.type('5000'); await p.key('Enter'); await sees('/2,140 credits of 5,000 credits/')
  await named(`${row('elevenlabs')} .b`, 'Remove'); await sees('/takes your key out of/'); await named(`${row('elevenlabs')} .b`, 'Remove ElevenLabs'); await until(p, `/Reads text aloud/.test(document.querySelector('${row('elevenlabs')}').innerText)`, 'it is gone')
  assert.equal(await p.run(() => document.querySelectorAll('.cn-np').length), 0, 'nothing about prices when all are known')
  await page('connected&noprice'); await press(`${row('openrouter')} .cn-l`); await there('.cn-np'); assert.match(await text('.cn-np'), /3 requests this month gave no price[\s\S]*They aren’t counted here/); await snap('no-price')
  await page('connecttrouble'); assert.match(await text(row('openai')), /no credit left at OpenAI/); await snap('trouble')
  console.log('ok models, a voice, a limit and removing')

  // In the chat.
  await p.open('?full&still&connected'); await there('.nav.task'); await named('.nav.task', 'A picture for the harbour'); await there('.mk-say', 'the player')
  await until(p, `document.querySelectorAll('.mk-img img').length === 2 && [...document.querySelectorAll('.mk-img img')].every((i) => i.complete && i.naturalWidth)`, 'two pictures')
  await wait(300); await snap('chat')
  assert.match(await text('.mk-pic'), /OpenAI · about \$0\.03[\s\S]*Open[\s\S]*Save[\s\S]*Copy[\s\S]*Change this/)
  assert.match(await text('.mk-say'), /Alice · ElevenLabs · 86 credits/)
  await named('.mk-pic .b', 'Open'); await there('.scrim .pic', 'the picture, large'); await p.key('Escape'); await until(p, `!document.querySelector('.scrim .pic')`, 'closed')
  await named('.mk-pic .b', 'Save'); await until(p, `window.saved?.some((s) => /night\\.png$/.test(s.path))`, 'saved')
  await named('.mk-pic .b', 'Change this'); await until(p, `/Change this picture/.test(document.querySelector('.box textarea').value)`, 'in the box'); await snap('change')
  await p.run(() => { window.plays = 0; HTMLAudioElement.prototype.play = function () { window.plays++; this.dispatchEvent(new Event('play')); return Promise.resolve() } })
  await until(p, `/0:06/.test(document.querySelector('.mk-f').innerText)`, 'how long it is')
  await press('.mk-play'); assert.equal(await p.run(() => window.plays), 1)
  await p.run(() => { const e = document.querySelector('.mk-bar'); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(e, '3'); e.dispatchEvent(new Event('input', { bubbles: true })) })
  await until(p, `/0:03/.test(document.querySelector('.mk-f').innerText)`, 'another moment')
  await p.size(480, 800); await wait(300); await snap('chat-narrow')
  assert.ok(await p.run(() => document.documentElement.scrollWidth <= innerWidth), 'nothing sticks out'); await p.size(1440, 900)
  await p.open('?full&still&connected'); await there('.nav.task'); await named('.nav.task', 'Make a poster of a red fox'); await sees('/Make this\\?/'); await wait(200); await snap('asks')
  assert.match(await p.run(() => document.body.innerText), /costs money/)
  console.log('ok a picture and speech in the chat')

  // While it is made: a place in the right shape, tiles that light runs through, and nothing jumps when the picture comes out of them.
  // Whether a canvas is drawn on: its picture now and a moment later.
  const moves = (s) => p.run(async (s) => { const all = [...document.querySelectorAll(s)], now = () => all.map((e) => { const c = e.querySelector('canvas'), t = document.createElement('canvas'); t.width = c.clientWidth; t.height = c.clientHeight; t.getContext('2d').drawImage(c, 0, 0, t.width, t.height); return t.toDataURL() }), a = now(); let b = a; for (let i = 0; i < 12 && b.every((x, k) => x === a[k]); i++) { await new Promise((r) => setTimeout(r, 150)); b = now() } return b.map((x, k) => x !== a[k]) }, s)
  const harbour = async (q) => { await p.open(`?full&${q}`); await there('.nav.task'); await named('.nav.task', 'Pictures for the harbour'); await there('.mk-pic, .mk-no', 'the pictures') }
  const places = () => p.run(() => [...document.querySelectorAll('.mk-place')].map((e) => { const r = e.getBoundingClientRect(); return [r.width, r.height].map(Math.round).join('x') }).join())
  // A Windows server has motion off, and then they rightly stand still.
  await p.media({ 'prefers-reduced-motion': 'no-preference' }); await p.size(1000, 1400); await harbour('making&makingends'); await until(p, `document.querySelectorAll('.mk-place .mk-tiles').length === 3 && document.querySelectorAll('.mk-line .mk-tiles').length === 1`, 'four at once')
  const before = await places(); assert.match(before, /^420x280,280x420,420x280$/, 'in their shapes'); await snap('making')
  assert.match(await text('.mk-pic'), /Making your picture\s· \d[\s\S]*Stop/); assert.match(await p.run(() => document.body.innerText), /Changing the picture[\s\S]*Making the sound/)
  assert.deepEqual(await p.run(() => [...new Set(document.getAnimations().filter((a) => a.effect.target.closest('.mk-pic, .mk-say')).flatMap((a) => a.effect.getKeyframes().flatMap((k) => Object.keys(k))))].filter((k) => !['offset', 'computedOffset', 'easing', 'composite', 'transform', 'opacity'].includes(k))), [], 'only transform and opacity')
  assert.deepEqual(await p.run(() => [...document.querySelectorAll('.mk-pic [role=status]')].map((e) => e.innerText)), ['Making your picture', 'Making your picture', 'Changing the picture'], 'said once, without the time')
  assert.ok((await moves('.mk-tiles')).some(Boolean), 'light goes through them')
  // Scrolled away it stands still.
  await p.size(1000, 420); await wait(500); await p.run(() => { for (const c of document.querySelectorAll('.mk-tiles')) { const r = c.getBoundingClientRect(); c.toggleAttribute('data-out', r.bottom < 0 || r.top > innerHeight) } })
  assert.ok(await p.run(() => document.querySelectorAll('.mk-tiles[data-out]').length > 0), 'one is away'); assert.ok(!(await moves('.mk-tiles[data-out]')).some(Boolean), 'nothing is drawn where nobody looks'); await p.size(1000, 1400)
  await until(p, `document.querySelectorAll('.mk-img img').length === 3 && document.querySelector('.mk-bar')`, 'they came', 60_000); assert.equal(await places(), before, 'nothing jumped')
  await until(p, `document.querySelectorAll('.mk-tiles, .mk-under').length === 0`, 'the tiles became the pictures'); await snap('made')
  console.log('ok a place for each while it is made, and the picture comes into it')

  await harbour('making&drafts'); await until(p, `/^data:image/.test(document.querySelector('.mk-under')?.src ?? '')`, 'how it looks so far'); assert.ok(await p.run(() => !!document.querySelector('.mk-tiles.over')), 'with the tiles over it')

  // Stop, an error, no credit, and Savrion that closed halfway.
  await harbour('making'); await named('.mk-pic .b', 'Stop'); await sees('/Stopped before it was done/'); assert.equal(await p.run(() => document.querySelectorAll('.mk-place').length), 2, 'only that one')
  await named('.mk-no .b', 'Try again'); await until(p, `document.querySelectorAll('.mk-place .mk-tiles').length === 3`, 'it is made again')
  await harbour('making&makingfails'); await sees('/no credit left at OpenAI/'); await sees('/too many requests/'); assert.equal(await p.run(() => document.querySelectorAll('.mk-tiles').length), 0); await snap('making-failed')
  await harbour('making&makingcut'); await sees('/Savrion closed before this was done/'); assert.equal(await p.run(() => document.querySelectorAll('.mk-no .b').length), 4)
  // Without motion.
  await p.media({ 'prefers-reduced-motion': 'reduce' }); await harbour('making'); await there('.mk-tiles'); await wait(300); assert.ok(!(await moves('.mk-tiles')).some(Boolean), 'it stands still'); assert.ok(await p.run(() => { const c = document.querySelector('.mk-tiles canvas'), t = document.createElement('canvas'); t.width = 200; t.height = 200; const x = t.getContext('2d'); x.drawImage(c, 0, 0, 200, 200); return x.getImageData(0, 0, 200, 200).data.some((v, i) => i % 4 === 3 && v > 60) }), 'and there is something to see'); await snap('making-still', [{ name: 'prefers-reduced-motion', value: 'reduce' }]); await p.media({}); await p.size(1440, 900)
  console.log('ok stopped, failed, cut off and without motion')

  // Without a connection.
  await p.open('?full&still'); await there('.nav.task'); assert.equal(await p.run(() => /ElevenLabs|OpenRouter/.test(document.body.innerText)), false)
  console.log('ok nothing of it without a connection')
})
