import type { BackingUp } from './backing-up'
import { address, home } from './pics'
import type { News } from './news'
import type { Push, Request } from './protocol'
import { keep, type Win } from './store'
import { say, type View } from './ui'
import type { UpdateDo, Updates } from './updates'
import type { Do, Heard } from './webpage'
import type { Dictated, DictationDo, Dictation } from './dictation'
import type { SoundChoices, SoundEdit } from './sound-choices'

// Listen before the first message box appears, even while the updates screen is still loading.
let typed = 0
globalThis.addEventListener?.('input', () => { typed = Date.now() }, true)
export const recentInput = () => Date.now() - typed < 60_000

export type Then = 'nothing' | 'open' | 'beside'
export type WinDo = { do: 'list' } | { do: 'open'; task: string; mouse?: boolean } | { do: 'go'; task: string | null; go: object } | { do: 'leave'; task?: string; then: Then } | { do: 'blocked'; attempt: number } | { do: 'done'; attempt: number; draft: Record<string, string> } | { do: 'top' | 'narrow'; on: boolean } | { do: 'title'; text: string }
export type WinSaid = { is: 'list'; all: Win[] } | { is: 'left'; task: string; draft: Record<string, string> | null; then: Then } | { is: 'close'; attempt: number } | { is: 'news'; news: News } | { is: 'go'; go: { task?: string; auto?: string; new?: boolean; search?: boolean; view?: View } }

/// Everything the interface needs from outside. The app has one through Tauri, `npm run dev` has one that plays a recording.
export interface Link {
  /// Starts listening. The first message is a snapshot.
  attach(on: (p: Push) => void): void
  send(r: Request): void
  /// None of these are part of the protocol, because only the window can do them.
  pickFolder(): Promise<string | null>
  pickFiles(): Promise<string[]>
  openUrl(url: string, error?: 'inline'): void | Promise<boolean>
  /// Explorer, at the folder of a project or the copy of a task, with `path` in it selected. Refuses with a Problem.
  showFolder(at: { project?: string; task?: string; path?: string }): Promise<void>
  /// The editors that are here, with an id and a name. The first one is used until the user chooses.
  editors?(): Promise<[string, string][]>
  /// A file of the copy of a task, in the user's own editor or else the program Windows opens it with. Refuses with a Problem.
  /** `own`: in the program that belongs to the file, such as the browser for a page. */ openEditor(at: { task: string; path: string; own?: boolean; /** Counted from 1. A window from before 21 December 2026 opens only the file. */ line?: number; column?: number }): Promise<void>
  /// Where the window can load a picture from. Null: it may not. `task`: `file` is a step's file in the copy of that task.
  picture(file: string, task?: string): string | null
  /// Files of a task that aren't text or a picture (`see.rs`). Not there: this window can't show them. `bytes` and `page` refuse with a
  /// Problem. `play`: where a player gets sound and film. `page`: a new address for the frame of a web page, with what the user allows it.
  /// `frame`: the page that draws a PDF. `alone`: a frame has a program of its own, so scripts in one can't hold up the window.
  see?: { bytes(task: string, path: string): Promise<ArrayBuffer>; page(task: string, path: string, scripts: boolean, net: boolean): Promise<string>; play(task: string, path: string): string; frame: string; alone: boolean }
  /// `onFullScreen` says whether the window is really full screen (F11), at once and after each change. It gives back
  /// what ends the listening.
  window: { minimise(): void; maximise(): void; close(): void; fullScreen(): void; drag(): void; zoom(by: number): void; onFullScreen(f: (full: boolean) => void): () => void }
  /// Files that are dropped on the window. `over` is true while they hang above it.
  /// `folder`: only one folder was dropped, and this is its path.
  onDrop(f: (files: string[] | null, over: boolean, folder?: string, at?: [number, number]) => void): void
  notificationSounds?(edit?: SoundEdit): Promise<SoundChoices | null>
  /// The sound of a notification, once, if the user turned it on for one of these.
  newsSound?(kinds: News['kind'][]): void
  /// Whether Savrion starts with Windows, in the tray. Null: this system can't do it.
  startup(): Promise<boolean | null>
  setStartup(on: boolean): Promise<void>
  /// How this computer writes a time. Null: not known, then the language decides.
  clockHours?(): Promise<'12' | '24' | null>
  /// The icon of the program in Windows, as pixels in every size (see appicon.ts).
  appIcon?(pixels: Uint8Array): Promise<void>
  /// Windows asks where a file goes and what it's called there, and whether it may replace one. Null: nowhere.
  saveAs(name: string): Promise<string | null>
  /// A picture by the address it shows at, saved where the user picks. Gives the name it got. Null: they changed their mind.
  savePicture?(src: string): Promise<string | null>
  /// A text such as a whole chat, saved where the user picks. `name`: what the window to save starts with. Gives the name it got. Null: they changed their mind.
  saveText?(name: string, text: string): Promise<string | null>
  /// The browser tab of a task: what it should do, and what its page does. Not there: this system has no such tab.
  browser?(task: string, project: string, what: Do): Promise<unknown>
  onBrowser?(f: (h: Heard) => void): void
  /// What the tab doesn't have on this system: `find`, `tools`, `point` or `scheme`. Not there: it has everything, as on Windows.
  browserLacks?: string[]
  /// Said once: the page crashed and was loaded again just now, or the whole window was.
  cameBack?(): Promise<'page' | 'window' | null>
  /// Windows with one chat: what should happen, and what did. Not there: this is the only window. See chats.rs.
  windows?(what: WinDo): Promise<unknown>
  onWindows?(f: (h: WinSaid) => void): void | Promise<void>
  /// New versions appear in main. Every chat window answers typing checks.
  updates?(what: UpdateDo): Promise<Updates>
  onUpdates?(f: (u: Updates | null, probe?: number) => void): void
  /// While the engine backs up the chats before a new version changes how they are saved. See backing-up.ts.
  onBackup?(f: (b: BackingUp) => void): void
  /// Speaking a message (dictation.rs). Not there: a desktop window from before it.
  dictation?(what: DictationDo): Promise<Dictation>
  /// A model is on its way, came or went. Every window hears it.
  onDictation?(f: (d: Dictation) => void): void
  /// Starts the program that writes down one message. Refuses with a word for why. `speaks`: the language, as two or three letters.
  listen?(id: string, speaks: string, hear: (h: Dictated) => void): Promise<void>
  /// The next part of the sound: 16,000 samples a second, two bytes each. It stays in memory.
  sound?(part: Uint8Array): Promise<void>
  /// What the spelling check would write instead, after a right click in a box that wasn't taken away from the browser.
  onSpelling?(f: (words: string[]) => void): void
}

async function tauri(): Promise<Link> {
  const [{ invoke, Channel, convertFileSrc }, { getCurrentWindow }, { getCurrentWebview }] = await Promise.all([
    import('@tauri-apps/api/core'), import('@tauri-apps/api/window'), import('@tauri-apps/api/webview')])
  // Where the engine keeps pasted files: the window knows it, also when SAVRION_DATA points elsewhere.
  void invoke<string>('data_folder').then(home).catch(() => {})
  // WebKit uses pic://localhost/. Keep the validated path segments encoded individually.
  const pictureRoot = convertFileSrc('', 'pic')
  const docRoot = convertFileSrc('', 'doc')
  const win = getCurrentWindow(), view = getCurrentWebview()
  // Windows has the browser tab. Elsewhere the window knows whether it's switched on (`computer::browser_tab`), and what it lacks.
  const windows = /^Win/i.test(navigator.platform)
  const lacks = windows ? [] : await invoke<string[] | null>('browser', { task: '', project: '', what: { do: 'there' } }).catch(() => null)
  return {
    attach(on) { const ch = new Channel<Push>(); ch.onmessage = on; void invoke('attach', { ch }) },
    send(r) { void invoke('send', { m: JSON.stringify(r) }) },
    // Cancel resolves to null. A rejected desktop call may contain a private path or sign-in URL.
    pickFolder: () => invoke<string | null>('plugin:dialog|open', { options: { directory: true } })
      .catch(() => { say('Couldn’t open the folder picker', { bad: true }); return null }),
    // The window keeps picked and dropped pictures in our own folder first, so they can be shown.
    pickFiles: () => invoke<string[]>('pick_files'),
    picture: (file, task) => address(file, task)?.replace('http://pic.localhost/', pictureRoot) ?? null,
    see: {
      bytes: (task, path) => invoke<ArrayBuffer>('see_file', { task, path }), page: (task, path, scripts, net) => invoke<string>('see_page', { task, path, scripts, net }),
      play: (task, path) => docRoot + 'play/' + [task, ...path.split('/')].map(encodeURIComponent).join('/'), frame: docRoot + 'pdf/frame.html', alone: /^Win/i.test(navigator.platform),
    },
    openUrl: async (url, error) => {
      try { await invoke('plugin:opener|open_url', { url }); return true }
      catch { if (error !== 'inline') say('Couldn’t open this link', { bad: true }); return false }
    },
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
    notificationSounds: (edit) => invoke<SoundChoices | null>('notification_sounds', { edit: edit ?? null }),
    newsSound: (kinds) => void invoke('news_sound', { kinds }),
    clockHours: () => invoke<'12' | '24' | null>('clock_hours'),
    startup: () => invoke<boolean | null>('starts_with_windows'), setStartup: (on) => invoke('start_with_windows', { on }),
    appIcon: (pixels) => invoke('app_icon', pixels),
    savePicture: (src) => invoke('save_picture', { src }), saveText: (name, text) => invoke('save_text', { name, text }),
    saveAs: (name) => invoke<string | null>('plugin:dialog|save', { options: { defaultPath: name } }),
    // A system without the tab opens every address in the user's own browser.
    ...(Array.isArray(lacks) ? {
      browser: (task, project, what) => invoke('browser', { task, project, what }),
      onBrowser: (f) => void win.listen<Heard>('browser', (e) => f(e.payload)),
      ...(lacks.length ? { browserLacks: lacks } : {}),
    } satisfies Pick<Link, 'browser' | 'onBrowser' | 'browserLacks'> : {}),
    cameBack: () => invoke<'page' | 'window' | null>('came_back'),
    windows: (what) => invoke('windows', { what }),
    onWindows(f) {
      const ready = win.listen<Win[]>('chats', (e) => f({ is: 'list', all: e.payload })); void win.listen<Extract<WinSaid, { is: 'left' }>>('chats-left', (e) => f({ ...e.payload, is: 'left' }))
      void win.listen<number>('savrion-close', (e) => f({ is: 'close', attempt: e.payload })); void win.listen<News>('savrion-news', (e) => f({ is: 'news', news: e.payload })); void win.listen<Extract<WinSaid, { is: 'go' }>['go']>('savrion-go', (e) => f({ is: 'go', go: e.payload }))
      return ready.then(() => {})
    },
    updates: (what) => invoke('updates', { what }), onUpdates(f) { void win.listen<Updates>('updates', (e) => f(e.payload)); void win.listen<number>('updates-typed', (e) => f(null, e.payload)) },
    onBackup(f) { void win.listen<BackingUp>('backing-up', (e) => f(e.payload)) },
    dictation: (what) => invoke('dictation', { what }), onDictation(f) { void win.listen<Dictation>('dictation', (e) => f(e.payload)) },
    listen(id, speaks, hear) { const ch = new Channel<Dictated>(); ch.onmessage = hear; return invoke('dictation_listen', { ch, id, speaks }) },
    sound: (part) => invoke('dictation_sound', part),
    onSpelling: (f) => void win.listen<string[]>('savrion-spelling', (e) => f(e.payload)),
  }
}

export const connect = (): Promise<Link> =>
  // The recording is left out of the real app by the build, so it can never show up there.
  import.meta.env.MODE === 'demo' ? import('./demo').then((m) => m.demo()) : tauri()

export function watchWindows(l: Link, load: () => Promise<{ hear: (event: WinSaid) => void }>) {
  // Register before asking. A later broadcast wins even while the screen is loading.
  let live = false, loading: ReturnType<typeof load> | undefined
  const screen = () => loading ??= load()
  const ready = l.onWindows?.(event => {
    if (event.is === 'list') live = true
    void screen().then(m => m.hear(event))
  })
  void Promise.resolve(ready).then(() => l.windows?.({ do: 'list' })).then(all => {
    if (live || !Array.isArray(all)) return
    return screen().then(m => { if (!live) m.hear({ is: 'list', all }) })
  })
}
