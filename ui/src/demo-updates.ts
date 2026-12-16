import type { Link } from './link'
import type { Updates } from './updates'

/// The desktop window's part of updates, played. `?newversion`: one is ready. `&busywork`: a task works. `&serves`: a program runs.
/// `?updated`: this version came just now. `?looks`: Check now finds one. `?noinstall`: it didn't work. `?noupdates`: no place to look.
export function updatesOf(on: (k: string) => boolean, title: () => string | undefined): Pick<Link, 'updates' | 'onUpdates'> {
  const news = ['Chats open twice as fast on a busy computer.', 'You can search in what agents wrote, also in chats from last year.', 'A photo from an iPhone can go straight into the message box.']
  const ready = { version: '0.2.0', news }, all = ['newversion', 'updated', 'looks', 'noinstall'].some(on)
  let u: Updates = { can: all, on: true, version: on('updated') ? '0.2.0' : '0.1.0', doing: null, part: 0, ready: on('newversion') || on('noinstall') ? ready : null, looked: all ? Date.now() - 3.6e6 : null, problem: on('noinstall') ? 'Savrion 0.2.0 couldn’t be installed. You still have 0.1.0, and nothing changed.' : null, calm: null, done: on('updated') ? ready : null }
  let hear: (u: Updates | null, probe?: number) => void = () => {}
  let failOnce = on('unsavedupdate')
  const to = (c: Partial<Updates>) => { u = { ...u, ...c }; hear(u); return u }, calm = { works: [] as string[], runs: [] as string[], waits: [], soon: false }, done: object[] = []
  Object.assign(window, { updatesAsked: done, askTyped: (probe?: number) => hear(null, probe), workDone: () => to({ doing: 'installing', calm: null }) })
  return {
    onUpdates: (f) => { hear = f },
    updates: async (w) => {
      done.push(w)
      switch (w.do) {
        case 'on': { const unsaved = failOnce; failOnce = false; return to({ on: w.on, unsaved }) }
        case 'seen': return to({ done: null })
        case 'cancel': return to({ calm: null, doing: null })
        case 'look':
          setTimeout(() => to(on('nonet') ? { doing: null, problem: 'There is no connection to the list of versions now. Savrion tries it again later.' } : on('looks') ? { doing: 'getting', part: 40 } : { doing: null, looked: Date.now() }), 300)
          if (on('looks') && !on('nonet')) setTimeout(() => to({ doing: null, ready, looked: Date.now() }), 900)
          return to({ doing: 'looking', problem: null })
        case 'install': {
          if (on('busywork')) return to({ doing: 'waiting', calm: { ...calm, works: [title() ?? 'fix it'] } })
          if (on('serves') && !w.anyway) return to({ calm: { ...calm, runs: ['localhost:5173'] } })
          return to({ doing: 'installing', calm: null })
        }
        default: return u
      }
    },
  }
}
