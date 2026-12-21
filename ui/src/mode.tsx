import { Suspense } from 'react'
import { part } from './part'
import type { Setting } from './types'

export const icons = { on_its_own: 'shield-alert', automatic: 'shield-check', ask_me: 'hand', plan_first: 'list-checks' } as const
export const modes = Object.keys(icons) as Setting[]

/// The menu itself is read right after the first screen.
export type ModeMenuProps = { value: Setting; agent: string; set: (s: Setting) => void; close: () => void; task?: string | null }
export const menu = part<ModeMenuProps>(() => import('./modemenu').then((m) => m.ModeMenu))
const Menu = menu
export const ModeMenu = (p: ModeMenuProps) => <Suspense fallback={null}><Menu {...p} /></Suspense>
