import { type CSSProperties, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { shape } from './codeshape'
import { B, count, cx, Icon } from './kit/kit'
import { fileIcon, Pm } from './kit/more'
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
export function Code({ text, info }: { text: string; info: string }) {
  const c = useMemo(() => shape(text, info), [text, info]), n = c.lines.length, long = n > FOLD + 6
  const [all, setAll] = useState(!long), body = useRef<HTMLDivElement>(null), from = useRef(0)
  const shown = all || !long ? c.lines : c.lines.slice(0, FOLD), hl = colours.paint
  const coloured = useMemo(() => (hl ? hl.lines(shown.map((l) => l.text), c.lang) : null), [hl, c, shown.length])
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
        <pre tabIndex={0} aria-label={file ? `Code of ${file}` : 'Code'}><code>{shown.map((l, i) => <span key={i} className={l.k ? 'cl ' + l.k : 'cl'} data-n={c.numbered ? l.n ?? (l.k === 'hunk' ? '⋯' : '') : undefined}>{l.k === 'hunk' || l.k === 'file' ? l.k === 'file' ? shownName(l.text) : l.text : coloured?.[i] ?? l.text}</span>)}</code></pre>
      </div>
      {long && <button type="button" className="more cb-more" aria-expanded={all} onClick={fold}><Icon n="chevron-down" z={14} />{all ? 'Show less' : `Show ${count(n - FOLD, 'more line')}`}</button>}
    </div>
  )
}
