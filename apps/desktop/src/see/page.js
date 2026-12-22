// Goes in front of every web page from a file that is shown beside the chat, and runs before anything of the page itself.
// It can only talk to our own window, which trusts nothing of it: a page with scripts could say the same things.
(() => {
  const own = document.currentScript, still = own.hasAttribute('data-still')
  let ready = !still
  const say = (m) => parent.postMessage({ savrion: 'page', ...m }, '*')
  // What the rules of the frame held back, so that the window can offer it. Once each.
  const said = new Set()
  document.addEventListener('securitypolicyviolation', (e) => {
    const script = /^script-src/.test(e.effectiveDirective || e.violatedDirective), far = /^(https?|wss?):/.test(e.blockedURI) && !e.blockedURI.startsWith(location.origin + '/')
    for (const is of [script && 'script', far && 'net']) if (is && !said.has(is)) { said.add(is); say({ held: is }) }
  })
  // A link goes to the browser of the user or to another file. Only a place in this page is for the frame itself.
  // The frame never follows one by itself, also not when we can't read where it goes: a drawing can give its link an address later
  // (`<set>`), and only `animVal` knows that one. So a link of a drawing is always stopped, and its place in the page is found here.
  const MATH = 'http://www.w3.org/1998/Math/MathML'
  const link = (e) => {
    const a = e.composedPath().find((x) => x.tagName && (/^(a|area)$/i.test(x.localName) || x.namespaceURI === MATH) && (typeof x.href === 'object' || x.hasAttribute('href')))
    if (!a || e.defaultPrevented || (e.type === 'auxclick' && e.button !== 1)) return
    const drawn = typeof a.href === 'object', raw = drawn ? a.href.animVal || a.href.baseVal : a.getAttribute('href')
    let to = ''
    try { if (!drawn || raw) to = new URL(raw, document.baseURI).href } catch { /* no address */ }
    const here = to.includes('#') && to.split('#')[0] === location.href.split('#')[0]
    if (here && !drawn && e.type === 'click') return
    e.preventDefault()
    if (here) location.hash = new URL(to).hash
    else if (to) say({ link: to })
  }
  addEventListener('click', link)
  addEventListener('auxclick', link)
  addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.defaultPrevented) say({ esc: true }) })
  addEventListener('message', (e) => { if (e.source === parent && e.data?.there) say({ here: e.data.there, ready }) })
  // A page without a place of its own can't keep anything, and many small ones stop when they try. These forget when it closes.
  for (const name of ['localStorage', 'sessionStorage']) try { window[name] } catch {
    const all = new Map(), kept = { getItem: (k) => all.get(String(k)) ?? null, setItem: (k, v) => { all.set(String(k), String(v)) }, removeItem: (k) => { all.delete(String(k)) }, clear: () => all.clear(), key: (i) => [...all.keys()][i] ?? null, get length() { return all.size } }
    try { Object.defineProperty(window, name, { value: kept, configurable: true }) } catch { /* then it stays as it was */ }
  }
  if (!still) return say({ here: true })

  // Without scripts the page comes as text. The rules of the frame hold back every request, but not a browser that already
  // connects to a site because of a hint, or because the page sends itself there. So the browser reads the page without showing it,
  // which touches nothing, and only what can't reach out is put here.
  const clean = (d) => {
    const all = (s) => [...d.querySelectorAll(s)]
    // What a page has for people without scripts.
    for (const e of all('noscript')) e.replaceWith(...e.childNodes)
    const runs = all('script').some((e) => /^$|script|^module$/i.test((e.getAttribute('type') ?? '').trim())) || d.querySelector('[onclick], [onload], [onchange], [oninput], [onsubmit]')
    for (const e of all('script, base, meta[http-equiv], meta[name=referrer i]')) e.remove()
    // Only a style sheet, also when it says that it's something else as well.
    for (const e of all('link')) { const is = (e.getAttribute('rel') ?? '').toLowerCase().split(/\s+/); if (is.includes('stylesheet')) e.setAttribute('rel', is.includes('alternate') ? 'alternate stylesheet' : 'stylesheet'); else e.remove() }
    for (const e of all('iframe, frame, object, embed, fencedframe')) for (const a of ['src', 'srcdoc', 'data']) e.removeAttribute(a)
    for (const a of ['ping', 'referrerpolicy']) for (const e of all(`[${a}]`)) e.removeAttribute(a)
    return runs
  }
  /// The letters as the page itself says, when the answer doesn't know them.
  const read = (bytes, kind) => {
    let name = 'utf-8'
    if (!/utf-8/i.test(kind)) { name = /<meta[^>]*charset\s*=\s*["']?\s*([\w:.-]+)/i.exec(new TextDecoder('latin1').decode(bytes.slice(0, 4096)))?.[1] ?? 'windows-1252'; if (/^utf-?16/i.test(name)) name = 'utf-8' }
    try { return new TextDecoder(name).decode(bytes) } catch { return new TextDecoder('windows-1252').decode(bytes) }
  }
  const here = own.src.slice(0, own.src.lastIndexOf('/') + 1)
  fetch(here + '.savrion/' + location.href.slice(here.length).split(/[?#]/)[0]).then(async (r) => {
    if (!r.ok) throw new Error('gone')
    const d = new DOMParser().parseFromString(read(await r.arrayBuffer(), r.headers.get('content-type') ?? ''), 'text/html'), runs = clean(d)
    document.replaceChild(document.importNode(d.documentElement, true), document.documentElement)
    ready = true; say({ here: true }); if (runs) { said.add('script'); say({ held: 'script' }) }
  }).catch(() => say({ failed: true }))
})()
