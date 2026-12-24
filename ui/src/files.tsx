import { createRoot, type Root } from 'react-dom/client'
import type { ChipsProps } from './chips'
export { chatPictures, isShot, openInChat, picOf, Thumb } from './pictures'
import { base, fileIcon } from './kit/more'
import { piece } from './part'
import { shownName } from './shown'
import { shell, Signal, useSignal } from './store'

/// Files that go with a message. Agents read them by their path, so what was pasted is saved as a file first.

/// Pictures that were pasted in this window, at once. Everything else comes through the window's own address for pictures.
export const pasted = new Map<string, string>()
export const isPicture = (p: string) => fileIcon(p) === 'image'
/// `task`: a step's file in that task's copy. Null: the window may not show it, so it's only a name.
export const source = (p: string, task?: string) => (isPicture(p) ? (task === undefined && pasted.get(p)) || shell()?.picture(p, task) || null : null)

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

/// The chips of a message come in a file of their own. A chat that opens waits for them.
export const Chips = piece<ChipsProps>(() => import('./chips').then((m) => m.Chips))
