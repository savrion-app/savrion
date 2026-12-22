import type { Change, Problem, Reply, Request, SearchFile, SearchLine, Task, TextFile, TextForm } from './types'

/// Working with files in the demo: what the engine does, in memory. `?slowsearch`: a search takes its time.
type Needs = {
  on: (k: string) => boolean
  send: (...c: Change[]) => void
  /// Every file of a task (an empty folder ends with `/`), what is in it, and whether Git leaves it out.
  all: (t: Task) => Set<string>; text: (t: Task, path: string) => string; quiet: (path: string) => boolean
  put: (t: Task, path: string, text: string) => void; drop: (t: Task, path: string) => void
}
const no = (text: string): Problem => ({ kind: 'other', text, detail: null })
const SECRET = /(^|\/)\.env(\.(?!.*example$).*)?$/i, BINARY = /\.(png|jpe?g|gif|zip|exe|pdf)$/i
export function workDemo({ on, send, all, text, quiet, put, drop }: Needs) {
  let run = 0
  const forms = new Map<string, TextForm>()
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
  const file = (t: Task, path: string): TextFile => { const s = text(t, path); return { text: s, state: `s${s.length}-${[...s].reduce((h, c) => (h * 31 + c.charCodeAt(0)) | 0, 7)}`, form: forms.get(path) ?? { code: 'utf8', mark: false, ends: 'lf' } } }
  const done: Reply = { is: 'done' }
  return {
    /// Another program writes in a file.
    write: (t: Task, path: string, s: string | null) => (s === null ? drop(t, path) : put(t, path, s)),
    read: (t: Task, path: string) => text(t, path),
    answer(r: Request, t?: Task): Reply | null {
      switch (r.cmd) {
        case 'task.search': void search(t!, r.args.id, r.args.text, !!r.args.exact, !!r.args.word); return done
        case 'task.search.stop': run++; return done
        case 'task.text': {
          const { path } = r.args
          if (SECRET.test(path)) throw no('This file holds secrets, so Savrion doesn’t open it. You can change it in your own editor.')
          if (BINARY.test(path)) throw no('This isn’t plain text, or a save could damage it, so it can’t be changed here.')
          if (!all(t!).has(path)) throw no('This file isn’t there anymore.')
          return { is: 'text_file', file: file(t!, path) }
        }
        case 'task.write': {
          const { path, state } = r.args, now = all(t!).has(path) ? file(t!, path) : null
          if ((now?.state ?? null) !== state && now?.text !== r.args.text) return { is: 'differs', now }
          forms.set(path, r.args.form); put(t!, path, r.args.text)
          return { is: 'written', state: file(t!, path).state }
        }
      }
      return null
    },
  }
}
