import { Menu, type MenuItem } from './kit/kit'
import { shownName } from './shown'
import { addProject, openAdd } from './start'
import { world } from './store'
import type { Project } from './types'

const recent = () => [...world.projects.values()].sort((a, b) => b.used.localeCompare(a.used))
export function Folders({ p, set, shut }: { p?: Project; set: (id: string) => void; shut: () => void }) {
  const list = recent()
  return <Menu className="projects" label="Folder" close={shut} items={[{ t: 'No folder', sub: 'Just a chat. Files it makes are kept with it', icon: 'message-square', radio: true, on: !p, do: () => set('') }, null,
      ...list.map((x): MenuItem => ({ t: shownName(x.name), sub: shownName(x.folder), icon: 'folder-git-2', radio: true, on: x.id === p?.id, do: () => set(x.id) })), ...(list.length ? [null] : []),
      { t: 'Choose a folder', icon: 'folder', do: () => void addProject().then((x) => x && set(x.id)) }, { t: 'Clone from GitHub or start from nothing', icon: 'plus', do: openAdd }]} />
}
