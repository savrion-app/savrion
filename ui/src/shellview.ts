import { FitAddon } from '@xterm/addon-fit'
import { SearchAddon } from '@xterm/addon-search'
import { Unicode11Addon } from '@xterm/addon-unicode11'
import { WebLinksAddon } from '@xterm/addon-web-links'
import { WebglAddon } from '@xterm/addon-webgl'
import { type IBufferRange, type ILink, type ITheme, Terminal } from '@xterm/xterm'
import '@xterm/xterm/css/xterm.css'
import { copy } from './md'
import { FILE, fileIn } from './path'
import { ask, hears, terms, world } from './store'
import { calm, isLight, scale, sUi } from './ui'
import type { Id, Problem } from './types'

/// The screens of the terminals: xterm.js and the engine's side of each. A screen stays as long as its terminal, also while
/// another part of the panel or another task is open. This file and xterm.js are only read when there is a terminal.

const enc = new TextEncoder(), dec = new TextDecoder()
/// So much may be on its way before we say that it is drawn.
const ACK = 32 * 1024
const quiet = (p: Promise<unknown>) => void p.catch(() => {})

const css = (n: string) => getComputedStyle(document.documentElement).getPropertyValue(n).trim()
function theme(): ITheme {
  const l = isLight(), bg = css('--bg'), t = css('--t'), blu = css('--blu')
  const [black, yellow, cyan, white, b] = l ? ['#16171A', '#8A5A00', '#0B7285', '#4C5058', ['#62666E', '#D0453F', '#1A8F5A', '#9A6700', '#2F72E0', '#7D5AD9', '#0E8799', '#16171A']]
    : ['#3A3D43', '#F0C14B', '#5CC8D7', '#C9CCD2', ['#868A92', '#FF9B94', '#6FD9A6', '#FFD166', '#92BEFF', '#CDB9FF', '#86DDE8', '#FFFFFF']]
  return {
    background: bg, foreground: t, cursor: t, cursorAccent: bg, selectionBackground: blu + (l ? '40' : '59'), selectionInactiveBackground: blu + (l ? '26' : '33'),
    scrollbarSliderBackground: css('--bar'), scrollbarSliderHoverBackground: css('--barh'), scrollbarSliderActiveBackground: css('--barh'), overviewRulerBorder: bg,
    black, red: css('--red'), green: css('--grn'), yellow, blue: blu, magenta: css('--vio'), cyan, white,
    brightBlack: b[0], brightRed: b[1], brightGreen: b[2], brightYellow: b[3], brightBlue: b[4], brightMagenta: b[5], brightCyan: b[6], brightWhite: b[7],
  }
}
const look = () => ({ theme: theme(), fontFamily: css('--mono'), fontSize: Math.max(6, Math.round(12.5 * scale() * 2) / 2), lineHeight: 1.25, letterSpacing: 0, cursorBlink: !calm() })

/// What the part around the screen does with what happens in it.
export type Ears = { web: (url: string) => void; file: (path: string, line?: number) => void; find: () => void; paste: (text: string) => void; failed: (p: Problem) => void }

/// Keys that are always the app's own. Everything else goes to what runs in the terminal.
export function forApp(e: Pick<KeyboardEvent, 'key' | 'code' | 'ctrlKey' | 'altKey' | 'shiftKey'>): boolean {
  const c = e.ctrlKey && !e.altKey
  return (c && e.shiftKey && !/^[cv]$/i.test(e.key)) || (c && (['Tab', '`', '+', '=', '-', '0', ',', '/'].includes(e.key) || e.code === 'Backquote')) || (e.ctrlKey && e.altKey && e.key.toLowerCase() === 'b') || (!e.ctrlKey && !e.altKey && (e.key === 'F6' || e.key === 'F11'))
}

/// Until Windows 11 the terminal of Windows breaks long lines itself and draws them again after a new width. xterm.js has to know,
/// or else both do it and lines double. Windows 11 calls itself 13 or higher here.
export const buildOf = (platformVersion: string) => (parseInt(platformVersion) >= 13 ? 22631 : 19045)
let build = 22631
void (navigator as unknown as { userAgentData?: { getHighEntropyValues(k: string[]): Promise<{ platform?: string; platformVersion?: string }> } }).userAgentData?.getHighEntropyValues(['platformVersion']).then((v) => {
  if (v.platform !== 'Windows' || !v.platformVersion) return
  build = buildOf(v.platformVersion); for (const s of screens.values()) s.x.options.windowsPty = { backend: 'conpty', buildNumber: build }
}, () => {})

export class Screen {
  host = document.createElement('div')
  x: Terminal
  search = new SearchAddon()
  private fit = new FitAddon()
  private opened = false
  /// Up to where the output is here, in bytes. Null: not attached yet, and what comes meanwhile waits.
  private at: number | null = null
  private waits: { at: number; data: string }[] = []
  private drawn = 0; private acked = 0; private acking = 0; private sizing = 0
  /// What an old output asks the terminal was answered long ago.
  private replay = true
  private typed = ''; private sending = false
  /// Nothing before this is shown again, because you cleared it.
  private cleared = 0
  ears: Ears | null = null

  constructor(public id: Id, public task: Id, fresh: boolean) {
    this.host.className = 'sh-x'; this.host.dataset.keys = ''
    const info = terms.get(id)
    const x = this.x = new Terminal({
      ...look(), cols: info?.cols || 80, rows: info?.rows || 24, allowProposedApi: true, scrollback: 20_000, minimumContrastRatio: 4.5, windowsPty: { backend: 'conpty', buildNumber: build }, drawBoldTextInBrightColors: false,
      cursorStyle: 'bar', cursorWidth: 2, cursorInactiveStyle: 'outline', macOptionIsMeta: true, rightClickSelectsWord: false, scrollOnUserInput: true,
      linkHandler: { activate: (e, url) => this.web(e, url), hover: () => this.hint(true), leave: () => this.hint(false) },
    })
    x.loadAddon(this.fit); x.loadAddon(this.search); x.loadAddon(new Unicode11Addon()); x.unicode.activeVersion = '11'
    x.loadAddon(new WebLinksAddon((e, url) => this.web(e, url), { hover: () => this.hint(true), leave: () => this.hint(false) }))
    x.registerLinkProvider({ provideLinks: (y, give) => give(this.files(y)) })
    x.onData((d) => { if (!this.replay) this.type(d) })
    x.onResize(({ cols, rows }) => { clearTimeout(this.sizing); this.sizing = window.setTimeout(() => { if (terms.get(id)?.alive) quiet(ask({ cmd: 'term.resize', args: { term: id, cols, rows } })) }, 80) })
    x.attachCustomKeyEventHandler((e) => this.key(e))
    // What the terminal doesn't use still isn't for the app: there Esc would stop an agent.
    this.host.addEventListener('keydown', (e) => { if (!forApp(e)) e.stopPropagation() })
    this.host.addEventListener('paste', (e) => { e.preventDefault(); e.stopPropagation(); this.ears?.paste(e.clipboardData?.getData('text/plain') ?? '') }, true)
    void this.attach(fresh)
  }

  private key(e: KeyboardEvent): boolean {
    if (e.type !== 'keydown') return true
    if (forApp(e)) return false
    const k = e.key.toLowerCase(), c = e.ctrlKey && !e.altKey
    if (c && k === 'c' && (e.shiftKey || this.x.hasSelection())) { e.preventDefault(); this.copy(); return false }
    // The browser pastes by itself, and then it comes here as a paste.
    if ((c && k === 'v') || (e.shiftKey && k === 'insert')) return false
    if (c && !e.shiftKey && k === 'insert') { this.copy(); return false }
    if (c && !e.shiftKey && k === 'f') { e.preventDefault(); this.ears?.find(); return false }
    return true
  }
  copy() { const t = this.x.getSelection(); if (t) { copy(t); this.x.clearSelection() } }
  private hint(on: boolean) { this.host.title = on ? 'Ctrl click to open' : '' }
  private web(e: MouseEvent, url: string) { if (e.ctrlKey || e.metaKey) this.ears?.web(url) }
  private files(y: number): ILink[] | undefined {
    const line = this.x.buffer.active.getLine(y - 1); if (!line) return
    const text = line.translateToString(true), out: ILink[] = []
    for (const m of text.matchAll(FILE)) {
      const f = /[\w/:]$/.test(text.slice(0, m.index)) ? null : fileIn(m[0], this.task, world.tasks.get(this.task)?.folder); if (!f) continue
      // A wide sign takes two places and is one in the text.
      const col = (n: number) => { let c = 0; for (let k = 0; k < n; c++) { const s = line.getCell(c); if (!s) break; k += s.getWidth() ? s.getChars().length || 1 : 0 } while (line.getCell(c)?.getWidth() === 0) c++; return c }
      const range: IBufferRange = { start: { x: col(m.index) + 1, y }, end: { x: col(m.index + m[0].length), y } }
      out.push({ range, text: m[0], activate: (e) => { if (e.ctrlKey || e.metaKey) this.ears?.file(f.path, f.line) }, hover: () => this.hint(true), leave: () => this.hint(false) })
    }
    return out
  }

  /// Goes to the shell in order: one at a time, and what you type meanwhile goes together.
  type(d: string) { this.typed += d; if (!this.sending) void this.send() }
  private async send() {
    this.sending = true
    while (this.typed) { const data = this.typed; this.typed = ''; try { await ask({ cmd: 'term.input', args: { term: this.id, data } }) } catch (e) { this.typed = ''; if (terms.get(this.id)?.alive) this.ears?.failed(e as Problem) } }
    this.sending = false
  }

  async attach(fresh = false) {
    this.at = null; this.waits = []; this.replay = !fresh
    try {
      const r = await ask({ cmd: 'term.attach', args: { term: this.id } })
      if (r.is !== 'term_text') return
      const all = r.data, end = r.at + enc.encode(all).length, skip = Math.max(0, this.cleared - r.at)
      this.x.reset(); this.drawn = this.acked = r.at; this.at = end
      this.x.write(skip ? dec.decode(enc.encode(all).subarray(skip)) : all, () => { this.replay = false; this.done(end) })
      const w = this.waits; this.waits = []; for (const c of w) this.hear(c.at, c.data)
    } catch (e) { this.replay = false; if (terms.has(this.id)) this.ears?.failed(e as Problem) }
  }
  hear(at: number, data: string) {
    if (this.at === null) { this.waits.push({ at, data }); return }
    const b = enc.encode(data), end = at + b.length
    if (end <= this.at) return
    // The part in between is gone, because this window was far behind.
    if (at > this.at) this.x.reset(); else if (at < this.at) data = dec.decode(b.subarray(this.at - at))
    this.at = end; this.x.write(data, () => this.done(end))
  }
  /// Says how far it is drawn: after a good piece, or when it's quiet for a moment.
  private done(to: number) {
    this.drawn = to
    const tell = () => { clearTimeout(this.acking); this.acking = 0; if (this.drawn > this.acked) { this.acked = this.drawn; quiet(ask({ cmd: 'term.ack', args: { term: this.id, at: this.drawn } })) } }
    if (this.drawn - this.acked >= ACK) tell(); else this.acking ||= window.setTimeout(tell, 80)
  }

  /// The shell clears its own screen, or else its next words would come in the middle of an empty one. The lines above go here.
  clear() {
    const shell = terms.get(this.id)
    if (!shell?.alive) { this.x.clear(); return }
    this.type(shell.shell === 'Command Prompt' ? '\x1bcls\r' : '\x0c')
    setTimeout(() => { this.x.write('\x1b[3J'); this.cleared = this.at ?? 0 }, 120)
  }
  show(into: HTMLElement) {
    into.append(this.host)
    if (!this.opened) { this.opened = true; this.x.open(this.host); this.x.textarea!.setAttribute('aria-label', 'Terminal') }
    this.fast(); this.resize()
    // Measured again when the font is there, or else the letters stand too far apart.
    void document.fonts.load(`12px ${css('--mono')}`).then(() => { this.restyle(true); this.resize() })
  }
  /// Draws with the graphics card while it's on the screen: frames and bars of programs join up, and a lot of output stays
  /// smooth. Without one, or when Windows takes it away, xterm.js goes on with ordinary text.
  private gl: WebglAddon | null = null
  private fast() { if (!this.gl) try { const g = new WebglAddon(); g.onContextLoss(() => this.slow()); this.x.loadAddon(g); this.gl = g } catch { this.gl = null } }
  private slow() { const g = this.gl; this.gl = null; g?.dispose() }
  hide() { this.slow(); this.host.remove() }
  resize() { const r = this.host.getBoundingClientRect(); if (this.host.isConnected && r.width > 40 && r.height > 20) this.fit.fit() }
  private styled = ''
  restyle(again = false) {
    const l = look(), k = JSON.stringify(l); if (k === this.styled && !again) return
    this.styled = k; if (again) this.x.options.fontFamily = 'monospace'
    this.x.options = l; this.resize()
  }
  gone() { clearTimeout(this.sizing); clearTimeout(this.acking); this.x.dispose(); this.host.remove() }
}

const screens = new Map<Id, Screen>()
/// `fresh`: this window opened it just now, so what its shell asks the terminal wasn't answered yet.
export const screenOf = (id: Id, task: Id, fresh = false) => screens.get(id) ?? screens.set(id, new Screen(id, task, fresh)).get(id)!
hears.add((c) => {
  if (c?.is === 'term_output') screens.get(c.term)?.hear(c.at, c.data)
  else if (c?.is === 'term_gone') { screens.get(c.id)?.gone(); screens.delete(c.id) }
  // A new engine, or a new way to it: what isn't there anymore goes, the rest is asked again.
  else if (!c) for (const [id, s] of screens) if (terms.has(id)) void s.attach(); else { s.gone(); screens.delete(id) }
})
sUi.sub(() => { for (const s of screens.values()) s.restyle() })
