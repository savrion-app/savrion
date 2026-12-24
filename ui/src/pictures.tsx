import { fail, isPicture, loadViewer, openIn, pic, type Pic, shows, useGone } from './files-show'
import { Icon } from './kit/kit'
import { learn } from './pics'
import type { Item, Row } from './rows'
import { shownName } from './shown'
import type { Step } from './types'

/// The pictures of a chat. files.tsx has what the message box needs of a picture; this comes with the chat's rows.

/// A small picture. When it can't be loaded, its name and a quiet note instead, never a broken picture.
export function Thumb({ p, open, className }: { p: Pic; open?: () => void; className?: string }) {
  useGone()
  if (!shows(p)) return <span className="pic-no" title={shownName(p.path)}><Icon n="image" z={14} /><span>{p.name}</span><small>{p.src ? 'can’t be loaded' : 'not shown here'}</small></span>
  // The viewer is read as soon as there is something to open with it.
  void loadViewer()
  const img = <img src={p.src!} alt={p.name} draggable={false} loading="lazy" onError={() => fail(p.src!)} />
  return open ? <button type="button" className={className ?? 'pic-t'} title={shownName(p.path)} aria-label={`Open ${p.name}`} onClick={open}>{img}</button> : img
}

/// A step with a picture in the chat: one that the agent made, or how the page in the browser tab looked after it.
export const isShot = (it: { step: Step; state: string }) => (it.step.kind === 'picture' || it.step.kind === 'page') && it.state === 'ok'
/// The picture of a step. One of the page is in Savrion's own folder, at a place that Savrion chose, and the other ones are in the copy of the task.
export function picOf(s: Step, task: string): Pic { if (s.kind !== 'page') return pic(s.file!, task); learn(s.file!); return pic(s.file!) }
/// What stands with a step or in an answer: what came from a tool, and the picture of the step itself.
export const picsOf = (x: Item | Row, task: string): Pic[] => [...(x.k === 'step' && isShot(x) && x.step.file ? [picOf(x.step, task)] : []), ...((x.k === 'step' ? x.pics : x.k === 'pics' ? x : null)?.files ?? []).map((f) => pic(f))]
/// Every picture of a chat that can be shown, in order: yours and the agent's. The viewer goes from one to the next.
export const openInChat = (rows: Row[], task: string, p: Pic) => openIn(chatPictures(rows, task), p)
export function chatPictures(rows: Row[], task: string): Pic[] {
  const out: Pic[] = []
  for (const r of rows) {
    if (r.k === 'me') for (const f of r.files) { if (isPicture(f)) out.push(pic(f)) }
    else if (r.k === 'line') { if (r.made?.kind === 'picture' && r.made.file) out.push(pic(r.made.file)) }
    else for (const x of r.k === 'work' ? r.items : [r]) out.push(...picsOf(x, task))
  }
  return out.filter(shows)
}
