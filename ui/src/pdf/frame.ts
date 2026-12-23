import { pdf } from './lib'
import { EventBus, PDFFindController, PDFLinkService, PDFViewer } from 'pdfjs-dist/legacy/web/pdf_viewer.mjs'
import worker from 'pdf-worker'
import type { FromFrame, Place, ToFrame } from './said'

/// The page inside the frame of a PDF. It has no origin, no way out and no rights: it gets the bytes from the window, draws them, and
/// says where you are. Scripts in a PDF never run, because the part of PDF.js that could do that isn't here.

const $ = (id: string) => document.getElementById(id) as HTMLDivElement
let say = (_: FromFrame) => {}
const bus = new EventBus(), links = new PDFLinkService({ eventBus: bus }), finder = new PDFFindController({ eventBus: bus, linkService: links })
const viewer = new PDFViewer({ container: $('c'), viewer: $('v'), eventBus: bus, linkService: links, findController: finder, annotationMode: pdf.AnnotationMode.ENABLE, removePageBorders: true, maxCanvasPixels: 1 << 24 })
links.setViewer(viewer)
let whole = true, last = ''
const size = () => { const k = viewer.currentScale; say({ is: 'size', k, whole }) }
/// As wide as its place, but a page never larger than on paper.
const fit = () => { whole = true; viewer.currentScaleValue = 'page-width'; if (viewer.currentScale > 1.5) viewer.currentScaleValue = 'auto'; size() }
const look = (ground: string, mark: string) => { document.documentElement.style.setProperty('--ground', ground); document.documentElement.style.setProperty('--mark', mark) }

// Until it stands where you were, it says nothing about where it is.
let place: Place | null = null, placed = false
bus.on('pagesinit', () => {
  fit()
  if (place) {
    const n = Math.min(place.n, viewer.pagesCount)
    if (place.k) viewer.currentScale = place.k
    viewer.scrollPageIntoView({ pageNumber: n, destArray: [null, { name: 'XYZ' }, place.x, n === place.n ? place.y : null, null], allowNegativeOffset: true })
  }
  placed = true
})
bus.on('updateviewarea', ({ location: l }: { location: { pageNumber: number; left: number; top: number } }) => { if (placed) say({ is: 'place', at: { n: l.pageNumber, x: l.left, y: l.top, k: whole ? null : viewer.currentScale } }) })
bus.on('pagechanging', (e: { pageNumber: number }) => say({ is: 'page', n: e.pageNumber }))
bus.on('scalechanging', (e: { presetValue?: string }) => { if (!e.presetValue) whole = false; size() })
const count = (e: { matchesCount: { current: number; total: number } }, busy = false) => say({ is: 'found', at: e.matchesCount.current, of: e.matchesCount.total, busy })
bus.on('updatefindmatchescount', count)
bus.on('updatefindcontrolstate', (e: { state: number; matchesCount: { current: number; total: number } }) => count(e, e.state === 3))
new ResizeObserver(() => { if (whole && viewer.pagesCount) fit() }).observe($('c'))

let answer: ((text: string) => void) | null = null
async function open(data: ArrayBuffer) {
  // Also around the start of the worker: a browser that refuses one throws there, and then nobody heard of it.
  try {
    // A frame without an origin may only start a worker that it made itself, and no browser lets that one be a module.
    const port = new Worker(URL.createObjectURL(new Blob([worker], { type: 'text/javascript' })))
    port.onerror = () => say({ is: 'bad', why: 'other' })
    const at = (folder: string) => new URL(folder + '/', location.href).href
    const task = pdf.getDocument({
      data: new Uint8Array(data), worker: pdf.PDFWorker.create({ port }), cMapUrl: at('cmaps'), cMapPacked: true, standardFontDataUrl: at('fonts'), wasmUrl: at('wasm'), iccUrl: at('wasm'),
      useWorkerFetch: false, enableXfa: false, verbosity: 0, maxImageSize: 1 << 27, disableAutoFetch: true, BinaryDataFactory: Parts,
    })
    task.onPassword = (next: (text: string) => void, why: number) => { answer = next; say({ is: 'locked', wrong: why === pdf.PasswordResponses.INCORRECT_PASSWORD }) }
    const doc = await task.promise
    if (!doc.numPages) throw new pdf.InvalidPDFException('empty')
    say({ is: 'open', pages: doc.numPages }); viewer.setDocument(doc); links.setDocument(doc, null); finder.setDocument(doc)
  } catch (e) { say({ is: 'bad', why: (e as Error)?.name === 'InvalidPDFException' ? 'damaged' : 'other' }) }
}
/// Fonts, letters of other languages and drawers of old pictures: read next to this page, when a PDF needs one.
class Parts {
  at: Record<string, string | null>
  constructor(at: Record<string, string | null>) { this.at = at }
  async fetch({ kind, filename }: { kind: string; filename: string }) {
    const r = await fetch(this.at[kind] + filename)
    if (!r.ok) throw new Error(`${filename} isn't there`)
    return new Uint8Array(await r.arrayBuffer())
  }
}

const hear = (m: ToFrame) => {
  if (m.do === 'open') { place = m.place; look(m.ground, m.mark); void open(m.data) }
  else if (m.do === 'ground') look(m.ground, m.mark)
  else if (m.do === 'password') { answer?.(m.text); answer = null }
  else if (m.do === 'focus') $('c').focus()
  else if (!viewer.pagesCount) return
  else if (m.do === 'size') { if (m.by === 'fit') fit(); else { whole = false; viewer.updateScale({ scaleFactor: m.by }) } }
  else if (m.do === 'page') { viewer.currentPageNumber = Math.max(1, Math.min(viewer.pagesCount, m.n)) }
  else if (m.do === 'find') { bus.dispatch('find', { source: window, type: m.again ? 'again' : m.q === last ? 'again' : '', query: m.q, caseSensitive: false, entireWord: false, highlightAll: true, findPrevious: m.again === -1, matchDiacritics: false }); last = m.q; if (!m.q) bus.dispatch('findbarclose', { source: window }) }
}
addEventListener('message', function first(e) {
  if (e.source !== parent || !e.ports[0]) return
  removeEventListener('message', first)
  const port = e.ports[0]
  say = (m) => port.postMessage(m); port.onmessage = (x) => hear(x.data)
})

// ---------- the mouse and the keys

document.addEventListener('click', (e) => {
  const a = (e.target as Element).closest?.('a')
  // Places in the PDF have `#` and are for the library.
  if (!a?.href || a.getAttribute('href')?.startsWith('#') || a.href.split('#')[0] === location.href.split('#')[0]) return
  e.preventDefault(); say({ is: 'link', to: a.href })
}, true)
const zoom = (by: number, at?: [number, number]) => { whole = false; viewer.updateScale({ scaleFactor: by, origin: at }) }
$('c').addEventListener('wheel', (e) => { if (!e.ctrlKey && !e.metaKey) return; e.preventDefault(); if (viewer.pagesCount) zoom(Math.max(1 / 1.3, Math.min(1.3, Math.exp(-e.deltaY * 0.00182))), [e.clientX, e.clientY]) }, { passive: false })
addEventListener('keydown', (e) => {
  const mod = e.ctrlKey || e.altKey || e.metaKey
  // Copy and select all are for the text here.
  if ((e.ctrlKey || e.metaKey) && !e.altKey && /^[ac]$/i.test(e.key)) return
  if (!mod && viewer.pagesCount) {
    if (e.key === '+' || e.key === '=') return e.preventDefault(), zoom(1.2)
    if (e.key === '-') return e.preventDefault(), zoom(1 / 1.2)
    if (e.key === '0') return e.preventDefault(), fit()
    if (e.key === 'Home' || e.key === 'End') { e.preventDefault(); viewer.currentPageNumber = e.key === 'Home' ? 1 : viewer.pagesCount; return }
  }
  // The keys of the app go on working while you read.
  if (mod || /^(Escape|F\d+)$/.test(e.key)) { e.preventDefault(); say({ is: 'key', key: e.key, code: e.code, ctrl: e.ctrlKey, alt: e.altKey, shift: e.shiftKey, meta: e.metaKey }) }
})
