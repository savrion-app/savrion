// What test/see.mjs shows, and a server that answers as the real window does: with the rules and the script of apps/desktop/src/see.
import { randomBytes } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'

const desktop = join(import.meta.dirname, '../../apps/desktop'), read = (f) => readFileSync(join(desktop, f), 'utf8')
const POLICY = read('src/see/policy.txt').trim(), PAGE = read('src/see/page.js'), CSP = JSON.parse(read('tauri.conf.json')).app.security.csp

/// The same as `rules` in see.rs, whose own test holds it to these words.
const rules = (here, nonce, scripts, net) => { const far = net ? ' https:' : ''; return POLICY.replaceAll('{here}', here).replaceAll('{net}', far).replace('{run}', scripts ? `${here} 'unsafe-inline' 'unsafe-eval' data: blob:${far}` : `'nonce-${nonce}'`).replace('{work}', scripts ? 'blob: data:' : `'none'`).replace('{ask}', !scripts ? here : net ? 'https: wss:' : `'none'`) }

/// A PDF with so many pages, a link on every page, and a script that would run when it opens.
export function makePdf(n, word = '') {
  const out = ['%PDF-1.7\n'], at = [], add = (i, s) => { at[i] = out.join('').length; out.push(`${i} 0 obj\n${s}\nendobj\n`) }
  add(1, `<< /Type /Catalog /Pages 2 0 R /OpenAction << /S /JavaScript /JS (app.alert\\("ran"\\); app.launchURL\\("https://example.org/ran"\\)) >> >>`); add(2, `<< /Type /Pages /Count ${n} /Kids [${Array.from({ length: n }, (_, i) => `${4 + i * 3} 0 R`).join(' ')}] >>`); add(3, '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>')
  for (let i = 0; i < n; i++) {
    const s = `BT /F1 28 Tf 60 760 Td (Tides of the harbour${word}) Tj 0 -40 Td /F1 14 Tf (This is page ${i + 1} of a long report.) Tj 0 -24 Td (High water comes twice a day, a little later each time.) Tj ET 0.11 0.42 0.47 rg 60 420 ${120 + (i * 37) % 300} 90 re f 0.91 0.64 0.48 rg 60 300 ${300 - (i * 29) % 200} 90 re f`
    add(4 + i * 3, `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> /Contents ${5 + i * 3} 0 R /Annots [${6 + i * 3} 0 R] >>`); add(5 + i * 3, `<< /Length ${s.length} >>\nstream\n${s}\nendstream`); add(6 + i * 3, '<< /Type /Annot /Subtype /Link /Rect [60 690 300 715] /Border [0 0 0] /A << /S /URI /URI (https://example.org/tides) >> >>')
  }
  const x = out.join('').length; out.push(`xref\n0 ${at.length}\n0000000000 65535 f \n${at.slice(1).map((a) => `${String(a).padStart(10, '0')} 00000 n \n`).join('')}trailer\n<< /Size ${at.length} /Root 1 0 R >>\nstartxref\n${x}\n%%EOF`)
  return Buffer.from(out.join(''), 'latin1')
}

const run = (text, more) => ({ text, ...more }), p = (...runs) => ({ is: 'paragraph', runs })
/// As crates/documents gives them.
export const DOCUMENTS = {
  'Letter.docx': { document: { is: 'text', blocks: [{ is: 'heading', level: 1, runs: [run('Swimming lessons')] }, p(run('Dear parents, the lessons start on '), run('Monday 11 January', { bold: true }), run('. Read more on '), run('our site', { link: 'https://example.org/lessons' }), run('.')), p(run('This one goes nowhere', { link: 'javascript:alert(1)' })), { is: 'heading', level: 2, runs: [run('What to bring')] }, ...['A towel', 'Swimming clothes', 'Two euros for the locker'].map((t) => ({ is: 'item', level: 0, runs: [run(t)] })), { is: 'item', level: 1, mark: 'a)', runs: [run('One coin, not two')] },
    { is: 'table', rows: [{ cells: [{ runs: [run('Group', { bold: true })] }, { runs: [run('Time', { bold: true })] }] }, { cells: [{ runs: [run('Beginners')] }, { runs: [run('17:00')] }] }] }, { is: 'note', mark: '1', runs: [run('Ask at the desk when you forgot yours.')] }] }, more: false },
  'Budget.xlsx': { document: { is: 'sheets', sheets: [{ name: 'Costs 2027', rows: 20000, cols: 6, cells: [...['Item', 'Price', 'Twice', 'Share', 'When', 'Who'].map((shown, i) => ({ row: 1, col: i + 1, shown, bold: true })), ...Array.from({ length: 19999 }, (_, i) => i + 2).flatMap((r) => (r < 400 || r === 20000 ? [{ row: r, col: 1, shown: `Lane rope ${r}, long version with floats` }, { row: r, col: 2, shown: `€${(r * 3.5).toFixed(2)}`, number: r * 3.5 }, { row: r, col: 3, shown: `€${(r * 7).toFixed(2)}`, number: r * 7, formula: `B${r}*2` }, { row: r, col: 4, shown: `${r % 100}%`, number: (r % 100) / 100 }, { row: r, col: 5, shown: '14 Dec 2026', number: 46370 }, { row: r, col: 6, shown: 'Sam' }] : []))] }, { name: 'Notes', rows: 1, cols: 1, cells: [{ row: 1, col: 1, shown: 'Second' }] }] }, more: true },
  'Talk.pptx': { document: { is: 'slides', slides: [{ blocks: [{ is: 'heading', level: 1, runs: [run('A new season')] }, { is: 'item', level: 0, runs: [run('Three pools')] }, { is: 'item', level: 0, runs: [run('Twelve coaches')] }], notes: [p(run('Say hello first'))] }, { hidden: true, blocks: [{ is: 'heading', level: 1, runs: [run('Numbers')] }] }, { blocks: [] }] }, more: false },
  'Orders.csv': { document: { is: 'sheets', sheets: [{ name: '', rows: 2, cols: 2, cells: [{ row: 1, col: 1, shown: 'name' }, { row: 1, col: 2, shown: 'price' }, { row: 2, col: 1, shown: 'Soap' }, { row: 2, col: 2, shown: '13', number: 13 }] }] }, more: false },
}

/// Pages with scripts stand at another address, as in the window. For a browser this name is another place than the number.
const runs = (root) => root.replace('127.0.0.1', 'localhost')

export function fromHere({ pages, files, kinds, says }) {
  const open = new Map(), ranges = [], types = { html: 'text/html; charset=utf-8', css: 'text/css', svg: 'image/svg+xml' }
  const answer = (q, a, url) => {
    const path = decodeURIComponent(url.pathname), name = path.split('/').at(-1), root = `http://${q.headers.host}`, no = (text) => { a.writeHead(400, { 'content-type': 'text/plain; charset=utf-8' }).end(text); return true }
    // The page of the app has the rules of the app, with this server in the place of the frame's address.
    if (path === '/') { a.setHeader('content-security-policy', CSP.replaceAll('http://doc.localhost doc://localhost', root).replace('http://run.localhost', runs(root)).replace('connect-src', "connect-src 'self'")); return false }
    if (path.startsWith('/pdf/')) { a.setHeader('access-control-allow-origin', '*'); return false }
    if (path.startsWith('/see/bytes/')) { if (says[name]) return no(says[name]); a.end(files[name]()); return true }
    if (path.startsWith('/see/document/')) { if (!DOCUMENTS[name]) return no('This file is damaged, so Savrion can\'t show it.'); a.writeHead(200, { 'content-type': 'application/json; charset=utf-8' }).end(JSON.stringify(DOCUMENTS[name])); return true }
    if (path === '/see/page') { const file = url.searchParams.get('path'); if (!pages[file.split('/').at(-1)]) return no('This file is empty.'); const word = randomBytes(20).toString('hex'); open.set(word, [url.searchParams.get('scripts') === 'true', url.searchParams.get('net') === 'true']); a.end(`${open.get(word)[0] ? runs(root) : ''}/page/${word}/${file}`); return true }
    if (path.startsWith('/page/')) {
      const word = path.split('/')[2], here = `${root}/page/${word}/`, nonce = randomBytes(20).toString('hex'), may = open.get(word), head = { 'access-control-allow-origin': '*', 'cache-control': 'no-store', 'x-content-type-options': 'nosniff' }
      if (!may || may[0] !== q.headers.host.startsWith('localhost')) { a.writeHead(404).end(); return true }
      if (name === '.savrion.js') { a.writeHead(200, { ...head, 'content-type': 'text/javascript' }).end(PAGE); return true }
      const text = pages[name], is = types[name.split('.').at(-1)], scripts = may[0], plain = path.includes('/.savrion/'); if (text === undefined) { a.writeHead(404, head).end(); return true }
      a.writeHead(200, { ...head, 'content-type': plain ? 'text/plain; charset=utf-8' : is, 'content-security-policy': rules(here, nonce, ...may), ...(is.startsWith('text/html') ? {} : { 'content-disposition': 'attachment' }) }).end(plain || !is.startsWith('text/html') ? text : scripts ? text.replace(/^(<!doctype html>)?/i, (x) => `${x}<script nonce="${nonce}" src="${here}.savrion.js"></script>`) : `${/^(<!doctype html>)?/i.exec(text)[0]}<script nonce="${nonce}" src="${here}.savrion.js" data-still></script>`); return true
    }
    if (path.startsWith('/see/play/')) {
      const all = files[name](), r = /bytes=(\d+)-(\d*)/.exec(q.headers.range ?? ''), head = { 'content-type': kinds[name.split('.').at(-1)], 'accept-ranges': 'bytes', 'x-content-type-options': 'nosniff' }
      if (!r) { a.writeHead(200, head).end(all); return true }
      const from = +r[1], to = Math.min(all.length, r[2] ? +r[2] + 1 : from + 16384); ranges.push([from, to]); a.writeHead(206, { ...head, 'content-range': `bytes ${from}-${to - 1}/${all.length}` }).end(all.subarray(from, to)); return true
    }
    return false
  }
  return { answer, ranges }
}
