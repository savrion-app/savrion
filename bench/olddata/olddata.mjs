// People who come from an older Savrion lose nothing: the released engine makes a rich data folder, this version opens it and goes on
// with it, then the released one opens it again. Everything is compared by content.
//   node bench/olddata/olddata.mjs <0.1.1|0.1.2> <upgrade|kills|two|full|readonly|powercut>
// The programs are in out-programs/<version> and out-programs/new. Only on a machine of GitHub, or with SAVRION folders of its own.
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, statSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, dirname, join } from 'node:path'
import { differ, Engine, files, keep, mac, mirror, OUT, photo, say, sleep, windows } from './lib.mjs'
import { cutOff, rich, WORDS } from './rich.mjs'
import { again, first, user } from './use.mjs'
import * as hard from './hard.mjs'

const [old, part = 'upgrade'] = process.argv.slice(2), bad = []
const base = process.env.OLD_TOP ?? (mac ? '/private/tmp' : tmpdir()), top = realpathSync.native(mkdtempSync(join(base, 'svo-'))), data = join(top, 'data'), saved = process.env.OLD_SAVED ?? `${top}-saved`
mkdirSync(data, { mode: 0o700 })
const fault = (text) => { bad.push(text); say(`**${text}**`) }
const engine = (v) => new Engine(v === 'old' ? old : 'new', data, top)

/// Ids and moments in a path of a difference say nothing: the kind of place does.
const place = (at) => at.replace(/[0-9A-HJKMNP-TV-Z]{26}/g, '#').replace(/\/ \d+ /g, '/ n ')
/// What differs, in kinds with one example each.
export function tell(name, was, is, fine = []) {
  const all = differ(was, is), kinds = new Map()
  for (const d of all) { const k = place(d.at), ok = fine.find(([r, why]) => r.test(k) && (typeof why === 'string' || why(d)))?.at(-1), key = ok ? k : k + ' ', has = kinds.get(key) ?? { n: 0, d, fine: ok }; has.n++; kinds.set(key, has) }
  const short = (x) => { const t = JSON.stringify(x) ?? 'nothing'; return t.length > 260 ? t.slice(0, 260) + `… (${t.length})` : t }
  keep(`${part}-${old}-${name}.json`.replace(/[^\w.-]+/g, '-'), all)
  const open = [...kinds].filter(([, k]) => !k.fine), known = [...kinds].filter(([, k]) => k.fine)
  say(`${old} ${name}: ${all.length} differences in ${kinds.size} kinds, ${known.length} of them known`)
  for (const [k, v] of known) console.log(`     known, ${v.n} x ${k}: ${v.fine}`)
  for (const [k, v] of open) { console.log(`     ${v.n} x ${k}\n        was ${short(v.d.was)}\n        is  ${short(v.d.is)}`) }
  return open
}
/// Moments after `from` are "now": they differ between two starts.
const calm = (p, from) => JSON.parse(JSON.stringify(p, (k, v) => (typeof v === 'string' && /^20\d\d-\d\d-\d\dT[\d:.]+Z$/.test(v) && k !== 'until' && Date.parse(v) >= from && Date.parse(v) < Date.now() + 60_000 ? 'now' : k === 'free' || k === 'cpu' || k === 'memory' ? 0 : v)))
const settled = (e) => sleep(2500).then(() => e)
/// Of the disk: what went, and what changed. A chat may only get longer.
function disk(name, was, is, before) {
  for (const f of Object.keys(was)) {
    if (/^(engine\.(log|lock|address|sock)|lock|index\.db.*|words\.db.*|format.*|aside\/.*|trash.*|ready.*|list\.jsonl|empty\.gitconfig|started\.json)$/.test(f)) continue
    if (!(f in is)) { console.log(`     ${name}: gone from the disk: ${f}`); if (/^(chats|files|snaps|desks|copies|auto|accounts|[^/]+\.json$)/.test(f)) fault(`${old} ${name}: gone from the disk: ${f.slice(0, 160)}`) }
    else if (/^chats\/.*events\.jsonl$/.test(f) && was[f] !== is[f]) { const a = readFileSync(join(before, 'data', f)), b = readFileSync(join(data, f)); if (!b.subarray(0, a.length).equals(a)) { const cut = a.lastIndexOf(10) + 1; if (!b.subarray(0, cut).equals(a.subarray(0, cut))) fault(`${old} ${name}: a chat file changed instead of getting longer: ${f}`); else console.log(`     ${name}: an unfinished last line went: ${f}`) } }
    else if (was[f] !== is[f] && !/\/\.git\/|\.git\//.test(f)) { console.log(`     ${name}: changed on the disk: ${f}`); if (/^([^/]+|auto\/.*)\.json$/.test(f)) try { for (const d of differ(...[before + '/data', data].map((at) => JSON.parse(readFileSync(join(at, f), 'utf8')))).slice(0, 6)) console.log(`        ${d.at}: was ${JSON.stringify(d.was)?.slice(0, 160)}, is ${JSON.stringify(d.is)?.slice(0, 160)}`) } catch (x) { console.log(`        not to compare: ${x.message}`) } }
  }
}
const report = (name, all) => { for (const p of all) { console.log(`     ${p.ok ? 'ok' : 'FAIL'} ${p.what}${p.why ? `: ${p.why}` : ''} (${p.ms} ms)`); if (!p.ok) fault(`${old} ${name}, ${p.what}: ${p.why}`) } say(`${old} ${name}: ${all.filter((p) => p.ok).length} of ${all.length} went well`) }

/// Makes the rich folder with the released engine, ends it in the middle of work, and keeps a copy.
async function make(many) {
  const e = await engine('old').open(), from = Date.now(), r = await rich(e, top, { many }); r.made.at = r.dirs.at
  for (const t of r.told) fault(`${old} couldn't be made: ${t}`)
  await cutOff(e, r.made); mirror(top, saved); keep(`${part}-${old}-made.json`, r.made)
  const chats = readdirSync(join(data, 'chats')).length; say(`${old}: made ${Object.keys(r.made.tasks).length} kinds of chats (${chats} chat files), ${Object.keys(r.made.projects).length} projects and ${Object.keys(r.made.autos).length} automations in ${Math.round((Date.now() - from) / 1000)} s`)
  return r.made
}
const back = () => mirror(saved, top)

/// The same start by two versions, or two times by one.
const WAITS = 'a moment of this start'
export const START = [[/^more \/ agents/, 'the pretend agents, with the version of the engine and a plan that begins now'], [/ \/ since$/, WAITS],
  // Before, only Windows could do this: see crates/engine/src/awake.rs.
  [/^more \/ awake \/ awake \/ cannot$/, 'this version can keep a Mac and Linux awake too'], [/^more \/ awake \/ awake \/ now$/, 'whether something works at that moment'],
  [/ plugins \/ page \/ (ready|skills)$/, (d) => d.was === undefined || d.is === undefined, 'new in this version: the list of skills to add, and of those that were added'],
  [/^tasks \/ # \/ (behind|head|solve)$/, 'looked at again while it runs, and never kept']]

const parts = {
  async upgrade() {
    const made = await make(12)
    let from = Date.now(), e = await settled(await engine('old').open()); const control = calm(await photo(e, WORDS), from); await e.kill(); back()
    const before = files(data), projects = files(made.at)
    from = Date.now(); e = await settled(await engine('new').open()); const opened = calm(await photo(e, WORDS), from); say(`${old}: this version was there after ${e.took} ms`)
    const open = tell('opened by this version', control, opened, START); if (open.length) fault(`${old}: ${open.length} kinds of differences after opening`)
    disk('after opening', before, files(data), saved); for (const d of differ(projects, files(made.at))) fault(`${old}: opening changed a file of a project: ${d.at}`)
    let u = user(e, made); report('used in this version', await first(u))
    const more = await hard.newThings(e, made, top); for (const t of more.told) say(`${old}, new things: ${t}`)
    from = Date.now(); const left = await photo(e, WORDS); let there = files(data); mirror(top, `${top}-new`, true)
    // The older version doesn't show these, on purpose. They have to be there again after the next update: see `stillThere`.
    const mine = (d) => [more.task, more.chatId, more.file && basename(dirname(more.file)), more.skill && `skill:${more.skill}`].some((id) => id && d.at.includes(id))
    const HIDDEN = [...START, [/./, mine, 'only this version shows it, and it is there again after the next update'], [/^caps \/ # \/ used$/, 'counts the chat that only this version shows']]
    if (await quits(e)) say(`${old}: this version ended by Quit`)
    // Back to the released one.
    e = await settled(await engine('old').open()); const returned = await photo(e, WORDS)
    const lost = tell('back in the released version', calm(left, from), calm(returned, from), HIDDEN); if (lost.length) fault(`${old}: ${lost.length} kinds of differences after going back`)
    disk('after going back', there, files(data), `${top}-new`); u = user(e, made); report('used again in the released version', await again(u))
    from = Date.now(); const last = await photo(e, WORDS); there = files(data); mirror(top, `${top}-new`, true); await quits(e)
    e = await settled(await engine('new').open()); const forward = await photo(e, WORDS)
    const gone = tell('once more in this version', calm(last, from), calm(forward, from), HIDDEN); if (gone.length) fault(`${old}: ${gone.length} kinds of differences after the second update`)
    disk('after the second update', there, files(data), `${top}-new`); for (const t of await hard.stillThere(e, made, more)) fault(`${old}: ${t}`)
    report('used once more in this version', await again(user(e, made))); await quits(e)
  },
}
async function quits(e) { try { await e.stop(); return true } catch (x) { fault(`${e.v} doesn't quit: ${x.message}`); await e.kill(); return false } }
for (const [name, f] of Object.entries(hard.parts)) parts[name] = () => f({ make, back, engine, top, data, saved, old, photo: async (e, from) => calm(await photo(e, WORDS), from), tell, fault, say, settled, files, START, disk, report, quits })

const began = Date.now()
try { await parts[part]() } catch (x) { fault(`${old} ${part} stopped: ${x.stack}`) }
for (const d of [top, saved, `${top}-new`]) if (!process.env.OLD_KEEP) try { rmSync(d, { recursive: true, force: true, maxRetries: 5 }) } catch { /* of a runner that goes away */ }
say(`${old} ${part}: ${bad.length ? `${bad.length} things to look at` : 'all good'} (${Math.round((Date.now() - began) / 1000)} s)`); void windows; void statSync; void OUT
process.exit(bad.length ? 1 : 0)
