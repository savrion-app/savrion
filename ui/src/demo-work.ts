import type { Change, Reply, Request, SearchFile, SearchLine, Task } from './types'

/// Working with files in the demo: what the engine does, in memory. `?slowsearch`: a search takes its time.
type Needs = {
  on: (k: string) => boolean
  send: (...c: Change[]) => void
  /// Every file of a task (an empty folder ends with `/`), what is in it, and whether Git leaves it out.
  all: (t: Task) => Set<string>; text: (t: Task, path: string) => string; quiet: (path: string) => boolean
}
const SECRET = /(^|\/)\.env(\.(?!.*example$).*)?$/i, BINARY = /\.(png|jpe?g|gif|zip|exe|pdf)$/i
export function workDemo({ on, send, all, text, quiet }: Needs) {
  let run = 0
  async function search(t: Task, id: string, want: string, exact: boolean, word: boolean) {
    const me = ++run, low = (s: string) => (exact ? s : s.toLowerCase()), w = low(want), part = /[\p{L}\p{N}_]/u; let looked = 0
    for (const path of [...all(t)].sort()) {
      if (quiet(path) || SECRET.test(path) || BINARY.test(path) || path.endsWith('/')) continue
      await new Promise((r) => setTimeout(r, on('slowsearch') ? 150 : 1))
      if (run !== me) return
      looked++
      const lines = text(t, path).split('\n').flatMap((s, i): SearchLine[] => {
        const trim = s.trim(), hay = low(trim), at: [number, number][] = []
        for (let k = hay.indexOf(w); k >= 0; k = hay.indexOf(w, k + w.length)) if (!word || !(part.test(hay[k - 1] ?? '') || part.test(hay[k + w.length] ?? ''))) at.push([k, k + w.length])
        return at.length ? [{ line: i + 1, text: trim, at }] : []
      })
      if (lines.length) send({ is: 'search', id, files: [{ path, lines } satisfies SearchFile], end: null })
    }
    send({ is: 'search', id, files: [], end: { looked, large: on('largefile') ? 1 : 0, more: false, problem: null } })
  }
  const done: Reply = { is: 'done' }
  return {
    answer(r: Request, t?: Task): Reply | null {
      switch (r.cmd) {
        case 'task.search': void search(t!, r.args.id, r.args.text, !!r.args.exact, !!r.args.word); return done
        case 'task.search.stop': run++; return done
      }
      return null
    },
  }
}
