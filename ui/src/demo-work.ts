import type { Change, Problem, Reply, Request, SearchFile, SearchLine, Task, TextFile, TextForm } from './types'

/// Working with files in the demo: what the engine does, in memory. `?slowsearch`: a search takes its time. `?nobin`: there is
/// no Recycle Bin.
type Needs = {
  on: (k: string) => boolean
  send: (...c: Change[]) => void
  /// Every file of a task (an empty folder ends with `/`), what is in it, and whether Git leaves it out.
  all: (t: Task) => Set<string>; text: (t: Task, path: string) => string; quiet: (path: string) => boolean
  put: (t: Task, path: string, text: string) => void; drop: (t: Task, path: string) => void
}
const no = (text: string): Problem => ({ kind: 'other', text, detail: null })
const SECRET = /(^|\/)\.env(\.(?!.*example$).*)?$/i, BINARY = /\.(png|jpe?g|gif|zip|exe|pdf)$/i, up = (p: string) => (p.includes('/') ? p.slice(0, p.lastIndexOf('/')) : '')
export function workDemo({ on, send, all, text, quiet, put, drop }: Needs) {
  let run = 0, n = 0
  const bin = new Map<string, { path: string; files: [string, string][] }>(), forms = new Map<string, TextForm>()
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
  const inside = (t: Task, p: string) => [...all(t)].filter((x) => x === p || x.startsWith(p + '/')), there = (t: Task, p: string) => inside(t, p).length > 0
  const takeOut = (t: Task, p: string) => { const l = inside(t, p).map((x): [string, string] => [x, x.endsWith('/') ? '' : text(t, x)]); for (const [x] of l) drop(t, x); return l }
  /// A folder that gets empty stays.
  const stays = (t: Task, p: string) => { const d = up(p); if (d && !there(t, d)) put(t, d + '/', '') }
  const name = (p: string) => { for (const x of p.split('/')) { if (!x || x === '.' || x === '..') throw no('This isn’t a name.'); if (/[<>:"|?*\\]/.test(x)) throw no('A name can’t have any of these signs: < > : " | ? *'); if (/^(con|nul|aux|prn|com\d|lpt\d)(\.|$)/i.test(x)) throw no('Windows keeps this name for itself.') } }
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
        case 'task.make': name(r.args.path); if (there(t!, r.args.path)) throw no('Something here already has this name.'); put(t!, r.args.path + (r.args.folder ? '/' : ''), ''); return done
        case 'task.rename': {
          const { from, to } = r.args
          name(to); if (there(t!, to) && from.toLowerCase() !== to.toLowerCase()) throw no('Something here already has this name.')
          if (!there(t!, from)) throw no('This file isn’t there anymore.')
          for (const [p, s] of takeOut(t!, from)) put(t!, to + p.slice(from.length), s)
          stays(t!, from); return done
        }
        case 'task.remove': {
          if (on('nobin') && !r.args.forever) return { is: 'removed', gone: [], no_bin: r.args.paths, left: [] }
          const gone = r.args.paths.map((path) => { const back = r.args.forever ? null : `bin${++n}`, files = takeOut(t!, path); if (back) bin.set(back, { path, files }); stays(t!, path); return { path, back } })
          return { is: 'removed', gone, no_bin: [], left: [] }
        }
        case 'task.remove.undo': {
          const gone = r.args.back.flatMap((id) => { const b = bin.get(id); if (!b) return []; bin.delete(id); for (const [p, s] of b.files) put(t!, p, s); return [{ path: b.path, back: null }] })
          return { is: 'removed', gone, no_bin: [], left: [] }
        }
      }
      return null
    },
  }
}
