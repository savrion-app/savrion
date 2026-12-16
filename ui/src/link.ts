import { address, home } from './pics'
import type { Push, Request } from './protocol'
import { keep, type Win } from './store'
import type { View } from './ui'
import type { UpdateDo, Updates } from './updates'
import type { Do, Heard } from './webpage'

// Listen before the first message box appears, even while the updates screen is still loading.
let typed = 0
globalThis.addEventListener?.('input', () => { typed = Date.now() }, true)
export const recentInput = () => Date.now() - typed < 60_000

export type Then = 'nothing' | 'open' | 'beside'
export type WinDo = { do: 'list' } | { do: 'open'; task: string; mouse?: boolean } | { do: 'go'; task: string | null; go: object } | { do: 'leave'; task?: string; then: Then } | { do: 'done'; draft: Record<string, string> } | { do: 'top' | 'narrow'; on: boolean } | { do: 'title'; text: string }
export type WinSaid = { is: 'list'; all: Win[] } | { is: 'left'; task: string; draft: Record<string, string> | null; then: Then } | { is: 'close' } | { is: 'go'; go: { task?: string; auto?: string; new?: boolean; search?: boolean; view?: View } }

/// Everything the interface needs from outside. The app has one through Tauri, `npm run dev` has one that plays a recording.
export interface Link {
  /// Starts listening. The first message is a snapshot.
  attach(on: (p: Push) => void): void
  send(r: Request): void
  /// None of these are part of the protocol, because only the window can do them.
  pickFolder(): Promise<string | null>
  pickFiles(): Promise<string[]>
  openUrl(url: string): void
  /// Explorer, at the folder of a project or the copy of a task, with `path` in it selected. Refuses with a Problem.
  showFolder(at: { project?: string; task?: string; path?: string }): Promise<void>
  /// The editors that are here, with an id and a name. The first one is used until the user chooses.
  editors?(): Promise<[string, string][]>
  /// A file of the copy of a task, in the user's own editor or else the program Windows opens it with. Refuses with a Problem.
  /** `own`: in the program that belongs to the file, such as the browser for a page. */ openEditor(at: { task: string; path: string; own?: boolean }): Promise<void>
  /// Where the window can load a picture from. Null: it may not. `task`: `file` is a step's file in the copy of that task.
  picture(file: string, task?: string): string | null
  /// `onFullScreen` says whether the window is really full screen (F11), at once and after each change. It gives back
  /// what ends the listening.
  window: { minimise(): void; maximise(): void; close(): void; fullScreen(): void; drag(): void; zoom(by: number): void; onFullScreen(f: (full: boolean) => void): () => void }
  /// Files that are dropped on the window. `over` is true while they hang above it.
  /// `folder`: only one folder was dropped, and this is its path.
  onDrop(f: (files: string[] | null, over: boolean, folder?: string, at?: [number, number]) => void): void
  /// Whether Savrion starts with Windows, in the tray. Null: this system can't do it.
  startup(): Promise<boolean | null>
  setStartup(on: boolean): Promise<void>
  /// The icon of the program in Windows, as pixels in every size (see appicon.ts).
  appIcon?(pixels: Uint8Array): Promise<void>
  /// Windows asks where a file goes and what it's called there, and whether it may replace one. Null: nowhere.
  saveAs(name: string): Promise<string | null>
  /// The browser tab of a task: what it should do, and what its page does. Not there: this system has no such tab.
  browser?(task: string, project: string, what: Do): Promise<unknown>
  onBrowser?(f: (h: Heard) => void): void
  /// Said once: the page crashed and was loaded again just now, or the whole window was.
  cameBack?(): Promise<'page' | 'window' | null>
  /// Windows with one chat: what should happen, and what did. Not there: this is the only window. See chats.rs.
  windows?(what: WinDo): Promise<unknown>
  onWindows?(f: (h: WinSaid) => void): void
  /// New versions appear in main. Every chat window answers typing checks.
  updates?(what: UpdateDo): Promise<Updates>
  onUpdates?(f: (u: Updates | null, probe?: number) => void): void
  /// What the spelling check would write instead, after a right click in a box that wasn't taken away from the browser.
  onSpelling?(f: (words: string[]) => void): void
}

async function tauri(): Promise<Link> {
  const [{ invoke, Channel }, { getCurrentWindow }, { getCurrentWebview }] = await Promise.all([
    import('@tauri-apps/api/core'), import('@tauri-apps/api/window'), import('@tauri-apps/api/webview')])
  // Where the engine keeps pasted files: the window knows it, also when SAVRION_DATA points elsewhere.
  void invoke<string>('data_folder').then(home).catch(() => {})
  const win = getCurrentWindow(), view = getCurrentWebview()
  const pick = (options: object) => invoke<string | string[] | null>('plugin:dialog|open', { options })
  return {
    attach(on) { const ch = new Channel<Push>(); ch.onmessage = on; void invoke('attach', { ch }) },
    send(r) { void invoke('send', { m: JSON.stringify(r) }) },
    pickFolder: async () => (await pick({ directory: true })) as string | null,
    // The window keeps picked and dropped pictures in our own folder first, so they can be shown.
    pickFiles: () => invoke<string[]>('pick_files'),
    picture: (file, task) => address(file, task),
    openUrl: (url) => void invoke('plugin:opener|open_url', { url }),
    showFolder: (at) => invoke('show_in_folder', at),
    openEditor: (at) => invoke('open_in_editor', { ...at, with: keep.get<string | null>('editor', null) }),
    editors: () => invoke('editors'),
    window: {
      minimise: () => void win.minimize(), maximise: () => void win.toggleMaximize(), close: () => void win.close(), drag: () => void win.startDragging(),
      fullScreen: async () => win.setFullscreen(!(await win.isFullscreen())), zoom: (by) => void view.setZoom(by),
      onFullScreen(f) {
        let off: (() => void) | undefined, gone = false
        const tell = () => void win.isFullscreen().then((full) => { if (!gone) f(full) }).catch(() => {})
        tell(); void win.onResized(tell).then((u) => { if (gone) u(); else off = u })
        return () => { gone = true; off?.() }
      },
    },
    onDrop(f) {
      void view.onDragDropEvent(({ payload: p }) => { if (p.type === 'leave') f(null, false); else if (p.type !== 'drop') f(null, true, undefined, [p.position.x / devicePixelRatio, p.position.y / devicePixelRatio]) })
      void win.listen<string[]>('dropped', (e) => f(e.payload, false))
      void win.listen<string>('dropped_folder', (e) => f([e.payload], false, e.payload))
    },
    startup: () => invoke<boolean | null>('starts_with_windows'), setStartup: (on) => invoke('start_with_windows', { on }),
    appIcon: (pixels) => invoke('app_icon', pixels),
    saveAs: (name) => invoke<string | null>('plugin:dialog|save', { options: { defaultPath: name } }),
    browser: (task, project, what) => invoke('browser', { task, project, what }), onBrowser: (f) => void win.listen<Heard>('browser', (e) => f(e.payload)),
    cameBack: () => invoke<'page' | 'window' | null>('came_back'),
    windows: (what) => invoke('windows', { what }),
    onWindows(f) {
      void win.listen<Win[]>('chats', (e) => f({ is: 'list', all: e.payload })); void win.listen<Extract<WinSaid, { is: 'left' }>>('chats-left', (e) => f({ ...e.payload, is: 'left' }))
      void win.listen('savrion-close', () => f({ is: 'close' })); void win.listen<Extract<WinSaid, { is: 'go' }>['go']>('savrion-go', (e) => f({ is: 'go', go: e.payload }))
    },
    updates: (what) => invoke('updates', { what }), onUpdates(f) { void win.listen<Updates>('updates', (e) => f(e.payload)); void win.listen<number>('updates-typed', (e) => f(null, e.payload)) },
    onSpelling: (f) => void win.listen<string[]>('savrion-spelling', (e) => f(e.payload)),
  }
}

export const connect = (): Promise<Link> =>
  // The recording is left out of the real app by the build, so it can never show up there.
  import.meta.env.MODE === 'demo' ? import('./demo').then((m) => m.demo()) : tauri()
