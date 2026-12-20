import { tell } from './ask'
import { goItems } from './goopen'
import { type MenuItem } from './kit/kit'
import { copy } from './md'
import { busy, elsewhere, mine, shelved, stoppable, shell } from './store'
import { keyOf } from './theme'
import type { Problem, Task } from './types'
import { allPinned, archive, comeBack, laterBox, pin } from './putaway'
import { deleteWord, remove, rename } from './tasks'
import { giveAny } from './works'
import { cols, fits, go, markUnread, openTask, readTo, say, unread, view } from './ui'

/// The menu of a task, the same from the title, the sidebar, the overview and a right click. In a file of its own, because only
/// a click needs it: the sidebar reads it after the first screen.

/// A chat without a folder can get one at any moment.
const placeRow = (t: Task): MenuItem[] => (t.works !== 'alone' ? [] : [{ t: 'Give it a folder', icon: 'folder-git-2', off: stoppable(t), r: stoppable(t) ? 'when it’s done' : undefined, do: stoppable(t) ? undefined : () => giveAny(t) }])

/// Groups by what they're about, each with the same order every time: open it, its changes, keep it tidy, its work, another
/// agent or chat, its files, and last what takes it away. A group without anything in it leaves no line behind.
export function taskItems(ts: Task[]): MenuItem[] {
  const t = ts[0], one = ts.length === 1, works = ts.filter(stoppable), waits = ts.filter((x) => x.state === 'stopped' || x.state === 'failed'), dots = ts.filter(unread), v = view()
  // Only what a task has: without changes there is nothing to read or to send, without a pull request nothing to open.
  const changed = one && t.lines.files > 0, pull = one && t.github?.pull && !t.github.merged ? t.github.pull : null
  const groups: MenuItem[][] = [
    [...(one && !('task' in v && v.task === t.id) ? [{ t: 'Open', icon: 'message-square', r: 'Enter', do: () => openTask(t) } as const] : []),
      ...(one && !mine && !t.deleted && !elsewhere(t.id) ? [
        ...(v.at === 'chat' && v.task !== t.id && !cols().includes(t.id) ? [{ t: 'Open beside', icon: 'panel-right', off: fits() < 2, r: fits() < 2 ? 'needs a wider window' : undefined, do: fits() < 2 ? undefined : () => void import('./beside').then((m) => m.place(t.id)) } as const] : []),
        ...(shell()?.windows ? [{ t: 'Open in its own window', icon: 'external-link', r: keyOf('own'), do: () => void import('./windows').then((m) => m.popOut(t.id)) } as const] : [])] : [])],
    [...(changed && !(v.at === 'review' && v.task === t.id) ? [{ t: 'Read the changes', icon: 'eye', do: () => go({ at: 'review', task: t.id }) } as const] : []),
      ...(changed && t.works === 'copy' && !busy(t) && t.state !== 'question' && t.state !== 'merging' ? [{ t: pull ? `Push to #${pull}` : 'Make a pull request', icon: 'git-merge', do: () => go({ at: 'send', task: t.id }) } as const] : []),
      ...(pull ? [{ t: `Open pull request #${pull}`, icon: 'eye', do: () => go({ at: 'pull', project: t.project, number: pull }) } as const] : [])],
    [{ t: allPinned(ts) ? 'Take off the top' : 'Pin', icon: 'pin', r: keyOf('pin'), do: () => void pin(ts) },
      ...(one ? [{ t: 'Rename', icon: 'pencil', r: keyOf('rename'), do: () => rename(t) } as const] : []),
      ...(dots.length ? [{ t: 'Mark as read', icon: 'check', do: () => dots.forEach(readTo) } as const] : ts.some((x) => !busy(x)) ? [{ t: 'Mark as unread', icon: 'circle-dot', do: () => ts.filter((x) => !busy(x)).forEach(markUnread) } as const] : []),
      ...(ts.some(shelved) ? [{ t: 'Bring back', icon: 'undo-2', do: () => void comeBack(ts) } as const] : []),
      ...(ts.some((x) => !x.put.archived) ? [{ t: 'Put away until…', icon: 'clock', r: keyOf('later'), do: () => laterBox.open(ts.filter((x) => !x.put.archived)) } as const] : [])],
    [...(works.length ? [{ t: 'Stop', icon: 'pause', r: one ? undefined : `${works.length} working`, do: () => works.forEach((x) => void tell({ cmd: 'task.stop', args: { task: x.id } })) } as const] : []),
      ...(waits.length ? [{ t: waits.every((x) => x.state === 'failed') ? 'Try again' : 'Continue', icon: 'play', r: one ? undefined : `${waits.length} stopped`, do: () => waits.forEach((x) => void tell({ cmd: 'task.continue', args: { task: x.id } })) } as const] : [])],
    one ? goItems(t) : [],
    // The task's own copy, where the agent works. Your folder is in the project menu.
    one ? [...placeRow(t), { t: t.works === 'folder' ? 'Show the folder in Explorer' : t.works === 'alone' ? 'Show its files in Explorer' : 'Show its copy in Explorer', icon: 'folder', off: t.works === 'alone' && !t.folder, r: t.works === 'alone' && !t.folder ? 'none yet' : undefined, do: t.works === 'alone' && !t.folder ? undefined : () => void shell()?.showFolder({ task: t.id }).catch((e: Problem) => say(e?.text ?? 'Couldn’t open the folder')) } as const, { t: 'Copy the title', icon: 'copy', do: () => copy(t.title) } as const] : [],
    [...(ts.some((x) => !x.put.archived) ? [{ t: works.length ? 'Stop and archive' : 'Archive', icon: 'archive', r: keyOf('archive'), do: () => void archive(ts) } as const] : []),
      { t: deleteWord(ts), icon: 'trash', red: true, r: 'Del', do: () => remove(ts) }],
  ]
  return groups.filter((g) => g.length).flatMap((g, i) => (i ? [null, ...g] : g))
}

