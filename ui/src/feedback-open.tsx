import { Suspense } from 'react'
import { later } from './part'
import { Signal, useSignal } from './store'

/// Demo sessions stay local and use an example repository only when requested.
const REPO = 'savrion-app/savrion'
export const repo = import.meta.env.MODE === 'demo' ? (new URLSearchParams(location.search).has('repo') ? 'savrion-example/savrion' : '') : REPO

/// The window comes when it's asked for, from Settings or from Ctrl K. Never by itself.
const on = { open: false }, sOn = new Signal()
export const openFeedback = () => { on.open = true; sOn.fire() }
const Window = later(() => import('./feedback').then((m) => ({ default: m.Feedback })))
export function FeedbackHost() { useSignal(sOn); return on.open ? <Suspense fallback={null}><Window close={() => { on.open = false; sOn.fire() }} /></Suspense> : null }
