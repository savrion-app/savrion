import type { FileKind, FileLook, Reply } from './types'
import { keep } from './store'

/// What the engine would say of these files. The password of every locked one is "geheim 12". `slow` in a name takes a second.
const MB = 1024 * 1024, DATA = 'C:\\Savrion\\files'
const known: [RegExp, FileKind, Partial<FileLook>, string | null][] = [
  [/\.docx$/i, 'word', { size: 1.2 * MB, count: 12 }, '.md'],
  [/long.*\.xlsx$/i, 'sheets', { size: 38 * MB, count: 4, line: 'Very long. The agent gets the first part, and knows that.' }, '.md'],
  [/\.xlsx$/i, 'sheets', { size: 84_000, count: 3 }, '.md'],
  [/\.pptx$/i, 'slides', { size: 6.4 * MB, count: 18 }, '.md'],
  [/\.pdf$/i, 'pdf', { size: 2.3 * MB, count: 2 }, '.md'],
  [/\.csv$/i, 'table', { size: 240_000, count: 5120 }, null],
  [/\.heic$/i, 'photo', { size: 2.1 * MB }, 'jpg'],
  [/\.(mp[34]|zip|bmp|epub)$/i, 'other', { size: 9.6 * MB, line: 'The agent gets its name and place, not what is in it.' }, null],
  [/\.svg$/i, 'other', { size: 4200, line: 'The agent reads it as text, not as a picture.' }, null],
  [/\.docx?$/i, 'other', { size: 52_000, state: 'unread', line: 'Can’t be read: it’s from an old version of Word. Save it as .docx and add that one.' }, null],
]
const made = new Map<string, FileLook>()
let n = 0
export async function lookAt(file: string, password: string | null): Promise<Reply> {
  // The engine keeps a .look record beside a converted file. On a demo restart,
  // restore only records from the pretend user's files, without reading any files.
  const was = made.get(file) ?? (file.startsWith(DATA + '\\L') ? keep.get<FileLook | null>('demo:look:' + file, null) : null)
  if (was?.give === file && was.from !== file) return { is: 'look', look: was }
  const name = file.split('\\').at(-1)!, x = known.find(([r]) => r.test(name)), locked = /locked/i.test(name)
  if (/slow/.test(name)) await new Promise((r) => setTimeout(r, 1000))
  const l: FileLook = { kind: x?.[1] ?? 'other', state: 'ready', name, size: x ? 0 : 48_000, count: null, give: file, from: file, line: null, ...x?.[2] }
  if (l.size) l.size = Math.round(l.size)
  if (locked && password !== 'geheim 12') return { is: 'look', look: { ...l, count: null, state: password === null ? 'locked' : 'wrong_password' } }
  if (x?.[3]) {
    n = Math.max(n, keep.get('demo:look-id', 0)) + 1
    l.give = `${DATA}\\L${n}\\${x[3] === '.md' ? name + '.md' : name.replace(/\.\w+$/, '.jpg')}`
    made.set(l.give, l)
    if (file.startsWith('C:\\Users\\sam\\') && keep.set('demo:look-id', n)) keep.set('demo:look:' + l.give, l)
  }
  return { is: 'look', look: l }
}
