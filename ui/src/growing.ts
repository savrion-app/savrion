/// A text box that grows with its text, for a WebKit without `field-sizing: content` (Safari before 26.2, and WebKitGTK of that
/// time). main.tsx reads this only there. The build marks each box that has that style with `--grows` (vite.config.ts), because a
/// browser that doesn't know a style forgets it. The smallest and largest height stay in the styles.

/// The text is measured in a second box out of sight. Making the real one small for a moment would move the chat above it.
let twin: HTMLTextAreaElement | null = null
const LIKE = ['font', 'letterSpacing', 'wordSpacing', 'lineHeight', 'textIndent', 'tabSize', 'whiteSpace', 'overflowWrap', 'wordBreak', 'direction', 'textAlign', 'padding', 'borderWidth', 'borderStyle', 'boxSizing'] as const
const mine = new WeakMap<HTMLTextAreaElement, { width: number; height: string }>()

export function fit(el: HTMLTextAreaElement) {
  const s = getComputedStyle(el), width = el.offsetWidth
  if (!width || s.getPropertyValue('--grows').trim() !== '1') return
  // Whoever dragged the corner of a box chose its height.
  if (el.style.height && el.style.height !== mine.get(el)?.height) return
  if (!twin) {
    twin = document.createElement('textarea'); twin.tabIndex = -1; twin.setAttribute('aria-hidden', 'true'); twin.dataset.twin = ''
    twin.style.cssText = 'position:fixed;top:0;left:-9999px;height:0;min-height:0;max-height:none;overflow:hidden;visibility:hidden;resize:none;pointer-events:none;contain:strict'
  }
  if (!twin.isConnected) document.body.append(twin)
  for (const k of LIKE) twin.style[k] = s[k]
  twin.style.width = width + 'px'; twin.value = el.value || el.placeholder
  const edge = s.boxSizing === 'border-box' ? Number.parseFloat(s.borderTopWidth) + Number.parseFloat(s.borderBottomWidth) : -Number.parseFloat(s.paddingTop) - Number.parseFloat(s.paddingBottom)
  el.style.height = Math.ceil(twin.scrollHeight + edge) + 'px'; mine.set(el, { width, height: el.style.height })
}

/// Another width, or a box that shows again.
let sizes: ResizeObserver
function watch(el: HTMLTextAreaElement) {
  if (mine.has(el) || el === twin || Object.hasOwn(el.dataset, 'twin')) return
  mine.set(el, { width: 0, height: '' })
  // Text that the page itself puts in a box gives no event, such as a draft or the empty box after sending.
  const own = Object.getOwnPropertyDescriptor(el, 'value') ?? Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!
  Object.defineProperty(el, 'value', { configurable: true, enumerable: own.enumerable, get() { return own.get!.call(el) }, set(v) { own.set!.call(el, v); fit(el) } })
  el.addEventListener('input', () => fit(el))
  fit(el); sizes.observe(el)
}

export function grow() {
  sizes = new ResizeObserver((all) => { for (const { target } of all) { const el = target as HTMLTextAreaElement; if (!el.isConnected) sizes.unobserve(el); else if (el.offsetWidth !== mine.get(el)?.width) fit(el) } })
  const look = (at: ParentNode) => { for (const el of at.querySelectorAll('textarea')) watch(el) }
  look(document)
  new MutationObserver((all) => {
    for (const { addedNodes } of all) for (const n of addedNodes) if (n instanceof HTMLTextAreaElement) { if (mine.has(n)) sizes.observe(n); watch(n) } else if (n instanceof Element && n.firstElementChild) look(n)
  }).observe(document.body, { childList: true, subtree: true })
  // Letters that come later have another size.
  void document.fonts?.ready.then(() => { for (const el of document.querySelectorAll('textarea')) fit(el) })
}
