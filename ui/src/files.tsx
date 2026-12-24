import type { ChipsProps } from './chips'
import { piece } from './part'

/// The chips of a message come in a file of their own. A chat that opens waits for them.
export const Chips = piece<ChipsProps>(() => import('./chips').then((m) => m.Chips))
