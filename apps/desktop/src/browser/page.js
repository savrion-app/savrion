(agent, EVENT) => {
  // Our side of a page in WebKit, in a world of its own: the page can't see or change any of this. It waits for a question of the
  // window and answers it. Nothing is run from the outside: only what stands below, with other words. WebKit counts a script that
  // an app runs as a click of the user. An answer to a question that was already asked it doesn't, so that's how this works.
  const door = webkit.messageHandlers.savrion, tell = (m) => door.postMessage(JSON.stringify(m)), heard = []
  // What `console.js` hears in the world of the page. It's the page's word, and the page can make it up.
  addEventListener(EVENT, (e) => { if (heard.length < 5000 && typeof e.detail === 'string') heard.push(e.detail) })
  const does = {
    agent,
    spot: () => [scrollX, scrollY],
    to: (left, top) => scrollTo({ left, top, behavior: 'instant' }),
    by: (left, top) => scrollBy({ left, top, behavior: 'instant' }),
    errors: () => heard.flatMap((s) => { try { return [JSON.parse(s)] } catch { return [] } }),
  }
  let turn = 0
  const work = async () => {
    for (const mine = ++turn; mine === turn;) {
      let ask, said = null
      // The window doesn't answer a page that is left.
      try { ask = JSON.parse(await tell({ is: 'waits' })) } catch { return }
      try { said = await does[ask.what](...ask.with) } catch { /* the window hears null */ }
      try { await tell({ is: 'said', id: ask.id, said: said ?? null }) } catch { return }
    }
  }
  void work()
  // Back in history the same page can go on as it was.
  addEventListener('pageshow', (e) => { if (e.persisted) void work() })
}
