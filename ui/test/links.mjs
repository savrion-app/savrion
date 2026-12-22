// Addresses in text that isn't Markdown (src/linked.tsx): which are one, where they end, and that no text makes it slow.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { after, test } from 'node:test'
import { createServer } from 'vite'

Object.assign(globalThis, {
  localStorage: { getItem: () => null, setItem() {}, removeItem() {}, clear() {} },
  location: { search: '' }, document: { hidden: true, documentElement: { dataset: {}, style: { setProperty() {}, getPropertyValue: () => '' }, toggleAttribute() {} }, body: {} }, window: globalThis, innerWidth: 1440, innerHeight: 900,
  getComputedStyle: () => ({ fontSize: '13px' }), matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {}, requestAnimationFrame: (f) => setTimeout(f),
})
const vite = await createServer({ configFile: false, server: { middlewareMode: true, ws: false, watch: null }, appType: 'custom', logLevel: 'error', optimizeDeps: { noDiscovery: true } })
after(() => vite.close())
const { addresses } = await vite.ssrLoadModule('/src/linked.tsx'), { contrast, over } = await vite.ssrLoadModule('/src/theme.ts')
const links = (t) => { const all = addresses(t); assert.equal(all.map((x) => (typeof x === 'string' ? x : x.text)).join(''), t, 'no sign gets lost'); return all.filter((x) => typeof x !== 'string') }
const texts = (t) => links(t).map((x) => x.text)

test('an address is found, and what stands around it is not part of it', () => {
  for (const [t, ...want] of [
    ['See https://example.com.', 'https://example.com'], ['https://example.com/a?b=c&d=e#f, and more', 'https://example.com/a?b=c&d=e#f'],
    ['(https://example.com/x)', 'https://example.com/x'], ['(see https://en.wikipedia.org/wiki/Foo_(bar)).', 'https://en.wikipedia.org/wiki/Foo_(bar)'],
    ['[text](https://example.com/y)', 'https://example.com/y'], ['[https://a.example](https://a.example)', 'https://a.example', 'https://a.example'],
    ['**https://example.com**!', 'https://example.com'], ['`https://example.com`', 'https://example.com'], ['"https://example.com", \'https://example.org\'', 'https://example.com', 'https://example.org'],
    ['<https://example.com>', 'https://example.com'], ['Is it https://example.com?', 'https://example.com'], ['https://example.com/…', 'https://example.com/'],
    ['HTTPS://EXAMPLE.COM/A', 'HTTPS://EXAMPLE.COM/A'], ['看https://example.com/路径。然后', 'https://example.com/路径'], ['https://пример.example/x', 'https://пример.example/x'],
    ['http://localhost:5173/a', 'http://localhost:5173/a'], ['http://127.0.0.1:8080', 'http://127.0.0.1:8080'], ['http://[::1]:3000/x]', 'http://[::1]:3000/x'],
    ['https://user:word@example.com/', 'https://user:word@example.com/'], ['line one\nhttps://example.com\nline three', 'https://example.com'], ['https://a.example https://b.example', 'https://a.example', 'https://b.example'],
    ['www.example.com/x.', 'www.example.com/x'], ['mail me@example.com.', 'me@example.com'], ['mailto:me@example.com?subject=Hi', 'mailto:me@example.com?subject=Hi'], ['<first.last+tag@mail.example.co.uk>', 'first.last+tag@mail.example.co.uk'],
    ['https://example.com/a\u202Egnp.exe', 'https://example.com/a'],
  ]) assert.deepEqual(texts(t), want, t)
  assert.deepEqual(links('www.example.com and me@example.com').map((x) => x.href), ['http://www.example.com', 'mailto:me@example.com'])
})
test('what only looks like an address stays text', () => {
  for (const t of ['', ' ', 'http://', 'https://.', 'https:// example.com', 'src/cart.ts:19', 'example.com', 'www.example', 'www.', '@name', 'react@19.0.0', '@scope/pkg@1.2.3', 'git@github.com:tide/tidepool.git', 'ssh://git@github.com/tide/x', 'postgres://me:word@db.example.com/app', 'file:///C:/work/a.txt', 'javascript:alert(1)', 'JAVASCRIPT://example.com/%0aalert(1)', 'data:text/html,<b>x</b>', 'vbscript:x', 'ftp://example.com/x', 'xhttps://example.com', 'mailto:', 'mailto:x', 'a@b', 'https://' + 'a'.repeat(5000)]) assert.deepEqual(texts(t), [], t.slice(0, 60))
})
// Under 50 ms each on a quiet computer, most of them about 20. A busy one gets more room: what reads the text again and again takes seconds.
test('a million signs of anything stay fast', () => {
  const M = 1_000_000, fill = (s) => s.repeat(Math.ceil(M / s.length)).slice(0, M), slow = []
  for (const [name, t] of Object.entries({
    words: fill('one two three '), letters: fill('a'), dots: fill('a.'), dashes: fill('a-'), ats: fill('a@'), 'mail that never ends': fill('a@b.'), 'almost mail': fill('x@a.b.c.d.e.f.g.h.i.j.1 '), 'mail before a colon': fill('x@a.bb.cc.dd.ee:/ '),
    schemes: fill('http://'), 'empty ones': fill('http:// '), 'bad ones': fill('http://% '), many: fill('https://a.example/x '), 'one long': 'https://a.example/' + fill('x'), brackets: 'https://a.example/' + fill('('), closers: 'https://a.example/' + fill(')'), pairs: 'https://a.example/' + fill('()'), 'dots at the end': 'https://a.example/x' + fill('.'),
    'as long as may be': fill('https://a.example/' + '(x)'.repeat(1320) + ' '), 'signs at the end': fill('https://a.example/' + '.'.repeat(3900) + ' '), www: fill('www.'), 'www ones': fill('www.a.b '), colons: fill('a:'), slashes: fill('/'), 'other schemes': fill('abc://x '), plus: fill('a+'), lines: fill('\n'), hidden: fill('\u200B'), emoji: fill('👩‍💻'), 'long labels': fill('a@' + 'b'.repeat(63) + '.'), tabs: fill('\t'),
  })) {
    addresses(t.slice(0, 1000)); let best = Infinity
    for (let i = 0; i < 8 && best > 50; i++) { const from = performance.now(); addresses(t); best = Math.min(best, performance.now() - from) }
    if (process.env.TIMES) console.log(name, best.toFixed(1))
    if (best > 150) slow.push(`${name}: ${best.toFixed(0)} ms`)
    assert.ok(addresses(t).length <= 1001, `${name}: not more pieces than a screen can take`)
  }
  assert.deepEqual(slow, [])
})
test('the blue of an address can be read on every ground, with every theme, and your own colour never changes it', () => {
  const css = readFileSync(join(import.meta.dirname, '../src/tokens.css'), 'utf8'), theme = readFileSync(join(import.meta.dirname, '../src/theme.ts'), 'utf8')
  const block = (sel) => { const from = css.indexOf(sel); assert.ok(from >= 0, sel); return Object.fromEntries([...css.slice(css.indexOf('{', from), css.indexOf('}', from)).matchAll(/--([\w-]+):\s*(#[0-9a-fA-F]{6})/g)].map((m) => [m[1], m[2]])) }
  const dark = block(':root {'), day = block(':root[data-theme=light] {'), on = ['bg', 'p', 'r', 'h', 'f', 'me', 'qa', 'pop', 'cmd', 'boxc']
  for (const skin of ['dark', 'light', 'black', 'nebula', 'fjord', 'moss', 'paper']) {
    const base = skin === 'light' || skin === 'paper' ? { ...dark, ...day } : dark, has = skin === 'dark' || skin === 'light' ? base : { ...base, ...block(`:root[data-skin=${skin}]`) }
    for (const g of on) assert.ok(contrast(has.lnk, has[g]) >= 4.5, `${skin}, --${g}: ${contrast(has.lnk, has[g]).toFixed(2)}`)
    assert.ok(contrast(has.lnk, over(has.me, 0.7, has.p)) >= 4.5, `${skin}, a message that waits`)
  }
  assert.ok(contrast(block(':root[data-glass]').lnk, '#3E3E3E') >= 4.5); assert.ok(contrast(block(':root[data-theme=light][data-glass]').lnk, '#BEBEBE') >= 4.5)
  assert.ok(!theme.includes("'--lnk'"), 'no colour you choose sets it')
})
