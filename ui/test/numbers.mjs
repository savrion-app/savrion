// Every field where you type a number reads it as you mean it, says what it understood or why not, and sends just that. npm run demo first.
// With a folder behind it: pictures, in dark and in light.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until as untilOf, wait, withEdge } from './edge.mjs'

const shots = process.argv[2], J = JSON.stringify
if (shots) mkdirSync(shots, { recursive: true })
await withEdge(async (p) => {
  const until = (is, what = is) => untilOf(p, `!!(${is})`, what), text = (s) => p.run((s) => document.querySelector(s)?.innerText.replace(/\s+/g, ' ').trim() ?? '', s)
  const snap = async (name) => { if (shots) for (const v of ['dark', 'light']) { await p.media({ 'prefers-color-scheme': v }); await wait(700); writeFileSync(join(shots, `${name}-${v}.png`), await p.shot()) } }
  const press = async (s, t = '') => { await until(`[...document.querySelectorAll(${J(s)})].some((b) => b.innerText.trim().startsWith(${J(t)}))`, `${s} ${t}`); await p.run((s, t) => [...document.querySelectorAll(s)].find((b) => b.innerText.trim().startsWith(t)).click(), s, t); await wait(120) }
  const open = async (q) => { await p.open(`?full&still&${q}`); await until(`document.querySelector('.side-b .nav')`, 'the app'); await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) }) }
  const fill = async (s, t) => { await until(`document.querySelector(${J(s)})`, s); await p.run((s) => { const e = document.querySelector(s); e.focus(); e.select() }, s); await p.type(t); await wait(60) }
  const sent = (cmd) => p.run((cmd) => window.said.filter((r) => r.cmd === cmd).map((r) => r.args), cmd)
  await p.size(1280, 860)

  // A limit of yours. This is about money, so it's the one that may not be read wrong.
  await open('key'); await press('.side-b .nav', 'Settings'); await press('.side-l .nav', 'Usage'); await press('[aria-label="Your limits"] .b', 'Add a limit'); await press('.cap-f [role=radio]', 'Money')
  const field = '.cap-f input[type=text]', off = () => p.run(() => document.querySelector('.cap-f .b.pri').getAttribute('aria-disabled') === 'true')
  for (const [typed, says] of [['2,50', 'Stops at $2.50 a day'], ['2.50', 'Stops at $2.50 a day'], ['1,5', 'Stops at $1.50 a day'], ['1.000', 'Stops at $1,000.00 a day'], ['1.000,50', 'Stops at $1,000.50 a day']]) { await fill(field, typed); assert.equal(await text('.cap-is'), says, typed); assert.equal(await off(), false) }
  await fill(field, '12,34,56'); assert.match(await text('.cap-is'), /two ways/); assert.equal(await off(), true); await snap('unclear'); await p.key('Enter'); await wait(200); assert.deepEqual(await sent('cap.set'), [], 'nothing is set')
  await fill(field, '2,50'); await snap('money'); await p.key('Enter'); await until(`document.querySelector('[data-cap]')`, 'the limit')
  assert.equal((await sent('cap.set'))[0].cap.amount, 2.5); assert.match(await text('[data-cap]'), /\$2\.50 a day/)
  // Changing it starts from the same number.
  await press('[data-cap] [aria-label^=Change]'); assert.equal(await text('.cap-is'), 'Stops at $2.50 a day')
  await press('.cap-f [role=radio]', 'Tokens'); await fill(field, '1.000.000'); assert.equal(await text('.cap-is'), 'Stops at 1,000,000 tokens a day'); await fill(field, '1,5'); assert.match(await text('.cap-is'), /whole numbers/)
  await press('.cap-f [aria-label^=For]'); await press('.menu .mi', 'Claude'); await press('.cap-f [role=radio]', 'Percent'); await fill(field, '80,5'); assert.match(await text('.cap-is'), /^Stops at 80\.5% of the plan/); await fill(field, '805'); assert.match(await text('.cap-is'), /100 percent or less/)
  await p.size(560, 700); await fill(field, '12,34,56'); assert.ok(await p.run(() => document.documentElement.scrollWidth <= innerWidth && [...document.querySelectorAll('.cap-f, .cap-is')].every((e) => e.scrollWidth <= e.clientWidth + 1)), 'it fits a small window'); await p.size(1280, 860)
  console.log('ok a limit of yours')

  // The time of one check.
  await open('x=1'); await press('.nav.task', 'Fix double'); await until(`document.querySelector('.own-first .b, .review-l .checks')`, 'the review')
  await press('.own-first .b'); const mins = '.own-time input'
  await fill(mins, '1,5'); assert.match(await text('.own-why'), /whole minutes/); assert.equal(await p.run(() => [...document.querySelectorAll('.own-set .b.pri')].at(-1).getAttribute('aria-disabled')), 'true'); await snap('checks')
  await fill(mins, '1.440'); assert.equal(await text('.own-why'), ''); await fill(mins, '12'); await press('.own-set .b.pri', 'Save checks'); await until(`!document.querySelector('.own-set')`, 'saved')
  assert.equal((await sent('project.checks.set'))[0].checks.seconds, 720)
  console.log('ok the time of a check')

  // Automations: the limits of one run.
  await open('autos'); await press('.side > .nav', 'Automations'); await press('[data-auto=au1] .au-name'); await press('[aria-label^="Limit:"]')
  const run = '.au-pop [aria-label=Minutes]', part = '.au-pop [aria-label="Percent of the plan"]'
  await fill(run, '1.000'); assert.equal(await text('.au-why'), ''); await fill(part, '80,5'); assert.match(await text('.au-why'), /whole number/); await snap('automation')
  await fill(part, '250'); assert.match(await text('.au-why'), /1 to 100/); await fill(part, '40'); await p.key('ArrowUp'); assert.equal(await p.run((s) => document.querySelector(s).value, part), '41')
  await p.key('Escape'); await until(`!document.querySelector('.au-pop')`, 'closed'); assert.match(await text('.au-l'), /1,?000 minutes.*41%/)
  console.log('ok the limits of an automation')
  assert.deepEqual(p.errors, [])
})
