import { tell } from './ask'
import { goItems } from './goopen'
import { agentTerm, back, canTerm, toTerm } from './interm-open'
import { count, type MenuItem } from './kit/kit'
import { groups } from './kit/more'
import { copy } from './md'
import { agentName, busy, elsewhere, isEarly, mine, shelved, stoppable, shell } from './store'
import { keyOf } from './theme'
import type { Problem, Task } from './types'
import { allPinned, archive, comeBack, laterBox, pin } from './putaway'
import { remove, rename } from './tasks'
import { deleteWord } from './tasks-more'
import { giveAny } from './works'
import { cols, fits, go, markUnread, openTask, readTo, say, unread, view } from './ui'
import { folderApp, inFolders } from './startup-label'

/// The menu of a task, the same from the title, the sidebar, the overview and a right click. In a file of its own, because only
/// a click needs it: the sidebar reads it after the first screen.

/// A chat without a folder can get one, once it is done.
const placeRow = (t: Task): MenuItem[] => (t.works !== 'alone' || t.spot || stoppable(t) ? [] : [{ t: 'Give it a folder', icon: 'folder', do: () => giveAny(t) }])

const show = (t: Task) => void shell()?.showFolder({ task: t.id }).catch((e: Problem) => say(e?.text ?? 'Couldn’t open the folder', { bad: true }))

/// What few people need every day stands together behind one line. With only one choice left, that one stands there itself, with its
/// whole name. `short`: its name in the second list, where the line above it says the rest.
type Few = Exclude<MenuItem, null> & { short: string }
const few = (t: string, icon: 'external-link' | 'copy', all: Few[]): MenuItem[] => (all.length > 1 ? [{ t, icon, into: all.map(({ short, ...m }) => ({ ...m, t: short })) }] : all.map(({ short: _, ...m }) => m))

/// Grouped by what you want: open it, get on with the work, keep it in order, open it elsewhere or take it along, and last, in red,
/// delete. What can't be done now isn't in it. `editor`: opens a file in your editor, when the bar above the chat has no button for it.
export function taskItems(ts: Task[], editor?: () => void): MenuItem[] {
  // What was chosen can be gone before the code of this menu is there.
  if (!ts.length) return []
  // The engine doesn't have these yet, so there is less to do with them.
  if (ts.some((t) => isEarly(t.id))) return [
    ...(ts.length > 1 ? [] : [{ t: 'Rename', icon: 'pencil', r: keyOf('rename'), do: () => rename(ts[0]) } as const, { t: 'Copy the title', icon: 'copy', do: () => copy(ts[0].title) } as const]),
    { t: allPinned(ts) ? 'Unpin' : 'Pin', icon: 'pin', r: keyOf('pin'), do: () => void pin(ts) }, null,
    { t: 'Delete', icon: 'trash', red: true, r: 'Del', do: () => remove(ts) },
  ]
  const t = ts[0], one = ts.length === 1, works = ts.filter(stoppable), waits = ts.filter((x) => x.state === 'stopped' || x.state === 'failed'), dots = ts.filter(unread), v = view()
  const here = 'task' in v && v.task === t.id, live = one && !mine && !t.deleted && !elsewhere(t.id)
  const pull = one && t.works === 'copy' && t.lines.files > 0 && !busy(t) && t.state !== 'question' && t.state !== 'merging', open = t.github?.pull && !t.github.merged ? t.github.pull : null
  return groups(
    one && [
      ...(!here ? [{ t: 'Open', icon: 'message-square', r: 'Enter', do: () => openTask(t) } as const] : []),
      ...(live && v.at === 'chat' && v.task !== t.id && !cols().includes(t.id) && fits() >= 2 ? [{ t: 'Open beside', icon: 'panel-right', do: () => void import('./beside').then((m) => m.place(t.id)) } as const] : []),
      ...(here && agentTerm(t.id) ? [{ t: 'Back to the chat', icon: 'message-square', do: () => back(agentTerm(t.id)!.id) } as const] : []),
    ],
    [
      ...(works.length ? [{ t: 'Stop', icon: 'pause', r: one ? undefined : `${works.length} working`, do: () => works.forEach((x) => void tell({ cmd: 'task.stop', args: { task: x.id } })) } as const] : []),
      ...(waits.length ? [{ t: waits.every((x) => x.state === 'failed') ? 'Try again' : 'Continue', icon: waits.every((x) => x.state === 'failed') ? 'retry' : 'play', r: one ? undefined : `${waits.length} stopped`, do: () => waits.forEach((x) => void tell({ cmd: 'task.continue', args: { task: x.id } })) } as const] : []),
      ...(one && t.lines.files > 0 && !(v.at === 'review' && v.task === t.id) ? [{ t: 'Read the changes', icon: 'eye', r: count(t.lines.files, 'file'), do: () => go({ at: 'review', task: t.id }) } as const] : []),
      ...(pull ? [{ t: open ? `Push to #${open}` : 'Make a pull request', icon: 'git-pull-request', do: () => go({ at: 'send', task: t.id }) } as const] : []),
      ...(one && open ? [{ t: `Open pull request #${open}`, icon: 'git-pull-request', do: () => go({ at: 'pull', project: t.project, number: open }) } as const] : []),
      ...(one ? goItems(t) : []),
    ],
    [
      { t: allPinned(ts) ? 'Unpin' : 'Pin', icon: 'pin', r: keyOf('pin'), do: () => void pin(ts) },
      ...(one ? [{ t: 'Rename', icon: 'pencil', r: keyOf('rename'), do: () => rename(t) } as const] : []),
      ...(dots.length ? [{ t: 'Mark as read', icon: 'check', do: () => dots.forEach(readTo) } as const] : ts.some((x) => !busy(x) && x.state !== 'question') ? [{ t: 'Mark as unread', icon: 'circle-dot', do: () => ts.filter((x) => !busy(x) && x.state !== 'question').forEach(markUnread) } as const] : []),
      ...(ts.some(shelved) ? [{ t: 'Bring back', icon: 'undo-2', do: () => void comeBack(ts) } as const] : []),
      ...(ts.some((x) => !x.put.archived) ? [{ t: 'Put away until…', icon: 'clock', r: keyOf('later'), do: () => laterBox.open(ts.filter((x) => !x.put.archived)) } as const] : []),
      ...(ts.some((x) => !x.put.archived) ? [{ t: works.length ? 'Stop and archive' : 'Archive', icon: 'archive', r: keyOf('archive'), do: () => void archive(ts) } as const] : []),
    ],
    // The task's own copy, where the agent works. Your folder is in the project menu.
    one && [
      ...placeRow(t),
      // What a chat without a folder made is only there, so that stays one click away.
      ...(t.works === 'alone' && t.folder ? [{ t: `Show its files ${inFolders()}`, icon: 'folder', do: () => show(t) } as const] : []),
      ...few('Open in', 'external-link', [
        ...(live && shell()?.windows ? [{ t: 'Open in its own window', short: 'Its own window', icon: 'external-link', r: keyOf('own'), do: () => void import('./windows').then((m) => m.popOut(t.id)) } as const] : []),
        ...(canTerm(t) ? [{ t: 'Open in its terminal', short: `${t.agent === 'claude' ? 'Claude Code' : agentName(t.agent)}, in the terminal`, icon: 'square-terminal', do: () => toTerm(t) } as const] : []),
        ...(editor ? [{ t: 'Open in editor', short: 'Editor', icon: 'file-text', r: keyOf('editor'), do: editor } as const] : []),
        ...(t.works === 'alone' ? [] : [{ t: `Show ${t.works === 'folder' ? 'the folder' : 'its copy'} ${inFolders()}`, short: folderApp(), icon: 'folder', do: () => show(t) } as const]),
      ]),
      ...few('Copy or save', 'copy', [
        { t: 'Copy the title', short: 'Copy the title', icon: 'copy', do: () => copy(t.title) },
        ...(t.seq > 0 ? [{ t: 'Copy the whole chat', short: 'Copy the whole chat', icon: 'copy', do: () => void import('./savechat').then((m) => m.copyChat(t)) }, { t: 'Save the chat as a file…', short: 'Save the chat as a file…', icon: 'file-text', do: () => void import('./savechat').then((m) => m.saveChat(t)) }] as const : []),
      ]),
    ],
    [{ t: deleteWord(ts), icon: 'trash', red: true, r: 'Del', do: () => remove(ts) }],
  )
}
