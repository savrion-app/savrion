// Nothing of the window goes away for a moment between Enter on a first message and the first word of the answer.
import { join } from 'node:path'
import { gaps, said } from '../gaps.mjs'
import { assert, shop, sleep } from './lib.mjs'

const OUT = process.env.E2E_OUT ?? join(import.meta.dirname, 'out')

export default [
  ['the box, its buttons and the sidebar stay after a first message', async (t) => {
    const { begin, end } = gaps({ run: t.run, shot: async (f) => { await t.w.shot(f) } }, OUT)
    const first = async (name, text) => {
      await t.say(text, { send: false }); await begin(); await t.key('Enter')
      await t.until(`[...document.querySelectorAll('[data-chat] .say')].some((e) => e.innerText.trim())`, 'the first word of the answer', 60_000); await sleep(500)
      const r = await end(name); assert.equal(r.long.length, 0, said(r))
      console.log(`     ${name}: ${r.frames} frames in ${r.ms} ms, the longest something was away is ${r.most} ms`)
    }
    // The very first one, without a folder. The agent starts for it.
    await t.until(`!!document.querySelector('.start .box textarea') && document.querySelectorAll('.fr').length > 0`, 'the start screen')
    await first('without a folder', 'hello there')
    await t.wait(() => t.events().some((e) => e.type === 'turn.done'), 'the end of that answer', 60_000)
    await t.click('aside[aria-label=Tasks] .nav', 'New task'); await t.until(`!!document.querySelector('.start .box textarea')`, 'New task')
    await t.folder(shop(join(t.top, 'shop')), 'shop'); await first('in a project', 'fix the total')
  // The pretend agent works at the speed of a real one.
  }, { env: { SAVRION_FAKE_SPEED: '1' } }],
]
