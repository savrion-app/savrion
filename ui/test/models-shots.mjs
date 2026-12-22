// Pictures of Settings: Agents and models, How each model did, Rules and a project page, through the demo, in dark and light, 1366 and 900 wide.
// OUT=<folder> PRE=<prefix>, after `npm run demo`. Headless Edge only: nothing opens on the screen.
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const out = process.env.OUT ?? join(import.meta.dirname, '../node_modules/.shots'), pre = process.env.PRE ?? ''
const themes = (process.env.THEMES ?? 'dark,light').split(','), widths = (process.env.WIDTHS ?? '1366,900').split(',').map(Number)
mkdirSync(out, { recursive: true })
const J = JSON.stringify
// What to show: the demo query, then the page and, for a project, its name.
const states = [
  ['?full&still&judged', 'models', 'models'],
  ['?full&still&judged', 'agents', 'agents'],
  ['?empty&still', 'models', 'models-empty'],
  ['?slowagent&empty&still', 'agents', 'agents-no-agent'],
  ['?full&still&opencode', 'agents', 'agents-opencode'],
  ['?full&still', 'rules', 'rules'],
  ['?full&unused&still', 'rules', 'rules-empty'],
  ['?full&still&rulesfail', 'rules', 'rules-error'],
  ['?full&still', 'tidepool', 'project'],
  ['?full&still&nogit', 'tidepool', 'project-no-git'],
  ['?full&unused&still', 'docs-site', 'project-quiet'],
  // What a click does: a rule open to change, and the second step before a project goes.
  ['?full&still', 'rules', 'rules-editing', () => document.querySelector('.rule-t')?.click()],
  ['?full&still', 'tidepool', 'project-remove', () => { const b = [...document.querySelectorAll('.pro-danger .b')].find((x) => x.innerText.startsWith('Remove')); b?.click(); setTimeout(() => document.querySelector('.pro-danger')?.scrollIntoView({ block: 'end' }), 250) }],
]
const only = process.env.ONLY?.split(',')
await withEdge(async (p) => {
  const shot = async (name) => { await wait(500); writeFileSync(join(out, `${pre}${name}.png`), await p.shot()) }
  const clickText = (sel, t) => p.run(`(() => { const e = [...document.querySelectorAll(${J(sel)})].find(x => x.offsetParent && x.innerText.trim().split('\\n')[0] === ${J(t)}); if (!e) return false; e.click(); return true })()`)
  const bottom = () => p.run(() => { const e = document.querySelector('.set-page'); if (!e || e.scrollHeight <= e.clientHeight + 20) return false; e.scrollTop = e.scrollHeight; return true })
  for (const theme of themes) for (const w of widths) {
    await p.size(w, 820); await p.media({ 'prefers-color-scheme': theme })
    for (const [q, page, name, act] of states) {
      if (only && !only.includes(name)) continue
      await p.open(q)
      await until(p, () => document.querySelector('.side .nav'), 'the app')
      await wait(400)
      if (!(await clickText('.nav', 'Settings'))) await p.key(',', { ctrl: true })
      const pg = { models: 'Agents and models', agents: 'Agents and models', rules: 'Rules' }[page] ?? page
      await until(p, `[...document.querySelectorAll('.side-l .nav')].some(x => x.innerText.trim().split('\\n')[0] === ${J(pg)})`, 'the settings')
      if (!(await clickText('.side-l .nav', pg))) throw new Error(`No page ${pg}`)
      if (page === 'models') { await until(p, () => document.querySelector('[data-into=models]'), 'its line'); await p.run(() => document.querySelector('[data-into=models]').click()) }
      await until(p, () => !document.querySelector('.set-page [role=status]')?.textContent?.startsWith('Loading') && !document.querySelector('.set-page .wait-s'), 'the page')
      await wait(700)
      if (act) { await p.run(act); await wait(600); await shot(`${theme}-${w}-${name}`); continue }
      await shot(`${theme}-${w}-${name}`)
      if (await bottom()) await shot(`${theme}-${w}-${name}-bottom`)
    }
  }
  if (p.errors.length) console.log('errors:', p.errors.slice(0, 5))
})
console.log('done', out)
