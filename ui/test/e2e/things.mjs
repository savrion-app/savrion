// Made-up files and small tools for the flows that look at the real window: test/e2e/things.test.mjs tries them without a window.
import { createServer } from 'node:net'
import { chmodSync, readFileSync, writeFileSync } from 'node:fs'
import { delimiter, join } from 'node:path'
import { crc32, deflateSync, inflateSync } from 'node:zlib'
import { shop, sleep, str, windows } from './lib.mjs'

/// Presses a button above a web page. Those rest for 0.6 seconds when they come.
export const allow = async (t, button) => { await t.until(`!!${t.find('.see-l .b', button)}`, button); await sleep(700); await t.click('.see-l .b', button) }

// ---------- pictures

/// A PNG of a screen, as `at(x, y)` → [red, green, blue]. Every kind but the interlaced: ImageMagick on Linux makes a screen with few colours smaller, with a palette or in black and white.
export function readPng(data) {
  let size = null, colours = null; const parts = []
  for (let i = 8; i < data.length;) { const n = data.readUInt32BE(i), is = data.toString('latin1', i + 4, i + 8), d = data.subarray(i + 8, i + 8 + n); if (is === 'IHDR') size = d; else if (is === 'PLTE') colours = d; else if (is === 'IDAT') parts.push(d); i += n + 12 }
  const w = size.readUInt32BE(0), h = size.readUInt32BE(4), [deep, kind, , , laced] = size.subarray(8), each = { 0: 1, 2: 3, 3: 1, 4: 2, 6: 4 }[kind]
  if (!each || laced) throw new Error(`a PNG of another kind: ${[...size.subarray(8)]}`)
  const step = Math.max(1, each * deep / 8), line = Math.ceil(w * each * deep / 8), raw = inflateSync(Buffer.concat(parts)), px = Buffer.alloc(line * h)
  for (let y = 0; y < h; y++) {
    const how = raw[y * (line + 1)], from = y * (line + 1) + 1, to = y * line
    for (let i = 0; i < line; i++) {
      const a = i < step ? 0 : px[to + i - step], b = y ? px[to + i - line] : 0, c = y && i >= step ? px[to + i - line - step] : 0
      const pa = Math.abs(b - c), pb = Math.abs(a - c), pc = Math.abs(a + b - 2 * c)
      px[to + i] = raw[from + i] + [0, a, b, (a + b) >> 1, pa <= pb && pa <= pc ? a : pb <= pc ? b : c][how]
    }
  }
  /// Part `k` of a point, 0 to 255. Of 16 bits only the high half, and a number in the palette as it is.
  const part = (x, y, k) => { if (deep >= 8) return px[y * line + x * step + k * deep / 8]; const v = (px[y * line + (x * deep >> 3)] >> (8 - deep - x * deep % 8)) & ((1 << deep) - 1); return kind === 3 ? v : v * 255 / ((1 << deep) - 1) }
  return { w, h, at: (x, y) => { const v = part(x, y, 0); return kind === 3 ? [...colours.subarray(v * 3, v * 3 + 3)] : kind === 0 || kind === 4 ? [v, v, v] : [v, part(x, y, 1), part(x, y, 2)] } }
}
/// A PNG in one colour.
export function makePng(w, h, [r, g, b]) {
  const part = (is, d) => { const out = Buffer.alloc(d.length + 12); out.writeUInt32BE(d.length, 0); out.write(is, 4, 'latin1'); d.copy(out, 8); out.writeUInt32BE(crc32(out.subarray(4, d.length + 8)), d.length + 8); return out }
  const head = Buffer.alloc(13); head.writeUInt32BE(w, 0); head.writeUInt32BE(h, 4); head.set([8, 2, 0, 0, 0], 8)
  const line = Buffer.alloc(1 + w * 3); for (let x = 0; x < w; x++) line.set([r, g, b], 1 + x * 3)
  return Buffer.concat([Buffer.from('89504e470d0a1a0a', 'hex'), part('IHDR', head), part('IDAT', deflateSync(Buffer.concat(Array(h).fill(line)))), part('IEND', Buffer.alloc(0))])
}
/// How many of the points in this place of the picture have about this colour, 0 to 1. A screen has a colour profile of its own.
export function share(png, [x, y, w, h], colour, near = 26) {
  let all = 0, good = 0
  for (let j = Math.max(0, Math.round(y)); j < Math.min(png.h, y + h); j += 2) for (let i = Math.max(0, Math.round(x)); i < Math.min(png.w, x + w); i += 2) { all++; const p = png.at(i, j); if (p.every((v, k) => Math.abs(v - colour[k]) <= near)) good++ }
  return all ? good / all : 0
}
/// Waits until the part of the window at `s` really shows these colours: the only proof for what a frame draws.
export async function drawn(t, s, colours, what, least = 0.004) {
  let had = null
  for (let i = 0; i < 30; i++, await sleep(400)) {
    const at = await t.run((s) => { const e = document.querySelector(s); if (!e) return null; const r = e.getBoundingClientRect(); return [r.x, r.y, r.width, r.height, innerWidth] }, s), file = join(t.top, 'look.png')
    if (!at) continue
    await t.main.shot(file); const png = readPng(readFileSync(file)), k = png.w / at[4]
    had = colours.map((c) => share(png, at.slice(0, 4).map((v) => v * k), c)); if (had.every((n) => n >= least)) return
  }
  throw new Error(`${what} isn't on the screen: ${str(colours)} fill ${str(had)} of ${s}`)
}

// ---------- files

/// A tone as a WAV file: 8000 a second, 8 bits.
export function makeWav(seconds, loud = 60) {
  const n = 8000 * seconds, b = Buffer.alloc(44 + n); b.write('RIFF', 0); b.writeUInt32LE(36 + n, 4); b.write('WAVEfmt ', 8); b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22); b.writeUInt32LE(8000, 24); b.writeUInt32LE(8000, 28); b.writeUInt16LE(1, 32); b.writeUInt16LE(8, 34); b.write('data', 36); b.writeUInt32LE(n, 40)
  for (let i = 0; i < n; i++) b[44 + i] = 128 + Math.round(loud * Math.sin(i * 2 * Math.PI * 220 / 8000))
  return b
}
/// A zip whose files are stored as they are.
function zip(files) {
  const out = [], list = []; let at = 0
  for (const [name, text] of files) {
    const n = Buffer.from(name), d = Buffer.from(text), head = Buffer.alloc(30), row = Buffer.alloc(46)
    head.writeUInt32LE(0x04034b50, 0); head.writeUInt16LE(20, 4); head.writeUInt16LE(0x21, 12); head.writeUInt32LE(crc32(d), 14); head.writeUInt32LE(d.length, 18); head.writeUInt32LE(d.length, 22); head.writeUInt16LE(n.length, 26)
    row.writeUInt32LE(0x02014b50, 0); row.writeUInt16LE(20, 4); head.copy(row, 6, 4, 30); row.writeUInt32LE(at, 42)
    out.push(head, n, d); list.push(row, n); at += 30 + n.length + d.length
  }
  const end = Buffer.alloc(22), size = list.reduce((s, b) => s + b.length, 0); end.writeUInt32LE(0x06054b50, 0); end.writeUInt16LE(files.length, 8); end.writeUInt16LE(files.length, 10); end.writeUInt32LE(size, 12); end.writeUInt32LE(at, 16)
  return Buffer.concat([...out, ...list, end])
}
/// A Word file with a heading and a line.
export function makeWord(heading, line) {
  const xml = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>', w = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"', type = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships', rels = (...all) => `${xml}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${all.map(([kind, to], i) => `<Relationship Id="r${i + 1}" Type="${type}/${kind}" Target="${to}"/>`).join('')}</Relationships>`
  const main = 'application/vnd.openxmlformats-officedocument.wordprocessingml'
  return zip([
    ['[Content_Types].xml', `${xml}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="${main}.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="${main}.styles+xml"/></Types>`],
    ['_rels/.rels', rels(['officeDocument', 'word/document.xml'])], ['word/_rels/document.xml.rels', rels(['styles', 'styles.xml'])],
    ['word/styles.xml', `${xml}<w:styles ${w}><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:rPr><w:b/></w:rPr></w:style></w:styles>`],
    ['word/document.xml', `${xml}<w:document ${w}><w:body><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>${heading}</w:t></w:r></w:p><w:p><w:r><w:t>${line}</w:t></w:r></w:p></w:body></w:document>`],
  ])
}

// ---------- in the window

/// Counts everyone who connects, also when it says nothing or doesn't get further. `asked`: what was asked in plain HTTP.
export async function listener() {
  const asked = []; let n = 0
  const server = createServer((c) => { n++; c.on('error', () => {}); c.setTimeout(3000, () => c.destroy()); c.once('data', (d) => { const line = d.toString('latin1').split('\r\n')[0]; if (/^[A-Z]+ \S+ HTTP\//.test(line)) asked.push(line); c.destroy() }) })
  await new Promise((r) => server.listen(0, '127.0.0.1', r))
  return { port: server.address().port, count: () => n, asked: () => asked, close: () => server.close() }
}
/// Waits until the box stands still: from the start screen it moves down to the chat, and gets smaller. The start screen fades with a box of its own, so that has to be gone first.
export const still = async (t) => {
  const where = () => t.run((s) => { const r = !document.querySelector('.leaving') && [...document.querySelectorAll(s)].find((e) => e.checkVisibility())?.getBoundingClientRect(); return r ? [r.x, r.y, r.width, r.height].map(Math.round).join() : '' }, '.box textarea')
  for (let last = '', same = 0, n = 0; n < 60; n++, await sleep(150)) { const now = await where(); same = now && now === last ? same + 1 : 0; last = now; if (same >= 5) return }
  throw new Error('the box keeps moving')
}
/// The shop with these files in it, as the folder of a chat that is open.
export async function chat(t, files = {}, { say = 'say: Ready.', until = /Ready\./ } = {}) {
  // The files stand beside the chat only in a wide window, and the screen of a Windows runner can be small.
  if (windows && (await t.run('innerWidth')) < 1200) await t.main.send('Emulation.setDeviceMetricsOverride', { width: 1360, height: 860, deviceScaleFactor: 0, mobile: false })
  const dir = shop(join(t.top, 'shop')); for (const [name, data] of Object.entries(files)) writeFileSync(join(dir, name), data)
  await t.folder(dir, 'shop'); await t.say(say); await answered(t, until, 1); await still(t); return dir
}
/// Waits for the end of turn `n`, with an answer that says this.
export async function answered(t, words, n) {
  await t.wait(() => t.events().filter((e) => e.type === 'turn.done').length >= n, `the end of turn ${n}`, 60_000)
  const last = t.events().filter((e) => e.type === 'message.agent').at(-1)?.data.text ?? ''
  if (!words.test(last)) throw new Error(`The agent said something else: ${last.slice(0, 300)}`)
}
/// Opens a file beside the chat, by its name.
export async function open(t, name) {
  for (let i = 0; !(await t.run(`!!${t.find('.ft-f input')}`)); i++) {
    if (i === 20) throw new Error(`the files don't open. The keys are ${await t.run(`document.hasFocus() ? 'here' : 'not in this page'`)}, at ${await t.run(`document.activeElement?.outerHTML.slice(0, 80)`)}`)
    if (await t.run(`!!${t.find('[data-tab=files]')}`)) await t.click('[data-tab=files]'); else await t.key('p', { ctrl: true })
    await sleep(300)
  }
  await t.click('.ft-f input'); await t.run(`document.querySelector('.ft-f input').select()`); await t.main.type(name)
  await t.until(`document.querySelector('.tr .tr-n')?.innerText.startsWith(${str(name)})`, `${name} in the list`); await t.click('.tr .tr-n', name)
  await t.until(`document.querySelector('.fp')?.dataset.path === ${str(name)}`, `${name} is open`)
}
/// `serve:` of the test agent runs a command in PowerShell. Elsewhere this stands in for it, in the folder of this test only.
export function shell({ bin }) {
  if (windows) return {}
  const file = join(bin, 'powershell'); writeFileSync(file, '#!/bin/sh\n# -NoProfile -NonInteractive -Command <line>\nexec /bin/sh -c "$4"\n'); chmodSync(file, 0o755)
  return { PATH: bin + delimiter + process.env.PATH }
}
/// The words of the first thing that `s` finds.
export const words = (t, s) => t.run(`(document.querySelector(${str(s)})?.innerText ?? '').replace(/\\s+/g, ' ').trim()`)
export const sees = (t, text, s = 'body', ms) => t.until(`[...document.querySelectorAll(${str(s)})].some((e) => e.innerText.replace(/\\s+/g, ' ').includes(${str(text)}))`, `“${text}” in ${s}`, ms)
/// The title of a card with a question.
export const card = (title) => `[...document.querySelectorAll('section.card h2')].find((h) => h.checkVisibility() && h.innerText.startsWith(${str(title)}))`
