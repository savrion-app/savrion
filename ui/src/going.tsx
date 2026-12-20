import { lazy, Suspense } from 'react'
import { Signal, useSignal } from './store'

/// Which window of going back, earlier versions or handing over is open. Only this little part is in the first file: the
/// rest of it, in goopen.tsx and goback.tsx, comes when a menu or a chat needs it.

export type Going = { is: 'back'; task: string; message: string; text: string; files: string[] } | { is: 'kept'; task: string } | { is: 'hand'; task: string; /** The same agent with this account. */ account?: string }
export const going = { it: null as Going | null, s: new Signal(), set(x: Going | null) { this.it = x; this.s.fire() } }
const Window = lazy(() => import('./goback').then((m) => ({ default: m.GoWindow })))
export function GoHost() { useSignal(going.s); return going.it ? <Suspense fallback={null}><Window key={JSON.stringify(going.it)} /></Suspense> : null }
