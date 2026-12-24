import { useEffect, useRef, useState } from 'react'
import { picturesIn } from './answerpic'
import { MadeList } from './folder'
import { isPicture, pic } from './files-show'
import { draw, readable } from './ink'
import { B, count } from './kit/kit'
import { useFiles } from './panel'
import type { Row } from './rows'
import { ask, busy, type Chat, useSignal } from './store'
import type { FileChange, Task } from './types'

/// What an agent made to be used, in a project: a letter, a sheet, a picture, sound or film. It stands under the answer with Open
/// and Save as, the same as in a chat without a folder. Code never does, because then every answer would end with a list.

/// Not `.key`: that is a presentation on a Mac and a secret everywhere else. Not `.md`, `.html` and `.json`: in a project those are code.
const FOR_YOU = /\.(pdf|docx?|odt|rtf|xlsx?|ods|csv|tsv|pptx?|odp|png|jpe?g|gif|webp|avif|bmp|svg|tiff?|heic|mp3|wav|m4a|aac|ogg|opus|flac|mp4|m4v|mov|webm|mkv|avi)$/i
/// Where tools keep their own files, such as `.next/`, `node_modules/` and `__snapshots__/`.
const TOOLS = /(^|\/)(\.[^/]+|node_modules|__[^/]+__)\//
export const forYou = (path: string) => FOR_YOU.test(path) && !TOOLS.test(path)

type Foot = Extract<Row, { k: 'foot' }>
type Props = { task: Task; chat: Chat; foot: Foot }
/// A turn that only talked or read made nothing, so then nobody has to look.
const makes = (rows: Row[]) => rows.some((r) => r.k === 'work' && r.items.some((x) => x.k === 'helper' || (x.k === 'step' && x.step.kind !== 'read' && x.step.kind !== 'web')))
/// Each file stands under the last answer that changed it.
export function MadeCards({ task, chat, foot }: Props) {
  useSignal(chat.signal)
  const rows = chat.rows.list, to = rows.findIndex((r) => r.key === foot.key), from = rows.findLastIndex((r, i) => i < to && r.k === 'foot'), turn = rows.slice(from + 1, to)
  if (to < 0 || !makes(turn)) return null
  // The next message has the moment that it began. What changed after that belongs to its own answer.
  const next = rows.find((r, i) => i > to && r.k === 'me' && !!r.commit && r.commit !== foot.commit), until = next?.k === 'me' ? next.commit : null
  // A picture that stands in the answer itself has everything there already.
  const drawn = new Set(turn.flatMap((r) => (r.k === 'say' ? picturesIn(r.text, task.id) : [])).map((p) => p.path))
  // One that the agent sent into its answer is a file of Savrion's own, so only what is in it tells that it's the same.
  const sent = turn.flatMap((r) => (r.k === 'pics' ? r.files : [])).join('\n')
  return until && foot.commit ? <Older task={task} from={foot.commit} until={until} drawn={drawn} sent={sent} /> : <Newest task={task} from={foot.commit} drawn={drawn} sent={sent} />
}
type Shown = { drawn: Set<string>; sent: string }
const Newest = ({ task, from, ...shown }: { task: Task; from: string | null } & Shown) => <Cards task={task} files={useFiles(task, from).files} {...shown} />
/// Looked up once, and again when a later turn is over or was taken back. Not at every step of the agent.
function Older({ task, from, until, ...shown }: { task: Task; from: string; until: string } & Shown) {
  const [files, set] = useState<FileChange[] | null>(null), l = task.lines, stamp = useRef('')
  if (!stamp.current || !busy(task)) stamp.current = `${l.files} ${l.added} ${l.removed}`
  useEffect(() => {
    let on = true
    const since = (from: string) => ask({ cmd: 'task.files', args: { task: task.id, from } }).then((a) => (a.is === 'files' ? a.files : []))
    void since(from).then(async (all) => { const mine = all.filter((f) => forYou(f.path)), later = mine.length ? new Set((await since(until)).map((f) => f.path)) : null; if (on) set(mine.filter((f) => !later?.has(f.path))) }, () => {})
    return () => { on = false }
  }, [task.id, from, until, stamp.current])
  return <Cards task={task} files={files} {...shown} />
}
/// What is in a picture, small enough to compare. Null: it can't be read.
const printOf = (src: string | null) => (src ? readable(src).then((i) => `${i.naturalWidth} ${i.naturalHeight} ${draw(i, 256, 256).c.toDataURL()}`).catch(() => null) : Promise.resolve(null))
/// Which of these files are the same picture as one that was sent. Null while it's being looked at.
function useSame(task: string, files: string, sent: string) {
  const key = files && sent ? `${files}\n\n${sent}` : '', [found, set] = useState<{ key: string; same: Set<string> }>({ key: '', same: new Set() })
  useEffect(() => {
    if (!key) return
    let on = true
    const names = files.split('\n'), prints = (all: (string | null)[]) => Promise.all(all.map(printOf))
    void Promise.all([prints(names.map((f) => pic(f, task).src)), prints(sent.split('\n').map((f) => pic(f).src))]).then(([a, b]) => { if (on) set({ key, same: new Set(names.filter((_, i) => a[i] !== null && b.includes(a[i]))) }) })
    return () => { on = false }
  }, [key, task])
  return !key || found.key === key ? found.same : null
}
const SHOWN = 3
function Cards({ task, files, drawn, sent }: { task: Task; files: FileChange[] | null } & Shown) {
  const mine = (files ?? []).filter((f) => f.state !== 'removed' && forYou(f.path) && !drawn.has(f.path)), same = useSame(task.id, mine.filter((f) => isPicture(f.path)).map((f) => f.path).join('\n'), sent)
  // Until that is known a picture waits, so that no card comes and goes.
  const [all, setAll] = useState(false), list = mine.filter((f) => (same ? !same.has(f.path) : !isPicture(f.path))), more = list.length - SHOWN
  if (!list.length) return null
  // One more takes no more room than the button for it.
  return <div className="made-in"><MadeList task={task} files={all || more < 2 ? list : list.slice(0, SHOWN)} />
    {more > 1 && <B k="gho" className="made-m" icon={all ? 'chevrons-up' : 'chevrons-down'} aria-expanded={all} onClick={() => setAll(!all)}>{all ? 'Show fewer' : `Show ${count(more, 'more file')}`}</B>}</div>
}
