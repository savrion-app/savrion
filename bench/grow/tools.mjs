// How a browser says what its memory is made of. For grow.mjs and demo.mjs.
import { writeFileSync } from 'node:fs'
const str = JSON.stringify
export const MB = (n) => Math.round(n / 104857.6) / 10

/// A line of our own to the browser of the window, for what kit.mjs doesn't pass on.
export async function line(url) {
  const ws = new WebSocket(url), wait = new Map(), on = new Map(); let n = 0; await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = no })
  ws.onmessage = (e) => { const m = JSON.parse(e.data); if (m.id) { const w = wait.get(m.id); wait.delete(m.id); m.error ? w.no(new Error(m.error.message)) : w.ok(m.result) } else on.get(m.method)?.(m.params) }
  return { on: (k, f) => on.set(k, f), send: (method, params = {}) => new Promise((ok, no) => { const id = ++n; wait.set(id, { ok, no }); setTimeout(() => { if (wait.delete(id)) no(new Error('No answer to ' + method)) }, 120_000); ws.send(str({ id, method, params })) }), close: () => ws.close() }
}
/// How the browser itself divides the memory of its programs.
export async function parts(b) {
  const all = []; let end; const done = new Promise((r) => { end = r }); b.on('Tracing.dataCollected', (p) => all.push(...p.value)); b.on('Tracing.tracingComplete', end)
  await b.send('Tracing.start', { transferMode: 'ReportEvents', traceConfig: { includedCategories: ['disabled-by-default-memory-infra', '__metadata'], excludedCategories: ['*'], memoryDumpConfig: { triggers: [] } } })
  const r = await b.send('Tracing.requestMemoryDump', { levelOfDetail: 'detailed' }); await b.send('Tracing.end'); await done
  const names = new Map(all.filter((e) => e.ph === 'M' && e.name === 'process_name').map((e) => [e.pid, e.args.name])), res = { ok: r.success, programs: [] }
  for (const e of all.filter((e) => e.ph === 'v')) {
    const d = e.args.dumps, a = d?.allocators; if (!a) continue
    const size = (k) => parseInt(a[k]?.attrs?.size?.value ?? '0', 16), kids = (k) => Object.keys(a).filter((x) => x.startsWith(k + '/') && !x.slice(k.length + 1).includes('/')), sum = (k, deep = 3) => size(k) || (deep ? kids(k).reduce((n, x) => n + sum(x, deep - 1), 0) : 0)
    const list = {}; for (const k of [...new Set(Object.keys(a).map((k) => k.split('/')[0]))]) { if (k === 'global') continue; const v = sum(k); if (v < 2e5) continue; list[k] = MB(v); for (const x of kids(k)) { const y = sum(x); if (y > 4e5) list[x.replace(/0x[0-9A-Fa-f]+/, '#')] = MB(y); for (const z of kids(x)) { const q = sum(z); if (q > 1e6) list[z.replace(/0x[0-9A-Fa-f]+/g, '#')] = MB(q) } } }
    const t = d.process_totals; res.programs.push({ pid: e.pid, is: names.get(e.pid), totals: t && Object.fromEntries(Object.entries(t).filter(([, v]) => typeof v === 'string').map(([k, v]) => [k, MB(parseInt(v, 16))])), whole: Object.values(list).length && Object.entries(list).filter(([k]) => !k.includes('/')).reduce((n, [, v]) => n + v, 0), list })
  }
  return res
}
/// The objects of the page by kind, from a snapshot after a collection.
export async function objects(p, file) {
  let text = []; p.on('HeapProfiler.addHeapSnapshotChunk', (x) => text.push(x.chunk)); await p.send('HeapProfiler.enable'); await p.send('HeapProfiler.takeHeapSnapshot', { reportProgress: false }); const s = JSON.parse(text.join('')); text = null
  const f = s.snapshot.meta.node_fields, w = f.length, [T, N, S] = ['type', 'name', 'self_size'].map((k) => f.indexOf(k)), types = s.snapshot.meta.node_types[T], by = new Map(), kind = new Map(), long = []
  for (let i = 0; i < s.nodes.length; i += w) { const t = types[s.nodes[i + T]], z = s.nodes[i + S], name = s.strings[s.nodes[i + N]], k = `${t}: ${['string', 'concatenated string', 'sliced string', 'code'].includes(t) ? '' : name.slice(0, 60)}`, o = by.get(k) ?? [0, 0]; o[0] += z; o[1]++; by.set(k, o); kind.set(t, (kind.get(t) ?? 0) + z); if (t === 'string' && z > 20_000) long.push([MB(z), name.slice(0, 90)]) }
  writeFileSync(file, str({ kinds: Object.fromEntries([...kind].sort((a, b) => b[1] - a[1]).map(([k, v]) => [k, MB(v)])), top: [...by].sort((a, b) => b[1][0] - a[1][0]).slice(0, 60).map(([k, [z, n]]) => [k, MB(z), n]), long: long.sort((a, b) => b[0] - a[0]).slice(0, 25) }, null, 1))
}

