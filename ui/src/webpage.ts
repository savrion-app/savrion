import { type At, setLast, sites } from './browse'
import { shell, Signal } from './store'
import type { Id, Task } from './types'
import { say } from './ui'

/// What is known of the page of each task, as the window tells it. It stays when you look at another tab or task.

export type Area = { x: number; y: number; width: number; height: number; /** How wide the whole interface is, in the same pixels. Not on Windows. */ of?: number }
/// The calls of `apps/desktop/src/browser.rs`.
export type Do =
  | { do: 'open'; url?: string; path?: string; at?: Area; scroll?: [number, number] } | { do: 'place'; at: Area | null } | { do: 'reload'; fresh: boolean } | { do: 'zoom'; to: number } | { do: 'scheme'; scheme: string }
  | { do: 'aside' | 'back' | 'forward' | 'stop' | 'tools' | 'find' | 'picture' | 'last' | 'clear' | 'marks' | 'close' | 'now' }
  | { do: 'where'; sel: string; tag: string; words: string } | { do: 'scroll'; x: number; y: number } | { do: 'answer'; id: number; yes: boolean; path?: string }
/// What the page did or asks. Its words come from the page or from another site: only ever shown as text.
export type Line = { key: number; is: 'asks' | 'leaves' | 'saved' | 'stuck'; id?: number; what?: string; from?: string; name?: string; size?: number; url?: string; ok?: boolean }
export type Heard = { task: Id } & (
  | { is: 'page'; url: string; file: string | null; title: string; loading: boolean; error: string | null; back: boolean; forward: boolean }
  | { is: 'agent'; url: string; file: string | null }
  | { is: 'zoom'; to: number } | { is: 'key'; key: string; ctrl: boolean; alt: boolean; shift: boolean; /** Cmd on a Mac. */ meta?: boolean } | { is: 'rests' | 'crashed' } | { is: 'over'; id: number } | Omit<Line, 'key'>)

/// `undefined`: it didn't work, and a message said why.
export const ask = <T = unknown>(t: Task, what: Do): Promise<T | undefined> => shell()!.browser!(t.id, t.project || t.id, what).then((r) => r as T, (e) => { if (what.do !== 'place' && what.do !== 'aside' && what.do !== 'picture') say(typeof e === 'string' ? e : 'The browser can’t do that now', { bad: true }); return undefined })

export const sPage = new Signal()
let keys = 0
export class Page {
  url = ''; file: string | null = null; title = ''; loading = false; error: string | null = null; back = false; forward = false
  alive = false; opening = false; asked = 0; lines: Line[] = []
  zoom = 1; size: 'full' | 'tablet' | 'phone' = 'full'; scheme: 'savrion' | 'light' | 'dark' = 'savrion'
  /// How much the page is made smaller to fit a size of a phone. The zoom that you chose comes on top of it.
  fit = 1
  picture: { src: string; at: number } | null = null
  scroll: [number, number] | undefined
  /// The project is made with tools: its index.html only works with its own server.
  needsServer = false
  /// Looks again where it stands. There while the tab is open.
  follow: (() => void) | null = null
  private shot: Promise<void> | null = null
  private read = false
  constructor(public task: Task) {}
  set(c: Partial<Page>) { Object.assign(this, c); sPage.fire() }

  open(at: At) {
    this.set({ opening: true, error: null, loading: true, ...(at.path !== undefined ? { file: at.path, url: this.file === at.path ? this.url : '' } : { file: null, url: at.url! }) })
    const scroll = this.scroll; this.scroll = undefined
    void ask(this.task, { do: 'open', ...at, scroll }).then((r) => { this.set({ opening: false, alive: r !== undefined, ...(r === undefined ? { loading: false, error: 'other' } : {}) }) })
  }
  /// Takes over a page that the agent opened before this tab was there. False: there is none.
  async adopt(): Promise<boolean> {
    const n = await ask<Extract<Heard, { is: 'page' }> | null>(this.task, { do: 'now' })
    if (!n?.url || n.url === 'about:blank' || this.alive || this.opening) return !!this.alive || this.opening
    this.hear({ ...n, task: this.task.id, is: 'page' }); this.set({ alive: true }); return true
  }
  /// The page as it looks now. Two at once share one.
  shoot(): Promise<void> {
    return (this.shot ??= ask<string | null>(this.task, { do: 'picture' }).then(async (src) => {
      if (typeof src !== 'string') return
      const i = new Image(); i.src = src; await i.decode().catch(() => {})
      this.set({ picture: { src, at: Date.now() } })
    }).finally(() => { this.shot = null }))
  }
  /// The picture from before, also from before a restart.
  async readLast() {
    if (this.read) return
    this.read = true
    const l = await ask<{ picture: string; at: number; scroll: [number, number] } | null>(this.task, { do: 'last' })
    if (l?.picture && !this.picture) this.set({ picture: { src: l.picture, at: l.at } })
  }
  answer(l: Line, yes: boolean, path?: string) { this.drop(l); void ask(this.task, { do: 'answer', id: l.id!, yes, path }) }
  drop(l: Line) { this.set({ lines: this.lines.filter((x) => x !== l) }) }

  hear(h: Heard) {
    switch (h.is) {
      case 'page':
        if (h.url === 'about:blank') return
        this.set({ url: h.url, file: h.file, title: h.title, loading: h.loading, error: h.error, back: h.back, forward: h.forward })
        if (!h.error && !h.loading) setLast(this.task.id, h.file ? { path: h.file } : { url: h.url })
        return
      // The agent made the page, or used it. It's the same one that you see.
      case 'agent': this.set({ alive: true, opening: false, url: h.url, file: h.file, error: this.error === 'crashed' ? null : this.error }); return
      case 'zoom': { const z = h.to / this.fit; if (Math.abs(z - this.zoom) > 0.01) this.set({ zoom: Math.round(z * 100) / 100 }); return }
      case 'key': (document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent('keydown', { key: h.key, ctrlKey: h.ctrl, altKey: h.alt, shiftKey: h.shift, metaKey: !!h.meta, bubbles: true, cancelable: true })); return
      case 'rests': this.read = false; this.set({ alive: false, loading: false, lines: [] }); void ask<{ scroll?: [number, number] } | null>(this.task, { do: 'last' }).then((l) => { if (Array.isArray(l?.scroll)) this.scroll = l.scroll }); return
      case 'crashed': this.set({ alive: false, loading: false, error: 'crashed', lines: [] }); return
      case 'over': this.set({ lines: this.lines.filter((l) => l.id !== h.id) }); return
      default: {
        const { task: _, ...l } = h as { task: Id } & Omit<Line, 'key'>
        // A page that keeps trying gets one line, not a hundred.
        this.set({ lines: [...this.lines.filter((x) => x.is !== l.is || (l.is === 'asks' && x.what !== l.what)), { ...l, key: ++keys }].slice(-4) })
      }
    }
  }
}

const pages = new Map<Id, Page>()
let hears = false
export function pageOf(t: Task): Page {
  if (!hears) { hears = true; shell()!.onBrowser!((h) => pages.get(h.task)?.hear(h)) }
  let p = pages.get(t.id)
  if (!p) pages.set(t.id, (p = new Page(t)))
  p.task = t; p.needsServer = !!sites.get(t.id)?.includes('package.json')
  return p
}
