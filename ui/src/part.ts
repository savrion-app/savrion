import { type ComponentType, createElement, lazy, Suspense, useEffect, useReducer, useRef } from 'react'
import { moreIcons } from './kit/icons'

/// A screen that comes in a file of its own.
// Once a file is there, its screen is drawn at once: React would otherwise wait a moment before it shows something that was suspended.
export function part<P extends object>(load: () => Promise<ComponentType<P>>) {
  let got: ComponentType<P> | null = null
  const read = () => Promise.all([load(), moreIcons()]).then(([c]) => (got = c))
  const Later = lazy(() => read().then((c) => ({ default: c })))
  return Object.assign((p: P) => (got ? createElement(got, p) : createElement(Later, p)), { read, wait: () => (got ? null : read()) })
}
/// Whether a piece can be drawn, for what comes while you look: until then the screen stays as it was, instead of moving twice.
/// When its file can't be read it counts as there, so that the piece itself says so.
export function useThere(piece: { wait: () => Promise<unknown> | null } | null) {
  const [, again] = useReducer((n: number) => n + 1, 0), failed = useRef(false), w = piece && !failed.current ? piece.wait() : null
  useEffect(() => { if (!w) return; let on = true; w.then(() => on && again(), () => { failed.current = true; if (on) again() }); return () => { on = false } })
  return !w
}
/// The same for a piece of a screen. When its file isn't there yet, only its own place stays empty for that moment.
/// `room`: keeps that place as large as it will be, so that nothing moves when it comes.
export function piece<P extends object>(load: () => Promise<ComponentType<P>>, room?: ComponentType<P>) {
  const C = part(load)
  return Object.assign((p: P) => createElement(Suspense, { fallback: room ? createElement(room, p) : null }, createElement(C, p)), { read: C.read, wait: C.wait })
}
