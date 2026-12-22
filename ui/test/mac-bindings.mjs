import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import { command, appShortcut, shortcutLabel } from '../src/command.ts'
import * as modifiers from '../src/command.ts'
import { startupLabel } from '../src/startup-label.ts'

const source = name => readFileSync(new URL('../src/' + name, import.meta.url), 'utf8')
const mac = 'MacIntel'
test('Command click selects more rows on Mac, where Control click belongs to the context menu', () => {
  for (const platform of [mac, 'Win32', 'Linux x86_64']) {
    assert.equal(modifiers.selectMore({metaKey:true},platform),platform===mac)
    assert.equal(modifiers.selectMore({ctrlKey:true},platform),platform!==mac)
    assert.equal(modifiers.selectMore({},platform),false)
  }
})
function press(key, code, options = {}) {
  const e = { key, code, shiftKey: false, altKey: false, ctrlKey: false, metaKey: true, ...options }
  command(e, mac)
  return e
}

test('answer shortcuts use Command and Option together, leaving Option characters alone', () => {
  for (let i = 1; i <= 9; i++) {
    const code = 'Digit'+i
    const e = press('¡',code,{ altKey: true })
    assert.ok(appShortcut(e,mac))
    assert.deepEqual([e.key,e.altKey,e.ctrlKey], [String(i),true,false])
    assert.equal(shortcutLabel('Alt '+i,mac), 'Cmd Option '+i)
    assert.equal(appShortcut(press('¡',code,{ metaKey: false, altKey: true }),mac), false)
  }
  assert.equal(shortcutLabel('Alt 1 to Alt 4',mac),'Cmd Option 1 to Cmd Option 4')
  assert.equal(shortcutLabel('Ctrl Alt B',mac),'Cmd Option B')
  assert.equal(shortcutLabel('Alt Enter',mac),'Option Enter')
  assert.equal(shortcutLabel('Ctrl Alt B','Win32'),'Ctrl Alt B')
})

test('mode uses a distinct Command chord, never Option typing or physical Control', () => {
  const e = press('D','KeyD',{shiftKey:true})
  assert.ok(appShortcut(e,mac))
  assert.deepEqual([e.key,e.ctrlKey,e.altKey,e.shiftKey], ['m',false,true,false])
  assert.equal(shortcutLabel('Alt M',mac), 'Cmd Shift D')
  assert.equal(appShortcut(press('µ','KeyM',{metaKey:false,altKey:true}),mac),false)
  assert.equal(appShortcut(press('D','KeyD',{shiftKey:true,isComposing:true}),mac),false)
})

test('startup wording makes no platform or tray promise for unsupported systems', () => {
  for (const platform of ['MacIntel', 'Linux x86_64', '']) assert.equal(startupLabel(platform), 'Start Savrion when you sign in')
  assert.equal(startupLabel('Win32'), 'Start Savrion with Windows')
  for (const name of ['startup.tsx','set-general.tsx','settings.tsx']) {
    assert.doesNotMatch(source(name),/Start Savrion with Windows/)
    assert.match(source(name),/startupLabel\(\)/)
  }
  assert.match(source('set-general.tsx'),/on === null \|\| on === undefined \? null/)
  assert.match(source('startup.tsx'),/await read\(\) !== false/)
})

test('the window routes Mac choices and permission changes once without eating native shortcuts', () => {
  const body = source('keys.tsx').split('function pressed(')[1].split('export function useKeys')[0]
  const actions = []
  const act = { answer: n => actions.push(n), mode: () => actions.push('mode') }
  const pressed = new Function('appShortcut','toComposer','act','layerOpen',
    stripTypeScriptTypes('function pressed(' + body) + '\nreturn pressed')(
      e => appShortcut(e,mac), () => false, act, () => false)
  for (const repeat of [false,true]) pressed(press('¡','Digit1',{ altKey:true, repeat }))
  for (const repeat of [false,true]) pressed(press('D','KeyD',{ shiftKey:true, repeat }))
  pressed(press('µ','KeyM',{ metaKey:false,altKey:true }))
  pressed(press('D','KeyD',{ shiftKey:true,isComposing:true }))
  pressed(press('D','KeyD',{ shiftKey:true,target:{closest: s => s === '.sh-b'} }))
  assert.deepEqual(actions, [0,'mode'])
})

test('only an available disabled startup service offers sign-in, and enabling it needs consent', async () => {
  const body = source('startup.tsx').split('export function OfferStartup')[0].replace(/^import .*$/gm,'').replace(/^export /gm,'')
  const make = new Function('Signal','withShell','keep','say',stripTypeScriptTypes(body) + '\nreturn {offerStartup,setStartup,asked:()=>asks}')
  for (const state of [null,undefined,true,false,'failed']) {
    const saved = new Map(), writes = [], errors = []
    const shell = { startup:async () => { if (state === 'failed') throw Error(); return state },
      setStartup: async on => { writes.push(on); throw Error() } }
    const service = make(class { fire() {} }, f=>f(shell), saved, message=>errors.push(message))
    await service.offerStartup({on:'hand'})
    assert.equal(service.asked(),false)
    await service.offerStartup({on:'time'})
    assert.equal(service.asked(),state===false)
    assert.equal(saved.has('startup-asked'),state===false)
    assert.deepEqual(writes,[])
    if (state === false) {
      assert.equal(await service.setStartup(true),false)
      assert.deepEqual(writes,[true])
      assert.equal(errors.length,1)
    }
  }
})

test('settings display the active platform keys but preserve each stored binding and detect conflicts', () => {
  const body = 'type Where = ' + source('theme.ts').split('type Where = ')[1]
  const load = new Function('settings','shortcutLabel',stripTypeScriptTypes(body.replace(/^export /gm,'')) +
    '\nreturn {pressedKeys,bindingOf,keyOf,bindings,holds}')
  const prefs = source('themeset.ts').split('export type Shortcut = ')[1]
  const table = new Function('shortcutLabel','keyOf','bindings','holds','settings',
    stripTypeScriptTypes('type Shortcut = '+prefs.replace(/^export /gm,''))+'\nreturn {refused,sameKeys,keyTable,shortcuts}')
  const settings = { keys: { new:'Ctrl J' } }
  for (const platform of [mac, 'Linux x86_64', 'Win32']) {
    const show = key => shortcutLabel(key,platform)
    const t = load(settings,show), p = table(shortcutLabel,t.bindingOf,t.bindings,t.holds,settings)
    const by = id => p.shortcuts.find(s=>s.id===id)
    for (const { id, t } of p.shortcuts) assert.ok(t?.length, id)
    assert.equal(by('next').t, 'Next task that needs you')
    assert.equal(t.bindingOf('new'),'Ctrl J')
    assert.equal(t.keyOf('new'),platform===mac?'Cmd J':'Ctrl J')
    assert.deepEqual(p.sameKeys(by('next')).map(s=>s.id),['new'])
    assert.equal(t.keyOf('mode'),platform===mac?'Cmd Shift D':'Alt M')
    assert.equal(t.keyOf('last'),'Ctrl Tab')
    assert.equal(t.keyOf('chats'),platform===mac?'Cmd 1 to Cmd 9':'Ctrl 1 to Ctrl 9')
    assert.equal(t.keyOf('reopen'),platform===mac?'Cmd Shift T':'Ctrl Shift T')
    assert.equal(t.keyOf('term'),'Ctrl `')
    assert.equal(p.refused(by('new'),'Ctrl C',platform),platform==='Win32'?'Windows uses Ctrl C':'Reserved shortcut ('+show('Ctrl C')+')')
    assert.equal(p.refused(by('new'),'Q',platform),platform===mac?'Add Cmd or Option to it':'Add Ctrl or Alt to it')
    assert.equal(t.pressedKeys(press('D','KeyD',{shiftKey:true})),'Alt M')
    assert.equal(t.pressedKeys(press('¡','Digit1',{altKey:true})),'Alt 1')
  }
})
