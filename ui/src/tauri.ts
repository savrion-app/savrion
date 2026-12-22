import { Channel, convertFileSrc, invoke } from '@tauri-apps/api/core'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { getCurrentWindow } from '@tauri-apps/api/window'
import type { BackingUp } from './backing-up'
import type { Dictated, Dictation } from './dictation'
import type { Link, WinSaid } from './link'
import type { News } from './news'
import { address, home } from './pics'
import type { Push } from './protocol'
import type { SoundChoices } from './sound-choices'
import { keep, type Win } from './store'
import { say } from './ui'
import type { Updates } from './updates'
import type { Heard } from './webpage'

/// The link of the real app, through Tauri. In a file of its own together with Tauri's own code: that had to be read before the first
/// word to the engine anyway, so this costs no extra wait, and the first script is smaller.
export function tauri(): Link {
  // Where the engine keeps pasted files: the window knows it, also when SAVRION_DATA points elsewhere.
  void invoke<string>('data_folder').then(home).catch(() => {})
  // WebKit uses pic://localhost/. Keep the validated path segments encoded individually.
  const pictureRoot = convertFileSrc('', 'pic')
  const docRoot = convertFileSrc('', 'doc')
  const win = getCurrentWindow(), view = getCurrentWebview()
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
    // The embedded tab uses WebView2. Other systems follow the existing external-browser path.
    ...(/^Win/i.test(navigator.platform) ? {
      browser: (task, project, what) => invoke('browser', { task, project, what }),
      onBrowser: (f) => void win.listen<Heard>('browser', (e) => f(e.payload)),
    } satisfies Pick<Link, 'browser' | 'onBrowser'> : {}),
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
