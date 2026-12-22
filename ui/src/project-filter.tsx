import { B, cx, Icon, Mark } from './kit/kit'
import { ovOnly } from './nav'
import { shownName, shownText } from './shown'
import { addProject } from './start'
import { busy, needsYou, sAny, shelved, useSignal, useWorld, world } from './store'
import { CHATS, groupOf } from './works'

/// The overview already shows every task. There the sidebar has one line per project: what needs you and what works in it.
export function ProjectFilter() {
  const w = useWorld(); useSignal(sAny); useSignal(ovOnly.s)
  const counts = new Map<string, { you: number; on: number }>()
  for (const t of w.tasks.values()) {
    if (t.deleted || shelved(t)) continue
    const key = groupOf(t), row = counts.get(key) ?? { you: 0, on: 0 }
    if (needsYou(t)) row.you++
    if (busy(t)) row.on++
    counts.set(key, row)
  }
  return (
    <>
      {world.projects.size > 0 && <h2><span className="side-p"><span>Projects</span></span><B k="gho" h={24} icon="plus" lab="Open another folder" onClick={() => void addProject()} /></h2>}
      {[...[...w.projects.values()].sort((a, b) => b.used.localeCompare(a.used)), ...(counts.has(CHATS) ? [{ id: CHATS, name: 'Chats', folder: 'Without a folder' }] : [])].map((p) => {
        const { you, on } = counts.get(p.id) ?? { you: 0, on: 0 }, cur = ovOnly.id === p.id
        return <button key={p.id} type="button" className={cx('nav', cur && 'on')} aria-pressed={cur} title={shownName(p.folder)} onClick={() => ovOnly.set(cur ? null : p.id)}>
          <Icon n={p.id === CHATS ? 'message-square' : 'folder'} z={18} /><span dir="auto">{shownText(p.name)}</span>
          {(you > 0 || on > 0) && <small className="pc">{you > 0 && <><Mark s="ask" z={12} />{you}</>}{on > 0 && <><Mark s="work" z={12} />{on}</>}</small>}</button>
      })}
    </>
  )
}
