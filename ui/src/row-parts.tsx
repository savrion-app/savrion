import { base, dir } from './kit/more'
import { shownName } from './shown'
import type { CheckKind } from './types'

/// The folders give way first, the name of the file stays.
export const Path = ({ p }: { p: string }) => <span className="p" title={shownName(p)}><i>{shownName(dir(p))}</i><b>{shownName(base(p))}</b></span>

export const checkName: Record<CheckKind, string> = { test: 'Tests', types: 'Types', lint: 'Lint', format: 'Format', build: 'Build' }
