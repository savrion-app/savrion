import type { Link } from './link'
import type { Updates } from './updates'

/// The desktop window's part of updates, played. `?newversion`: one is ready. `&busywork`: a task works. `&serves`: a program runs.
/// `?updated`: this version came just now. `?looks`: Check now finds one. `?noinstall`: it didn't work. `?noupdates`: no place to look.
/// `&slowget`: the download takes a minute. `?upd=<state>` starts in one state, for pictures: looking, getting, current, off, offline, pending, broken, unsigned, room, failed,
/// gone (failed, and the download is gone too), drafts, waiting, installing, cant, long.
export function updatesOf(on: (k: string) => boolean, title: () => string | undefined): Pick<Link, 'updates' | 'onUpdates'> {
  const news = ['Chats open twice as fast on a busy computer.', 'You can search in what agents wrote, also in chats from last year.', 'A photo from an iPhone can go straight into the message box.']
  const state = new URLSearchParams(location.search).get('upd')
  const long = state === 'long'
  const ready = long ? { version: '0.12.0-beta.3+windows-x64', news: [...news, 'When an agent asks for permission while you are in another window, Savrion now shows the question in the notification itself, so you can answer without switching back.', 'Settings, Usage shows the cost of each project for the last thirty days, split by agent and by model, with the busiest hour of each day.', 'Very long words likeaveryveryveryveryveryveryveryveryverylongpathwithoutanyspacesinit wrap instead of pushing the window wider.'] } : { version: '0.2.0', news }
  const all = ['newversion', 'updated', 'looks', 'noinstall'].some(on) || (!!state && state !== 'cant')
  const failure = (version: string) => `Savrion ${version} couldn’t be installed. You still have 0.1.0, and nothing changed.`
  const problems: Record<string, string> = {
    offline: 'There is no connection to the list of versions now. Savrion tries it again later.',
    pending: 'The installer isn’t available yet. Savrion will try again later.',
    broken: 'The new version didn’t come in whole, so it was thrown away. Savrion tries it again tomorrow.',
    unsigned: 'What came in wasn’t signed by the makers of Savrion, so it was thrown away. Nothing of it ran.',
    room: 'There is not enough room on this disk for the new version.',
    failed: failure('0.2.0'), gone: failure('0.2.0'),
    drafts: 'A draft hasn’t been saved yet. Try again in a moment.',
  }
  const busyTitle = 'Fix double charge on retry'
  let u: Updates = { can: all, on: state !== 'off', version: on('updated') ? '0.2.0' : '0.1.0', doing: null, part: 0,
    ready: on('newversion') || on('noinstall') || ['failed', 'drafts', 'waiting', 'installing', 'long'].includes(state ?? '') ? ready : null,
    looked: all && state !== 'unknown' ? Date.now() - 3.6e6 : null, problem: on('noinstall') ? failure('0.2.0') : problems[state ?? ''] ?? null, calm: null, done: on('updated') ? ready : null }
  if (state === 'looking') u = { ...u, doing: 'looking' }
  if (state === 'getting') u = { ...u, doing: 'getting', part: 62 }
  if (state === 'waiting') u = { ...u, doing: 'waiting', calm: { works: [busyTitle], runs: [], waits: [], soon: false } }
  if (state === 'installing') u = { ...u, doing: 'installing' }
  let hear: (u: Updates | null, probe?: number) => void = () => {}
  let failOnce = on('unsavedupdate')
  const to = (c: Partial<Updates>) => { u = { ...u, ...c }; hear(u); return u }, calm = { works: [] as string[], runs: [] as string[], waits: [], soon: false }, done: object[] = []
  Object.assign(window, { updatesAsked: done, askTyped: (probe?: number) => hear(null, probe), workDone: () => to({ doing: 'installing', calm: null }), updatesTo: to })
  return {
    onUpdates: (f) => { hear = f },
    updates: async (w) => {
      done.push(w)
      switch (w.do) {
        case 'on': { const unsaved = failOnce; failOnce = false; return to({ on: w.on, unsaved }) }
        case 'seen': return to({ done: null })
        case 'cancel': return to({ calm: null, doing: null })
        case 'look': {
          if (u.doing) return u
          const finds = on('looks') || ['broken', 'room', 'gone', 'unsigned', 'pending'].includes(state ?? '')
          // `&slowget`: slow enough to look at the download.
          const slow = on('slowget') ? 60 : 1
          setTimeout(() => to(on('nonet') ? { doing: null, problem: problems.offline } : finds ? { doing: 'getting', part: 12 } : { doing: null, looked: Date.now() }), 300)
          if (finds && !on('nonet')) for (const [at, part] of [[500, 40], [700, 62], [850, 100]]) setTimeout(() => to({ part }), at * (part > 62 ? slow : 1))
          if (finds && !on('nonet')) setTimeout(() => to({ doing: null, ready, looked: Date.now() }), 900 * slow)
          return to({ doing: 'looking', problem: null })
        }
        case 'install': {
          if (!u.ready || u.doing) return u
          if (on('busywork')) return to({ doing: 'waiting', problem: null, calm: { ...calm, works: [title() ?? 'fix it'] } })
          if (on('serves') && !w.anyway) return to({ calm: { ...calm, runs: ['localhost:5173'] } })
          return to({ doing: 'installing', problem: null, calm: null })
        }
        default: return u
      }
    },
  }
}
