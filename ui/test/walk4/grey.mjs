// Tries to get the grey block behind the list of tasks on a picture again: the update window closed with Escape, many times.
import { hands, wait, withEdge } from './lib.mjs'
await withEdge(async (p) => {
  for (const [w, theme] of [[560, 'dark'], [560, 'light'], [1100, 'dark']]) for (let n = 0; n < 12; n++) {
    const h = hands(p, `grey${w}${theme[0]}${n}`), small = w < 800
    await h.start('full&newversion&busywork', w, 760, theme); if (small) await h.click(null, '.show-side')
    await h.click('Restart to update'); await wait(400); await h.click(null, '[role=dialog] .b.pri'); await wait(300 + n * 100)
    await h.key('Escape'); await wait(n % 3 ? 150 : 500)
    for (const at of ['soon', 'later']) {
      h.say(at, await p.run(`JSON.stringify([...document.querySelectorAll('.side, .side *')].filter((e) => { const r = e.getBoundingClientRect(); return r.width > 250 && r.height > 60 }).map((e) => { const s = getComputedStyle(e); return [e.className, s.backgroundColor, s.opacity, s.maskImage.slice(0, 40), e.matches(':hover'), e.matches(':focus-visible'), e.getAnimations().map((a) => a.playState + (a.transitionProperty ?? a.animationName ?? '')).join()] }))`))
      await h.pic(at); await wait(700)
    }
  }
})
