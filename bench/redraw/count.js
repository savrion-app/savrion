// Runs in the page before anything else. Hears every drawing of React and counts which parts were drawn, and how long each took itself.
(() => {
  const c = window.counted = { commits: 0, parts: {}, ms: 0 }
  const nameOf = (f) => { const t = f.type; return f.tag === 5 ? '<elements>' : typeof t === 'function' ? t.displayName || t.name || 'no name' : t && typeof t === 'object' && [11, 14, 15].includes(f.tag) ? t.displayName || t.type?.name || t.render?.name || 'no name' : null }
  // When the list of children is another one, React looked at each of them. When it's the same one, it left all of it alone.
  const visit = (f, was) => {
    let inner = 0
    if (f.child !== was?.child) for (let k = f.child; k; k = k.sibling) { inner += k.actualDuration ?? 0; visit(k, k.alternate) }
    const name = nameOf(f)
    if (!name || (f.tag === 5 ? was && was.memoizedProps === f.memoizedProps : !(f.flags & 1))) return
    const p = c.parts[name] ??= { n: 0, ms: 0 }; p.n++; p.ms += Math.max(0, (f.actualDuration ?? 0) - inner)
  }
  window.__REACT_DEVTOOLS_GLOBAL_HOOK__ = { renderers: new Map(), supportsFiber: true, inject: () => 1, onScheduleFiberRoot() {}, onCommitFiberUnmount() {}, onPostCommitFiberRoot() {}, checkDCE() {},
    onCommitFiberRoot(_, root) { c.commits++; c.ms += root.current.actualDuration ?? 0; visit(root.current, root.current.alternate) } }
})()
