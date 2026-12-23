// Looks at every frame for what must never go away: the message box, its buttons, the sidebar and the buttons of the window.
// For no-gap.mjs (the demo) and e2e/stays.mjs (the real window and engine).
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

/// Longer than this many ms is a fault.
const MOST = 100

/// In the page: what has to be there, looked at right before every frame is drawn.
function watch() {
  const seen = (e) => {
    const r = e.getBoundingClientRect(); if (r.width < 4 || r.height < 4 || r.right <= 0 || r.bottom <= 0 || r.left >= innerWidth || r.top >= innerHeight) return false
    if (getComputedStyle(e).visibility !== 'visible') return false
    let o = 1; for (let x = e; x; x = x.parentElement) { const s = getComputedStyle(x); if (s.display === 'none') return false; o *= +s.opacity } return o >= 0.1
  }
  const any = (s, full) => [...document.querySelectorAll(s)].some((e) => seen(e) && (!full || full(e))), sign = (e) => !!e.querySelector('svg, img'), words = (re) => (e) => re.test(e.textContent.trim())
  const need = {
    'the message box': () => any('.box textarea'),
    'the plus of the box': () => any('.box-r [data-plus]', sign),
    'the model button of the box': () => any('.box-r .pick', words(/\S/)),
    'the send button of the box': () => any('.box-r .send', sign),
    'New task in the sidebar': () => any('aside[aria-label=Tasks] .nav', words(/^New task/)),
    'Settings in the sidebar': () => any('aside[aria-label=Tasks] .nav', words(/^Settings/)),
    'the buttons of the window': () => any('header.title button', sign),
  }
  // At a very first start there is no chat yet.
  if (document.querySelector('.nav.task')) need['the chats in the sidebar'] = () => any('aside[aria-label=Tasks] .nav.task', words(/\S/))
  const began = performance.now(), away = {}, all = []; let on = true, frames = 0
  const back = (what, now) => { const a = away[what]; delete away[what]; all.push({ what, ms: Math.round(now - a.since), at: Math.round(a.since - began), html: a.html, root: a.root }) }
  const look = () => {
    const now = performance.now(); frames++; let html
    for (const [what, there] of Object.entries(need)) {
      if (there()) { if (away[what]) back(what, now) }
      else away[what] ??= { since: now, html: html ??= document.body.innerHTML, root: Object.fromEntries([...document.documentElement.attributes].map((x) => [x.name, x.value])) }
    }
  }
  const step = () => { if (!on) return; look(); requestAnimationFrame(step) }
  look(); window.gaps = {
    all, missing: Object.keys(away),
    end() { look(); on = false; const now = performance.now(); for (const what of Object.keys(away)) back(what, now); return { frames, ms: Math.round(now - began), all: all.map(({ what, ms, at }) => ({ what, ms, at })) } },
    /// The page as it was at that moment, for the picture. The app itself is gone after this.
    show(i) { const x = all[i]; for (const [k, v] of Object.entries(x.root)) document.documentElement.setAttribute(k, v); document.body.innerHTML = x.html },
  }
  requestAnimationFrame(step)
  return window.gaps.missing
}

/// What was away for too long, in words, with its pictures.
export const said = (r) => [...r.long.map((x) => `${x.what} was away for ${x.ms} ms, ${x.at} ms after the start`), ...r.pictures].join('\n     ')

/// `p`: a page with `run` and `shot`, which gives the picture or writes it to the file. `end` puts what was away back on the screen
/// for its picture, so the page can't be used after a fault.
export const gaps = (p, folder) => ({
  begin: async () => assert.deepEqual(await p.run(watch), [], 'everything is there before it begins'),
  end: async (name) => {
    const r = await p.run(() => window.gaps.end()), long = r.all.map((x, i) => ({ ...x, i })).filter((x) => x.ms > MOST), pictures = []
    assert.ok(r.frames > 10 && r.ms / r.frames < 60, `${name}: only ${r.frames} frames in ${r.ms} ms were looked at`)
    for (const x of long.filter((x, n) => long.findIndex((y) => y.at === x.at) === n)) {
      mkdirSync(folder, { recursive: true }); await p.run((i) => window.gaps.show(i), x.i); await new Promise((r) => setTimeout(r, 100))
      const f = join(folder, `${name.replace(/\W+/g, '-')}-${x.at}ms.png`), picture = await p.shot(f); if (picture) writeFileSync(f, picture); pictures.push(f)
    }
    return { ...r, long, pictures, most: Math.max(0, ...r.all.map((x) => x.ms)) }
  },
})
