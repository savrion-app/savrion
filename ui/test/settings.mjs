// Every colour stays readable, the settings survive rubbish, and your own keys do what they should.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { test } from 'node:test'
import { createServer } from 'vite'

const root = { dataset: {}, style: { setProperty() {}, getPropertyValue: () => '' }, offsetWidth: 0, toggleAttribute() {} }, heard = {}
Object.assign(globalThis, {
  localStorage: { getItem: () => null, setItem() {}, removeItem() {} }, location: { search: '' }, window: globalThis, innerWidth: 1440, innerHeight: 900,
  document: { hidden: true, documentElement: root, body: {}, querySelector: () => null },
  getComputedStyle: () => ({ fontSize: '13px' }), matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener: (n, f) => { heard[n] = f }, dispatchEvent() {}, requestAnimationFrame: (f) => setTimeout(f),
  KeyboardEvent: class { constructor(type, o) { Object.assign(this, o) } },
})
// The keys below are the ones on Windows and Linux. Node reports the system it runs on, so name it here.
Object.defineProperty(globalThis, 'navigator', { value: { platform: 'Win32' }, configurable: true })
const vite = await createServer({ configFile: false, server: { middlewareMode: true, ws: false, watch: null }, appType: 'custom', logLevel: 'error', optimizeDeps: { noDiscovery: true } })
const t = { ...await vite.ssrLoadModule('/src/theme.ts'), ...await vite.ssrLoadModule('/src/themeset.ts') }
// The settings read the glass by themselves when it is on, so it is there before the server closes.
await vite.ssrLoadModule('/src/glass.ts')
const glass = await vite.ssrLoadModule('/src/still-draw.ts')
test.after(() => vite.close())
const skins = ['dark', 'light', 'black', 'nebula', 'fjord', 'moss', 'paper']

const accents = [...t.accentNames, ...Array.from({ length: 360 }, (_, i) => i)]
test('text can be read with every accent, in dark and light', () => {
  let least = 21
  for (const skin of skins) for (const a of accents) {
    const day = skin === 'light' || skin === 'paper', c = t.colours(a, day, skin), g = t.grounds[skin], say = `${a} ${skin}`
    for (const x of ['p', 'bg', 'r', 'h', 'qa', 'f']) { const n = t.contrast(c['--ion'], g[x]); least = Math.min(least, n); assert.ok(n >= 4.5, `links, ${say}, on ${x}: ${n}`) }
    const [r, gr, b, share] = c['--sel'].match(/[\d.]+/g).map(Number)
    for (const x of ['p', 'bg', 'r', 'qa']) for (const w of ['t', 's']) { const n = t.contrast(g[w], t.over(`${r},${gr},${b}`, share, g[x])); least = Math.min(least, n); assert.ok(n >= 4.5, `selected words, ${say}, ${w} on ${x}: ${n}`) }
    assert.ok(t.contrast(c['--ink'], c['--logo-2']) >= 3, `the arrow on the send button, ${say}`)
  }
  console.log(`the lowest contrast of text is ${least.toFixed(2)}`)
})
test('the grounds are the ones of tokens.css', () => {
  const css = readFileSync(join(import.meta.dirname, '../src/tokens.css'), 'utf8'), at = css.search(/\[data-theme="?light"?\]\s*\{/)
  assert.ok(at > 0)
  const of = (s, k) => new RegExp(`--${k}:\\s*(#[0-9a-fA-F]{3,6})`).exec(s)?.[1].toUpperCase().replace(/^#(.)(.)(.)$/, '#$1$1$2$2$3$3')
  const block = (sel) => { const i = css.indexOf(sel); assert.ok(i > 0, sel); return css.slice(i, css.indexOf('}', i)) }
  for (const [name, s] of [['dark', css.slice(0, at)], ['light', css.slice(at, css.indexOf('}', at))], ...['black', 'nebula', 'fjord', 'moss', 'paper'].map((x) => [x, block(`:root[data-skin=${x}]`)])]) for (const [k, v] of Object.entries(t.grounds[name])) assert.equal(of(s, k), v, `${name} --${k}`)
})
test('grey text stays readable at every contrast, on every ground', () => {
  const css = readFileSync(join(import.meta.dirname, '../src/tokens.css'), 'utf8'), val = (sel, k) => new RegExp(`--${k}:\\s*(#[0-9a-fA-F]{6})`).exec(css.slice(css.indexOf(sel), css.indexOf('}', css.indexOf(sel))))?.[1]
  const high = { dark: [':root[data-contrast=high]'], light: [':root[data-theme=light][data-contrast=high]'] }, soft = { dark: ':root[data-contrast=soft]', light: ':root[data-theme=light][data-contrast=soft]' }
  for (const skin of skins) {
    const day = skin === 'light' || skin === 'paper' ? 'light' : 'dark', g = t.grounds[skin]
    for (const x of ['p', 'bg', 'r', 'h', 'qa', 'f']) {
      for (const k of ['s', 'd']) {
        const c = val(high[day][0], k); assert.ok(t.contrast(c, g[x]) >= 4.5, `high ${skin} --${k} on ${x}`)
        const own = val(skin === 'dark' ? ':root {' : skin === 'light' ? ':root[data-theme=light] {' : `:root[data-skin=${skin}]`, k) ?? val(day === 'dark' ? ':root {' : ':root[data-theme=light] {', k)
        assert.ok(t.contrast(c, g[x]) > t.contrast(own, g[x]), `high is clearer than normal: ${skin} --${k} on ${x}`)
      }
      assert.ok(t.contrast(val(soft[day], 't'), g[x]) >= 7, `soft ${skin} text on ${x}`)
    }
  }
})
test('Dark and Black look the same with and without glass', () => {
  const css = readFileSync(join(import.meta.dirname, '../src/tokens.css'), 'utf8'), vals = (sel) => { const i = css.indexOf(sel); assert.ok(i >= 0, sel); return Object.fromEntries([...css.slice(i, css.indexOf('}', i)).matchAll(/--(\w+):\s*(#[0-9a-fA-F]{6})/g)].map((m) => [m[1], m[2]])) }
  const dark = vals(':root {'), black = { ...dark, ...vals(':root[data-skin=black]') }
  for (const [k, v] of Object.entries(vals(':root[data-glass]'))) for (const x of [dark, black]) assert.equal(x[k], v, `--${k}`)
})
test('on glass, text can be read on any picture, in every theme', () => {
  const css = readFileSync(join(import.meta.dirname, '../src/tokens.css'), 'utf8'), vals = (sel) => Object.fromEntries([...css.slice(css.indexOf(sel), css.indexOf('}', css.indexOf(sel))).matchAll(/--(\w+):\s*(#[0-9a-fA-F]{6})/g)].map((m) => [m[1], m[2]]))
  const base = { dark: vals(':root {'), light: vals(':root[data-theme=light] {') }, on = { dark: vals(':root[data-glass]'), light: vals(':root[data-theme=light][data-glass]') }, hex = (r, g, b) => '#' + [r, g, b].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')
  const pictures = { white: () => [255, 255, 255], black: () => [0, 0, 0], noise: () => [0, 0, 0].map(() => Math.floor(Math.random() * 256)), neon: (i) => [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 0], [0, 255, 255], [255, 0, 255]][i % 6], half: (i) => (i % 2 ? [255, 255, 255] : [0, 0, 0]), spot: (i) => (i % 97 ? [12, 16, 40] : [255, 240, 200]) }
  let least = 21
  for (const skin of skins) {
    const day = skin === 'light' || skin === 'paper', way = day ? 'light' : 'dark', text = { ...base[way], ...on[way] }, ground = [1, 3, 5].map((i) => parseInt(t.grounds[skin].p.slice(i, i + 2), 16))
    for (const [name, f] of Object.entries(pictures)) for (const share of [0.05, 0.35, 0.7, 1]) {
      const from = new Uint8ClampedArray(4 * 600), out = new Uint8ClampedArray(4 * 600)
      for (let i = 0; i < 600; i++) from.set([...f(i), 255], i * 4)
      glass.tame(from, day); glass.mix(out, from, ground, share)
      // The deepest layer that a row may lie on it, as in glass.css: 10% white, or 8% black.
      for (let i = 0; i < out.length; i += 4) for (const layer of [0, day ? 0.08 : 0.1]) {
        const g = t.over(day ? '#000000' : '#FFFFFF', layer, hex(out[i], out[i + 1], out[i + 2]))
        for (const k of ['t', 's', 'd', 'grn', 'red', 'blu', 'vio']) { const n = t.contrast(text[k], g); least = Math.min(least, n); assert.ok(n >= 4.5, `${skin}, ${name} at ${share * 100}%: --${k} on ${g}: ${n.toFixed(2)}`) }
      }
    }
    for (const a of accents) assert.ok(t.contrast(t.colours(a, day, skin, true)['--ion'], t.glassGrounds[way]) >= 4.5, `links on glass, ${a} ${skin}`)
  }
  console.log(`the lowest contrast on glass is ${least.toFixed(2)}`)
})
test('a picture with a bright spot keeps its shapes', () => {
  // A white and a grey half must not become the same.
  const d = new Uint8ClampedArray(4 * 100); for (let i = 0; i < 100; i++) d.set(i < 50 ? [250, 250, 250, 255] : [120, 120, 120, 255], i * 4)
  glass.tame(d, false); assert.ok(d[0] > d[4 * 60] + 12, `${d[0]} and ${d[4 * 60]}`)
})
test('code colours can be read on every ground of code, in every theme', () => {
  for (const skin of skins) {
    const day = skin === 'light' || skin === 'paper' ? 'light' : 'dark', g = t.grounds[skin]
    for (const [k, c] of Object.entries(t.syntax[day])) for (const on of [g.p, g.r, g.qa, g.bg, ...t.codeGrounds[day]]) assert.ok(t.contrast(c, on) >= 4.5, `${skin} ${k} ${c} on ${on}: ${t.contrast(c, on).toFixed(2)}`)
  }
})
test('glass starts at ten percent and keeps saved choices', () => {
  assert.equal(t.standard.glass, 10)
  assert.equal(t.clean({}).glass, 10)
  for (const glass of [0, 5, 30, 100]) assert.equal(t.clean({ glass }).glass, glass)
})
test('whatever was saved, the app starts', () => {
  for (const x of [null, 1, 'x', [], { keys: 5 }, { accent: 'red', text: 900, chat: "a';}", rows: {}, glass: 900, back: 'x', icon: 'red', logo: 'javascript:alert(1)', keys: { none: 'Ctrl Q', stop: 'Q', new: 7 } }]) assert.deepEqual(t.clean(x), t.standard)
  const good = { ...t.standard, accent: 200, text: 16, chat: 'Segoe UI', theme: 'paper', planet: 'both', glass: 35, back: 'own', battery: false, logo: 'data:image/webp;base64,AAAA', logoName: 'mine.svg', icon: 'none', contrast: 'high', corners: 'round', times: 'clock', hours: '12', syntax: 'few', keys: { new: 'Ctrl Q', side: '' } }
  assert.deepEqual(t.clean(JSON.parse(JSON.stringify(good))), good)
  // From before the planet had three places.
  assert.deepEqual([true, false].map((planet) => t.clean({ planet }).planet), ['start', 'off'])
})
const key = (k, o = {}) => ({ key: k, code: '', ctrlKey: false, altKey: false, shiftKey: false, ...o }), by = (id) => t.shortcuts.find((s) => s.id === id)
test('keys get the name that is on them', () => {
  for (const [e, name] of [[key('m', { ctrlKey: true, shiftKey: true }), 'Ctrl Shift M'], [key('-', { ctrlKey: true }), 'Ctrl −'], [key('ArrowLeft', { altKey: true }), 'Alt ←'], [key('?', { shiftKey: true }), '?'], [key('!', { code: 'Digit1', ctrlKey: true, shiftKey: true }), 'Ctrl Shift 1'], [key('F7', { shiftKey: true }), 'Shift F7'], [key('Control', { ctrlKey: true }), '']]) assert.equal(t.pressedKeys(e), name)
})
test('the clock changes at once, and automatic follows this computer', async () => {
  const { timeAt } = await vite.ssrLoadModule('/src/times.ts'), nine = 21 * 60
  t.begin({ read: () => t.standard, write() {} }); let drawn = 0; const off = t.sSettings.sub(() => drawn++)
  t.toldHours('24'); assert.equal(timeAt(nine), '21:00'); assert.equal(drawn, 1)
  t.toldHours('24'); assert.equal(drawn, 1, 'the same answer draws nothing')
  t.change({ hours: '12' }); assert.match(timeAt(nine), /9:00/); t.toldHours('12'); t.change({ hours: '24' }); assert.equal(timeAt(nine), '21:00')
  t.change({ hours: 'auto' }); assert.match(timeAt(nine), /(^|\D)9:00/); t.toldHours(null); off()
})
test('keys that cannot work are refused, and the standard ones are not', () => {
  assert.match(t.refused(by('new'), 'Ctrl C'), /Windows/); assert.equal(t.refused(by('new'), 'Ctrl C', 'Linux x86_64'), 'Reserved shortcut (Ctrl C)'); assert.equal(t.refused(by('new'), 'Ctrl C', 'MacIntel'), 'Reserved shortcut (Cmd C)'); assert.match(t.refused(by('new'), 'Esc'), /fixed/); assert.match(t.refused(by('new'), 'Q'), /Ctrl or Alt/)
  assert.equal(t.refused(by('read'), 'Q'), null); assert.equal(t.refused(by('new'), 'Ctrl Q'), null)
  for (const s of t.shortcuts) { if (!s.fixed) assert.equal(t.refused(s, s.k), null, s.t); assert.deepEqual(t.sameKeys(s), [], s.t) }
})
test('nine keys for the chats in the sidebar change together', () => {
  const s = by('chats'); assert.equal(t.asKeys(s, 'Alt Shift 4'), 'Alt Shift 1 to Alt Shift 9'); assert.equal(t.asKeys(s, 'Ctrl Q'), null); assert.equal(t.asKeys(s, '5'), null); assert.equal(t.asKeys(by('new'), 'Ctrl 5'), 'Ctrl 5')
  for (const [keys, k, yes] of [[s.k, 'Ctrl 1', true], [s.k, 'Ctrl 9', true], [s.k, 'Ctrl 0', false], [s.k, 'Alt 3', false], ['Alt 1 to Alt 4', 'Alt 5', false], ['Ctrl J', 'Ctrl J', true], ['', '', true]]) assert.equal(t.holds(keys, k), yes, `${keys}, ${k}`)
  const press = (e) => { const out = { stopped: false, sent: null }; heard.keydown({ ...e, isTrusted: true, isComposing: false, repeat: false, getModifierState: () => false, target: { closest: () => null, tagName: 'BODY', dispatchEvent: (x) => { out.sent = x } }, preventDefault() {}, stopImmediatePropagation: () => { out.stopped = true } }); return out }
  t.begin({ read: () => ({ ...t.standard, keys: { chats: 'Alt Shift 1 to Alt Shift 9' } }), write() {} })
  const four = press(key('$', { code: 'Digit4', altKey: true, shiftKey: true })); assert.equal(four.sent.key, '4'); assert.ok(four.sent.ctrlKey && !four.sent.altKey && !four.sent.shiftKey)
  assert.deepEqual(press(key('4', { code: 'Digit4', ctrlKey: true })), { stopped: true, sent: null }, 'the old keys do nothing')
  // One of the nine for something else: that one wins, and both rows say so.
  t.begin({ read: () => ({ ...t.standard, keys: { new: 'Ctrl 5' } }), write() {} })
  assert.equal(press(key('5', { code: 'Digit5', ctrlKey: true })).sent.key, 'n'); assert.deepEqual(press(key('6', { code: 'Digit6', ctrlKey: true })), { stopped: false, sent: null })
  assert.deepEqual([t.sameKeys(by('chats')).map((x) => x.id), t.sameKeys(by('new')).map((x) => x.id)], [['new'], ['chats']])
})
test('what Enter does while an agent works is kept, and Alt Enter is called what it then does', () => {
  assert.equal(t.standard.enter, 'step'); assert.equal(t.clean({ enter: 'x' }).enter, 'step'); assert.equal(by('done').t, 'Send when the task is done')
  t.begin({ read: () => ({ ...t.standard, enter: 'done' }), write() {} }); assert.equal(by('done').t, 'Send after this step')
})
test('your keys take the place of the standard ones, and two the same are found', () => {
  t.begin({ read: () => ({ ...t.standard, keys: { new: 'Ctrl Q', side: 'Ctrl J', panel: '' } }), write() {} })
  assert.deepEqual(t.sameKeys(by('next')).map((s) => s.id), ['side'])
  const press = (e) => { const out = { stopped: false, sent: null }; heard.keydown({ ...e, isTrusted: true, isComposing: false, repeat: false, getModifierState: () => false, target: { closest: () => null, tagName: 'BODY', dispatchEvent: (x) => { out.sent = x } }, preventDefault() {}, stopImmediatePropagation: () => { out.stopped = true } }); return out }
  const q = press(key('q', { ctrlKey: true })); assert.ok(q.stopped); assert.equal(q.sent.key, 'n'); assert.ok(q.sent.ctrlKey)
  assert.deepEqual(press(key('n', { ctrlKey: true })), { stopped: true, sent: null }, 'the old keys do nothing')
  assert.deepEqual(press(key('b', { ctrlKey: true, altKey: true })), { stopped: true, sent: null }, 'no keys at all')
  assert.deepEqual(press(key('o', { ctrlKey: true })), { stopped: false, sent: null }, 'the others are left alone')
})
