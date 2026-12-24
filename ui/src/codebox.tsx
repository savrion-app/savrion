import { type CSSProperties, memo, type ReactNode, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { type CodeLine, longer, type Shape, shape } from './codeshape'
import type { Painted } from './hl'
import { B, count, cx, fileIcon, Icon, Pm } from './kit/kit'
import { colours, CopyB, Named, opens, placeOf } from './md'
import { named, type Where } from './path'
import { shownName } from './shown'
import { shell } from './store'
import { DUR, move, speak } from './ui'
import { editAt } from './goto'

/// A block of code in an answer: the file it comes from with Open in your editor and Copy, numbers, + and − lines of a
/// change, and a long block that folds. It comes with the colours, right after the start (see `colours` in md.tsx).

/// A long block shows this many lines, and the rest after a click. A few more lines than that are shown at once.
export const FOLD = 16
const langNames: Record<string, string> = { ts: 'TypeScript', tsx: 'TypeScript', typescript: 'TypeScript', js: 'JavaScript', jsx: 'JavaScript', javascript: 'JavaScript', py: 'Python', python: 'Python', rs: 'Rust', rust: 'Rust', go: 'Go', sh: 'Shell', bash: 'Shell', zsh: 'Shell', shell: 'Shell', console: 'Shell', ps1: 'PowerShell', powershell: 'PowerShell', pwsh: 'PowerShell', json: 'JSON', yaml: 'YAML', yml: 'YAML', toml: 'TOML', sql: 'SQL', html: 'HTML', css: 'CSS', scss: 'SCSS', md: 'Markdown', markdown: 'Markdown', rb: 'Ruby', ruby: 'Ruby', java: 'Java', kt: 'Kotlin', cs: 'C#', csharp: 'C#', cpp: 'C++', c: 'C', swift: 'Swift', php: 'PHP', xml: 'XML', dockerfile: 'Dockerfile' }
/// Opens a file of the project in the editor of the user. Not for a chat without a project: there is no folder to open it from.
/// At the line the block starts at, or for a change at its first changed line, when the agent said where that is.
const editorFor = (name: string | null, line: number | null) => {
  const w = opens.at() as (Where & { works?: string; project?: string }) | null, at = name && opens.file && w && w.works !== 'alone' && shell()?.openEditor ? named(name, w) : null
  return at && w ? () => void editAt(w.id, placeOf(at).path, { line }) : null
}
/// So many lines of a block are drawn together. While code arrives only the last of these groups is drawn again.
type Group = { lines: CodeLine[]; nodes: ReactNode[] | undefined; from: number; numbered: boolean }
const Lines = memo(({ lines, nodes, from, numbered }: Group) => <>{lines.map((l, i) => <span key={from + i} className={l.k ? 'cl ' + l.k : 'cl'} data-n={numbered ? l.n ?? (l.k === 'hunk' ? '⋯' : '') : undefined}>{l.k === 'hunk' || l.k === 'file' ? l.k === 'file' ? shownName(l.text) : l.text : nodes?.[i] ?? l.text}</span>)}</>,
  // A line that stays keeps its object and its colours (codeshape.ts, hl.tsx), and lines only come at the end.
  (a, b) => a.numbered === b.numbered && a.lines.length === b.lines.length && a.lines.every((l, i) => l === b.lines[i] && a.nodes?.[i] === b.nodes?.[i]))
export function Code({ text, info }: { text: string; info: string }) {
  const read = useRef<{ text: string; info: string; c: Shape } | null>(null), painted = useRef<Painted | null>(null)
  const c = useMemo(() => {
    const was = read.current, c = (was && was.info === info && was.text !== text && longer(was.c, was.text, text, info)) || shape(text, info)
    read.current = { text, info, c }
    return c
  }, [text, info]), n = c.lines.length, long = n > FOLD + 6
  const [all, setAll] = useState(!long), body = useRef<HTMLDivElement>(null), from = useRef(0)
  const shown = all || !long ? c.lines : c.lines.slice(0, FOLD), hl = colours.paint
  const coloured = useMemo(() => (hl ? (painted.current = hl.lines(shown, c.lang, painted.current)).nodes : undefined), [hl, c, shown.length])
  // Opening and closing grow from where it was, so the eye can follow. Without motion it is there at once.
  useLayoutEffect(() => { const b = body.current; if (!from.current || !b) return; const to = b.offsetHeight; move(b, [{ height: from.current + 'px', overflow: 'hidden' }, { height: to + 'px', overflow: 'hidden' }], DUR.slow); from.current = 0 }, [all])
  const fold = () => {
    from.current = body.current?.offsetHeight ?? 0; setAll(!all); speak(all ? 'Folded' : count(n, 'line') + ' shown')
    // Closing a long block from below: its top comes back into sight, and nothing else jumps.
    if (all) requestAnimationFrame(() => { const b = body.current?.closest('.codebox'), v = b?.closest('[data-chat]'); if (b && v && b.getBoundingClientRect().top < v.getBoundingClientRect().top) b.scrollIntoView({ block: 'start' }) })
  }
  const edit = editorFor(c.name, c.diff ? c.lines.find((l) => (l.k === 'add' || l.k === 'del') && l.n)?.n ?? null : c.line), file = c.name ? c.name + (c.line ? ':' + c.line : '') : null
  const digits = c.numbered ? String(c.lines.reduce((m, l) => Math.max(m, l.n ?? 0), 0)).length : 0
  return (
    <div className={cx('codebox', c.diff && 'diff', c.numbered && 'num', long && !all && 'folded')} style={digits ? ({ '--nw': digits } as CSSProperties) : undefined}>
      <div className="codebox-h">
        {file ? <span className="cb-name"><Icon n={fileIcon(c.name!)} z={14} /><Named of={file} no={<bdi title={shownName(file)}>{shownName(file)}</bdi>}><bdi>{shownName(file)}</bdi></Named></span>
          : <span className="cb-lang">{c.diff ? (c.files ?? 0) > 1 ? `Change of ${c.files} files` : 'Change' : langNames[c.lang] ?? (c.lang || 'Code')}</span>}
        {c.diff && <Pm a={c.added} d={c.removed} />}
        <span className="gap" />
        {edit && <B k="gho" h={26} icon="external-link" lab="Open in your editor" onClick={edit} />}
        <CopyB lab="Copy the code" word text={() => c.copy} />
      </div>
      <div className="cb-b" ref={body}>
        <pre tabIndex={0} aria-label={file ? `Code of ${file}` : 'Code'}><code>{Array.from({ length: Math.ceil(shown.length / FOLD) }, (_, g) => <Lines key={g} from={g * FOLD} lines={shown.slice(g * FOLD, (g + 1) * FOLD)} nodes={coloured?.slice(g * FOLD, (g + 1) * FOLD)} numbered={c.numbered} />)}</code></pre>
      </div>
      {long && <button type="button" className="more cb-more" aria-expanded={all} onClick={fold}><Icon n="chevron-down" z={14} />{all ? 'Show less' : `Show ${count(n - FOLD, 'more line')}`}</button>}
    </div>
  )
}
