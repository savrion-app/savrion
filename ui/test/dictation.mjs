// Speaking a message, without a browser and without a microphone: the sound, the microphone and the program are made up here.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { createServer } from 'vite'

const keep = new Map(), docs = {}
Object.assign(globalThis, {
  localStorage: { getItem: (k) => keep.get(k) ?? null, setItem: (k, v) => keep.set(k, v), removeItem: (k) => keep.delete(k), clear: () => keep.clear() },
  location: { search: '' }, window: globalThis, innerWidth: 1440, innerHeight: 900, getComputedStyle: () => ({ fontSize: '13px' }), matchMedia: () => ({ matches: false, addEventListener() {} }),
  addEventListener(k, f) { (docs[k] ??= []).push(f) }, removeEventListener() {}, requestAnimationFrame: (f) => setTimeout(f),
  document: { hidden: false, baseURI: 'http://x/', body: {}, documentElement: { dataset: {}, style: { setProperty() {}, getPropertyValue: () => '' }, toggleAttribute() {} }, addEventListener(k, f) { (docs[k] ??= []).push(f) }, querySelector: () => null, querySelectorAll: () => [] },
})
let refuse = null, tracks = [], node = null, order = [], opens = null
// `way`: sound that was heard already and is still on its way to the page. `mute`: the part next to the page says nothing anymore.
let way = [], mute = false
Object.defineProperty(globalThis, 'navigator', { configurable: true, value: { language: 'nl-NL', languages: ['nl-NL', 'en'], platform: 'Win32', mediaDevices: {
  addEventListener() {}, enumerateDevices: async () => [{ kind: 'audioinput' }],
  getUserMedia: async () => { order.push('microphone'); await opens; if (refuse) throw Object.assign(new Error('no'), { name: refuse }); const t = { on: true, stop() { t.on = false } }; tracks.push(t); return { getTracks: () => [t], getAudioTracks: () => [t] } },
} } })
globalThis.AudioContext = class { sampleRate = 16_000; destination = {}; audioWorklet = { addModule: async () => { order.push('listener') } }; async resume() {} async close() {} createMediaStreamSource() { return { connect: (n) => n } } }
globalThis.AudioWorkletNode = class { constructor() { node = this; const port = this.port = { postMessage: () => { if (!mute) setTimeout(() => { for (const p of [...way.splice(0), new Int16Array(3)]) port.onmessage({ data: { part: p, loud: 0.1, last: p.length < 800 } }) }) } } } connect() {} }

const vite = await createServer({ configFile: false, server: { middlewareMode: true, ws: false, watch: null }, appType: 'custom', logLevel: 'error', optimizeDeps: { noDiscovery: true } })
const load = (f) => vite.ssrLoadModule('/src/' + f)
test.after(() => vite.close())
const store = await load('store.ts'), d = await load('dictation.ts'), { fitted, mic } = await load('mic.ts')
const soon = () => new Promise((r) => setTimeout(r, 5))

// The desktop window, made up.
const asked = [], sent = []
let hear = null, tell = null, refused = null, deaf = false
const says = { can: true, mic: true, settings: true, getting: null, trouble: null, models: [{ id: 'parakeet', size: 486_280_096, here: true }, { id: 'whisper', size: 193_749_056, here: false }] }
const link = new Proxy({
  dictation: async (what) => { asked.push(what.do); return says }, onDictation: (f) => { tell = f },
  listen: async (id, speaks, f) => { asked.push(`listen ${id} ${speaks}`); if (refused) throw refused; hear = f },
  sound: async (part) => { if (deaf) throw 'Nobody listens anymore'; sent.push(part) },
}, { get: (o, k) => o[k] ?? (k === 'then' ? undefined : () => {}) })

test('words fit between what was there', () => {
  assert.equal(fitted('', ' Hello. ', ''), 'Hello.')
  assert.equal(fitted('Look at this:', 'the button', ''), ' the button')
  assert.equal(fitted('Look at ', 'the button', 'please'), 'the button ')
  assert.equal(fitted('one', 'two', ', three'), ' two')
  assert.equal(fitted('(', 'two', ')'), 'two')
  assert.equal(fitted('a\n', 'two', '\nb'), 'two')
  assert.equal(fitted('a', '  ', 'b'), '')
})

test('a language gets the model that knows it', () => {
  assert.equal(d.usual(['nl-NL', 'en']), 'nl'); assert.equal(d.usual(['nb-NO']), 'no'); assert.equal(d.usual(['xx', 'de']), 'de'); assert.equal(d.usual([]), 'en')
  assert.equal(d.modelFor({ language: 'nl', small: false }), 'parakeet'); assert.equal(d.modelFor({ language: 'nl', small: true }), 'whisper'); assert.equal(d.modelFor({ language: 'ja', small: false }), 'whisper')
  assert.equal(new Set(d.languages).size, d.languages.length)
  for (const l of d.languages) assert.notEqual(d.languageName(l), l, `${l} has a name`)
  assert.equal(new Set(d.languages.map(d.languageName)).size, d.languages.length, 'two languages never look the same in the list')
  assert.equal(d.sizeOf(486_280_096), '486 MB'); assert.equal(d.sizeOf(193_749_056), '194 MB')
})

test('time, and what went wrong, in plain words', () => {
  assert.equal(d.spokenTime(0), '0:00'); assert.equal(d.spokenTime(65_900), '1:05'); assert.equal(d.spokenTime(3_600_000), '60:00')
  assert.equal(d.whyNot({ name: 'NotAllowedError' }), 'denied'); assert.equal(d.whyNot({ name: 'NotFoundError' }), 'none'); assert.equal(d.whyNot({ name: 'NotReadableError' }), 'busy'); assert.equal(d.whyNot(null), 'broken')
  assert.equal(d.trouble('denied', false, true).do, 'settings'); assert.equal(d.trouble('denied', false, false).do, 'again')
  assert.match(d.trouble('broken', true, true).text, /in the box/); assert.doesNotMatch(d.trouble('broken', false, true).text, /in the box/)
})

test('the part next to the page makes whole numbers of 50 ms and says how loud', () => {
  let made, posts = []
  new Function('AudioWorkletProcessor', 'registerProcessor', readFileSync(new URL('../public/listen.js', import.meta.url), 'utf8'))(class { port = { postMessage: (m) => posts.push(m) } }, (_, c) => { made = new c() })
  for (let i = 0; i < 13; i++) assert.equal(made.process([[new Float32Array(128).fill(i % 2 ? 0.5 : -2)]]), true)
  assert.equal(posts.length, 2); assert.equal(posts[0].part.length, 800)
  assert.equal(posts[0].part[0], -32767, 'too loud is cut off'); assert.equal(posts[0].part[128], 16384)
  assert.ok(posts[0].loud > 0.5 && posts[0].loud <= 1)
  assert.equal(made.process([[]]), true, 'no sound yet')
  // The end comes with what there is of the next part, once.
  made.port.onmessage({ data: 'end' }); made.port.onmessage({ data: 'end' }); assert.equal(posts.length, 3); assert.equal(posts[2].last, true); assert.equal(posts[2].part.length, 13 * 128 - 1600); assert.equal(made.process([[new Float32Array(128)]]), false)
   assert.deepEqual([...d.joined([new Int16Array([1]), new Int16Array([-2, 256])])], [1, 0, 254, 255, 0, 1])
})

test('speaking a message', async (t) => {
  store.use(link)
  d.begin(); await soon()
  assert.equal(mic.can, true, 'the button is there')
  const got = [], press = (key) => mic.press('box', (w) => got.push(w), key), part = (loud = 0.1) => node.port.onmessage({ data: { part: new Int16Array(800).fill(7), loud } })
  const fresh = () => { d.cancel(); asked.length = sent.length = got.length = 0; tracks = []; refuse = refused = hear = null }

  await t.test('the first time it asks before anything opens', () => {
    press(); assert.equal(mic.is, 'card'); assert.equal(tracks.length, 0)
    press(); assert.equal(mic.is, null, 'again closes it')
  })
  d.choose({ language: 'nl', small: false })
  await t.test('stop writes it down where you were', async () => {
    fresh(); press(); assert.equal(mic.is, 'busy'); await soon()
    assert.equal(d.talk.phase.is, 'listening'); assert.ok(asked.includes('listen parakeet nl')); assert.ok(asked.indexOf('mic') < asked.indexOf('listen parakeet nl'))
    for (let i = 0; i < 6; i++) part()
    await soon(); press(); await soon()
    assert.equal(d.talk.phase.is, 'writing'); assert.equal(tracks[0].on, false, 'the microphone is closed at once')
    assert.deepEqual(sent.map((p) => p.length), [6400, 3206], 'all of it, in order'); assert.equal(asked.at(-1), 'end')
    hear({ is: 'words', text: ' First. ' }); hear({ is: 'words', text: 'Second.' }); assert.deepEqual(got, [], 'not in pieces')
    hear({ is: 'done' }); assert.deepEqual(got, ['First. Second.']); assert.equal(mic.is, null)
  })
  await t.test('what was said right before Stop still arrives, and the first word is heard', async () => {
    // The page was busy: 0.4 seconds were heard and hadn't come yet when you pressed Stop.
    fresh(); press(); await soon(); part(); way = Array.from({ length: 8 }, () => new Int16Array(800).fill(9)); press(); assert.equal(tracks[0].on, false, 'the microphone is closed at once')
    await soon(); await soon(); assert.equal(sent.reduce((n, p) => n + p.length, 0), 9 * 1600 + 6); assert.equal(asked.at(-1), 'end'); assert.equal(asked.filter((x) => x === 'end').length, 1)
    // Cancelled meanwhile, nothing goes out.
    fresh(); press(); await soon(); way = [new Int16Array(800)]; press(); d.cancel(); await soon(); assert.equal(sent.length, 0); assert.ok(!asked.includes('end'))
    // What takes the sound is ready before the microphone is.
    fresh(); order = []; let open; opens = new Promise((r) => { open = r }); press(); await soon(); assert.deepEqual(order.toSorted(), ['listener', 'microphone']); open(); opens = null; await soon(); assert.equal(d.talk.phase.is, 'listening')
    // The part next to the page is gone: it ends all the same.
    const wait = globalThis.setTimeout; fresh(); press(); await soon(); part(); mute = true; globalThis.setTimeout = (f, ms) => wait(f, ms === 3000 ? 1 : ms); try { press(); await soon(); await soon() } finally { mute = false; globalThis.setTimeout = wait }
    assert.deepEqual(sent.map((p) => p.length), [1600]); assert.equal(asked.at(-1), 'end')
  })
  await t.test('cancel throws it away', async () => {
    fresh(); press(); await soon(); part(); const late = hear; d.cancel(); await soon()
    assert.equal(tracks[0].on, false); assert.ok(asked.includes('cancel')); late({ is: 'words', text: 'No' }); late({ is: 'done' }); assert.deepEqual(got, []); assert.equal(mic.is, null)
  })
  await t.test('cancelled while the microphone opens, it closes again', async () => {
    fresh(); press(); d.cancel(); await soon(); assert.ok(tracks.every((x) => !x.on)); assert.equal(mic.is, null); assert.ok(!asked.includes('listen parakeet nl'))
  })
  await t.test('no permission, nothing heard, and a program that stops', async () => {
    fresh(); refuse = 'NotAllowedError'; press(); await soon(); assert.deepEqual(d.talk.phase, { is: 'trouble', why: 'denied', some: false })
    fresh(); press(); await soon(); press(); await soon(); hear({ is: 'done' }); assert.equal(d.talk.phase.why, 'silent')
    fresh(); press(); await soon(); hear({ is: 'words', text: 'Half' }); hear({ is: 'failed', why: 'broken' })
    assert.deepEqual(d.talk.phase, { is: 'trouble', why: 'broken', some: true }); assert.deepEqual(got, ['Half'], 'what was said is kept'); assert.equal(tracks[0].on, false)
    fresh(); refused = 'model'; press(); await soon(); assert.equal(d.talk.phase.why, 'model'); assert.equal(tracks[0].on, false)
  })
  await t.test('taken away by another window or without its model, it closes the microphone', async () => {
    for (const [why, says, next] of [['elsewhere', /another window.*in the box/, 'again'], ['removed', /model was removed.*in the box/, 'get']]) {
      fresh(); press(); await soon(); part(); hear({ is: 'words', text: 'Half' }); hear({ is: 'failed', why })
      assert.equal(tracks[0].on, false, why); assert.deepEqual(got, ['Half']); assert.deepEqual(d.talk.phase, { is: 'trouble', why, some: true }); assert.match(d.trouble(why, true, true).text, says); assert.equal(d.trouble(why, true, true).do, next)
    }
    // Also when nothing says so: its sound is refused.
    fresh(); press(); await soon(); deaf = true; try { for (let i = 0; i < 4; i++) part(); await soon() } finally { deaf = false }
    assert.equal(tracks[0].on, false, 'closed at once'); await new Promise((r) => setTimeout(r, 250)); assert.equal(d.talk.phase.why, 'broken')
    // The reason that comes a moment later is the one that counts.
    fresh(); press(); await soon(); deaf = true; try { for (let i = 0; i < 4; i++) part(); await soon(); hear({ is: 'failed', why: 'elsewhere' }) } finally { deaf = false }
    await new Promise((r) => setTimeout(r, 250)); assert.equal(d.talk.phase.why, 'elsewhere')
  })
  await t.test('held down it listens until you let go, and a short press leaves it on', async () => {
    const key = (k, timeStamp, repeat = false) => docs[k].forEach((f) => f({ timeStamp, repeat, key: 's' })), now = Date.now
    fresh(); key('keydown', 1000); press(true); await soon()
    // A busy page hears two seconds later that the key came up. It was still a short press.
    Date.now = () => now() + 2000; try { key('keyup', 1080) } finally { Date.now = now }
    assert.equal(d.talk.phase.is, 'listening')
    fresh(); key('keydown', 5000); press(true); await soon(); key('keydown', 6400, true); key('keyup', 6500)
    assert.equal(d.talk.phase.is, 'writing')
  })
  await t.test('a microphone whose sound never starts says so and closes', async () => {
    const { resume } = AudioContext.prototype, wait = globalThis.setTimeout
    fresh(); AudioContext.prototype.resume = () => new Promise(() => {}); globalThis.setTimeout = (f, ms) => wait(f, ms === 10_000 ? 1 : ms)
    try { press(); await soon(); await soon() } finally { AudioContext.prototype.resume = resume; globalThis.setTimeout = wait }
    assert.deepEqual(d.talk.phase, { is: 'trouble', why: 'busy', some: false }); assert.ok(tracks.length && tracks.every((x) => !x.on))
  })
  await t.test('a pulled out microphone and a window put away keep the words', async () => {
    fresh(); press(); await soon(); tracks[0].onended(); assert.equal(d.talk.phase.is, 'writing')
    fresh(); press(); await soon(); document.hidden = true; docs.visibilitychange.forEach((f) => f()); document.hidden = false; assert.equal(d.talk.phase.is, 'writing')
  })
  await t.test('leaving the chat stops, and the words still come', async () => {
    fresh(); press(); await soon(); mic.leave(); assert.equal(d.talk.phase.is, 'writing'); hear({ is: 'words', text: 'Late' }); hear({ is: 'done' }); assert.deepEqual(got, ['Late'])
  })
  await t.test('without a microphone there is no button', async () => {
    fresh(); tell({ ...says, mic: false }); await soon(); assert.equal(mic.can, false)
    tell({ ...says, mic: null }); await soon(); assert.equal(mic.can, true, 'where only the page can tell')
    tell({ ...says, can: false }); await soon(); assert.equal(mic.can, false, 'the program is missing')
  })
})
