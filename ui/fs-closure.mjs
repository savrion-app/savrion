// Which files has a chat to read, and how much, beyond the first script? Scratch.
import { readdirSync, readFileSync } from 'node:fs'
import { gzipSync } from 'node:zlib'
const dir = 'node_modules/.fs/assets/', js = readdirSync(dir).filter((f) => f.endsWith('.js')), code = new Map(js.map((f) => [f, readFileSync(dir + f, 'utf8')])), index = js.find((f) => /^index-/.test(f) && code.get(f).includes('__vite__mapDeps'))
const deps = (f) => [...code.get(f).matchAll(/(?:from|import)\s*["']\.\/([^"']+\.js)["']/g)].map((m) => m[1])
const names = 1
const reach = (roots) => { const s = new Set(), todo = [...roots]; while (todo.length) { const f = todo.pop(); if (s.has(f) || f === index || !code.has(f)) continue; s.add(f); todo.push(...deps(f)) } return s }
const named = (...n) => n.flatMap((x) => js.filter((f) => new RegExp(`^${x}-[\\w-]{8}\\.js$`).test(f)))
const kb = (s) => ([...s].reduce((n, f) => n + gzipSync(code.get(f)).length, 0) / 1000).toFixed(1)
const deep = (roots) => { let l = [...roots], n = 0; const s = new Set(); while (l.length) { n++; l.forEach((f) => s.add(f)); l = [...new Set(l.flatMap(deps))].filter((f) => f !== index && code.has(f) && !s.has(f)) } return n }
for (const [what, r] of Object.entries({ start: reach([index]).size ? named('reader', 'link-tauri', 'core', 'window', 'webview', 'icons-more', 'side-usage') : [], 'a chat': named('chat', 'md', 'panel', 'rows-read', 'pictures', 'subagents-open', 'rowview', 'chat-history', 'small', 'task-title', 'chips', 'panelview', 'more', 'chat-more') })) { const s = reach(r); console.log(`CLOSE ${process.argv[2]} ${what}: ${s.size} files, ${kb(s)} kB packed, ${deep(r)} steps deep | ${what === 'start' ? [...s].map((f) => f.replace(/-[\w-]{8}\.js$/, '')).join(' ') : ''}`) }
