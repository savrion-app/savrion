// Builds the page with the pretend engine and a handle for the bench (`window.bench`), without touching the source.
// node bench/redraw/build.mjs <ui folder> <out folder> [count]
// `count`: React's own timings and readable names, for counting. Without it: the page as people get it, for time.
import { pathToFileURL } from 'node:url'
import { createRequire } from 'node:module'
import { join, resolve } from 'node:path'
import { writeFileSync } from 'node:fs'

const [ui, out] = process.argv.slice(2, 4).map((x) => resolve(x)), count = process.argv[4] === 'count'
const need = createRequire(join(ui, 'package.json'))
const { build } = await import(pathToFileURL(join(ui, 'node_modules/vite/dist/node/index.js')).href)
const handle = `
  if (on('bench')) {
    world.tasks.length = world.projects.length = 0; world.skills.length = 0
    const ps = Array.from({ length: 6 }, (_, i) => project('project-' + i, 'C:\\\\Projects\\\\project-' + i)), n = +q.get('bench')!, long = +(q.get('messages') ?? 0)
    // Agent 0 to 4 work, the rest is finished.
    for (let i = n - 1; i >= 0; i--) {
      const t = task(ps[i % 6], (i < 5 ? 'Agent ' : 'Finished work ') + i, i % 2 ? 'codex' : 'claude'); pass(1)
      if (i === 0) for (let m = 0; m < long / 2; m++) { me(t, 'Question ' + m + ' about the part that handles orders'); says(t, 'Answer ' + m + ' with **bold words**, a list and \`code/file' + m + '.ts\`.\\n\\n- one\\n- two\\n\\nAnd a last line of plain words.') }
      else { me(t, 'Do the work of ' + i); if (i >= 5) says(t, 'Done.') }
      if (i >= 5) done(t, 1000)
      if (i === 0 && q.has('files')) put(t, Array.from({ length: +q.get('files')! }, (_, f) => file('src/part-' + (f % 12) + '/file-' + f + '.ts', '@@ -1,3 +1,5 @@\\n import { a } from "./a"\\n-const was = ' + f + '\\n+const now = ' + f + '\\n+export const more = a(now)\\n+export const last = "text"\\n // the end')))
      set(t, { state: i < 5 ? 'working' : 'answered' })
    }
    Object.assign(window, { bench: { world, ev, set, me, post: (...c: Change[]) => send({ t: 'changes', changes: c }), id, review: () => { void import('./ui').then((m) => m.go({ at: 'review', task: world.tasks.find((t) => t.title === 'Agent 0')!.id })) },
      // The words of an answer that is still being written, drawn from nothing: what a full redraw gives. open: with long code opened.
      fresh: async () => {
        const [{ createElement: h }, { createRoot }, { flushSync }, md, { WithPictures }, { chatOf }] = await Promise.all([import('react'), import('react-dom/client'), import('react-dom'), import('./md'), import('./answerpic'), import('./store')])
        const chat = chatOf(world.tasks.find((t) => t.title === 'Agent 0')!)
        return (text: string, of: string, open: boolean[]) => {
          for (let i = 0; i < 4; i++) md.readLive('\\u0000' + i)
          const box = document.createElement('div'), root = createRoot(box); document.body.append(box)
          flushSync(() => root.render(h(WithPictures as any, { chat, of, live: true }, h(md.Markdown, { text, live: true }))))
          for (const [i, b] of [...box.querySelectorAll<HTMLElement>('.cb-more')].entries()) if ((b.ariaExpanded === 'true') !== open[i]) flushSync(() => b.click())
          const html = box.innerHTML; root.unmount(); box.remove(); return html
        }
      } } })
  }
  past = false
`
await build({
  root: ui, configFile: join(ui, 'vite.config.ts'), mode: 'demo', logLevel: 'warn',
  ...(count ? { resolve: { alias: { 'react-dom/client': need.resolve('react-dom/profiling') } } } : {}),
  build: { outDir: out, emptyOutDir: true, ...(count ? { minify: false } : {}) },
  plugins: [{ name: 'bench', enforce: 'pre', transform(code, id) {
    id = id.replaceAll('\\', '/')
    if (id.endsWith('/src/demo.ts')) { const now = code.replace('\n  past = false\n', () => handle); if (now === code) throw new Error('demo.ts changed'); return now }
    if (count && id.includes('/src/') && id.endsWith('.tsx')) return code + [...code.matchAll(/^(?:export )?const (\w+) = memo\(/gm)].map((m) => `\n;(${m[1]} as any).displayName = '${m[1]}'`).join('')
  } }],
})
if (count) writeFileSync(join(out, 'counts'), '')
