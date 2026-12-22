// An automation made in the window starts by itself when its time comes, on the pretend clock of the engine.
import { existsSync, readdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { assert, shop, sleep, str } from './lib.mjs'

/// The pretend clock: a UTC time and how many minutes the local time is ahead. The engine reads it once it ends with a newline.
/// Windows doesn't replace a file at the moment that Savrion reads it, so then it's tried again.
const clock = (file, at) => {
  writeFileSync(file + '.new', `${at} 60\n`)
  for (let n = 0; ; n++) try { return renameSync(file + '.new', file) } catch (e) { if (n > 200 || !['EPERM', 'EACCES', 'EBUSY'].includes(e.code)) throw e; Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 25) }
}

export default [
  ['automation fires', async (t) => {
    const dir = shop(join(t.top, 'shop')), file = join(t.top, 'clock.txt')
    await t.folder(dir, 'shop')
    await t.click('.nav', 'Automations')
    await t.until(`!!document.querySelector('[aria-label="What should happen by itself?"]')`, 'the first question')
    await t.run(`document.querySelector('[aria-label="What should happen by itself?"]').focus()`)
    await t.w.main.send('Input.insertText', { text: 'fix the total' }); await t.key('Enter')
    await t.until(`!!document.querySelector('.au-e')`, 'the editor')
    const when = await t.run(`document.querySelector('[aria-label^="When it starts:"]')?.ariaLabel`)
    assert.match(when ?? '', /8(:00| AM)/, 'weekdays at 8 by default: ' + when)
    await t.click('.au-f button', 'Switch on')
    // The question about starting with Windows: not now (a test changes nothing of Windows).
    await t.until(`!!document.querySelector('.au-yes') || !!${t.find('.toast, [role=status]', '“')}`, 'it is on', 15_000)
    if (await t.run(`!!document.querySelector('.au-yes')`)) await t.click('.au-yes button', 'Not now')
    const list = await t.wait(() => { try { const l = JSON.parse(readFileSync(join(t.data, 'auto/list.json'), 'utf8')); return (l.autos ?? l).length ? l : null } catch { return null } }, 'the automation on disk')
    const tasks = () => t.events().filter((e) => e.type === 'message.user')
    await sleep(1500); assert.equal(tasks().length, 0, 'nothing runs before its time: ' + str(list).slice(0, 300))
    // Monday 07:00:01 UTC is 08:00:01 here.
    clock(file, '2026-12-14T07:00:01Z')
    const run = await t.wait(() => tasks().find((e) => e.data.text === 'fix the total'), 'the automation started a task', 30_000)
    await t.until(`!!document.querySelector(${str(`.nav.task[data-key="${run.task}"]`)})`, 'its task in the sidebar')
    await t.wait(() => t.events().some((e) => e.task === run.task && e.type === 'turn.done'), 'its task is done', 60_000)
    await t.wait(() => existsSync(join(t.data, 'auto/runs')) && readdirSync(join(t.data, 'auto/runs')).some((f) => readFileSync(join(t.data, 'auto/runs', f), 'utf8').includes(run.task)), 'the run is kept', 30_000)
    // Once: not again a moment later.
    await sleep(2000); assert.equal(tasks().filter((e) => e.data.text === 'fix the total').length, 1)
  }, {
    // Monday 06:59 UTC, a minute before 8 o'clock at an hour ahead of UTC.
    seed: ({ top }) => { clock(join(top, 'clock.txt'), '2026-12-14T06:59:00Z'); return { SAVRION_FAKE_CLOCK: join(top, 'clock.txt') } },
  }],
]
