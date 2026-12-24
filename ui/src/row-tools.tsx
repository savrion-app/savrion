import { useEffect, useState } from 'react'
import { took } from './kit/kit'
import { base, dir } from './kit/more'
import { piece } from './part'
import { shownName } from './shown'
import type { CheckKind } from './types'

// Keep shared labels and timers independent of the history renderer.
/// Counts by itself. Only this number is drawn again.
export function Timer({ from }: { from: string }) {
  const [, tick] = useState(0)
  useEffect(() => { const t = setInterval(() => tick((n) => n + 1), 1000); return () => clearInterval(t) }, [])
  return <>{took(Math.max(0, Date.now() - Date.parse(from)))}</>
}

/// The folders give way first, the name of the file stays.
export const Path = ({ p }: { p: string }) => <span className="p" title={shownName(p)}><i>{shownName(dir(p))}</i><b>{shownName(base(p))}</b></span>

export const checkName: Record<CheckKind, string> = { test: 'Tests', types: 'Types', lint: 'Lint', format: 'Format', build: 'Build' }

/// The lines of a change stand in diffbox.tsx: you only see them after a click.
export const DiffBox = piece(() => import('./diffbox').then((m) => m.DiffBox))
