import { glass, type GlassJob, icons } from './still-draw'

/// One order at a time, and then the page ends this worker (drawBeside in still.ts).
onmessage = (e: MessageEvent<{ glass: GlassJob } | { icons: Parameters<typeof icons> }>) => {
  if ('glass' in e.data) { const r = glass(e.data.glass); postMessage(r, { transfer: [r.data.buffer, r.out.buffer] }) }
  else { const r = icons(...e.data.icons); postMessage(r, { transfer: [r.buffer] }) }
}
