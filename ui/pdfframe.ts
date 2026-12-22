import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { Script } from 'node:vm'
import { build, type Plugin } from 'vite'

/// Puts the frame of a PDF in `pdf/` next to the app: our page with PDF.js in one plain script, and the parts it reads when a PDF needs
/// them. A frame without an origin can't import modules, so it's built apart. Nothing of it is read before someone opens a PDF.
const here = import.meta.dirname, lib = join(here, 'node_modules/pdfjs-dist')
const read = (p: string) => readFileSync(p)
/// The library styles much that isn't here, such as its editors. Their pictures would only be asked for in vain.
const style = () => read(join(lib, 'legacy/web/pdf_viewer.css')).toString().replace(/url\(\s*images\/[^)]*\)/g, 'none') + read(join(here, 'src/pdf/frame.css'))

/// One plain script of a module and all that it uses.
async function script(entry: string, plugins: Plugin[] = []) {
  const r = await build({ configFile: false, root: here, logLevel: 'error', publicDir: false, plugins, build: { write: false, target: ['chrome111', 'safari16.4'], lib: { entry, formats: ['iife'], name: 'savrionPdf', fileName: () => 'out.js' } } })
  const code = (Array.isArray(r) ? r : [r]).flatMap((x) => ('output' in x ? x.output : [])).find((x) => x.type === 'chunk')
  if (code?.type !== 'chunk') throw new Error(`Not built: ${entry}`)
  // Fails here when a word of a module is left in it, instead of on the screen of someone with a PDF.
  new Script(code.code)
  return code.code
}
async function frame(): Promise<Map<string, string | Uint8Array>> {
  const out = new Map<string, string | Uint8Array>()
  // The half that reads the PDF runs apart from the half that draws it. It goes into the frame as text.
  const worker = await script(join(lib, 'legacy/build/pdf.worker.mjs'))
  out.set('frame.js', await script(join(here, 'src/pdf/frame.ts'), [{ name: 'pdf-worker', enforce: 'pre', resolveId: (id) => (id === 'pdf-worker' ? '\0pdf-worker' : null), load: (id) => (id === '\0pdf-worker' ? `export default ${JSON.stringify(worker)}` : null) }])); out.set('frame.html', read(join(here, 'src/pdf/frame.html'))); out.set('frame.css', style())
  // Without the Liberation fonts in there: their licence is the GPL with exceptions. The letters of the computer itself stand in for them.
  for (const [from, to, only] of [['cmaps', 'cmaps', /\.bcmap$/], ['standard_fonts', 'fonts', /\.pfb$/], ['wasm', 'wasm', /^(jbig2|openjpeg|qcms_bg)\.wasm$/], ['iccs', 'wasm', /\.icc$/]] as const)
    for (const f of readdirSync(join(lib, from))) if (only.test(f)) out.set(`${to}/${f}`, read(join(lib, from, f)))
  // Their licences ask to go along with them.
  for (const [d, n] of [['standard_fonts', /^LICENSE_FOXIT$/], ['wasm', /^LICENSE_(JBIG2|OPENJPEG|QCMS|PDFJS_(JBIG2|OPENJPEG|QCMS))$/], ['cmaps', /^LICENSE/], ['iccs', /^LICENSE/], ['.', /^LICENSE$/]] as const) for (const f of readdirSync(join(lib, d))) if (n.test(f)) out.set(`licences/${d === '.' ? 'pdfjs' : d}-${f}.txt`, read(join(lib, d, f)))
  return out
}
const types: Record<string, string> = { html: 'text/html', js: 'text/javascript', css: 'text/css', wasm: 'application/wasm' }
export const pdfFrame: Plugin = {
  name: 'pdf-frame',
  async generateBundle() { for (const [name, source] of await frame()) this.emitFile({ type: 'asset', fileName: 'pdf/' + name, source }) },
  configureServer(s) {
    let made: ReturnType<typeof frame> | null = null
    s.middlewares.use('/pdf', (q, a, next) => void (made ??= frame()).then((all) => { const name = (q.url ?? '').slice(1).split('?')[0], x = all.get(name); if (x === undefined) return next(); a.setHeader('Content-Type', types[name.split('.').at(-1)!] ?? 'application/octet-stream'); a.setHeader('Access-Control-Allow-Origin', '*'); a.end(x) }))
  },
}
