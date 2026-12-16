async (sel) => {
  // Asks the tools that a website is made with for the file of an element. Runs in the page, so its answer is only data.
  const e = document.querySelector(sel); if (!e) return null
  const got = (file, line) => (file ? { file: String(file), line: +line || null } : null)
  const un = (u) => { try { return decodeURIComponent(new URL(u).pathname) } catch { return u } }
  // Which line of the original a place in the made file comes from, by its source map.
  const back = async (url, line, col) => {
    const text = await (await fetch(url)).text(), at = [...text.matchAll(/sourceMappingURL=(\S+)/g)].at(-1)?.[1]; if (!at) return null
    const map = await (await fetch(new URL(at, url))).json(), abc = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/'
    let l = 0, best = null
    const rows = map.mappings.split(';')
    for (let i = 0; i < Math.min(rows.length, line); i++) {
      let c = 0
      for (const s of rows[i].split(',')) {
        const n = []; let v = 0, sh = 0
        for (const k of s) { const d = abc.indexOf(k); v |= (d & 31) << sh; if (d & 32) sh += 5; else { n.push(v & 1 ? -(v >> 1) : v >> 1); v = sh = 0 } }
        if (!n.length) continue
        c += n[0]; if (n.length > 3) l += n[2]
        if (i === line - 1 && c <= col) best = l + 1
      }
    }
    return best
  }
  for (let x = e; x; x = x.parentElement) {
    const d = x.dataset ?? {}, i = d.inspectorRelativePath ?? d.sourceFile
    if (d.astroSourceFile) return got(d.astroSourceFile, d.astroSourceLoc?.split(':')[0])
    if (i) return got(i, d.inspectorLine ?? d.sourceLine)
    const s = x.__svelte_meta?.loc; if (s) return got(s.file, s.line + 1)
    const k = Object.keys(x).find((k) => k.startsWith('__reactFiber$'))
    for (let f = k && x[k], n = 0; f && n < 12; f = f.return, n++) {
      if (f._debugSource) return got(f._debugSource.fileName, f._debugSource.lineNumber)
      // Newer React only keeps where it was called, in the made file.
      const row = String(f._debugStack?.stack ?? '').split('\n').find((r) => /https?:/.test(r) && !/node_modules|\/@|jsx-dev-runtime|\.vite\//.test(r)), m = row && /(https?:\/\/[^\s)]+?):(\d+):(\d+)/.exec(row)
      if (m) return got(un(m[1]), await back(m[1], +m[2], +m[3]).catch(() => null))
    }
    const v = x.__vueParentComponent?.type?.__file; if (v) return got(v)
  }
  return null
}
