// Old and new in turns: node perchat-turns.mjs <before folder> <after folder> <out prefix> [rounds] [starts] [chats]
import { spawnSync } from 'node:child_process'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
const [, , before, after, out, rounds = '6', starts = '3', chats = '15'] = process.argv, bins = { before, after }, raw = (n) => `${out}-${n}.raw.json`; let failed = 0
const read = (n) => (existsSync(raw(n)) ? JSON.parse(readFileSync(raw(n), 'utf8')) : [])
for (let i = 0; i < +rounds; i++) for (const n of i % 2 ? ['after', 'before'] : ['before', 'after']) {
  const had = read(n).length; console.log(`--- round ${i + 1}, ${n}`)
  if (spawnSync(process.execPath, [join(import.meta.dirname, 'perchat-measure.mjs'), bins[n], raw(n), starts, chats], { stdio: 'inherit', windowsHide: true }).status) failed++
  const all = read(n); for (const r of all.slice(had)) r.round = i + 1; writeFileSync(raw(n), JSON.stringify(all, null, 1))
}
const med = (l) => { const s = [...l].sort((x, y) => x - y); return s.length % 2 ? s[s.length >> 1] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2 }, tell = (l) => { l = l.filter(Number.isFinite); return l.length ? { median: +med(l).toFixed(1), min: +Math.min(...l).toFixed(1), max: +Math.max(...l).toFixed(1), n: l.length } : null }
const res = { at: new Date().toISOString(), rounds: +rounds, chats_in_a_lot: +chats, failed, note: 'A hosted machine has no graphics card, so the memory of the GPU process there says nothing about a PC that has one.' }
const parts = (r) => ({ app: r.app_mb, // The cache of the graphics driver comes and goes by tens of MB, so the app is there without it too.
  app_without_gpu: r.app_mb - r.parts['webview gpu-process'], page: r.parts['webview renderer'], gpu: r.parts['webview gpu-process'], engine: r.parts['savrion-engine.exe'] })
for (const n of ['before', 'after']) {
  const rows = read(n), of = (what, f = () => true) => rows.filter((r) => r.what === what && f(r)), keys = ['app', 'app_without_gpu', 'page', 'gpu', 'engine'], o = (res[n] = {})
  for (const way of ['meter', 'after']) o['start_' + way] = Object.fromEntries(['ready_ms', 'first_picture_ms', 'page_ms', 'ready_in_page_ms'].map((k) => [k, tell(of('start', (r) => r.way === way).map((r) => r[k]))]))
  o.rest_mb = Object.fromEntries(keys.map((k) => [k, tell(of('rest').map((r) => parts(r)[k]))]))
  for (const lot of [1, 2]) for (const when of ['soon', 'later']) o[`after_${5 + lot * chats}_chats_${when}_mb`] = Object.fromEntries(keys.map((k) => [k, tell(of('chats', (r) => r.lot === lot && r.when === when).map((r) => parts(r)[k]))]))
  const each = (round, what, lot, when) => rows.find((r) => r.round === round && r.what === what && (!lot || (r.lot === lot && r.when === when))), all = [...Array(+rounds)].map((_, i) => i + 1)
  const cost = (a, b) => Object.fromEntries(keys.map((k) => [k, tell(all.map((r) => { const x = each(r, ...a), y = each(r, ...b); return x && y ? (parts(y)[k] - parts(x)[k]) / chats : NaN }))]))
  o.per_chat_mb = cost(['chats', 1, 'later'], ['chats', 2, 'later']); o.per_chat_as_measure_mjs_mb = cost(['rest'], ['chats', 1, 'soon'])
  o.elements_after_all_chats = tell(of('chats', (r) => r.lot === 2 && r.when === 'later').map((r) => r.elements))
}
writeFileSync(`${out}.json`, JSON.stringify(res, null, 1)); console.log(JSON.stringify(res, null, 1))
if (failed) { console.log(`${failed} of the rounds failed`); process.exit(1) }
