// Pull requests, issues, and from a task to GitHub: with the real mouse and the real keys of Edge. Nothing goes to GitHub: the
// recording answers, and `window.said` has what the window asked the engine.
// Run one part with: node test/pulls.mjs merge
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], str = JSON.stringify
await withEdge(async (p) => {
  const sees = (t) => until(p, `document.body.innerText.includes(${str(t)})`, t), there = (s) => until(p, `document.querySelector(${str(s)})`, s), not = (s) => until(p, `!document.querySelector(${str(s)})`, 'no ' + s)
  const text = (s, i = 0) => p.run(`[...document.querySelectorAll(${str(s)})].at(${i})?.innerText.replace(/\\s+/g, ' ').trim() ?? null`), n = (s) => p.run(`document.querySelectorAll(${str(s)}).length`)
  const click = async (s, i = 0) => {
    const [x, y] = await p.run(`(() => { const e = [...document.querySelectorAll(${str(s)})].at(${i}); if (!e) throw new Error('Not there: ' + ${str(s)}); e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
    const send = (type, more) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1, ...more })
    await send('mouseMoved', { button: 'none' }); await send('mousePressed'); await send('mouseReleased'); await wait(80)
  }
  /// The button with these words.
  const press = async (t, s = 'main, .dialog') => { const q = `[...document.querySelectorAll(${str(s)})].flatMap((e) => [...e.querySelectorAll('button')]).findIndex((b) => b.innerText.trim().startsWith(${str(t)}))`; await until(p, `${q} >= 0`, `the button ${t}`); await p.run(`(() => { const l = [...document.querySelectorAll(${str(s)})].flatMap((e) => [...e.querySelectorAll('button')]); document.querySelectorAll('[data-press]').forEach((e) => e.removeAttribute('data-press')); l[${q}].setAttribute('data-press', '') })()`); await click('[data-press]') }
  const asked = (cmd) => p.run(`(window.said ??= []).filter((r) => r.cmd === ${str(cmd)})`), posts = async () => (await Promise.all(['github.post', 'github.merge', 'task.pull', 'task.push'].map(asked))).flat()
  /// `hub`: in the overview, where the sidebar has no tasks.
  const open = async (q = '?full&still', hub = true) => { await p.size(1440, 900); await p.open(q); await there('.side'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'the screens'); await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) }); if (hub) { await click('.side > .nav', 2); await there('.views') } else await there('.nav.task') }
  const part = async (name, f) => { if (only && only !== name) return; const t = Date.now(); await f(); assert.deepEqual(p.errors, [], name); console.log(`${name}: good, ${Math.round((Date.now() - t) / 100) / 10} s`) }
  const row = (t) => p.run(`(() => { const l = [...document.querySelectorAll('.ov-line')], i = l.findIndex((b) => b.innerText.includes(${str(t)})); return i })()`)

  await part('list', async () => {
    await open(); await click('.views button', 1); await there('.ov-need.open')
    assert.match(await text('.ov-need.open'), /Add CSV export.*Refund mail fails/); assert.match(await text('.views button[aria-current]'), /Pull requests 4/)
    assert.ok((await p.run(`document.querySelector('.ov-need.open .ov-n').innerText`)).includes('#412'))
    await p.key('j'); assert.ok(!(await text('.ov-need.open')).includes('CSV')); await p.key('k'); assert.match(await text('.ov-need.open'), /CSV/)
    // Search in the title bar.
    await p.key('/'); await p.type('swap a'); await until(p, `document.querySelectorAll('.ov-run').length === 1`, 'one found'); await p.key('Escape'); await until(p, `document.querySelectorAll('.ov-run').length > 2`, 'all again')
    await click('.ov-fold'); await sees('Merged by mira')
    // The same filter holds for the three views.
    await click('.side .nav[aria-pressed]', 1); await there('.ov-chip'); const chip = await text('.ov-chip'); await click('.views button', 2); assert.equal(await text('.ov-chip'), chip); await click('.views button', 0); assert.equal(await text('.ov-chip'), chip)
    assert.deepEqual(await posts(), [])
  })

  await part('change', async () => {
    await open(); await click('.views button', 1); await there('.ov-need.open .ov-n'); await click('.ov-need.open .ov-n'); await there('.gh-p .sect')
    const menu = async (label) => { await click('[aria-label="More for this pull request"]'); await press(label, '.menu'); await there('.dialog') }
    const opened = () => p.run(() => window.opened ?? [])
    const url = 'https://github.com/tide/tidepool/pull/412'
    await menu('Draft changes')
    assert.match(await text('.dialog'), /tide\/tidepool #412.*sam/)
    assert.equal(await p.run(() => document.querySelector('.dialog input').value), 'Add CSV export to attendance')
    await p.key('a', { ctrl: true }); await p.type('Export the register')
    await click('.dialog textarea'); await p.key('a', { ctrl: true }); await p.type('Export a group as CSV.')
    await p.key('Escape'); await not('.dialog'); assert.deepEqual(await opened(), [])
    await menu('Draft changes')
    assert.equal(await p.run(() => document.querySelector('.dialog input').value), 'Export the register')
    assert.equal(await p.run(() => document.querySelector('.dialog textarea').value), 'Export a group as CSV.')
    await p.run(() => { navigator.clipboard.writeText = async () => { throw Error('unavailable') } })
    await press('Copy title', '.dialog'); await sees('Couldn’t copy')
    assert.equal(await p.run(() => document.querySelector('.dialog input').value), 'Export the register')
    // The pretend opener records URLs by pushing them into this array. Refuse the launch.
    await p.run(() => { window.opened = Object.freeze([]) })
    await press('Open on GitHub', '.dialog'); await there('.dialog [role=alert]')
    assert.match(await text('.dialog [role=alert]'), /Couldn’t open your browser/)
    assert.equal(await p.run(() => document.querySelector('.dialog textarea').value), 'Export a group as CSV.')
    await p.run(() => { navigator.clipboard.writeText = async value => { window.copied = value } })
    await press('Copy link', '.dialog')
    assert.equal(await p.run(() => window.copied), url)
    assert.deepEqual(await opened(), []); assert.deepEqual(await posts(), [])
    await p.run(() => { window.opened = [] })
    await press('Open on GitHub', '.dialog'); await until(p, 'window.opened?.length === 1', 'one handoff')
    assert.deepEqual(await opened(), [url]); await p.key('Escape'); await not('.dialog')
    await menu('Close on GitHub')
    assert.equal(await p.run(() => document.activeElement.innerText.trim()), 'Cancel')
    await p.key('Enter'); await not('.dialog'); assert.deepEqual(await opened(), [url])
    await menu('Close on GitHub')
    await p.run(() => { Object.freeze(window.opened) })
    await press('Open on GitHub', '.dialog'); await there('.dialog [role=alert]')
    assert.match(await text('.dialog [role=alert]'), /Couldn’t open your browser/)
    assert.deepEqual(await opened(), [url]); assert.deepEqual(await posts(), [])
    await p.run(() => { window.opened = [...window.opened] })
    await press('Open on GitHub', '.dialog')
    await not('.dialog'); assert.deepEqual(await opened(), [url, url])
    assert.deepEqual(await posts(), [])
    await open('?full&still&ghreview'); await click('.views button', 1); await there('.ov-need.open .ov-n'); await click('.ov-need.open .ov-n'); await there('.gh-p .sect')
    await menu('Draft changes')
    const switchLogin = me => p.run(me => {
      dispatchEvent(new CustomEvent('demo-review', { detail: { repo: 'tide/tidepool', me } }))
      return new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true))))
    }, me)
    await switchLogin('kim')
    await not('.dialog')
    await switchLogin('sam')
    assert.equal(await p.run(() => !!document.querySelector('.dialog')), false, 'returning to the previous account must not reopen an old dialog')
    assert.deepEqual(await opened(), []); assert.deepEqual(await posts(), [])
    await open('?full&still&ghpush'); await click('.views button', 1); await there('.ov-need.open .ov-n'); await click('.ov-need.open .ov-n'); await there('.gh-p .sect')
    await menu('Draft changes'); await p.key('a', { ctrl: true }); await p.type('Preserve this draft')
    await press('Open on GitHub', '.dialog'); await sees('The pull request or account changed')
    assert.doesNotMatch(await text('.dialog'), /Copy link/)
    assert.equal(await p.run(() => document.querySelector('.dialog input').value), 'Preserve this draft')
    assert.deepEqual(await opened(), []); assert.deepEqual(await posts(), [])
  })

  // Opening a different row glides and clips its title. A real mouse needs
  // the settled button for this pull, even when the previous row was open.
  const open418 = async () => {
    const target = '.ov-need.open[data-row$=" 418"] button.ov-n'
    await until(p, () => {
      const row = document.querySelector('.ov-need.open[data-row$=" 418"]')
      const button = row?.querySelector('button.ov-n')
      if (!button || !button.innerText.includes('Give back')) return false
      if (row.getAnimations().some(a => ['glide', 'clip'].includes(a.id) && (a.pending || a.playState === 'running'))) return false
      button.scrollIntoView({ block: 'nearest' })
      const r = button.getBoundingClientRect()
      return button.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2))
    }, 'pull #418 title has finished moving and can be clicked')
    const before = (await asked('github.pull')).length
    await click(target)
    try {
      await until(p, `window.said.filter(r => r.cmd === 'github.pull').length > ${before}`, 'click requested a fresh pull page')
      assert.equal((await asked('github.pull'))[before].args.number, 418)
      await there('.gh-p .sect')
    } catch (e) {
      console.error('Pull #418 after mouse click', await p.run(() => ({
        row: document.querySelector('.ov-need.open')?.dataset.row,
        pulls: window.said.filter(r => r.cmd === 'github.pull').map(r => r.args.number),
        loading: !!document.querySelector('.gh-load'), problem: document.querySelector('.gh-none h2')?.innerText,
      })), p.errors)
      throw e
    }
  }

  await part('review-destination', async () => {
    await open('?full&still&ghreview')
    await click('.views button', 1)
    await click('.ov-line', await row('Give back'))
    await p.run(() => {
      window.heard = r => {
        window.said.push(r)
        if (r.cmd === 'github.pull' && r.args.number === 418 && !window.oldReview) {
          window.oldReview = 'pull:' + r.args.project + ':418'
          localStorage.setItem(oldReview, JSON.stringify({ text: 'Before destinations', lines: [] }))
        }
      }
    })
    await open418()
    const change = async (repo, me) => {
      await p.run(([repo, me]) => {
        dispatchEvent(new CustomEvent('demo-review', { detail: { repo, me } }))
        return new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true))))
      }, [repo, me])
      await there('.gh-p .sect')
    }
    const review = async who => {
      await p.run('document.activeElement.blur()')
      await p.key('s')
      await there('.dialog textarea')
      assert.ok((await text('.dialog')).includes(who))
      return p.run(() => document.querySelector('.dialog textarea').value)
    }
    const later = async () => { await p.key('Escape'); await not('.dialog') }
    const original = 'tide/tidepool #418 as sam'
    assert.equal(await review(original), '', 'no automatic import of text with an unknown destination')
    await p.type('Sam only')
    await later()
    await click('.sect .num', 5)
    await there('.comment textarea')
    await p.type('Sam on this line')
    await p.key('Enter')
    await sees('not posted yet')
    await press('Answer', '.gh-talk')
    await p.run(() => {
      const save = Storage.prototype.setItem
      Storage.prototype.setItem = function (key, value) {
        if (key.startsWith('answer:')) throw new DOMException('Full', 'QuotaExceededError')
        return save.call(this, key, value)
      }
    })
    await p.type('Sam in this thread')
    for (const [repo, me] of [['tide/renamed', 'sam'], ['tide/tidepool', 'kim']]) {
      await change(repo, me)
      assert.equal(await n('.gh-ans textarea'), 0, 'reply stays in the original thread')
      assert.equal(await review(repo + ' #418 as ' + me), '')
      assert.doesNotMatch(await text('.dialog'), /Sam on this line/)
      await p.type('A different review')
      await change('tide/tidepool', 'sam')
      await not('.dialog')
      assert.equal(await p.run(() => document.querySelector('.gh-ans textarea')?.value), 'Sam in this thread')
      assert.equal(await review(original), 'Sam only')
      assert.match(await text('.dialog'), /Sam on this line/)
      await later()
    }
    assert.equal(await p.run(() => JSON.parse(localStorage.getItem(oldReview)).text), 'Before destinations')
    await click('[data-older-review] summary')
    await there('[data-older-review] textarea[readonly]')
    assert.match(await p.run(() => document.querySelector('[data-older-review] textarea').value), /Before destinations/)
    assert.deepEqual(await posts(), [])
    assert.deepEqual(await p.run(() => window.opened ?? []), [])
    await p.run(() => localStorage.removeItem(oldReview))
  })

  for (const scenario of ['quota-answer', 'quota-review', 'return-answer', 'retype-answer']) await part('pending-' + scenario, async () => {
    const review = scenario === 'quota-review', quota = scenario.startsWith('quota-')
    await open('?full&still&ghreview&speed=1')
    await click('.views button', 1)
    await click('.ov-line', await row('Give back'))
    await open418()
    const edit = async who => {
      if (review) { await p.run(() => document.activeElement.blur()); await p.key('s') }
      else await press('Answer', '.gh-talk')
      await sees('tide/tidepool #418 as ' + who)
      const field = review ? '.dialog textarea' : '.gh-ans textarea'
      await there(field)
      return p.run(s => { const el = document.querySelector(s); el.focus(); return el.value }, field)
    }
    assert.equal(await edit('sam'), '')
    await p.run(([prefix, quota]) => {
      const write = Storage.prototype.setItem
      Storage.prototype.setItem = function(k, v) {
        if (k.startsWith(prefix)) {
          window.samKey = k
          if (quota) throw new DOMException('Full', 'QuotaExceededError')
        }
        return write.call(this, k, v)
      }
      const heard = window.heard
      window.heard = r => {
        heard(r)
        if (r.cmd !== 'github.post') return
        // Freeze just the pretend provider's 300 ms post, leaving account changes operational.
        const timer = window.setTimeout
        window.setTimeout = (f, delay, ...args) => {
          if (delay !== 300) return timer(f, delay, ...args)
          window.setTimeout = timer
          window.releasePost = () => f(...args)
          return 0
        }
      }
      window.switchTo = me => dispatchEvent(new CustomEvent('demo-review', { detail: { repo: 'tide/tidepool', me } }))
      window.restoreDisk = () => { Storage.prototype.setItem = write }
    }, [review ? 'pull:v2:' : 'answer:v2:', quota])
    await p.type('Sam submitted this')
    await until(p, () => window.samKey, 'destination-specific draft key')
    if (quota) {
      await sees('Keep this window open')
      assert.equal(await p.run(() => localStorage.getItem(samKey)), null)
    }
    await p.key('Enter', { ctrl: true })
    await until(p, () => window.releasePost, 'pretend post paused')
    await p.run(() => { restoreDisk(); switchTo('kim') })
    await not('.dialog, .gh-ans textarea')
    await there('.gh-p .sect')
    assert.equal(await edit('kim'), '')
    await p.type('Kim still editing')
    if (quota) {
      // Another writer can now save to Sam's old slot, before the first post completes.
      await p.run(review => {
        const value = JSON.stringify(review ? { text: 'Sam newer draft', lines: [] } : 'Sam newer draft')
        localStorage.setItem(samKey, value)
        dispatchEvent(new StorageEvent('storage', { storageArea: localStorage, key: samKey, newValue: value }))
      }, review)
    } else {
      await p.run(() => switchTo('sam'))
      await until(p, () => document.querySelector('.gh-ans')?.innerText.includes('as sam'), 'original thread remounted')
    }
    if (scenario === 'retype-answer') {
      // A new draft can end up with exactly the same text as the old one.
      await p.run(() => document.querySelector('.gh-ans textarea').select())
      await p.type('Fresh words')
      await until(p, () => JSON.parse(localStorage[samKey]) === 'Fresh words', 'new draft saved')
      await p.run(() => document.querySelector('.gh-ans textarea').select())
      await p.type('Sam submitted this')
      await until(p, () => JSON.parse(localStorage[samKey]) === 'Sam submitted this', 'same text saved again')
    }
    await p.run(() => releasePost())
    await sees(review ? 'You asked for changes on GitHub' : 'Your answer is on GitHub')
    assert.equal((await posts()).length, 1)
    if (quota) {
      assert.equal(await p.run(() => document.querySelector('.dialog textarea, .gh-ans textarea').value), 'Kim still editing')
      assert.deepEqual(await p.run(() => JSON.parse(localStorage.getItem(samKey))), review ? { text: 'Sam newer draft', lines: [] } : 'Sam newer draft')
    } else if (scenario === 'retype-answer') {
      assert.equal(await p.run(() => document.querySelector('.gh-ans textarea')?.value), 'Sam submitted this')
      assert.equal(await p.run(() => JSON.parse(localStorage.getItem(samKey))), 'Sam submitted this')
    } else {
      assert.notEqual(await p.run(() => document.querySelector('.gh-ans textarea')?.value), 'Sam submitted this', 'posted text cannot remain ready to resend')
    }
  })

  await part('review', async () => {
    await open(); await click('.views button', 1); await click('.ov-line', await row('Give back')); await open418()
    assert.equal(await n('main img'), 0, 'no picture of a stranger'); assert.equal(await n('main script'), 0); await sees('<script>')
    assert.match(await text('.review-l'), /High risk.*sends money back/)
    // A comment on a line stays here until you answer.
    await click('.sect .num', 5); await there('.comment textarea'); await p.type('Why not here?'); await p.key('Enter'); await sees('not posted yet'); assert.deepEqual(await posts(), [])
    await p.run(`document.activeElement.blur()`); await p.key('s'); await there('.dialog'); assert.match(await text('.dialog'), /Goes to tide\/tidepool #418 as sam/); assert.match(await text('.dialog'), /Why not here\?/)
    await p.key('Escape'); await not('.dialog'); assert.deepEqual(await posts(), [])
    await p.key('s'); await there('.dialog textarea'); await p.type('Almost there')
    // A fast second click posts it once.
    await p.run(`(() => { const b = [...document.querySelectorAll('.dialog .b')].at(-1); b.click(); b.click() })()`); await not('.dialog'); const [one, ...more] = await posts()
    assert.equal(more.length, 0); assert.deepEqual([one.args.post.kind, one.args.post.text, one.args.post.lines.length, one.args.repo], ['changes_asked', 'Almost there', 1, 'tide/tidepool'])
    // An answer to a comment.
    await press('Answer', '.gh-talk'); await p.type('Clear now'); await p.key('Enter', { ctrl: true }); await sees('Your answer is on GitHub'); assert.deepEqual((await posts()).at(-1).args.post.text, 'Clear now')
  })

  // Someone pushes after you read it. The page has the new commit by itself, and no button is for that before you looked.
  await part('pushed', async () => {
    const at = async () => { await click('.views button', 1); const i = await row('Give back'); if (i >= 0) await click('.ov-line', i); await open418() }
    await open('?full&still&ghpush'); await at(); assert.ok(!(await text('.gh-p')).includes('new commits')); await click('.side > .nav', 2); await at(); await sees('There are new commits since you looked')
    await press('Approve', '.bar'); await sees('Look at them first'); await wait(200); assert.equal(await n('.dialog'), 0); await p.run(`document.activeElement.blur()`); await p.key('s'); await wait(200); assert.equal(await n('.dialog'), 0); assert.deepEqual(await posts(), [])
    await press('I’ve seen them', '.gh-p'); await press('Approve', '.bar'); await there('.dialog'); await p.run(`[...document.querySelectorAll('.dialog .b')].at(-1).click()`); await not('.dialog'); const [one] = await posts(); assert.deepEqual([one.args.post.kind, one.args.post.head], ['approved', 'f'.repeat(40)])
  })

  await part('merge', async () => {
    await open(); await click('.views button', 1); await click('.ov-line', await row('Faster first')); await until(p, `document.querySelector('.ov-need.open')?.innerText.includes('Faster first')`, 'its row open'); await wait(300); await click('.ov-need.open .ov-n'); await there('.gh-mb')
    // The file that matters comes first.
    await press('Merge into main', '.bar'); assert.deepEqual(await posts(), []); await sees('Read the files that matter first')
    await p.run(`document.activeElement.blur()`); await p.key('e'); await sees('The file that matters is read'); await press('Merge into main', '.bar'); await sees('Merges into main in'); assert.equal((await asked('github.merge')).length, 1)
    await p.key('z'); await sees('Not merged'); await there('.gh-mb'); assert.equal((await asked('github.merge.undo')).length, 1)
    await click('.gh-mb .b', -1); await there('.gh-mb .menu'); await click('.gh-mb .mi', 1); await press('Merge into main', '.bar'); assert.equal((await asked('github.merge'))[1].args.way, 'merge')
    await until(p, `document.querySelector('.review > .bar').innerText.includes('Merged by you')`, 'the merge', 15_000)
    // While CI runs, the click counts for later.
    await click('.side > .nav', 2); await click('.views button', 1); await p.run(`[...document.querySelectorAll('.ov-run .ov-n')].find((b) => b.innerText.includes('Move the calendar')).click()`); await press('Merge when CI passes', '.bar'); await sees('isn’t done yet'); assert.equal((await asked('github.merge')).at(-1).args.when_passed, true)
    await press('Don’t merge', '.bar'); await there('.gh-mb')
  })

  await part('failed', async () => {
    await open(); await click('.views button', 1); await click('.ov-need.open .ov-n'); await there('.gh-err pre'); assert.match(await text('.gh-err'), /refund-mail\.test\.ts:15.*line 2,871 of 2,914.*AssertionError/)
    await press('Open full log'); await there('.gh-log .dl'); assert.match(await text('.gh-log'), /AssertionError/); await p.key('Escape'); await not('.gh-log')
    await p.key('f'); await there('.gh-s .box textarea'); await there('.gh-q-h:not([disabled])'); await click('.gh-q-h'); await there('.gh-q pre'); assert.match(await text('.gh-q pre'), /expected 4800/); assert.match(await text('.gh-s'), /Nothing is pushed before you do it/)
    await p.run(`document.querySelector('.gh-s .box textarea').focus()`); await p.key('Enter'); await there('[data-chat]'); const [t] = await asked('github.task'); assert.ok(t.args.pull && t.args.number === 412 && t.args.quote && !t.args.text.includes('AssertionError'), 'the words of GitHub are not yours')
    assert.deepEqual(await posts(), [])
  })

  const addPoint = async (count, value) => {
    await click('.is-add')
    await until(p, `document.querySelectorAll('.is-p textarea').length === ${count} && document.activeElement === document.querySelectorAll('.is-p textarea')[${count - 1}]`, 'focus on the added point')
    await p.type(value)
    assert.equal(await p.run(() => document.activeElement.value), value)
  }
  // demo-review changes only the pretend provider. It keeps issue numbers unchanged.
  const issueAs = async (me, repo = 'tide/tidepool') => {
    await p.run(([repo, me]) => {
      dispatchEvent(new CustomEvent('demo-review', { detail: { repo, me } }))
      return new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true))))
    }, [repo, me])
  }
  const issueValues = () => p.run(() => [...document.querySelectorAll('.is-p textarea')].map(e => e.value))
  const issueReady = async () => {
    await there('.is-c .gh-q-h:not([disabled]):not([aria-disabled=true])')
    assert.match(await text('.is-n'), /#389/)
  }
  await part('issue-account', async () => {
    await open('?full&still&ghreview'); await click('.views button', 2); await issueReady()
    const original = await issueValues()
    assert.equal(original.length, 2)
    await addPoint(3, 'Only Sam asked for this')
    await issueAs('kim'); await issueReady()
    assert.deepEqual(await issueValues(), original)
    await addPoint(3, 'Only Kim asked for this')
    const before = (await asked('github.quote')).length
    await issueAs(null)
    await there('.is-x [role="alert"]')
    assert.match(await text('.is-x [role="alert"]'), /GitHub account/)
    assert.equal(await n('.is-c, .is-p textarea, .gh-q pre'), 0)
    assert.equal((await asked('github.quote')).length, before)
    assert.deepEqual(await asked('github.task'), [])
    // A changed repository with the old issue URL is unverified too.
    await issueAs('sam', 'tide/other')
    await there('.is-x [role="alert"]')
    assert.equal(await n('.is-c'), 0)
    assert.equal((await asked('github.quote')).length, before)
    await issueAs('kim'); await issueReady()
    assert.deepEqual(await issueValues(), [...original, 'Only Kim asked for this'])
    await issueAs('sam'); await issueReady()
    assert.deepEqual(await issueValues(), [...original, 'Only Sam asked for this'])
    await click('.is-g .pri'); await there('[data-chat]')
    const tasks = await asked('github.task')
    assert.equal(tasks.length, 1)
    assert.match(tasks[0].args.text, /Only Sam asked for this/)
    assert.doesNotMatch(tasks[0].args.text, /Only Kim|euro sign/)
    assert.deepEqual(await posts(), [])
  })

  await part('issue-late-quote', async () => {
    await open('?full&still&ghreview&speed=1'); await click('.views button', 2); await issueReady()
    const [first, second] = await issueValues()
    await p.run(() => {
      const heard = window.heard
      window.heard = r => {
        heard(r)
        if (r.cmd !== 'github.quote' || r.args.part.picked?.length !== 1) return
        window.heard = heard
        const timer = window.setTimeout
        window.setTimeout = (f, delay, ...args) => {
          if (delay !== 40) return timer(f, delay, ...args)
          window.setTimeout = timer
          window.finishQuote = () => f(...args)
          return 0
        }
      }
    })
    await click('.is-p > div button', 0)
    await until(p, () => !!window.finishQuote, 'old quote held back')
    assert.deepEqual(await issueValues(), [second])
    assert.equal(await n('.gh-q-h:not([disabled])'), 0)
    await issueAs('kim'); await issueReady()
    assert.deepEqual(await issueValues(), [first, second])
    await click('.gh-q-h'); await there('.gh-q pre')
    const preview = await text('.gh-q pre')
    assert.ok(preview.includes('Picked by the user as what has to be true: - ' + first + ' - ' + second))
    await p.run(() => {
      window.finishQuote()
      return new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true))))
    })
    assert.equal(await text('.gh-q pre'), preview)
    await issueAs('sam'); await issueReady()
    assert.deepEqual(await issueValues(), [second])
    assert.deepEqual(await asked('github.task'), [])
    assert.deepEqual(await posts(), [])
  })

  await part('issue-edit-consent', async () => {
    await open(); await click('.views button', 2); await issueReady()
    await click('.is-p textarea')
    await p.key('a', { ctrl: true }); await p.type('Check this edited point')
    await there('.is-c input[type=checkbox]')
    await issueReady()
    await p.key('Enter', { ctrl: true })
    assert.deepEqual(await asked('github.task'), [])
    await click('.is-c input[type=checkbox]')
    await addPoint(3, 'One more requirement')
    assert.equal(await p.run(() => document.querySelector('.is-c input[type=checkbox]').checked), false)
    await click('.is-c input[type=checkbox]')
    assert.equal(await p.run(() => document.querySelector('.is-g .pri').matches(':disabled, [aria-disabled=true]')), false)
    await click('.is-g .pri'); await there('[data-chat]')
    const tasks = await asked('github.task')
    assert.equal(tasks.length, 1)
    assert.match(tasks[0].args.text, /Check this edited point/)
    assert.match(tasks[0].args.text, /One more requirement/)
    assert.doesNotMatch(tasks[0].args.text, /a part shows only that part|euro sign/)
    assert.deepEqual(await posts(), [])
  })

  await part('issue-return', async () => {
    await open(); await click('.views button', 2); await sees('Three parents called')
    await addPoint(3, 'First custom requirement')
    await click('.views button', 1); await not('.is-c')
    await click('.views button', 2); await sees('Three parents called')
    assert.equal(await p.run(() => document.querySelectorAll('.is-p textarea')[2]?.value), 'First custom requirement')
    await addPoint(4, 'Second custom requirement')
    assert.deepEqual(await p.run(() => [...document.querySelectorAll('.is-p textarea')].slice(2).map(e => e.value)), ['First custom requirement', 'Second custom requirement'])
  })

  await part('issues', async () => {
    await open(); await click('.views button', 2); await there('.is-c'); await sees('Three parents called'); assert.equal(await n('.is-p textarea'), 2)
    await addPoint(3, 'The mail says which lesson'); await p.run(`document.querySelector('.is-x').scrollTop = 0`); await wait(700); await click('.is-g .pri'); await there('[data-chat]')
    const [t] = await asked('github.task'); assert.ok(!t.args.pull && t.args.number === 389); assert.match(t.args.text, /the 2 points I picked/); assert.ok(t.args.text.includes('The mail says which lesson') && !t.args.text.includes('euro sign')); assert.deepEqual(await posts(), [])
    await click('.side > .nav', 2); await click('.views button', 2); await p.key('j'); await wait(200); await click('.gh-find input'); await p.type('https://github.com/tide/tidepool/issues/397'); await until(p, `document.querySelectorAll('.is-l').length === 1`, 'a link finds it'); await p.key('Escape')
    // A new issue goes nowhere before its button.
    await press('New issue', '.title'); await there('.gh-w'); await p.type('The menu is slow'); await p.key('Escape'); await not('.gh-w'); assert.deepEqual(await posts(), [])
    await press('New issue', '.title'); assert.equal(await p.run(`document.querySelector('.gh-w input').value`), 'The menu is slow'); await press('Post it on GitHub'); await not('.gh-w'); assert.equal((await posts())[0].args.post.title, 'The menu is slow'); await sees('The menu is slow')
  })

  const fix = async (q) => { await open(q, false); await p.run(`[...document.querySelectorAll('.nav.task')].find((x) => x.title.startsWith('Fix double')).click()`); await there('.review .bar'); await press('Pull request', '.bar'); await there('.gh-steps'); await until(p, `document.querySelectorAll('.gh-text > div').length > 2`, 'the text'); /* The button that sends rests at first, see second-press.mjs. */ await wait(650) }
  await part('send', async () => {
    await fix('?full&still&ghform'); await sees('.env.local'); await sees('your first message'); await click('.gh-file.check', 1); await sees('Left out')
    await press('See what is posted'); assert.match(await text('.gh-posted'), /What changed.*charged twice.*On a phone/); await press('Change it')
    await click('.gh-grow.big'); await p.key('a', { ctrl: true }); await p.type('Charge once'); await press('Add', '.gh-ppl'); await click('.gh-ppl .mi')
    // It's all there when you come back.
    await press('Back to the chat'); await there('[data-chat]'); await p.run(`[...document.querySelectorAll('.b')].find((b) => /^Read the changes/.test(b.innerText))?.click()`); await there('.review .bar'); await press('Pull request', '.bar'); await there('.gh-steps'); await until(p, `document.querySelector('.gh-grow.big')?.value === 'Charge once'`, 'the title'); assert.deepEqual(await posts(), []); await wait(650)
    await p.run(`(() => { const b = [...document.querySelectorAll('.gh-send > .bar .b')].at(-1); b.click(); b.click() })()`); await there('.gh-p'); const [one, ...more] = await posts()
    assert.equal(more.length, 0); assert.deepEqual([one.args.title, one.args.reviewers, one.args.leave.length, one.args.into, one.args.repo], ['Charge once', ['mira'], 1, 'main', 'tide/tidepool']); assert.ok(one.args.text.includes('## Checked'))
    assert.match(await text('.title h1'), /Charge once/)
  })
  await part('theirs', async () => {
    await fix('?full&still&ghtheirs'); await p.run(`document.activeElement.blur()`); await p.key('Enter', { ctrl: true }); await there('.gh-theirs'); await sees('Mira pushed to this branch before you'); assert.equal((await posts()).length, 1)
    await press('Use the branch'); assert.match(await p.run(`document.querySelector('.gh-row input').value`), /-2$/)
    // A second press right after the first counts as the same one.
    await wait(500); await p.key('Enter', { ctrl: true }); await there('.gh-p')
  })

  await part('number', async () => {
    await open(undefined, false); await p.run(() => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Upgrade')).click()); await there('textarea'); await click('textarea')
    await p.type('Does this solve #38'); await until(p, `document.querySelectorAll('.pmt-i').length > 1`, 'the numbers'); assert.match(await text('.pmt-i.on'), /^#38/)
    await p.type('9'); await until(p, `document.querySelectorAll('.pmt-i').length === 1`, 'one number'); assert.match(await text('.pmt-i'), /A refund shows the amount twice/)
    await p.key('Enter'); await not('.pmt'); assert.equal(await p.run(`document.querySelector('textarea').value`), 'Does this solve #389 ')
    assert.deepEqual((await asked('github.quote'))[0].args.part, { is: 'issue', number: 389, picked: [] }); assert.deepEqual(await posts(), [])
    // A heading and a number that isn't there are just text.
    await p.type('and # one'); await not('.pmt'); await p.type(' #99999'); await wait(200); assert.equal(await n('.pmt'), 0)
  })

  await part('connect', async () => {
    await open('?full&still&ghout'); await click('.views button', 1); await press('Connect GitHub'); await there('.gh-c'); assert.ok(await p.run(`document.querySelector('.gh-c').closest('.scrim').parentElement === document.body`), 'a page that slides in doesn’t move the window'); await press('Open GitHub'); await sees('3F7A-91CD'); await p.key('Escape'); await not('.gh-c'); assert.equal((await asked('github.signin.stop')).length, 1)
    await open('?full&still&ghmissing'); await click('.views button', 1); await press('Connect GitHub'); await sees('Get GitHub’s own program'); await p.key('Escape')
    await open('?full&still&ghoffline'); await click('.views button', 1); await there('.gh-strip'); await sees('GitHub can’t be reached'); await there('.ov-need'); await press('Try now'); await open('?full&still&ghwait'); await click('.views button', 2); await sees('GitHub asks for a break')
    await open('?full&still&ghnone'); await click('.views button', 1); await sees('None of your projects is on GitHub')
  })
})
