// Load the real bridge factory and link routing with fake desktop calls, no webview or server.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import { test } from 'node:test'

const source = name => readFileSync(new URL('../src/' + name, import.meta.url), 'utf8')
const bridge = source('link.ts').split('export const connect')[0].replace(/^import .*$/gm, '').replaceAll('import(', 'mockImport(')
const routing = source('browse.ts').replace(/^import .*$/gm, '')
const load = (code, args, result) => new Function(...Object.keys(args),
  stripTypeScriptTypes(code.replace(/^export /gm, '')) + '\nreturn ' + result)(...Object.values(args))

/// `tab`: what the window says about the browser tab. Null: its switch is off.
async function desktop(platform, reply = () => undefined, tab = null) {
  const calls = [], events = [], tabs = [], messages = [], asked = []
  const pictures = load(source('pics.ts'), {}, '{ address, home }')
  const api = {
    core: { convertFileSrc(path, protocol) {
      // Tauri encodes the whole argument, so only request the protocol root here.
      assert.equal(path, '')
      assert.ok(['pic', 'doc'].includes(protocol))
      return platform === 'Win32' ? `http://${protocol}.localhost/` : `${protocol}://localhost/`
    }, invoke: async (name, args) => {
      if (name === 'browser' && args.what.do === 'there') { asked.push(args); if (tab instanceof Error) throw tab; return tab }
      if (name === 'data_folder') return platform === 'Win32' ? 'C:\\Fixture' : '/fixture'
      calls.push([name, args])
      return reply(name)
    } },
    window: { getCurrentWindow: () => ({ listen: (name, f) => events.push([name, f]) }) },
    webview: { getCurrentWebview: () => ({}) },
  }
  const link = await load(bridge, {
    navigator: { platform }, ...pictures, say: text => messages.push(text), mockImport: name => api[name.split('/').at(-1)],
  }, 'tauri()')
  const routes = load(routing, {
    shell: () => link, view: () => ({ task:'t' }), openTab: tab => tabs.push(tab),
    Signal: class { fire() {} }, keep: { get: () => ({ t: { url: 'http://localhost:5173/' } }) },
  }, '{ hasSite, openHere, openLink, hearPages }')
  return { link, calls, events, tabs, messages, asked, ...routes }
}

for (const platform of ['Linux x86_64', 'MacIntel', 'Win32']) {
  test(platform + ' keeps private details out of link errors', async () => {
    const url = 'https://example.org/signin?code=private-test-value'
    const d = await desktop(platform, () => { throw new Error('Rejected ' + url) })
    d.link.openUrl(url)
    await new Promise(resolve => setImmediate(resolve))
    assert.deepEqual(d.messages, ['Couldn’t open this link'])
    assert.deepEqual(d.calls, [['plugin:opener|open_url', { url }]])
  })

  test(platform + ' keeps private details out of folder errors', async () => {
    const d = await desktop(platform, () => { throw { text: 'Cannot open /private/example', detail: 'bridge error' } })
    assert.equal(await d.link.pickFolder(), null)
    assert.deepEqual(d.messages, ['Couldn’t open the folder picker'])
    assert.deepEqual(d.calls, [['plugin:dialog|open', { options: { directory: true } }]])
  })

  test(platform + ' cancelling and choosing a folder stay silent', async () => {
    const folder = platform === 'Win32' ? 'C:\\Example' : '/tmp/example'
    const replies = [null, folder]
    const d = await desktop(platform, () => replies.shift())
    assert.equal(await d.link.pickFolder(), null)
    assert.equal(await d.link.pickFolder(), folder)
    d.link.openUrl('https://example.org/')
    await new Promise(resolve => setImmediate(resolve))
    assert.deepEqual(d.messages, [])
  })
}

for (const platform of ['MacIntel', 'Linux x86_64', 'Linux aarch64', '']) {
  test((platform || 'unknown platform') + ' uses the external browser even when a page was saved', async () => {
    const d = await desktop(platform)
    assert.equal(d.link.browser, undefined)
    assert.equal(d.link.onBrowser, undefined)
    d.hearPages()
    assert.equal(d.hasSite({ id:'t', programs:[{ address:'http://localhost:5173/' }] }), false)
    assert.equal(d.openHere({ path:'index.html' }), false)
    d.openLink('http://0.0.0.0:5173/')
    assert.deepEqual(d.calls, [['plugin:opener|open_url', { url:'http://localhost:5173/' }]])
    assert.deepEqual(d.tabs, [])
    assert.deepEqual(d.events, [])
  })
}

for (const platform of ['MacIntel', 'Linux x86_64']) {
  test(platform + ' has the tab once its switch is on, without what is missing there', async () => {
    const d = await desktop(platform, undefined, ['find', 'tools', 'point'])
    assert.deepEqual(d.asked, [{ task:'', project:'', what:{ do:'there' } }])
    assert.deepEqual(d.link.browserLacks, ['find', 'tools', 'point'])
    assert.equal(d.hasSite({ id:'t' }), true)
    d.openLink('http://localhost:5173/')
    assert.deepEqual(d.tabs, ['web'])
    d.openLink('https://example.org/')
    assert.deepEqual(d.calls, [['plugin:opener|open_url', { url:'https://example.org/' }]])
  })

  test(platform + ' has no tab when the window can\'t say it', async () => {
    const d = await desktop(platform, undefined, new Error('no such command'))
    assert.equal(d.link.browser, undefined)
  })
}

test('Windows keeps the embedded browser, native events and external links', async () => {
  const d = await desktop('Win32')
  assert.deepEqual(d.asked, [])
  assert.equal(d.link.browserLacks, undefined)
  d.hearPages()
  assert.deepEqual(d.events.map(([name]) => name), ['browser'])
  assert.equal(d.hasSite({ id:'t' }), true)
  d.openLink('http://localhost:5173/')
  assert.equal(d.openHere({ path:'index.html' }), true)
  assert.deepEqual(d.tabs, ['web', 'web'])
  await d.link.browser('t', 'p', { do: 'last' })
  d.openLink('https://example.org/')
  assert.deepEqual(d.calls, [
    ['browser', { task:'t', project:'p', what:{ do:'last' } }],
    ['plugin:opener|open_url', { url:'https://example.org/' }],
  ])
})

for (const [platform, root] of [['Linux x86_64', 'doc://localhost/'], ['MacIntel', 'doc://localhost/'], ['Win32', 'http://doc.localhost/']]) {
  test(platform + ' shows files beside the chat from their own address, and runs scripts of a page only on Windows', async () => {
    const { link } = await desktop(platform)
    assert.equal(link.see.frame, root + 'pdf/frame.html')
    assert.equal(link.see.play('t1', 'my film/a b#1.mp4'), root + 'play/t1/my%20film/a%20b%231.mp4')
    assert.equal(link.see.alone, platform === 'Win32')
  })
}
for (const [platform, root] of [['Linux x86_64', 'pic://localhost/'], ['MacIntel', 'pic://localhost/'], ['Win32', 'http://pic.localhost/']]) {
  test(platform + ' opens kept and task images through the local picture handler', async () => {
    const { link } = await desktop(platform)
    const data = platform === 'Win32' ? 'C:\\Fixture' : '/fixture'
    assert.equal(link.picture(data + '/files/F2/photo #1%.png'), root + 'files/F2/photo%20%231%25.png')
    assert.equal(link.picture(data + '/copies/T1/docs/café.webp'), root + 'copies/T1/docs/caf%C3%A9.webp')
    assert.equal(link.picture('docs/first #1.jpg', 'T1'), root + 'copies/T1/docs/first%20%231.jpg')
    for (const name of ['../other.png', '.git/x.png', 'http://elsewhere/x.png', '/tmp/x.png', 'page.svg.html'])
      assert.equal(link.picture(name, 'T1'), null)
    assert.equal(link.picture('art/logo.svg', 'T1'), root + 'copies/T1/art/logo.svg')
    assert.equal(link.picture('/foreign/files/F2/photo.png'), null)
  })
}

test('the desktop allows our own addresses for pictures, sound, film and frames only', () => {
  const config = JSON.parse(readFileSync(new URL('../../apps/desktop/tauri.conf.json', import.meta.url), 'utf8'))
  const policy = config.app.security.csp.split(';').map(d => d.trim().split(/\s+/))
  // A browser only reads the first of two rules with one name.
  assert.equal(new Set(policy.map(parts => parts[0])).size, policy.length)
  const pictures = ['pic://localhost', 'http://pic.localhost'], files = ['doc://localhost', 'http://doc.localhost'], scripts = 'http://run.localhost'
  const rule = name => policy.find(parts => parts[0] === name)
  for (const origin of pictures) assert.ok(rule('img-src').includes(origin), origin)
  assert.ok(!rule('img-src').some(p => ['*', 'pic:', 'http:', 'file:'].includes(p)))
  assert.deepEqual(rule('media-src').slice(1).sort(), [...pictures, ...files, 'blob:'].sort())
  // A page with scripts has an address of its own, so it can't reach the files at the other one.
  assert.deepEqual(rule('frame-src').slice(1).sort(), [...files, scripts].sort())
  for (const parts of policy) {
    if (!['img-src', 'media-src'].includes(parts[0])) assert.ok(!parts.some(p => pictures.includes(p)), parts[0])
    if (!['media-src', 'frame-src'].includes(parts[0])) assert.ok(!parts.some(p => files.includes(p)), parts[0])
    if (parts[0] !== 'frame-src') assert.ok(!parts.includes(scripts), parts[0])
  }
})

for (const platform of ['Linux x86_64', 'MacIntel']) {
  test(platform + ' distinguishes data roots by case and literal separators', async () => {
    const { link } = await desktop(platform)
    for (const outside of ['/Fixture/files/K1/a.png', '/fixture/FILES/K1/a.png', '/fixture/Copies/K1/a.png',
      '/fixture\\files\\K1\\a.png', '/fixture/copies/K1/a\\b.png', '/fixture2/files/K1/a.png']) {
      assert.equal(link.picture(outside), null, outside)
    }
    assert.equal(link.picture('/fixture/files/K1/A.PNG'), 'pic://localhost/files/K1/A.PNG')
  })
}

function attachment(root, folder) {
  const paths = load(source('pics.ts'), {}, '{ inCopy, home, learn }')
  if (root) paths.home(root)
  const whole = source('filetab.tsx').split('const wholeOf = ')[1].split('\n')[0]
  const world = { tasks: new Map([['T1', { folder }]]) }
  const wholeOf = load('const wholeOf = ' + whole, { world, ...paths }, 'wholeOf')
  return { ...paths, add: path => wholeOf('T1', path) }
}

test('Add to message keeps native separators in managed copies and project folders', () => {
  const unix = attachment('/tmp/Savrion/', null)
  assert.equal(unix.add('shots/É #1.png'), '/tmp/Savrion/copies/T1/shots/É #1.png')
  assert.equal(attachment(null, '/work/client/').add('docs/a.txt'), '/work/client/docs/a.txt')
  assert.equal(attachment(null, '/').add('docs/a.txt'), '/docs/a.txt')
  assert.equal(attachment(null, null).add('docs/a.txt'), null)
  unix.learn('/tmp/Savrion/files/K1/image.png')
  assert.equal(unix.add('docs/a.txt'), '/tmp/Savrion/copies/T1/docs/a.txt')
})

test('Windows task paths and case-folded previews keep working on drives and network shares', () => {
  const { address, inCopy, home, learn } = load(source('pics.ts'), {}, '{ address, inCopy, home, learn }')
  home('C:\\Folder')
  assert.equal(address('c:/folder/files/F2/A.png'), 'http://pic.localhost/files/F2/A.png')
  assert.equal(inCopy('T1', 'docs/a.txt'), 'C:\\Folder\\copies\\T1\\docs\\a.txt')
  learn('\\\\server\\team\\files\\K1\\x.png')
  assert.equal(inCopy('T1', 'a.png'), '\\\\server\\team\\copies\\T1\\a.png')
  assert.equal(address('\\\\SERVER\\TEAM\\files\\K1\\x.png'), 'http://pic.localhost/files/K1/x.png')
  assert.equal(attachment(null, 'C:\\').add('docs/a.txt'), 'C:\\docs\\a.txt')
})

test('A managed copy path cannot escape its task folder', () => {
  const { add, inCopy } = attachment('/fixture', null)
  for (const path of ['../other.png', '/tmp/other.png', 'a/../outside.png', '.git/config', 'a//file'])
    assert.equal(add(path), null, path)
  assert.equal(inCopy('../T1', 'image.png'), null)
})

test('literal backslashes in a Unix data root stay distinct from separators', () => {
  const { address, home, learn } = load(source('pics.ts'), {}, '{ address, home, learn }')
  home('/tmp/new\\place')
  assert.equal(address('/tmp/new/place/files/K1/x.png'), null)
  assert.equal(address('/tmp/new\\place/files/K1/x.png'), 'http://pic.localhost/files/K1/x.png')
  learn('/elsewhere\\files\\K1\\x.png')
  assert.equal(address('/elsewhere/files/K1/x.png'), null)
})
