// A later agent check cannot give a private draft to a different provider.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  // The outgoing form stays on screen briefly during the send animation.
  const ready = () => until(p, '!!document.querySelector(".start:not(.leaving) .box textarea") && !document.querySelector(".start.leaving")', 'new task')
  const model = async (name) => {
    await p.run(() => document.querySelector('[aria-label^="Model:"]').click())
    await until(p, `[...document.querySelectorAll('.model[role=option] b')].some(b => b.innerText === ${JSON.stringify(name)})`, name)
    await p.run((name) => [...document.querySelectorAll('.model[role=option] b')].find(b => b.innerText === name).click(), name)
    await until(p, `document.querySelector('[aria-label^="Model:"]').innerText.includes(${JSON.stringify(name)})`, 'chosen model')
    await p.key('Escape')
  }
  const frames = () => p.run(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true)))))
  const send = async () => {
    await p.run(() => document.querySelector('.box textarea').focus())
    await p.key('Enter')
    await frames()
  }
  const overview = () => p.run(() => [...document.querySelectorAll('button.nav')].find(b => b.innerText.startsWith('Overview')).click())
  const resume = async (text) => {
    await until(p, () => document.querySelector('.ov-one')?.innerText.includes('Continue your draft') ||
      document.querySelector('.ov-one .box textarea'), 'first-day Overview')
    assert.equal(await p.run(() => !!document.querySelector('.ov-one .box textarea')), false, 'Overview must not take over a private draft')
    await p.run(() => [...document.querySelectorAll('.ov-one button')].find(b => b.innerText.includes('Continue your draft')).click())
    await ready()
    assert.equal(await p.run(() => document.querySelector('.start .box textarea').value), text, 'same draft after Overview')
  }
  await p.size(1440, 900)
  const failures = []
  async function check(name, run) {
    try {
      await run()
      assert.deepEqual(p.errors, [])
      console.log('ok  ', name)
    } catch (e) {
      failures.push(name + ': ' + e.message)
      console.error('NOT ', name, e.message)
    }
  }
  const observe = () => p.run(() => {
    window.starts = []
    window.heard = r => { if (r.cmd === 'task.start') window.starts.push(r.args) }
  })
  const writeDraft = async text => {
    await p.run(() => document.querySelector('.box textarea').focus())
    await p.type(text)
    await until(p, `JSON.parse(localStorage.getItem('draft:new')) === ${JSON.stringify(text)}`, 'saved draft')
  }
  // `looking`: the engine still looks for the ones that aren't in its list.
  const refresh = (action, looking = false) => p.run((action, looking) => {
    const copy = window.structuredClone
    window.structuredClone = (value, options) => {
      const result = copy(value, options)
      if (result.t !== 'snapshot') return result
      window.structuredClone = copy
      const { agents, projects } = result.snapshot
      const claude = agents.find(a => a.kind === 'claude')
      if (action === 'remove Claude') agents.splice(agents.indexOf(claude), 1)
      else if (action === 'assign Work') claude.accounts.find(a => a.id === 'acc-work').projects = [projects.find(p => p.name === 'tidepool').id]
      else if (action === 'remove Work') claude.accounts = []
      else if (action === 'remove Sonnet') {
        claude.models = claude.models.filter(m => m.id !== 'sonnet-5.5')
        if (!claude.models.some(m => m.id === 'opus-5.5' && m.default)) throw Error('expected replacement model')
      } else throw Error('unknown refresh')
      window.refreshed = (window.refreshed ?? 0) + 1
      return { t: 'changes', changes: [{ is: 'looking', on: looking }, { is: 'agents', agents }] }
    }
    window.restart()
  }, action, looking)
  await check('a draft started with the default agent keeps it', async () => {
    await p.open('?empty&still')
    await ready()
    await until(p, () => document.querySelector('[aria-label^="Model:"]').innerText.includes('Opus 5.5'), 'default Claude')
    const text = 'Private draft with the default model'
    await writeDraft(text)
    await observe()
    await refresh('remove Claude')
    await until(p, () => /Claude (Code )?is unavailable/.test(document.body.innerText) ||
      document.querySelector('[aria-label^="Model:"]')?.innerText.includes('GPT-6.2 Sol'), 'default agent removed')
    await send()
    assert.deepEqual(await p.run(() => window.starts.map(r => r.agent)), [], 'draft silently changed agent')
    assert.equal(await p.run(() => document.querySelector('.box textarea').value), text)
    await model('GPT-6.2 Sol')
    await send()
    await until(p, () => window.starts.length, 'explicitly chosen agent')
    assert.deepEqual(await p.run(() => window.starts.map(r => [r.agent, r.text])), [['codex', text]])
  })
  // With ?full, because at the very first start the message waits in a chat of its own (firstrun.mjs).
  for (const query of ['?empty&still', '?full&still&copies']) await check('a draft for an agent that is only slow is kept, and it isn’t called removed ' + query, async () => {
    const box = () => p.run(() => ({ all: document.body.innerText, model: document.querySelector('[aria-label^="Model:"]').innerText, text: document.querySelector('.start .box textarea').value }))
    await p.open(query)
    await ready()
    await until(p, () => document.querySelector('[aria-label^="Model:"]').innerText.includes('Opus 5.5'), 'default Claude')
    const text = 'Private draft for a slow agent'
    await writeDraft(text)
    await observe()
    await refresh('remove Claude', true)
    await until(p, () => window.refreshed === 1, 'Claude left out of the list')
    await frames()
    if (query.includes('empty')) await until(p, () => /Looking for agents/.test(document.querySelector('.fr')?.ariaLabel), 'said that it looks')
    let now = await box()
    assert.doesNotMatch(now.all, /is unavailable|was removed/, 'slow is not removed')
    assert.doesNotMatch(now.model, /GPT/, 'no other agent takes its place')
    assert.equal(now.text, text)
    if (query.includes('full')) {
      await send()
      await until(p, () => document.body.innerText.includes('Savrion still looks for Claude'), 'said that it looks')
      assert.deepEqual(await p.run(() => window.starts), [], 'sent to nobody')
      assert.equal((await box()).text, text)
    }
    await refresh('remove Claude')
    await until(p, () => /Claude (Code )?is unavailable/.test(document.body.innerText), 'removed after all')
    now = await box()
    assert.equal(now.text, text)
    assert.doesNotMatch(now.model, /GPT/)
    assert.deepEqual(await p.run(() => window.starts), [])
  })
  await check('a draft for the project account cannot go to the personal account', async () => {
    await p.open('?full&still&copies&accounts')
    await ready()
    await until(p, () => document.querySelector('[aria-label="Folder: tidepool"]'), 'project with account')
    await refresh('assign Work')
    await p.run(() => document.querySelector('[aria-label^="Model:"]').click())
    await until(p, () => document.querySelector('[data-account=acc-work]')?.getAttribute('aria-checked') === 'true', 'Work assigned by project')
    await p.key('Escape')
    const text = 'For the project account only'
    await writeDraft(text)
    await observe()
    await refresh('remove Work')
    await until(p, () => !document.querySelector('.side-b').innerText.includes('Claude, Work'), 'Work removed')
    await send()
    assert.deepEqual(await p.run(() => window.starts.map(r => r.account)), [], 'draft silently changed account')
    assert.equal(await p.run(() => document.querySelector('.box textarea').value), text)
    await until(p, () => /account is unavailable/i.test(document.body.innerText), 'missing project account explained')
    await model('Opus 5.5')
    await send()
    await until(p, () => window.starts.length, 'explicitly chosen account')
    assert.deepEqual(await p.run(() => window.starts.map(r => [r.agent, r.account, r.text])), [['claude', '', text]])
  })
  for (const source of ['explicit pick', 'reopened draft', 'Overview']) await check(source + ' loses its model', async () => {
    await p.open('?empty&still')
    await ready()
    if (source === 'Overview') {
      await overview()
      await until(p, () => document.querySelector('.ov-one .box textarea'), 'Overview with no draft')
    }
    await model('Sonnet 5.5')
    const text = 'For Sonnet only'
    await writeDraft(text)
    if (source === 'reopened draft') {
      await p.open('?empty&still&keep', true)
      await ready()
      await until(p, () => document.querySelector('[aria-label^="Model:"]').innerText.includes('Sonnet 5.5'), 'restored Sonnet')
    }
    await observe()
    await refresh('remove Sonnet')
    await until(p, () => /model is unavailable|Continue your draft/i.test(document.body.innerText) ||
      document.querySelector('[aria-label^="Model:"]')?.innerText.includes('Opus 5.5'), 'model refresh')
    if (source === 'Overview') await resume(text)
    await send()
    assert.deepEqual(await p.run(() => window.starts.map(r => r.model)), [], 'unrequested model received the draft')
    assert.equal(await p.run(() => document.querySelector('.box textarea').value), text)
    await until(p, () => /model is unavailable/i.test(document.body.innerText), 'missing model explained')
    await model('Opus 5.5')
    await send()
    await until(p, () => window.starts.length, 'explicitly chosen replacement')
    assert.deepEqual(await p.run(() => window.starts.map(r => [r.agent, r.model, r.text])), [['claude', 'opus-5.5', text]])
  })
  const folder = async name => {
    await p.run(() => document.querySelector('[data-folder]').click())
    await until(p, () => document.querySelector('.menu.projects'), 'folder options')
    await p.run(name => [...document.querySelectorAll('.menu.projects .mi')].find(b => b.innerText.startsWith(name)).click(), name)
    await until(p, `document.querySelector('[data-folder]').getAttribute('aria-label') === ${JSON.stringify('Folder: ' + name)}`, 'folder selection')
  }
  for (const target of ['docs-site', 'No folder', 'missing project']) await check('restore draft for ' + target, async () => {
    await p.open('?full&still&copies')
    await ready()
    await until(p, () => document.querySelector('[aria-label="Folder: tidepool"]'), 'previous project')
    await p.run(() => {
      const copy = window.structuredClone
      window.structuredClone = (value, options) => {
        const result = copy(value, options)
        if (result.t === 'snapshot') {
          window.structuredClone = copy
          window.docsId = result.snapshot.projects.find(p => p.name === 'docs-site')?.id
        }
        return result
      }
      window.restart()
    })
    await until(p, () => window.docsId, 'demo project ID')
    const docs = await p.run(() => window.docsId)
    const missing = target === 'missing project', text = 'A private draft for ' + target
    await folder(missing ? 'docs-site' : target)
    await writeDraft(text)
    for (let reload = 0; reload < (missing ? 2 : 1); reload++) {
      await p.open(missing ? '?empty&still&keep' : '?full&still&keep', true)
      await ready()
      await observe()
      assert.equal(await p.run(() => document.querySelector('.start .box textarea').value), text)
      if (missing) {
        await send()
        assert.deepEqual(await p.run(() => window.starts.map(r => r.project)), [], 'a missing project must not become a loose chat')
        await until(p, () => /project is unavailable/i.test(document.body.innerText), 'missing folder explained')
        assert.equal(await p.run(() => document.querySelector('.box textarea').value), text)
      } else {
        assert.equal(await p.run(() => document.querySelector('[data-folder]').innerText), target)
      }
    }
    if (missing) await folder('No folder')
    await send()
    await until(p, () => window.starts.length, 'send using the restored or explicitly changed folder')
    assert.deepEqual(await p.run(() => window.starts.map(r => [r.project, r.text])), [[target === 'docs-site' ? docs : '', text]])
  })
  if (failures.length) assert.fail(failures.join('\n'))

  await p.open('?empty&still&accounts')
  await ready()
  await p.run(() => document.querySelector('[aria-label^="Model:"]').click())
  await until(p, () => document.querySelector('[data-account=acc-work]'), 'Work account')
  await p.run(() => document.querySelector('[data-account=acc-work]').click())
  await until(p, () => document.querySelector('[data-account=acc-work]').getAttribute('aria-checked') === 'true', 'Work selected')
  await p.key('Escape')
  await until(p, () => !document.querySelector('.models'), 'model menu closed')
  await model('Sonnet 5.5')
  await p.run(() => {
    window.starts = []
    window.heard = r => { if (r.cmd === 'task.start') window.starts.push(r.args) }
    document.querySelector('.box textarea').focus()
  })
  await p.type('Only for Work')
  await overview()
  await resume('Only for Work')
  assert.deepEqual(await p.run(() => window.starts), [], 'opening Overview must not submit')
  await send()
  await until(p, () => window.starts.length, 'send after resuming from Overview')
  assert.deepEqual(await p.run(() => window.starts.map(({ agent, account, model, text }) => [agent, account, model, text])),
    [['claude', 'acc-work', 'sonnet-5.5', 'Only for Work']], 'Overview must keep the chosen account and model')
  assert.deepEqual(p.errors, [])
  console.log('ok   first-day Overview keeps the selected agent, account and model')

  for (const source of ['explicit pick', 'project agent', 'reopened draft', 'fresh task', 'Overview']) for (const absent of [false, true]) {
    const scenario = source + (absent ? ' removed' : ' no longer answering')
    if (source === 'project agent') {
      await p.open('?full&still&copies')
      await ready()
      await p.run(() => {
        const id = JSON.parse(localStorage.getItem('project'))
        if (!id) throw Error('missing demo project')
        localStorage.setItem('project-starts', JSON.stringify({ [id]: { agent: 'codex' } }))
      })
      await p.open('?full&still&copies&keep', true)
      await ready()
      await until(p, () => document.querySelector('[aria-label^="Model:"]').innerText.includes('GPT-6.2 Sol'), 'Codex from project settings')
    } else {
      await p.open('?empty&still')
      await ready()
      if (source === 'Overview') {
        await overview()
        await until(p, () => document.querySelector('.ov-one .box textarea'), 'Overview with no draft')
      }
      await model('GPT-6.2 Sol')
    }
    const draft = 'A private draft for Codex'
    await p.run(() => document.querySelector('.box textarea').focus())
    await p.type(draft)
    if (source === 'reopened draft' || source === 'fresh task') {
      await until(p, `JSON.parse(localStorage.getItem('draft:new')) === ${JSON.stringify(draft)}`, 'saved draft')
      await p.open('?empty&still&keep', true)
      await ready()
      assert.equal(await p.run(() => document.querySelector('.box textarea').value), draft)
      await until(p, () => document.querySelector('[aria-label^="Model:"]').innerText.includes('GPT-6.2 Sol'), 'reopened Codex selection')
    }
    if (source === 'fresh task') {
      await p.run(() => {
        window.restored = []
        window.heard = r => { if (r.cmd === 'task.start') window.restored.push(r.args) }
      })
      await send()
      await until(p, () => document.querySelector('.chat > .dock .box:not(.waits) textarea') && !localStorage.getItem('draft:new'), 'confirmed restored draft')
      assert.deepEqual(await p.run(() => window.restored.map(({agent,text}) => [agent,text])), [['codex',draft]])
      await p.key('n', { ctrl: true })
      await ready()
      assert.equal(await p.run(() => document.querySelector('.start .box textarea').value), '')
    }
    await p.run((absent) => {
      window.starts = []
      window.heard = r => { if (r.cmd === 'task.start') window.starts.push(r.args) }
      const copy = window.structuredClone
      window.structuredClone = (value, options) => {
        const result = copy(value, options)
        if (result.t !== 'snapshot') return result
        window.structuredClone = copy
        const agents = result.snapshot.agents
        const codex = agents.find(a => a.kind === 'codex')
        if (!codex || !agents.some(a => a.kind === 'claude' && a.version && a.signed_in)) throw Error('expected two agents')
        if (absent) agents.splice(agents.indexOf(codex), 1)
        else Object.assign(codex, { version: null, models: [], signed_in: null })
        window.refreshed = true
        return { t: 'changes', changes: [{ is: 'agents', agents }] }
      }
      window.restart()
    }, absent)
    // Wait for either outcome of the refresh, including the old bug that silently selected Claude.
    await until(p, () => window.refreshed && (/Codex (is unavailable|doesn’t answer)|Continue your draft/.test(document.body.innerText) ||
      document.querySelector('[aria-label^="Model:"]')?.innerText.includes('Opus 5.5')), 'new list of agents')
    if (source === 'Overview') await resume(draft)
    if (source === 'fresh task') {
      assert.match(await p.run(() => document.querySelector('[aria-label^="Model:"]').innerText), /Opus 5\.5/)
      await p.run(() => document.querySelector('.box textarea').focus())
      await p.type('Fresh request')
      await send()
      await until(p, 'window.starts.length > 0', 'fresh task after restored draft')
      assert.deepEqual(await p.run(() => window.starts.map(({agent,text}) => [agent,text])), [['claude','Fresh request']])
      assert.deepEqual(p.errors, [])
      console.log('ok  ', scenario)
      continue
    }
    await send()
    // At the first start the message waits in a chat of its own, for the agent it was meant for. Otherwise, and when that agent
    // is gone from the list, it stays in the box.
    const waits = !absent && source !== 'project agent'
    if (waits) {
      await until(p, () => /Your message goes once Codex answers/.test(document.querySelector('.dock .fr-a')?.innerText), scenario + ' explained')
      assert.equal(await p.run(() => document.querySelector('.chat .r-me .bubble').innerText), draft, scenario)
      await p.run(() => [...document.querySelectorAll('.fr-e button')].find(b => b.innerText.includes('Edit message')).click())
      await until(p, () => document.activeElement?.matches('.fr-ed textarea'), scenario + ' can be changed')
      assert.equal(await p.run(() => document.activeElement.value), draft, scenario + ' in the editor')
      await p.key('Escape')
      await until(p, () => document.querySelector('.fr-e'), 'editor closed')
      // Claude is ready all this time, and still doesn't get it by itself.
      await frames()
      assert.deepEqual(await p.run(() => window.starts.map(r => r.agent)), [], scenario + ' sent the draft')
      // Another agent only when you say so.
      await p.run(() => document.querySelector('.dock .fr-o').click())
      await until(p, () => [...document.querySelectorAll('.fr-d button')].some(b => b.innerText === 'Send with Claude'), 'the agents that can have it')
      assert.deepEqual(await p.run(() => window.starts.map(r => r.agent)), [], scenario + ' waits for the choice')
      await p.run(() => [...document.querySelectorAll('.fr-d button')].find(b => b.innerText === 'Send with Claude').click())
    } else {
      await until(p, '/Codex (is unavailable|doesn’t answer)/.test(document.body.innerText)', scenario + ' explained')
      assert.deepEqual(await p.run(() => window.starts.map(r => r.agent)), [], scenario + ' sent the draft')
      assert.equal(await p.run(() => document.querySelector('.box textarea').value), draft, scenario)
      await model('Opus 5.5')
      await send()
    }
    await until(p, 'window.starts.length > 0', 'explicit replacement')
    assert.deepEqual(await p.run(() => window.starts.map(({agent,text}) => [agent,text])), [['claude',draft]])
    assert.deepEqual(p.errors, [])
    console.log('ok  ', scenario)
  }
})
