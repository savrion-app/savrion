import { createRoot, type Root } from 'react-dom/client'
import { tell } from './ask'
import type { ChipsProps } from './chips'
import { base, fileIcon, Icon } from './kit/kit'
import { piece } from './part'
import { learn } from './pics'
import type { Row } from './rows'
import { shownName } from './shown'
import { shell, Signal, useSignal } from './store'
import type { Step } from './types'

/// Files that go with a message. Agents read them by their path, so what was pasted is saved as a file first.

/// Pictures that were pasted in this window, at once. Everything else comes through the window's own address for pictures.
const pasted = new Map<string, string>()
const isPicture = (p: string) => fileIcon(p) === 'image'
/// `task`: a step's file in that task's copy. Null: the window may not show it, so it's only a name.
export const source = (p: string, task?: string) => (isPicture(p) ? (task === undefined && pasted.get(p)) || shell()?.picture(p, task) || null : null)

async function base64(b: Blob) {
  const url = await new Promise<string>((yes, no) => { const r = new FileReader(); r.onload = () => yes(r.result as string); r.onerror = () => no(r.error); r.readAsDataURL(b) })
  return url.slice(url.indexOf(',') + 1)
}
/// Gives the path, or null when it didn't work. `tell` then already said why.
export async function keepFile(b: Blob, name: string): Promise<string | null> {
  const r = await tell({ cmd: 'file.keep', args: { name, data: await base64(b) } })
  if (r?.is !== 'text') return null
  learn(r.text)
  if (b.type.startsWith('image/')) pasted.set(r.text, URL.createObjectURL(b))
  return r.text
}

// ---------- pictures, small, and large on click

/// A picture as the chat shows it. `path` is what the agent or you used, for the title.
export type Pic = { src: string | null; path: string; name: string }
export const pic = (path: string, task?: string): Pic => ({ src: source(path, task), path, name: shownName(base(path.replace(/\\/g, '/'))) })
/// Addresses that didn't give a picture: moved, deleted, or refused by the window.
const gone = new Set<string>()
const sGone = new Signal()
export const fail = (src: string) => { if (!gone.has(src)) { gone.add(src); sGone.fire() } }
/// Whether it can be shown, as far as anyone knows yet.
export const shows = (p: Pic) => !!p.src && !gone.has(p.src)
/// A picture can fail between rendering the thumbnail and subscribing to changes.
export function useGone() { useSignal(sGone) }

export const loadViewer = () => import('./viewer')
let root: Root | null = null
/// The picture large, with the others of the list next to it. Its code comes in its own file, after the first screen.
/// It lives on its own on the page: the rows of a chat come and go as you scroll or the window changes, and it must stay.
export function showPictures(list: Pic[], at: number) {
  void loadViewer().then(({ default: Viewer }) => {
    root ??= createRoot(document.body.appendChild(document.createElement('div')))
    root.render(<Viewer key={Math.random()} list={list} at={at} close={() => root?.render(null)} fail={fail} />)
  })
}
export const openIn = (list: Pic[], p: Pic) => { const at = list.findIndex((x) => x.src === p.src); showPictures(at < 0 ? [p] : list, Math.max(0, at)) }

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
/// Every picture of a chat that can be shown, in order: yours and the agent's. The viewer goes from one to the next.
export const openInChat = (rows: Row[], task: string, p: Pic) => openIn(chatPictures(rows, task), p)
export function chatPictures(rows: Row[], task: string): Pic[] {
  const out: Pic[] = []
  for (const r of rows) {
    if (r.k === 'me') for (const f of r.files) { if (isPicture(f)) out.push(pic(f)) }
    else if (r.k === 'work') for (const it of r.items) if (it.k === 'step' && isShot(it) && it.step.file) out.push(picOf(it.step, task))
  }
  return out.filter(shows)
}

/// The chips of a message come in a file of their own. A chat that opens waits for them.
export const Chips = piece<ChipsProps>(() => import('./chips').then((m) => m.Chips))
