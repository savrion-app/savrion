import react from '@vitejs/plugin-react'
import { readFileSync } from 'node:fs'
import { pdfFrame } from './pdfframe.ts'
// Windows has an up to date WebView2. A Mac has the WebKit of its own system: Safari 16.4 is that of macOS 13.3, the oldest one that
// Savrion is made for. Older ones can't read the regular expressions here, and there Savrion says what it needs (older_mac.rs). WebKitGTK of a supported Linux is newer than that.
// The page also works around what WebKit lacks: src/idle.ts, src/growing.ts.
// The first picture waits for the script, so that it already has your theme. Vite leaves this word out of the page it builds.
const noFlash = { name: 'no-flash', transformIndexHtml: { order: 'post', handler: (html) => html.replace('<script type="module"', '<script type="module" blocking="render"') } }
// What the first script itself imports (the bundler's own few helpers) is named in the page, so that it's read beside that script instead of after it.
const beside = { name: 'beside', transformIndexHtml: { order: 'post', handler: (_: string, at: { chunk?: { imports: string[] } }) => (at.chunk?.imports ?? []).map((f) => ({ tag: 'link', attrs: { rel: 'modulepreload', crossorigin: true, href: './' + f }, injectTo: 'head-prepend' })) } }
// Keep Temml's MathML layout, but use the system math font for script letters and primes.
// Remove the embedded font rule before Vite resolves URLs and copies font files.
const systemMath = {
  name: 'system-math', enforce: 'pre',
  transform(css, id) {
    if (!id.endsWith('/temml/dist/Temml-Local.css')) return
    const local = css.replace(/@font-face\s*\{[^}]*\}/g, '').replace(/font-family:\s*["']?Temml["']?;/g, 'font-family: inherit;')
    if (/url\(\s*["']?[^)]*?\.woff/i.test(local)) throw new Error('Review bundled fonts in Temml-Local.css')
    return local
  }
}
// WebKit before Safari 26.2 has no boxes that grow with their text, and forgets a style that it doesn't know. The mark tells
// src/growing.ts which boxes should. Nothing else reads it.
const grows = { name: 'grows', enforce: 'pre', transform(css: string, id: string) { if (/\/src\/.*\.css$/.test(id)) return css.replace(/field-sizing:\s*content/g, '$&; --grows: 1') } }
// These came out of files of the first script (kit.tsx, rows.ts, files.tsx, nav.tsx, times.ts, command.ts, mention.ts, usage.ts,
// works.ts, ask.tsx and browse.ts), which still give them on. They only define things, so the first script leaves them out, and
// they come along with the first part that uses them.
const apart = { name: 'apart', transform(_: string, id: string) { if (/\/src\/(kit\/more|rows-read|pictures|answers|times-read|terminal-keys|mention-write|usage-held|works-more|ask-cards|browse-open)\.tsx?$/.test(id)) return { moduleSideEffects: false } } }
// The version stands in one place, for the engine, the window and this.
const version = /^version = "([^"]+)"/m.exec(readFileSync(new URL('../Cargo.toml', import.meta.url), 'utf8'))![1]
export default { plugins: [react(), pdfFrame, noFlash, systemMath, grows, apart, beside], base: './', define: { __VERSION__: JSON.stringify(version) }, build: { target: ['chrome140', 'safari16.4'], modulePreload: false, rolldownOptions: { output: { codeSplitting: { includeDependenciesRecursively: false, groups: [{ name: 'small', test: /\/src\/(kit\/more|nav-more|files-show|where-place|toast-place|row-parts|tasks-more|shown-more|works-more|times-read|system-words|part-there)\.tsx?$/ }] } } } }, server: { port: 5199, strictPort: true, fs: { allow: ['..'] } } }
