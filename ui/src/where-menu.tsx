import { Menu, type MenuItem } from './kit/kit'
import { shownName } from './shown'
import { addProject, openAdd } from './start'
import { world } from './store'
import type { Project, WorksIn } from './types'

const recent = () => [...world.projects.values()].sort((a, b) => b.used.localeCompare(a.used))
export function Folders({ p, set, shut }: { p?: Project; set: (id: string) => void; shut: () => void }) {
  const list = recent()
  return <Menu className="projects" label="Folder" close={shut} items={[{ t: 'No folder', sub: 'Just a chat. Files it makes are kept with it', icon: 'message-square', radio: true, on: !p, do: () => set('') }, null,
      ...list.map((x): MenuItem => ({ t: shownName(x.name), sub: shownName(x.folder), icon: 'folder-git-2', radio: true, on: x.id === p?.id, do: () => set(x.id) })), ...(list.length ? [null] : []),
      { t: 'Choose a folder', icon: 'folder', do: () => void addProject().then((x) => x && set(x.id)) }, { t: 'Clone from GitHub or start from nothing', icon: 'plus', do: openAdd }]} />
}

export function Workplaces({ copy, set, shut }: { copy: boolean; set: (w: WorksIn) => void; shut: () => void }) {
  return <Menu className="works" label="Where it works" close={shut} items={[{ t: 'In the folder itself', sub: 'Changes are there at once, and you can undo almost all of them', icon: 'folder', radio: true, on: !copy, do: () => set('folder') }, { t: 'In its own copy', sub: 'Useful when several tasks change the same files, or to look before it counts', icon: 'layers', radio: true, on: copy, do: () => set('copy') }]} />
}
