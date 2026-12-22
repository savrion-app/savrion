// Apps with a key of your own, on the Plugins screen: adding one, what belongs to it, a picture and speech in the chat, and that nothing of it is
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
  const list = async (q) => { await p.open(`?full&still&${q}`); await there('.side-plugins'); await press('.side-plugins'); await there('.sv', 'the apps with a key of your own') }
  const row = (s) => `[data-service="${s}"]`, open = async (s) => { await press(`${row(s)} .pl-open`); await there(`.pl-det${row(s)}`, 'its page') }, back = async () => { await p.key('Escape'); await until(p, `!document.querySelector('.pl-det')`, 'the list') }
  const flat = (s) => p.run((s) => document.querySelector(s).innerText.replace(/\s+/g, ' ').trim(), s)
  await p.size(1440, 900)

  // Nothing added yet: with the other apps, in one list.
  await list('x=1'); await snap('page-empty')
  assert.deepEqual(await p.run(() => [...document.querySelectorAll('[aria-label="Apps"] [data-key]')].slice(0, 5).map((e) => e.dataset.key)), ['service:openai', 'service:openrouter', 'service:elevenlabs', 'server:playwright', 'server:claude.ai gmail'])
  assert.equal(await p.run(() => document.querySelectorAll('.sv svg.cn-logo path').length), 3, 'each with its own mark')
  assert.equal(await p.run(() => [...document.querySelectorAll('.sv > .b')].map((b) => b.innerText.trim()).join()), 'Add,Add,Add')
  assert.match(await flat('.pl-tabs'), /^All 12 Apps 7 Plugins 2 Skills 3$/)
  // The old words find them too, and MCP finds the servers and not these.
  /// What it finds, as soon as that is what it should be: the list follows the words a moment later.
  const find = async (t, want) => { await p.run(() => { const e = document.querySelector('.pl-find input'); e.focus(); e.select() }); await p.type(t); let now = []; for (let n = 0; n < 60; n++) { await wait(80); now = await p.run(() => [...document.querySelectorAll('.pl-list [data-key]')].map((e) => e.dataset.key)); if (String([...now].sort()) === String([...want].sort())) break } return now }
  assert.deepEqual(await find('connection', ['service:openai', 'service:openrouter', 'service:elevenlabs']), ['service:openai', 'service:openrouter', 'service:elevenlabs']); assert.deepEqual(await find('voice', ['service:elevenlabs']), ['service:elevenlabs'])
  assert.deepEqual((await find('mcp server', ['server:claude.ai gmail', 'server:playwright', 'server:postgres', 'server:sentry'])).sort(), ['server:claude.ai gmail', 'server:playwright', 'server:postgres', 'server:sentry']); await p.key('Escape')
  await open('elevenlabs'); assert.match(await flat('.pl-det'), /With your own key[\s\S]*Reads text aloud[\s\S]*bills you, not Savrion[\s\S]*api\.elevenlabs\.io[\s\S]*Windows Credential Manager/); await snap('page-not-added'); await back()
  assert.ok(await p.run(() => document.activeElement?.closest('[data-key]')?.dataset.key === 'service:elevenlabs'), 'back on its row')
  console.log('ok three apps with a key, one line each, one Add')

  // A wrong key says so and stays; a right one is out of the page at once.
  await p.run((s) => { const b = document.querySelector(s); b.focus(); b.click() }, `${row('openai')} > .b`); await there('.cn-k input[type=password]', 'the key'); await wait(80)
  assert.ok(await p.run(() => document.activeElement?.matches('.cn-k input')), 'ready to paste'); await snap('add-key')
  assert.match(await text('.cn-k'), /bills you, not Savrion[\s\S]*Windows Credential Manager[\s\S]*api\.openai\.com/)
  await p.key('Escape'); await until(p, `!document.querySelector('.cn-k')`, 'closed'); assert.ok(await p.run((s) => document.activeElement?.matches(s), `${row('openai')} > .b`), 'back on Add'); await press(`${row('openai')} > .b`); await there('.cn-k input'); await wait(80)
  await p.key('Enter'); await sees('/Paste your key first/')
  await p.type('made-up-wrong-key'); await p.key('Enter'); await sees('/doesn’t accept this key/'); await snap('wrong-key')
  assert.ok(await p.run(() => document.activeElement?.matches('.cn-k input')), 'back in the box')
  await p.run(() => { document.querySelector('.cn-k input').value = '' }); await p.type('made-up-test-key-0123456789'); await p.key('Enter')
  await there(`.pl-det${row('openai')} .cn-lim`, 'its choices'); assert.match(await flat('.pl-meta'), /App · Ready/)
  assert.equal(await p.run(() => document.documentElement.outerHTML.includes('made-up-test-key') || JSON.stringify({ ...localStorage, ...sessionStorage }).includes('made-up-test-key')), false, 'the key stays nowhere in the page')
  console.log('ok a key is added, and stays nowhere in the page')

  // What is left and what was used stand in the list; the rest is on the page of each.
  await list('connected'); await snap('page')
  assert.match(await flat(row('openrouter')), /12\.50 left on this key · \$3\.40 of \$20\.00 used this month Ready/); assert.match(await flat(row('elevenlabs')), /27,500 credits left · 2,140 credits used this month/)
  await open('openrouter'); await wait(200); await snap('openrouter')
  assert.match(await flat('.pl-det'), /Pictures are made with[\s\S]*OpenCode, Codex[\s\S]*\$3\.40 of \$20\.00/); assert.equal(await p.run(() => document.querySelectorAll('.cn-np').length), 0, 'nothing about prices when all are known')
  await named('.pl-det .drop > .b', '8 models'); await there('.cn-pl .mi'); await snap('models')
  await p.type('llama'); await until(p, `document.querySelectorAll('.cn-pl .mi').length === 1`, 'the search'); await press('.cn-pl .mi'); await p.key('Escape'); await sees('/9 models/'); assert.ok(await p.run(() => !!document.querySelector('.pl-det')), 'Esc only closed the choices')
  await back(); await open('elevenlabs'); await named('.pl-det .drop > .b', 'Alice'); await there('.cn-pl .mi'); await snap('voices')
  await named('.cn-pl .mi', 'George'); await until(p, `/George/.test(document.querySelector('.pl-det').innerText)`, 'the voice')
  // Your own limit: under what was used it's simply there, and once it's reached both the list and the page say so.
  const limit = async (n) => { await p.run(() => { const e = document.querySelector('.cn-lim input'); e.focus(); e.select() }); await p.type(n); await p.key('Enter') }
  await limit('5000'); await sees('/2,140 credits of 5,000 credits/'); await limit('2000'); await sees('/Your limit is reached/'); await snap('limit-reached'); await back()
  assert.match(await flat('[aria-label="Needs attention"]'), /ElevenLabs[\s\S]*Your limit is reached[\s\S]*2,140 credits of 2,000 credits this month[\s\S]*Change it/); await snap('limit-reached-list')
  await named(`${row('elevenlabs')} .b`, 'Change it'); await there('.cn-lim input')
  await named('.pl-end .b', 'Remove'); await sees('/takes your key out of/'); await snap('remove'); assert.ok(await p.run(() => /Keep it/.test(document.activeElement.innerText)), 'Keep it has the keys'); await named('.dialog .b', 'Remove ElevenLabs'); await until(p, `/With your own key/.test(document.querySelector('.pl-meta')?.innerText)`, 'it is gone')
  await list('connected&noprice'); assert.match(await flat(row('openrouter')), /3 requests without a known price/); await open('openrouter'); assert.match(await flat('.cn-np'), /3 requests this month gave no price[\s\S]*They aren’t counted here/); await snap('no-price')
  await list('connecttrouble'); assert.match(await flat('[aria-label="Needs attention"]'), /OpenAI[\s\S]*Doesn’t work[\s\S]*no credit left at OpenAI/); await snap('trouble')
  await named(`${row('openai')} .b`, 'Check again'); await until(p, `/Ready/.test(document.querySelector('[aria-label="Apps"] [data-service=openai]')?.innerText)`, 'it works again')
  // Nothing of the agents themselves: then these are what there is to add.
  await list('noplugs'); await sees('/Give your agents more to work with/'); assert.equal(await p.run(() => document.querySelectorAll('.sv').length), 3); await snap('page-nothing')
  // Small windows and large text.
  for (const [w, zoom] of [[480, 1], [900, 2]]) for (const q of ['connected&noprice', 'x=1']) {
    await p.size(1440, 900); await p.open(`?full&still&${q}`); await there('.side-plugins'); await press('.side-plugins'); await there('.sv'); await p.size(w, 800); if (zoom > 1) await p.run(() => { const s = document.createElement('style'); s.textContent = ':root { font-size: 12.5% !important }'; document.head.append(s); dispatchEvent(new Event('resize')) }); await wait(300); await snap(`list-${q[0]}-${w}-${zoom}`)
    const fits = () => p.run(() => document.documentElement.scrollWidth <= innerWidth && [...document.querySelectorAll('.pl-screen')].every((e) => e.scrollWidth <= e.clientWidth)); assert.ok(await fits(), `the list at ${w}, ${zoom} times`)
    await open('openrouter'); await wait(200); assert.ok(await fits(), `the page at ${w}, ${zoom} times`); await snap(`one-${q[0]}-${w}-${zoom}`)
  }
  await p.size(1440, 900)
  console.log('ok models, a voice, a limit, what has no price, trouble and removing')

  // From the settings: every old word leads there.
  await p.open('?full&still&connected'); await there('.side-b .nav'); await named('.side-b .nav', 'Settings'); await there('.set-find input'); assert.equal(await p.run(() => [...document.querySelectorAll('.side-l .nav')].some((b) => /^Connections/.test(b.innerText))), false)
  const look = async (t) => { await p.run(() => { const e = document.querySelector('.set-find input'); e.focus(); e.select() }); await p.type(t); await wait(150); return p.run(() => [...document.querySelectorAll('.set-in .ln.to b')].map((b) => b.innerText)) }
  assert.deepEqual((await look('connections')).slice(0, 4), ['Apps, skills and plugins of your agents', 'Pictures with OpenAI', 'Pictures and models of OpenRouter', 'Reading aloud with ElevenLabs'])
  assert.ok((await look('mcp server')).includes('Apps, skills and plugins of your agents')); await look('elevenlabs'); await named('.set-in .ln.to', 'Reading aloud'); await there(`.pl-det${row('elevenlabs')}`, 'its page')
  console.log('ok found from the settings')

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
  await harbour('making&makingcut'); await sees('/Savrion closed before this was done/'); await until(p, `document.querySelectorAll('.mk-no .b').length === 4`, 'each says so, a moment apart')
  // Without motion.
  await p.media({ 'prefers-reduced-motion': 'reduce' }); await harbour('making'); await there('.mk-tiles'); await wait(300); assert.ok(!(await moves('.mk-tiles')).some(Boolean), 'it stands still'); assert.ok(await p.run(() => { const c = document.querySelector('.mk-tiles canvas'), t = document.createElement('canvas'); t.width = 200; t.height = 200; const x = t.getContext('2d'); x.drawImage(c, 0, 0, 200, 200); return x.getImageData(0, 0, 200, 200).data.some((v, i) => i % 4 === 3 && v > 60) }), 'and there is something to see'); await snap('making-still', [{ name: 'prefers-reduced-motion', value: 'reduce' }]); await p.media({}); await p.size(1440, 900)
  console.log('ok stopped, failed, cut off and without motion')

  // Without a connection.
  await p.open('?full&still'); await there('.nav.task'); assert.equal(await p.run(() => /ElevenLabs|OpenRouter/.test(document.body.innerText)), false)
  console.log('ok nothing of it without a connection')
})
