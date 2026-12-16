() => {
  // What you can point at in what is on the screen now. Runs in the page, so its answer is only data.
  const cut = (s, n) => (s = String(s ?? '').replace(/\s+/g, ' ').trim()).length > n ? s.slice(0, n) + '…' : s
  const esc = (s) => CSS.escape(s), own = (id) => id && id.length < 60 && document.querySelectorAll('#' + esc(id)).length === 1
  const one = (e) => {
    if (own(e.id)) return '#' + esc(e.id)
    const t = e.localName, same = e.parentElement ? [...e.parentElement.children].filter((x) => x.localName === t) : [e]
    const c = typeof e.className === 'string' ? e.className.trim().split(/\s+/).filter((k) => /^[a-zA-Z][\w-]{1,24}$/.test(k)).slice(0, 2) : []
    return t + c.map((k) => '.' + esc(k)).join('') + (same.length > 1 ? `:nth-of-type(${same.indexOf(e) + 1})` : '')
  }
  const sel = (e) => {
    const all = []
    for (let x = e; x && x !== document.documentElement; x = x.parentElement) { all.unshift(one(x)); const s = all.join(' > '); if (s[0] === '#' || (all.length > 1 && document.querySelectorAll(s).length === 1)) return s }
    return all.join(' > ')
  }
  const out = [], W = innerWidth, H = innerHeight
  for (const e of document.body ? document.body.querySelectorAll('*') : []) {
    if (out.length >= 3000) break
    if (/^(script|style|link|meta|br|template|noscript|option)$/.test(e.localName) || (e.ownerSVGElement && e.localName !== 'svg')) continue
    const r = e.getBoundingClientRect()
    if (r.width < 3 || r.height < 3 || r.right <= 0 || r.bottom <= 0 || r.left >= W || r.top >= H || !e.checkVisibility({ opacityProperty: true, visibilityProperty: true })) continue
    const s = e.cloneNode(false).outerHTML ?? '', a = e.getAttribute('aria-label') || e.getAttribute('alt') || e.getAttribute('placeholder')
    out.push({ x: r.left, y: r.top, w: r.width, h: r.height, name: e.localName, sel: cut(sel(e), 400), words: cut(e.innerText || a || '', 300), tag: s.slice(0, Math.min(400, s.indexOf('>') + 1 || 400)) })
  }
  return { w: W, h: H, title: cut(document.title, 200), url: location.href, marks: out }
}
