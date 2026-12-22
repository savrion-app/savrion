// Old and new in turns: node bench/sleep-turns.mjs <old programs> <new programs> <out folder> [rounds]. One round is old, new, new, old.
import { spawnSync } from 'node:child_process'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
const [, , before, after, out, rounds = '2'] = process.argv, bins = { old: before, new: after }, raw = join(out, 'sleep-raw.json'); let failed = 0
for (let i = 0; i < +rounds; i++) for (const [k, n] of ['old', 'new', 'new', 'old'].entries()) {
  console.log(`--- round ${i + 1}, ${n}`)
  // Both ways for each chat, and both versions as often in both ways.
  const swap = (k >> 1) !== (i % 2) ? ['swap'] : []
  if (spawnSync(process.execPath, [join(import.meta.dirname, 'sleep-measure.mjs'), bins[n], raw, n, ...swap], { stdio: 'inherit', windowsHide: true }).status) { failed++; if (failed > 2) { console.log('Stopped: three rounds failed'); i = +rounds; break } }
}
const all = (existsSync(raw) ? JSON.parse(readFileSync(raw, 'utf8')) : []).filter((r) => r.good), round = (x) => +x.toFixed(2)
const tell = (l) => { l = l.filter(Number.isFinite).sort((a, b) => a - b); if (!l.length) return null; const m = l.length >> 1; return { median: round(l.length % 2 ? l[m] : (l[m - 1] + l[m]) / 2), min: round(l[0]), max: round(l.at(-1)), n: l.length } }
const res = { at: new Date().toISOString(), failed, note: 'The pretend agent is much lighter than a real one: its memory is not what is saved.' }
for (const n of ['old', 'new']) {
  const rows = all.filter((r) => r.name === n), at = (r, s) => r.watch.reduce((a, b) => (b.app_mb !== undefined && Math.abs(b.at - s) < Math.abs(a.at - s) ? b : a), r.watch.find((w) => w.app_mb !== undefined))
  const cpu = (r, a, b, k) => { const l = r.watch.filter((w) => w.at > a && w.at <= b); return (100 * l.reduce((s, w) => s + (k ? w[k] : w.app_cpu_s + w.agents_cpu_s), 0)) / (l.at(-1).at - a) }, sends = rows.flatMap((r) => r.sends)
  const time = (f, k = 'first_word_ms') => tell(sends.filter(f).map((s) => s[k]))
  res[n] = {
    rounds: rows.length, agents_after_2_minutes: tell(rows.map((r) => at(r, 120).claudes)), agent_processes_after_2_minutes: tell(rows.map((r) => at(r, 120).agent_processes)), agents_at_first: tell(rows.map((r) => r.watch[0].claudes)), agents_ended_in_the_wait: tell(rows.map((r) => r.ended_after_wait)),
    whole_tree_mb_after_2_minutes: tell(rows.map((r) => at(r, 120).app_mb + at(r, 120).agents_mb)), app_mb_after_2_minutes: tell(rows.map((r) => at(r, 120).app_mb)), pretend_agents_mb_after_2_minutes: tell(rows.map((r) => at(r, 120).agents_mb)),
    cpu_percent_of_a_core_first_70_seconds: tell(rows.map((r) => cpu(r, 3, 70))), cpu_percent_afterwards: tell(rows.map((r) => cpu(r, 70, 120))), engine_and_window_first_70_seconds: tell(rows.map((r) => cpu(r, 3, 70, 'app_cpu_s'))), busiest_second_percent: tell(rows.map((r) => Math.max(...r.watch.filter((w) => w.at > 3 && w.at < 120).map((w) => 100 * (w.app_cpu_s + w.agents_cpu_s))))),
    older_typed_ms: time((s) => !s.newest && s.way === 'typed'), older_pasted_ms: time((s) => !s.newest && s.way === 'pasted'), newest_typed_ms: time((s) => s.newest && s.way === 'typed'), newest_pasted_ms: time((s) => s.newest && s.way === 'pasted'),
    older_pasted_start_after_send_ms: time((s) => !s.newest && s.way === 'pasted' && s.slept, 'start_after_send_ms'), older_that_slept: `${sends.filter((s) => !s.newest && s.slept).length} of ${sends.filter((s) => !s.newest).length}`, newest_that_slept: `${sends.filter((s) => s.newest && s.slept).length} of ${sends.filter((s) => s.newest).length}`, same_chat: `${sends.filter((s) => s.same_chat).length} of ${sends.length}`, longest_idle_s: Math.max(...sends.map((s) => s.idle_s)),
  }
}
writeFileSync(join(out, 'sleep.json'), JSON.stringify(res, null, 1)); console.log(JSON.stringify(res, null, 1))
if (failed) { console.log(`${failed} rounds failed`); process.exit(1) }
