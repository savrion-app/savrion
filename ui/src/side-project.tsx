import { tell } from './ask'
import { openChecks } from './checks-open'
import { B, count, Dialog, groups, type MenuItem } from './kit/kit'
import { hubs } from './github'
import { copy } from './md'
import { openSetup } from './setup-open'
import { shell, world } from './store'
import type { Problem, Project } from './types'
import { go, readTo, say, unread } from './ui'
import { getNew } from './works'
import { laterBox, shelf } from './putaway'
import { keyOf } from './theme'
export { taskItems } from './task-menu'

// The menu of a project in the sidebar, and taking one off the list. Read after the first screen, because only a click needs it.

export function projectItems(p: Project, gone: (p: Project) => void): MenuItem[] {
  const news = [...world.tasks.values()].filter((t) => t.project === p.id && !t.deleted && unread(t))
  return groups(
    [{ t: 'New task here', icon: 'square-pen', do: () => go({ at: 'new', project: p.id }) }, ...(news.length ? [{ t: 'Mark all as read', icon: 'check', r: news.length, do: () => news.forEach(readTo) } as const] : [])],
    [{ t: 'Open folder', icon: 'folder', do: () => void shell()?.showFolder({ project: p.id }).catch((e: Problem) => say(e?.text ?? 'Couldn’t open the folder', { bad: true })) }, { t: 'Copy path', icon: 'copy', do: () => copy(p.folder) },
      ...(p.base && hubs.get(p.id)?.problem?.kind !== 'github_none' ? [{ t: 'Get what’s new from GitHub', icon: 'arrow-down', do: () => getNew(p) } as const] : []), { t: 'Find the folder', icon: 'search', r: 'if you moved it', do: () => void import('./computer').then((m) => m.findFolder(p)) }],
    [{ t: 'Getting copies ready', icon: 'package', do: () => openSetup(p.id) }, { t: 'Checks', icon: 'list-checks', r: 'yours to run', do: () => openChecks(p.id) }, { t: 'Project settings', icon: 'settings', do: () => go({ at: 'settings', page: 'project', project: p.id }) }],
    [{ t: 'Take it off the list…', icon: 'x', red: true, r: 'your files stay', do: () => gone(p) }],
  )
}

export const moreItems = (): MenuItem[] => [
  { t: 'Pull requests', icon: 'git-merge', do: () => go({ at: 'pulls' }) },
  { t: 'Issues', icon: 'circle-dot', do: () => go({ at: 'issues' }) },
  ...(shelf().length ? [{ t: 'Later', icon: 'clock', do: () => laterBox.open([]) } as const] : []),
  null,
  { t: 'Usage', icon: 'gauge', do: () => go({ at: 'settings', page: 'usage' }) },
  { t: 'Storage and memory', icon: 'monitor', do: () => go({ at: 'settings', page: 'resources' }) },
  { t: 'Shortcuts', icon: 'keyboard', r: keyOf('keys'), do: () => go({ at: 'settings', page: 'keys' }) },
]

export function Gone({ p, close }: { p: Project; close: () => void }) {
  return <Dialog label="Take this project off the list?" close={close} className="ask"><h2>Take “{p.name}” off the list?</h2><p>Your folder and its files stay. {p.tasks > 0 && `Its ${count(p.tasks, 'task')} also ${p.tasks === 1 ? 'leaves' : 'leave'} the list.`}</p>
    <div className="acts"><B data-first h={34} onClick={close}>Keep it</B><B h={34} onClick={() => { close(); void tell({ cmd: 'project.remove', args: { project: p.id } }) }}>Take it off</B></div></Dialog>
}
