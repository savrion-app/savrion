import { useEffect, useReducer, useRef } from 'react'

/// Whether a piece can be drawn, for what comes while you look: until then the screen stays as it was, instead of moving twice.
/// When its file can't be read it counts as there, so that the piece itself says so.
export function useThere(piece: { wait: () => Promise<unknown> | null } | null) {
  const [, again] = useReducer((n: number) => n + 1, 0), failed = useRef(false), w = piece && !failed.current ? piece.wait() : null
  useEffect(() => { if (!w) return; let on = true; w.then(() => on && again(), () => { failed.current = true; if (on) again() }); return () => { on = false } })
  return !w
}
