import assert from 'node:assert/strict'
import { test } from 'node:test'
import * as keys from '../src/command.ts'

const key = (key, extra = {}, inArea = '') => ({ key, code: '', ctrlKey: false, altKey: false, shiftKey: false,
  metaKey: false, isComposing: false, getModifierState: () => false,
  target: { closest: s => s.split(',').includes(inArea) }, ...extra })
const cmd = { metaKey: true }, ctrl = { ctrlKey: true }, mac = 'MacIntel'
function dispatch(e, platform = mac) {
  keys.command(e, platform)
  return keys.appShortcut(e, platform)
}

test('Command stays native in embedded editors, browser input and terminal', () => {
  for (const area of ['.web', '.sh-b', '[contenteditable]', '.cm-editor', '.monaco-editor']) {
    for (const k of ['c', 'v', 'f', 'k', 'z', 'Enter']) {
      const e = key(k, cmd, area)
      keys.command(e, mac)
      assert.equal(e.ctrlKey, false, area + ' ' + k)
    }
  }
})

test('terminal controls keep interrupt, copy, paste, search and kill-line before custom bindings', () => {
  for (const k of ['c','v','k','f','w','z','Enter']) {
    assert.equal(dispatch(key(k, ctrl, '.sh-b'), 'Linux'), false, k)
  }
  assert.equal(dispatch(key('b', { ...ctrl, altKey:true }, '.sh-b'), 'Win32'), true)
  assert.equal(dispatch(key('F6', {}, '.sh-b'), mac), true)
  assert.equal(dispatch(key('c', { ...ctrl, shiftKey:true }, '.sh-b'), 'Linux'), false)
})

test('OS modifiers and shortcuts do not activate app actions. Mac Control remains distinct', () => {
  for (const platform of ['Win32','Linux x86_64']) assert.equal(dispatch(key('F6', cmd), platform), false)
  for (const k of ['q','h','m','Tab','`',' ']) {
    const e = key(k, cmd)
    keys.command(e, mac)
    assert.equal(e.ctrlKey, false, k)
    assert.equal(keys.appShortcut(e, mac), false, k)
  }
  assert.equal(dispatch(key('k', ctrl, 'textarea')), false)
  assert.equal(dispatch(key('k', { ...cmd, ...ctrl })), false)
  assert.equal(dispatch(key('k', cmd, 'textarea')), true)
  assert.equal(dispatch(key('Tab', ctrl)), true)
  assert.equal(dispatch(key('`', ctrl)), true)
  assert.equal(dispatch(key('Enter', cmd, 'textarea')), true)
  assert.equal(dispatch(key('M', { ...cmd, shiftKey:true })), true)
})

test('dead keys, composition and layout-produced symbols cannot become commands or remaps', () => {
  for (const e of [
    key('k', { ...cmd, isComposing:true }), key('Enter', { ...cmd, keyCode:229 }),
    key('Dead', { ...cmd, altKey:true, code:'KeyB' }), key('Process', cmd),
    key('b', { ...ctrl, altKey:true, getModifierState:s=>s==='AltGraph' }),
    key('ø', { altKey:true, code:'KeyO' }), key('&', {altKey:true,code:'Digit1'}),
  ]) {
    const before = [e.key,e.ctrlKey]
    assert.equal(dispatch(e), false, e.key)
    assert.deepEqual([e.key,e.ctrlKey],before)
  }
  assert.equal(dispatch(key('&',{altKey:true,code:'Digit1'}),'Win32'),true)
  assert.equal(dispatch(key('z',{ ...cmd, code:'KeyY' })),true)
  assert.equal(dispatch(key('ArrowLeft',{altKey:true},'textarea')),false)
  assert.equal(dispatch(key('ArrowLeft',{altKey:true})),true)
  assert.equal(dispatch(key('k',{ ...ctrl,defaultPrevented:true }),'Linux'),false)
})

test('native clipboard, undo and navigation cannot be captured by user remaps', () => {
  for (const k of ['c','x','v','a','z','y','Backspace','ArrowLeft','ArrowRight']) {
    assert.equal(keys.remappable(key(k, ctrl,'input'),'Win32'),false,k)
  }
  assert.equal(keys.remappable(key('k',ctrl,'textarea'),'Win32'),true)
  assert.equal(keys.remappable(key('m',{...ctrl,shiftKey:true},'textarea'),'Win32'),false)
  assert.equal(keys.remappable(key('s',{},'textarea'),'Win32'),false)
  assert.equal(keys.remappable(key('s',{}),'Win32'),true)
  assert.equal(keys.remappable(key('Enter',ctrl,'textarea'),'Win32'),true)
  assert.equal(keys.remappable(key('k',ctrl,'.web'),'Win32'),false)
  assert.equal(keys.remappable(key('k',ctrl,'[data-keys]'),'Win32'),false)
})

test('terminal Command handles clipboard and find while physical Mac Ctrl stays with the shell', () => {
  for (const [k,action] of [['c','copy'],['v','paste'],['f','find']]) {
    assert.equal(keys.terminalAction(key(k,cmd),false,mac),action)
    assert.equal(keys.terminalAction(key(k,ctrl),true,mac),'shell')
    assert.equal(keys.terminalAction(key(k,{...cmd,isComposing:true}),true,mac),'shell')
  }
  assert.equal(keys.terminalAction(key('c',ctrl),false,'Win32'),'shell')
  assert.equal(keys.terminalAction(key('c',ctrl),true,'Win32'),'copy')
  assert.equal(keys.terminalAction(key('v',{...ctrl,shiftKey:true}),true,'Linux'),'paste')
  assert.equal(keys.terminalAction(key('Tab',ctrl),true,'Linux'),'host')
})

test('stored chords and keyboard hints have distinct Ctrl and Command labels', () => {
  assert.equal(keys.shortcutLabel('Ctrl Enter',mac),'Cmd Enter')
  assert.equal(keys.shortcutLabel('Ctrl Shift M',mac),'Cmd Shift M')
  assert.equal(keys.shortcutLabel('Ctrl Tab',mac),'Ctrl Tab')
  assert.equal(keys.shortcutLabel('Ctrl `',mac),'Ctrl `')
  assert.equal(keys.shortcutLabel('Ctrl Shift M','Linux'),'Ctrl Shift M')
  assert.equal(keys.appShortcut(keys.remapped(key('k',ctrl)),mac),true)
})

test('capture pipeline preserves text, remaps non-Latin keys once and skips local search', async () => {
  const { readFileSync } = await import('node:fs')
  const { stripTypeScriptTypes } = await import('node:module')
  const source = file => readFileSync(new URL('../src/'+file,import.meta.url),'utf8')
  // Load just the original keyboard listeners. Supply a minimal event target instead of a document or desktop.
  const latin = source('latin.ts').replace(/^import .*$/gm,'')
  const theme = source('theme.ts').split("type Where = ")[1]
  const nav = source('nav.tsx').split('export function searchKeys()')[1].split('/// Small letters')[0]
  const body = stripTypeScriptTypes((latin+'\ntype Where = '+theme+'\nfunction searchKeys()'+nav+'\naddEventListener("keydown", translate); searchKeys()').replace(/^export /gm,''))
  function wire(platform,bindings={}){
    const hooks=[],queries=[],emitted=[]
    const args = { navigator:{platform}, view:()=>({at:'review'}), layerOpen:()=>false, sView:{sub:()=>()=>{}},
      addEventListener:(_,listener)=>hooks.push(listener),document:{querySelector:()=>null},settings:{keys:bindings},
      KeyboardEvent:class {constructor(type,options){Object.assign(this,options,{type})}},
      search:{open:false},openSearch:()=>queries.push(1),command:keys.command,remapped:keys.remapped,
      appShortcut:e=>keys.appShortcut(e,platform),remappable:e=>keys.remappable(e,platform) }
    new Function(...Object.keys(args),body)(...Object.values(args))
    const press = e=>{
      let stopped = false
      e.defaultPrevented=false;e.isTrusted=true
      e.preventDefault=()=>{e.defaultPrevented=true};e.stopPropagation=()=>{};e.stopImmediatePropagation=()=>{stopped=true}
      e.target.dispatchEvent=child=>{emitted.push(child);return true}
      for(const listener of hooks)if(!stopped)listener(e)
      return e
    }
    return {press,queries,emitted}
  }
  const m=wire(mac,{new:'Ctrl N',archive:'Ctrl Shift R'})
  const typed=m.press(key('т',{code:'KeyN'},'textarea'))
  assert.equal(typed.key,'т')
  assert.equal(m.press(key('т',{...cmd,code:'KeyN'})).key,'n')
  assert.equal(m.emitted.length,1)
  assert.equal(m.emitted[0].key,'n')
  assert.equal(keys.appShortcut(m.emitted[0],mac),true)
  for(const area of ['.web','.sh-b','[contenteditable]'])assert.equal(m.press(key('k',cmd,area)).defaultPrevented,false)
  assert.equal(m.press(key('k',{...cmd,keyCode:229},'input')).defaultPrevented,false)
  assert.equal(m.press(key('&',{altKey:true,code:'Digit1'})).key,'&')
  assert.equal(m.press(key('k',ctrl,'textarea')).defaultPrevented,false)
  assert.equal(m.queries.length,0)
  assert.equal(m.press(key('k',cmd,'textarea')).defaultPrevented,true)
  assert.equal(m.queries.length,1)
  assert.equal(m.press(key('A',{...cmd,shiftKey:true})).defaultPrevented,true,'old archive chord is freed')
  const w=wire('Win32',{search:'Ctrl Y'})
  assert.equal(w.press(key('y',ctrl,'textarea')).defaultPrevented,false)
  assert.equal(w.press(key('k',ctrl,'.sh-b')).defaultPrevented,false)
  assert.equal(w.press(key('&',{altKey:true,code:'Digit1'})).key,'1')
  assert.equal(w.press(key('b',{...ctrl,altKey:true,getModifierState:k=>k==='AltGraph'})).defaultPrevented,false)
  assert.deepEqual(w.queries,[])
  assert.deepEqual(w.emitted,[])
})
test('terminal copy and search on non-Latin layouts stay inside the terminal', () => {
  for (const platform of ['Win32', 'Linux', mac]) {
    const chord = platform === mac ? cmd : ctrl
    for (const [letter, code, action] of [['с', 'KeyC', 'copy'], ['а', 'KeyF', 'find'], ['м', 'KeyV', 'paste']]) {
      const e = key(letter, { ...chord, code }, '.sh-b')
      assert.equal(keys.terminalAction(e, true, platform), action)
      assert.equal(keys.appShortcut(e, platform), false)
      assert.equal(e.key, letter)
    }
  }
  assert.equal(keys.terminalAction(key('с', { ...ctrl, code: 'KeyC' }), false, 'Win32'), 'shell')
  assert.equal(keys.terminalAction(key('с', { ...ctrl, code: 'KeyC' }), true, mac), 'shell')
  assert.equal(keys.terminalAction(key('x', { ...ctrl, code: 'KeyC' }), true, 'Linux'), 'shell')
})

test('merge after undo works in the chat composer and stays out of unrelated text fields', () => {
  for (const platform of ['Win32', 'Linux', mac]) {
    const chord = { ...(platform === mac ? cmd : ctrl), shiftKey: true }
    const target = { closest: s => s.split(',').some(t => t === 'textarea' || t === '.chat .box > textarea') }
    assert.equal(dispatch(key('M', { ...chord, target }), platform), true, platform)
    assert.equal(dispatch(key('M', chord, 'textarea'), platform), false)
    assert.equal(dispatch(key('M', { ...chord, target, isComposing: true }), platform), false)
    // On Mac, Option+Arrow moves by a word. On Windows and Linux this is Back or Forward.
    for (const arrow of ['ArrowLeft', 'ArrowRight'])
      assert.equal(dispatch(key(arrow, { altKey: true, target }), platform), platform !== mac)
  }
})

test('a terminal chord cannot merge a project or take back an answer', async () => {
  const { readFileSync } = await import('node:fs')
  const { stripTypeScriptTypes } = await import('node:module')
  const code=readFileSync(new URL('../src/ask.tsx',import.meta.url),'utf8')
  const listener=code.slice(code.indexOf("addEventListener('keydown'"),code.indexOf('export const undoMerge'))
  let undo=0, capture
  new Function('addEventListener','canUndo','undoAnswer','appShortcut',stripTypeScriptTypes(listener))(
    (_,f)=>{capture=f},()=>true,()=>undo++,e=>keys.appShortcut(e,'Win32'))
  const extra={...ctrl,preventDefault(){},stopPropagation(){}}
  capture(key('z',extra,'.sh-b'))
  capture(key('z',extra,'.web'))
  capture(key('z',{...extra,isComposing:true}))
  assert.equal(undo,0)
  capture(key('z',extra))
  assert.equal(undo,1)
  assert.equal(dispatch(key('M',{...ctrl,shiftKey:true},'.sh-b'),'Win32'),false)
  assert.equal(dispatch(key('M',{...ctrl,shiftKey:true},'input'),'Win32'),false)
  assert.equal(dispatch(key('M',{...ctrl,shiftKey:true}),'Win32'),true)
})

test('search works after using the browser toolbar while the address field keeps its own keys', () => {
  for (const [platform, chord] of [[mac, cmd], ['Win32', ctrl], ['Linux', ctrl]]) {
    const target = { closest: s => s.split(',').some(t => t === '.web' || t === '.web-h button') }
    assert.equal(dispatch(key('k', { ...chord, target }), platform), true)
    assert.equal(dispatch(key('k', chord, '.web'), platform), false)
    assert.equal(dispatch(key('k', { ...chord, target, isComposing: true }), platform), false)
  }
})

test('page pointing keeps Escape and the separate window shortcut during note saves', () => {
  for (const [platform, chord] of [[mac, cmd], ['Win32', ctrl], ['Linux', ctrl]]) {
    const target = { closest: s => s.split(',').some(t => t === '.web' || t === '.web-p') }
    assert.equal(dispatch(key('Escape', { target }), platform), true)
    assert.equal(dispatch(key('N', { ...chord, shiftKey: true, target }), platform), true)
    assert.equal(dispatch(key('N', { ...chord, shiftKey: true }, '.web'), platform), false)
  }
})
