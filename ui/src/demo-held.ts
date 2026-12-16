import type { Held, Id, Problem, World } from './types'

/// What was kept after a delete, for the demo and the tests. ?unused: nothing. ?helds: 500 of them. ?long: very long names. ?taken: something
/// else has the name of the first. ?gone: the first is put back or deleted somewhere else meanwhile. ?stuck: nothing can be deleted.
let list: Held[] | null = null, names: Set<string>
const no = (kind: Problem['kind'], text: string) => { throw { kind, text, detail: null } satisfies Problem }
function fresh(w: World, on: (k: string) => boolean): Held[] {
  if (on('unused')) return []
  const tasks = w.tasks.filter((t) => !t.deleted), far = on('long') ? `${'a-very-long-folder-name-that-never-ends\\'.repeat(5)}` : ''
  const all: [string, boolean, number, number][] = [['raw\\first day.mov', false, 2_100_000_000, 0.4], ['old exports', true, 940_000_000, 26], ['data\\customers.sqlite', false, 160_000_000, 24 * 9]]
  if (on('helds')) for (let i = 0; i < 497; i++) all.push([`raw\\take ${String(i + 1).padStart(3, '0')}${i % 9 ? '.mov' : ''}`, i % 9 === 0, 4e6 + ((i * 7_919_000) % 800e6), 24 * 10 + i * 20])
  return all.map(([path, folder, bytes, hours], i) => { const t = tasks[i % Math.max(1, tasks.length)], lost = i === 2 || !t; return { id: `held${i}`, task: lost ? 'a-task-that-is-gone' : t.id, title: lost ? 'Clean up the test data' : t.title, path: `C:\\Projects\\tidepool\\${far}${on('long') ? path.replace(/([^\\]+)$/, `${'Donaudampfschifffahrtsgesellschaft'.repeat(4)} $1`) : path}`, at: new Date(Date.now() - hours * 3.6e6).toISOString(), bytes, folder } })
}
export const heldCalls = {
  read: (w: World, on: (k: string) => boolean) => ({ is: 'held' as const, held: (list ??= fresh(w, on)) }),
  sum: (w: World, on: (k: string) => boolean) => heldCalls.read(w, on).held.reduce((n, h) => n + h.bytes, 0),
  act(id: Id, name: string | null | undefined, put: boolean, on: (k: string) => boolean) {
    const h = list?.find((x) => x.id === id), first = list?.[0]?.id === id
    if (on('gone') && first) list = list!.slice(1)
    if (!h || (on('gone') && first)) no('other', 'This isn’t there anymore.')
    if (!put && on('stuck')) no('folder_busy', 'Files of this task are still open in another program. Close it and try again.')
    const at = h!.path.lastIndexOf('\\') + 1; names ??= new Set(on('taken') && list![0] ? [list![0].path, list![0].path.replace(/(\.\w+)$/, ' (2)$1')] : [])
    if (put && name && /[\\/:*?"<>|]/.test(name)) no('other', 'A file can’t have this name.')
    if (put && names.has(name ? h!.path.slice(0, at) + name : h!.path)) no('taken', 'There is something else with this name now.')
    list = list!.filter((x) => x.id !== id)
  },
}
