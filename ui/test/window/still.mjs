// The glass and the icon are drawn by a worker (ui/src/still.ts). Here in the real window of this system, with its own rules for
// what a page may load: the background is there, and it isn't empty.  node ui/test/window/still.mjs <folder with the programs>
import assert from 'node:assert/strict'
import { sleep, withWindow } from './kit.mjs'

await withWindow(() => '', async (w) => {
  await w.main.until(`document.documentElement.dataset.glass !== undefined && document.querySelector('canvas.behind')?.width > 0`, 'the glass', 30_000)
  await sleep(2000)
  const { colours, asked } = await w.main.run(`(() => { const c = document.querySelector('canvas.behind'), x = c.getContext('2d'), seen = new Set(); for (let i = 8; i < c.width; i += 60) for (let k = 8; k < c.height; k += 60) seen.add([...x.getImageData(i, k, 1, 1).data].join()); return { colours: seen.size, asked: performance.getEntriesByType('resource').map((r) => r.name.split('/').at(-1)).filter((n) => /^(draw-worker|still-draw)/.test(n)) } })()`)
  assert.ok(colours > 8, `only ${colours} colours in the glass`)
  assert.deepEqual(await w.main.wrong(), [], 'errors in the page')
  console.log(`${process.platform}: the glass is there, ${colours} colours at 160 places; read for it: ${asked.join(', ') || 'not told by this system'}`)
})
