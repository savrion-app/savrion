// What the agent does in the page, in a world of its own: the page can't see or change any of this. It never reads a password
// or a cookie, and the page doesn't count it as a click of the user, so it can't open a window, a file or another site.
(what, at, text) => {
  const known = (globalThis.numbers ??= new Map()), last = () => Math.max(0, ...known.keys())
  for (const [n, e] of known) if (!e.isConnected) known.delete(n)
  const USE = 'a[href],button,input:not([type=hidden]),select,textarea,summary,[contenteditable=""],[contenteditable=true],[role=button],[role=link],[role=checkbox],[role=radio],[role=switch],[role=tab],[role=menuitem],[role=option],[role=combobox],[role=textbox],[onclick]'
  const flat = (s) => String(s ?? '').replace(/\s+/g, ' ').trim()
  const seen = (e) => (e.checkVisibility ? e.checkVisibility({ visibilityProperty: true }) : true)
  // What a label says without the field in it.
  const words = (l) => { const c = l.cloneNode(true); for (const x of c.querySelectorAll('input,select,textarea,button')) x.remove(); return c.textContent }
  // A box of its own drawing: the real one is hidden, and its label is what you click.
  const stands = (e) => e.tagName === 'LABEL' && !!e.control && !seen(e.control)
  const named = (e) => {
    if (e.tagName === 'LABEL') return flat(words(e)).slice(0, 80)
    const by = (e.getAttribute('aria-labelledby') ?? '').split(/\s+/).filter(Boolean).map((i) => e.getRootNode().getElementById?.(i)?.innerText).join(' ')
    const own = /^(INPUT|SELECT|TEXTAREA)$/.test(e.tagName) ? (/^(submit|button|reset)$/.test(e.type) && e.value) || [...(e.labels ?? [])].map(words).join(' ') || e.placeholder || e.name : e.innerText || e.querySelector?.('img[alt]')?.alt || e.querySelector?.('title')?.textContent
    return flat(by || e.getAttribute('aria-label') || own || e.title || e.value).slice(0, 80)
  }
  const kind = (e) => {
    if (e.tagName === 'LABEL') return kind(e.control)
    const role = e.getAttribute('role'), t = e.tagName
    if (role) return role
    if (t === 'A') return 'link'
    if (t === 'INPUT') return { checkbox: 'checkbox', radio: 'radio', submit: 'button', button: 'button', reset: 'button', image: 'button', file: 'file', range: 'slider' }[e.type] ?? 'field'
    return { SELECT: 'choice', TEXTAREA: 'field', BUTTON: 'button', SUMMARY: 'button' }[t] ?? (e.isContentEditable ? 'field' : 'button')
  }
  const secret = (e) => e.type === 'password' || /cc-|one-time-code|password/.test(e.autocomplete ?? '')
  const state = (e) => {
    if (e.tagName === 'LABEL') return state(e.control)
    const s = []
    if (e.disabled || e.getAttribute('aria-disabled') === 'true') s.push('off')
    if (e.type === 'checkbox' || e.type === 'radio') s.push(e.checked ? 'chosen' : 'not chosen')
    else if (/^(true|false)$/.test(e.getAttribute('aria-checked') ?? '')) s.push(e.getAttribute('aria-checked') === 'true' ? 'chosen' : 'not chosen')
    else if (e.tagName === 'SELECT') s.push(`is "${flat(e.selectedOptions[0]?.text)}" of ${[...e.options].slice(0, 30).map((o) => `"${flat(o.text)}"`).join(', ')}`)
    else if (kind(e) === 'field') { const v = e.value ?? (e.isContentEditable ? e.innerText : ''); if (v) s.push(secret(e) ? 'filled in' : `is "${flat(v).slice(0, 200)}"`) }
    return s.length ? `, ${s.join(', ')}` : ''
  }
  const number = (e) => { for (const [n, x] of known) if (x === e) return n; const n = last() + 1; known.set(n, e); return n }

  const read = () => {
    const out = []; let line = ''
    const end = () => { if (line.trim()) out.push(line.replace(/[^\S\n]+/g, ' ').trim()); line = '' }
    const go = (node) => {
      if (node.nodeType === 3) { line += node.data; return }
      if (node.nodeType !== 1 && node.nodeType !== 11 && node.nodeType !== 9) return
      if (node.nodeType === 1) {
        if (/^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE|HEAD)$/.test(node.tagName) || !seen(node)) return
        // The name of a field stands with the field.
        if (node.tagName === 'LABEL' && node.control && !stands(node)) { for (const c of node.querySelectorAll(USE)) go(c); return }
        if (node.matches(USE) || stands(node)) {
          const block = !/^inline/.test(getComputedStyle(node).display)
          if (block) end()
          line += ` [${number(node)}] ${named(node) || 'no name'} (${kind(node)}${state(node)}) `
          if (block) end()
          return
        }
        if (node.tagName === 'IMG') { if (node.alt) line += ` [picture: ${flat(node.alt)}] `; return }
        if (/^(CANVAS|VIDEO|SVG)$/i.test(node.tagName)) { line += ` [${node.tagName.toLowerCase()}] `; return }
        if (node.tagName === 'BR') { end(); return }
        if (node.tagName === 'IFRAME') { try { if (node.contentDocument?.body) go(node.contentDocument.body); else line += ' [a page inside this page] ' } catch { line += ' [a page inside this page] ' } return }
      }
      const own = node.nodeType === 1 ? getComputedStyle(node).display : 'block', block = !/^(inline|contents)/.test(own)
      if (block) { end(); if (/^H[1-6]$/.test(node.tagName)) line += `${'#'.repeat(+node.tagName[1])} ` }
      for (const c of node.tagName === 'SLOT' ? node.assignedNodes() : (node.shadowRoot ?? node).childNodes) go(c)
      if (block) end(); else if (/^(table-cell)/.test(own)) line += ' | '
    }
    go(document.body ?? document.documentElement); end()
    return out.join('\n')
  }
  const all = (root, out = []) => { for (const e of root.querySelectorAll('*')) { if ((e.matches(USE) || stands(e)) && seen(e)) out.push(e); if (e.shadowRoot) all(e.shadowRoot, out); if (e.tagName === 'IFRAME') try { if (e.contentDocument) all(e.contentDocument, out) } catch { /* of another site */ } } return out }
  const find = () => {
    const [, n, rest] = /^\s*\[?(\d+)?\]?\s*([\s\S]*?)\s*$/.exec(at), name = flat(rest).replace(/ \([^()]*\)$/, '')
    const e = n && known.get(+n)
    // The name has to fit, so that what the user read is what happens. A part of it is only enough where we cut it ourselves:
    // before a ( or a [ in it, and when it's long.
    const same = (is) => is.startsWith(name.slice(0, 60)) && (name.length >= 60 || /^$|^\s?[([]/.test(is.slice(name.length)))
    if (e && (!name || same(named(e)) || (!named(e) && name === 'no name'))) return e
    const full = flat(at), fits = all(document).filter((x) => [full, name].filter(Boolean).includes(named(x)))
    if (fits.length === 1) return fits[0]
    return fits.length ? `${fits.length} things are called that. Read the page, and give the number too.` : 'That isn’t on the page now. Read it again.'
  }

  if (what === 'read') return { text: read() }
  if (what === 'press') {
    const code = { Space: [' ', 32], Enter: ['Enter', 13], Escape: ['Escape', 27], Tab: ['Tab', 9], Backspace: ['Backspace', 8], Delete: ['Delete', 46], Shift: ['Shift', 16], Control: ['Control', 17], ArrowLeft: ['ArrowLeft', 37], ArrowUp: ['ArrowUp', 38], ArrowRight: ['ArrowRight', 39], ArrowDown: ['ArrowDown', 40], PageUp: ['PageUp', 33], PageDown: ['PageDown', 34], Home: ['Home', 36], End: ['End', 35] }
    const named = Object.keys(code).find((k) => k.toLowerCase() === at.toLowerCase()), one = [...at].length === 1
    if (!named && !one) return { no: `No key is called ${at}. Use one sign, or: ${Object.keys(code).join(', ')}` }
    const [key, n] = named ? code[named] : [at, at.toUpperCase().charCodeAt(0)]
    const o = { key, code: named ? { Shift: 'ShiftLeft', Control: 'ControlLeft' }[named] ?? named : /[a-z]/i.test(at) ? `Key${at.toUpperCase()}` : /\d/.test(at) ? `Digit${at}` : '', keyCode: n, which: n, bubbles: true, cancelable: true, composed: true }
    let to = document.activeElement ?? document.body
    while (to?.shadowRoot?.activeElement || (to?.tagName === 'IFRAME' && to.contentDocument?.activeElement)) to = to.shadowRoot?.activeElement ?? to.contentDocument.activeElement
    to ??= document.documentElement
    const K = to.ownerDocument.defaultView.KeyboardEvent
    if (text === 'up') to.dispatchEvent(new K('keyup', o))
    else if (to.dispatchEvent(new K('keydown', o)) && (key.length === 1 || key === 'Enter')) to.dispatchEvent(new K('keypress', o))
    return { name: named ?? at }
  }
  const e = find()
  if (typeof e === 'string') return { no: e }
  if (e.disabled || e.getAttribute('aria-disabled') === 'true') return { no: 'It’s off now, so nothing happens with it.' }
  e.scrollIntoView({ block: 'center', inline: 'nearest', behavior: 'instant' })
  const w = e.ownerDocument.defaultView, fire = (T, n, o = {}) => e.dispatchEvent(new T(n, { bubbles: true, cancelable: true, composed: true, view: w, ...o }))
  if (what === 'click') {
    if (e.type === 'file') return { no: 'Only the user can choose a file.' }
    const b = e.getBoundingClientRect(), p = { clientX: b.left + b.width / 2, clientY: b.top + b.height / 2, button: 0 }
    const top = w.document.elementFromPoint(p.clientX, p.clientY), over = top && !e.contains(top) && !top.contains(e) && !e.labels?.length && e.getRootNode() === w.document
    // `page`: what the page says. It never stands among our own words.
    if (over) return { no: 'Something else lies over it.', page: flat(top.innerText).slice(0, 80) || top.tagName.toLowerCase() }
    // There is one page in the tab, so what wants another one opens in this one.
    const a = e.closest('a[target]'); if (a) a.target = '_self'
    fire(w.PointerEvent, 'pointerover', p); fire(w.MouseEvent, 'mouseover', p)
    fire(w.PointerEvent, 'pointerdown', { ...p, buttons: 1, isPrimary: true, pointerId: 1 })
    if (fire(w.MouseEvent, 'mousedown', { ...p, buttons: 1, detail: 1 })) e.focus?.({ preventScroll: true })
    fire(w.PointerEvent, 'pointerup', { ...p, isPrimary: true, pointerId: 1 }); fire(w.MouseEvent, 'mouseup', { ...p, detail: 1 })
    // A button can have another name afterwards, such as Start that becomes Stop.
    const name = named(e); e.click()
    return { name }
  }
  const enter = /\n$/.test(text), value = enter && e.tagName !== 'TEXTAREA' ? text.replace(/\r?\n$/, '') : text
  if (e.tagName === 'SELECT') {
    const o = [...e.options].find((x) => flat(x.text) === flat(value) || x.value === value)
    if (!o) return { no: 'It can’t be that. What it can be stands below.', page: [...e.options].map((x) => flat(x.text).slice(0, 80)).join('\n').slice(0, 4000) }
    o.selected = true
  } else if (e.isContentEditable) {
    e.focus(); w.document.getSelection().selectAllChildren(e); w.document.execCommand('insertText', false, value)
  } else if ('value' in e && !/^(checkbox|radio|file|button|submit)$/.test(e.type)) {
    if (e.readOnly) return { no: 'It can’t be changed.' }
    e.focus(); e.value = value
  } else return { no: 'Nothing can be typed there. Click it instead.' }
  if (!e.isContentEditable) { fire(w.InputEvent, 'input', { inputType: 'insertText', data: value }); fire(w.Event, 'change') }
  if (enter && e.tagName !== 'TEXTAREA') {
    const k = { key: 'Enter', code: 'Enter', keyCode: 13, which: 13 }
    const goes = fire(w.KeyboardEvent, 'keydown', k) && fire(w.KeyboardEvent, 'keypress', k)
    fire(w.KeyboardEvent, 'keyup', k)
    if (goes && e.form) { const s = e.form.querySelector('[type=submit],button:not([type])'); if (s) s.click(); else e.form.requestSubmit() }
  }
  return { name: named(e) }
}
