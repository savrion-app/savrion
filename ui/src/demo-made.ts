import type { FileChange, Project, Step, StepKind, Task } from './types'

/// Things to use that an agent made in a project, for the recording. ?made (with ?full): a report in your own folder with pictures in the
/// answer, a price list in a copy, and a task that made a lot. ?realpics gives the addresses that the window would, for tests that answer them.

type File = FileChange & { diff: string }
type Needs = {
  task: (p: Project | null, title: string, agent?: 'claude' | 'codex', o?: Partial<Task>) => Task; me: (t: Task, text: string, f?: string[]) => void; says: (t: Task, text: string) => void; did: (t: Task, s: Step, ms: number) => void; pics: (t: Task, step: string | null, names: string[]) => void
  done: (t: Task, ms: number) => void; put: (t: Task, f: File[]) => void; set: (t: Task, c: Partial<Task>) => void; step: (k: StepKind, title: string, o?: Partial<Step>) => Step; edit: (f: File) => Step; file: (p: string, text: string, state?: FileChange['state']) => File
}
export function madeDemo(p: Project, n: Needs) {
  const it = (path: string): File => ({ ...n.file(path, '+', 'added'), binary: true, added: 0 }), code = (path: string) => n.file(path, '@@ -1,1 +1,2 @@\n export const tides = read()\n+export const months = byMonth(tides)')
  const many = n.task(p, 'Pictures of every month', 'codex', { works: 'folder', folder: p.folder })
  n.me(many, 'Draw a chart of every month.'); n.did(many, n.step('command', 'python charts.py'), 9000)
  n.put(many, [code('charts.py'), ...['January', 'February', 'March', 'April', 'May', 'June', 'July'].map((m) => it(`charts/${m}.png`)), it('.cache/old.png'), it('node_modules/logo/logo.png')])
  n.says(many, 'There is one chart for each month now.'); n.done(many, 20_000); n.set(many, { state: 'done' })

  const copy = n.task(p, 'A price list to print', 'claude', { works: 'copy' })
  n.me(copy, 'Make a price list I can print.'); n.did(copy, n.edit(code('src/prices.ts')), 900); n.did(copy, n.step('command', 'node print.js'), 3000)
  n.put(copy, [code('src/prices.ts'), it('Prices 2027.pdf'), code('src/print.ts')]); n.says(copy, 'The price list is one page, ready to print.'); n.done(copy, 30_000); n.set(copy, { state: 'ready' })

  // Pictures from everywhere: tools, the text of an answer, and one that the agent sent into it. That one is also a file of the project.
  const sent = n.task(p, 'Compare the pictures', 'claude', { works: 'folder', folder: p.folder }), shoot = (name: string) => { const s = n.step('tool', 'browser: shot'); n.did(sent, s, 900); n.pics(sent, s.id, [name]) }
  n.me(sent, 'Draw the tides, and show me how the page looks.'); shoot('start-night.png'); n.says(sent, 'This is the plan: ![the plan](report/plan.svg)'); shoot('start-morning.png')
  n.put(sent, [it('report/tides.png'), it('report/plan.svg'), it('report/Tides 2027.pdf')]); n.says(sent, 'Here is the chart.'); n.pics(sent, null, ['tides.png']); n.done(sent, 9000); n.set(sent, { state: 'done' })

  const t = n.task(p, 'Report about the tides', 'claude', { works: 'folder', folder: p.folder })
  n.me(t, 'Make a report about the tides of this year, with a chart.'); n.did(t, n.step('command', 'python report.py'), 9000)
  const all = [it('report/Tides 2027.pdf'), it('report/Tides 2027.xlsx'), it('report/tides.png'), { ...it('report/plan.svg'), binary: false }, it('report/Intro.mp4'), it('report/data.zip'), code('src/report.ts')]
  n.put(t, all)
  n.says(t, `High water is about 40 cm higher in spring.\n\n![High water in each month](report/tides.png)\n\nThis is how the numbers go into the report:\n\n![From the sensor to the report](${p.folder.replace(/\\/g, '/')}/report/plan.svg)\n\nThe idea comes from ![this chart](https://example.com/tides.png), the older one is gone: ![last year](report/2026.png). Outside: ![private](../private.png) ![far](//server/share/far.png)`)
  n.done(t, 52_000); n.me(t, 'Round the numbers too.'); n.did(t, n.edit(code('src/round.ts')), 700); n.put(t, [...all, code('src/round.ts')]); n.says(t, 'All numbers are whole centimetres now.'); n.done(t, 8000); n.set(t, { state: 'done' })
}

const svg = (w: number, h: number, inner: string) => 'data:image/svg+xml,' + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${inner}</svg>`)
/// A chart with its own white ground, and a drawing of black lines without any.
export function madePicture(at: string): string | null {
  const name = decodeURIComponent(at.split('/').at(-1)!)
  if (/^(tides|January|February|March|April|May|June|July)\.png$/.test(name)) {
    const bars = [62, 74, 96, 104, 88, 70, 58, 55, 64, 72, 69, 63]
    return svg(720, 360, `<rect width="720" height="360" fill="#fff"/><text x="36" y="44" font-family="sans-serif" font-size="19" font-weight="600" fill="#16171A">High water, in centimetres above the mean</text>${bars.map((v, i) => `<rect x="${40 + i * 54}" y="${318 - v * 2.3}" width="34" height="${v * 2.3}" rx="5" fill="${v > 90 ? '#2F72E0' : '#A9C4F0'}"/><text x="${57 + i * 54}" y="342" text-anchor="middle" font-family="sans-serif" font-size="13" fill="#5B5F66">${'JFMAMJJASOND'[i]}</text>`).join('')}`)
  }
  if (name === 'plan.svg') return svg(560, 120, ['Sensor', 'Table', 'Report'].map((s, i) => `<rect x="${8 + i * 200}" y="24" width="140" height="72" rx="12" fill="none" stroke="#111" stroke-width="2.5"/><text x="${78 + i * 200}" y="66" text-anchor="middle" font-family="sans-serif" font-size="18" fill="#111">${s}</text>${i ? `<path d="M${-46 + i * 200} 60h42m-10-8 10 8-10 8" fill="none" stroke="#111" stroke-width="2.5"/>` : ''}`).join(''))
  return null
}
