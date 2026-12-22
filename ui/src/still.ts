import type { GlassDone, GlassJob, icons } from './still-draw'

/// Draws the glass or the icon beside the page, in a worker that is gone when it's done. So typing doesn't wait for it, also right
/// after the start, and nothing of it stays in memory. A system without a worker, or where it fails, draws in the page.
type Icons = Parameters<typeof icons>
export function drawBeside(job: { glass: GlassJob }): Promise<GlassDone>
export function drawBeside(job: { icons: Icons }): Promise<Uint8Array<ArrayBuffer>>
export function drawBeside(job: { glass: GlassJob } | { icons: Icons }): Promise<unknown> {
  const here = () => import('./still-draw').then((m) => ('glass' in job ? m.glass(job.glass) : m.icons(...job.icons)))
  let w: Worker
  // A system can also refuse one right here.
  try { w = new Worker(new URL('./draw-worker.ts', import.meta.url), { type: 'module' }) } catch { return here() }
  // Your own picture is copied, not given away: when the worker fails it's still needed here.
  return new Promise((yes, no) => {
    w.onmessage = (e) => { w.terminate(); yes(e.data) }
    w.onerror = (e) => { e.preventDefault(); w.terminate(); here().then(yes, no) }
    w.postMessage(job)
  })
}
