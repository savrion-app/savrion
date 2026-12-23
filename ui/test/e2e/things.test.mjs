// The tools of the flows and the driver of WebKit, against made-up other ends. No window: `node --test ui/test/e2e/things.test.mjs`
import assert from 'node:assert/strict'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { createServer as http } from 'node:http'
import { connect, createServer } from 'node:net'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'
import { runInNewContext } from 'node:vm'
import { deflateSync } from 'node:zlib'
import { driven, passed } from '../window/webkit.mjs'
import { listener, makePng, makeWav, makeWord, readPng, share } from './things.mjs'

test('a picture is read back, and its colours are found', () => {
  const png = readPng(makePng(20, 10, [28, 107, 120])); assert.deepEqual([png.w, png.h, png.at(19, 9)], [20, 10, [28, 107, 120]])
  assert.equal(share(png, [0, 0, 20, 10], [40, 100, 110]), 1); assert.equal(share(png, [0, 0, 20, 10], [232, 163, 122]), 0); assert.equal(share(png, [30, 0, 5, 5], [28, 107, 120]), 0, 'outside the picture')
  // Every way in which a line can be written, with four colours a point.
  const w = 3, points = (y) => [0, 1, 2].flatMap((x) => [x * 40 + y, 200 - x * 30, y * 50, 255]), line = w * 4, rows = [0, 1, 2, 3, 4].map(points)
  const raw = Buffer.concat(rows.map((r, how) => Buffer.from([how, ...r.map((v, i) => { const a = i < 4 ? 0 : r[i - 4], b = how ? rows[how - 1][i] : 0, c = how && i >= 4 ? rows[how - 1][i - 4] : 0, p = a + b - c, near = [a, b, c].reduce((x, y) => (Math.abs(p - y) < Math.abs(p - x) ? y : x)); return (v - [0, a, b, (a + b) >> 1, near][how]) & 255 })])))
  const part = (is, d) => { const o = Buffer.alloc(d.length + 12); o.writeUInt32BE(d.length); o.write(is, 4); d.copy(o, 8); return o }, head = Buffer.alloc(13); head.writeUInt32BE(w); head.writeUInt32BE(5, 4); head.set([8, 6], 8)
  const back = readPng(Buffer.concat([Buffer.alloc(8), part('IHDR', head), part('IDAT', deflateSync(raw)), part('IEND', Buffer.alloc(0))]))
  for (let y = 0; y < 5; y++) for (let x = 0; x < w; x++) assert.deepEqual(back.at(x, y), rows[y].slice(x * 4, x * 4 + 3), `${x},${y}`)
  assert.equal(line, 12)
})

test('a picture with few colours is read too', () => {
  const part = (is, d) => { const o = Buffer.alloc(d.length + 12); o.writeUInt32BE(d.length); o.write(is, 4); d.copy(o, 8); return o }
  // Five points of one line, in the kinds that a black screen and an empty window get on Linux.
  const read = (deep, kind, line, palette) => { const head = Buffer.alloc(13); head.writeUInt32BE(5); head.writeUInt32BE(1, 4); head.set([deep, kind], 8); const png = readPng(Buffer.concat([Buffer.alloc(8), part('IHDR', head), ...(palette ? [part('PLTE', Buffer.from(palette))] : []), part('IDAT', deflateSync(Buffer.from([0, ...line]))), part('IEND', Buffer.alloc(0))])); return [0, 1, 2, 3, 4].map((x) => png.at(x, 0).join()) }
  const black = '0,0,0', white = '255,255,255', three = [1, 2, 3, 40, 50, 60, 250, 251, 252]
  assert.deepEqual(read(1, 0, [0b10110000]), [white, black, white, white, black])
  assert.deepEqual(read(2, 0, [0b00011011, 0b11000000]), [black, '85,85,85', '170,170,170', white, white])
  assert.deepEqual(read(8, 0, [0, 9, 80, 200, 255]), [black, '9,9,9', '80,80,80', '200,200,200', white])
  assert.deepEqual(read(8, 4, [7, 255, 8, 255, 9, 0, 10, 1, 11, 2]), ['7,7,7', '8,8,8', '9,9,9', '10,10,10', '11,11,11'])
  for (const [deep, line] of [[2, [0b00011010, 0b01000000]], [4, [0x01, 0x22, 0x10]], [8, [0, 1, 2, 2, 1]]]) assert.deepEqual(read(deep, 3, line, three), ['1,2,3', '40,50,60', '250,251,252', '250,251,252', '40,50,60'], `a palette of ${deep} bits`)
})

test('the made-up files are what they say', () => {
  const wav = makeWav(2); assert.equal(wav.length, 44 + 16000); assert.equal(wav.readUInt32LE(4), wav.length - 8); assert.ok(Math.max(...wav.subarray(44)) > 180)
  const word = makeWord('Lessons', 'Monday'); assert.equal(word.readUInt32LE(0), 0x04034b50); assert.equal(word.readUInt16LE(word.length - 12), 5); assert.ok(word.includes('<w:t>Lessons</w:t>'))
  const list = word.readUInt32LE(word.length - 6); assert.equal(word.readUInt32LE(list), 0x02014b50); assert.equal(word.readUInt32LE(list + 42), 0)
})

test('whoever connects is counted, also without a word', async () => {
  const l = await listener(); assert.equal(l.count(), 0)
  await new Promise((r) => connect(l.port, '127.0.0.1').on('error', () => {}).on('close', r)); assert.equal(l.count(), 1); l.close()
})

/// A page without a browser: enough for what the driver runs in it.
const page = () => { const window = {}; return { window, JSON, Error, String, Promise, Node: class {}, document: { title: 'Made up', execCommand: (a, b, text) => { window.typed = (window.typed ?? '') + text } }, addEventListener: () => {} } }

test('Linux: a session of WebDriver, its frames, keys and what goes wrong', async () => {
  const asked = [], main = page(), inner = { ...page(), document: { title: 'The frame' } }; let where = main
  const server = http((q, a) => {
    let body = ''; q.on('data', (d) => (body += d)); q.on('end', async () => {
      const b = body && JSON.parse(body), path = q.url.replace('/session/one', ''); asked.push([q.method, path, b])
      const answer = async () => {
        if (path === '/session') return { sessionId: 'one', capabilities: {} }
        if (path === '/execute/sync') return b.args[0] === '/page/' ? { 'element-6066-11e4-a52e-4f735466cecf': 'f1' } : null
        if (path === '/frame') { where = b.id ? inner : main; return null }
        if (path === '/execute/async') return new Promise((r) => runInNewContext(`(function () { ${b.script} })`, where)(r))
        if (path === '/screenshot') return Buffer.from('a picture').toString('base64')
        return null
      }
      a.end(JSON.stringify({ value: JSON.parse(JSON.stringify((await answer()) ?? null)) }))
    })
  })
  await new Promise((r) => server.listen(0, '127.0.0.1', r))
  const p = await driven(`http://127.0.0.1:${server.address().port}`, '/x/savrion'); assert.deepEqual(asked[0][2].capabilities.alwaysMatch, { 'webkitgtk:browserOptions': { binary: '/x/savrion', args: ['--fake'] } })
  assert.equal(await p.run('document.title'), 'Made up'); assert.equal(await p.run((a, b) => a + b, 2, 3), 5); assert.equal(await p.run('undefined'), null)
  const both = await Promise.all([p.frame('/page/', () => document.title), p.run('document.title')]); assert.deepEqual(both, ['The frame', 'Made up'], 'the page isn\'t asked while it looks in a frame')
  await assert.rejects(p.run(() => { throw new Error('went wrong') }), /went wrong/); await assert.rejects(p.frame('elsewhere', '1'), /no frame at elsewhere/)
  await p.key('s', { ctrl: true }); assert.deepEqual(asked.at(-1)[2].actions[0].actions.map((x) => [x.type, x.value]), [['keyDown', '\uE009'], ['keyDown', 's'], ['keyUp', 's'], ['keyUp', '\uE009']])
  await p.key('Enter'); assert.equal(asked.at(-1)[2].actions[0].actions[0].value, '\uE006'); await p.mouse(10.4, 20); assert.deepEqual(asked.at(-1)[2].actions[0].actions.map((x) => x.type), ['pointerMove', 'pointerDown', 'pointerUp'])
  const top = mkdtempSync(join(tmpdir(), 'savrion-things-')); try { await p.shot(join(top, 'a.png')); assert.equal(readFileSync(join(top, 'a.png'), 'utf8'), 'a picture') } finally { rmSync(top, { recursive: true }) }
  server.close(); server.closeAllConnections()
})

test('Mac: questions and answers over a socket, also in pieces', async () => {
  const main = page(), asked = [], server = createServer((s) => {
    let rest = '', last = Promise.resolve(); s.setEncoding('utf8'); s.on('error', () => {})
    s.on('data', (d) => { const lines = (rest + d).split('\n'); rest = lines.pop(); for (const l of lines) void (async () => {
      const m = JSON.parse(l); asked.push(m); let said
      if (m.frame) said = { id: m.id, wrong: `no frame at ${m.frame}` }
      else if (m.do === 'shot') said = { id: m.id, value: m.file }
      else try { said = { id: m.id, value: await runInNewContext(`(async function () { ${m.code} })`, main)() } } catch (e) { said = { id: m.id, wrong: String(e) } }
      const text = Buffer.from(JSON.stringify(said) + '\n'); last = last.then(async () => { s.write(text.subarray(0, 7)); await new Promise((r) => setTimeout(r, 5)); s.write(text.subarray(7)) })
    })() })
  })
  await new Promise((r) => server.listen(0, '127.0.0.1', r))
  const socket = connect(server.address().port, '127.0.0.1'); await new Promise((r) => socket.once('connect', r)); const p = passed(socket)
  assert.deepEqual(await Promise.all([p.run('document.title'), p.run((x) => ({ x }), 'é')]), ['Made up', { x: 'é' }])
  await assert.rejects(p.run(() => { throw new Error('went wrong') }), /went wrong/); await assert.rejects(p.frame('/pdf/', '1'), /no frame/)
  await p.type('Hello'); assert.equal(main.window.typed, 'Hello'); await p.shot('/tmp/a.png'); assert.deepEqual({ ...asked.at(-1), id: 0 }, { id: 0, do: 'shot', file: '/tmp/a.png' })
  // A window that is gone says so at once, and not after the 30 seconds of a slow answer.
  const gone = new Promise((r) => socket.once('close', r)); p.close(); await gone; server.close(); const from = Date.now(); await assert.rejects(p.run('1'), /the window closed/); assert.ok(Date.now() - from < 2000)
})
