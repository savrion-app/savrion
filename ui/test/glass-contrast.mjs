import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, withEdge } from './edge.mjs'

// Forced colours can hide native pseudo-elements even when the input still
// has a value and responds to keys. Check the actual track and thumb pixels.
async function thumb(p, theme) {
  const clip = await p.run(() => {
    // The page is taller than the window: look at the slider where it is shown.
    document.querySelector('.glass-r input').scrollIntoView({ block: 'center' })
    const { x, y, width, height } = document.querySelector('.glass-r input').getBoundingClientRect()
    return { x, y, width, height, scale: 1 }
  })
  const { data } = await p.cdp('Page.captureScreenshot', { format: 'png', clip })
  const { track, position } = await p.run(async data => {
    const img = new Image()
    img.src = 'data:image/png;base64,' + data
    await img.decode()
    const { width, height } = img
    const ctx = document.createElement('canvas').getContext('2d')
    ctx.canvas.width = width
    ctx.canvas.height = height
    ctx.drawImage(img, 0, 0)
    const pixels = ctx.getImageData(0, 0, width, height).data
    const row = y => Array.from({ length: width }, (_, x) => x).filter(x =>
      [0, 1, 2].some(c => Math.abs(pixels[4 * (y * width + x) + c] - pixels[c]) > 50))
    const center = Math.floor(height / 2)
    const handle = row(center - 5)
    return { track: row(center).length / width, position: handle.length ? handle[Math.floor(handle.length / 2)] : null }
  }, data)
  assert.ok(track > .8, theme + ' Glass slider track is hidden')
  assert.notEqual(position, null, theme + ' Glass slider handle is hidden')
  return position
}

await withEdge(async p => {
  await p.size(1440, 900)
  for (const theme of ['dark', 'light']) {
    await p.media({ 'prefers-color-scheme': theme, 'forced-colors': 'active', 'prefers-reduced-motion': 'reduce' })
    await p.open('?full&still')
    await until(p, () => document.querySelector('.side-b .nav'), 'settings')
    await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click())
    await until(p, () => document.querySelector('.glass-r input[aria-label="Glass"]'), 'Glass slider')
    const explained = () => p.run(() => {
      const id = document.querySelector('.glass-r input').getAttribute('aria-describedby')
      const note = id && document.getElementById(id)
      return !!note && note.offsetHeight > 0 && note.innerText.includes('High contrast turns Glass off')
    })
    assert.ok(await explained(), theme + ' Glass explains high contrast')
    const before = await thumb(p, theme)
    if (process.env.SETTINGS_SHOTS) writeFileSync(join(process.env.SETTINGS_SHOTS, 'Glass-' + theme + '.png'), await p.shot())
    await p.run(() => document.querySelector('.glass-r input').focus())
    await p.key('ArrowUp')
    await until(p, () => document.querySelector('.glass-r input').getAttribute('aria-valuetext') === '15%', 'spoken value')
    assert.ok(await thumb(p, theme) > before, theme + ' Glass slider handle should move right')
    const mode = forced => p.media({ 'prefers-color-scheme': theme, 'forced-colors': forced, 'prefers-reduced-motion': 'reduce' })
    await mode('none')
    await until(p, () => !document.querySelector('.glass-r input').hasAttribute('aria-describedby'), 'explanation removed')
    await mode('active')
    await until(p, () => document.querySelector('.glass-r input').hasAttribute('aria-describedby'), 'explanation restored')
    assert.ok(await explained())
    assert.equal(await p.run(() => document.querySelector('.glass-r input').value), '15')
    console.log(theme, 'Glass track, handle and keyboard change passed')
  }
  assert.deepEqual(p.errors, [])
})
