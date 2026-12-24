// Wrapping native Mac entry points is checked here. The guard's Rust tests exercise cancellation.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const source = name => readFileSync(new URL('../../apps/desktop/src/' + name + '.rs', import.meta.url), 'utf8')
test('Command-Q in the application menu follows the same safe quit path as the tray', () => {
  const main = source('main')
  assert.match(main, /#\[cfg\(target_os = "macos"\)\]\s+let builder = mac_menu::install\(builder\)/)
  const menu = source('mac_menu')
  assert.match(menu, /Menu::default\(app\)/)
  assert.match(menu, /"Quit Savrion",\s+true,\s+Some\("Cmd\+Q"\)/)
  assert.match(menu, /if event.id\(\).as_ref\(\) == QUIT[\s\S]*shell::act\(app, "quit\|"\)/)
  assert.doesNotMatch(menu, /\.exit\(|PredefinedMenuItem::quit/)
  const shell = source('shell')
  assert.match(shell, /"quit" => quit\(app\)/)
  assert.match(shell, /fn quit\([\s\S]*if !QUITTING.begin\(\)[\s\S]*Call::EngineStop/)
  const decision = shell.slice(shell.indexOf('.show(move |yes|'), shell.indexOf('reply =>', shell.indexOf('.show(move |yes|')))
  assert.match(decision, /if yes \{[\s\S]*?end\(&done\);[\s\S]*?\} else \{[\s\S]*?QUITTING.cancel\(\)/)
  assert.match(shell, /pub fn end\([^}]*tidy\(app\);[^}]*app.exit\(0\);\s+\}/)
  assert.match(shell, /fn tidy\([\s\S]*?chats::keep\(app\)/)
})

test('Mac Dock quit keeps open chat positions before the runtime tears down', () => {
  const main = source('main'), chats = source('chats')
  assert.match(main, /#\[cfg\(target_os = "macos"\)\]\s+\{\s+let app = _app;[\s\S]*if let tauri::RunEvent::Exit = _event \{\s+chats::keep_on_exit\(app\);/)
  assert.match(chats, /fn keep_on_exit\([\s\S]{1,140}begun\.load\([\s\S]{1,80}\.any\(\)[\s\S]{1,50}\.save\(\)/)
})

test('Mac close can hide without a tray and Dock reopen accounts for detached chats', () => {
  const main = source('main')
  assert.match(main, /let closes_to_tray = cfg!\(target_os = "macos"\) \|\| outside.is_some\(\)/)
  assert.match(main, /RunEvent::Reopen[\s\S]*test_place\(\).is_none\(\)[\s\S]*mac_menu::restore\(app, has_visible_windows\)[\s\S]*shell::show\(app\)/)
  const menu = source('mac_menu')
  assert.match(menu, /get_webview_window\("main"\)/)
  assert.match(menu, /is_visible\(\)/)
  assert.match(menu, /is_minimized\(\)/)
})

test('Mac quit saves before stopping the engine and checks again after waiting', () => {
  const shell = source('shell'), updates = source('update')
  const quit = shell.slice(shell.indexOf('fn quit('), shell.indexOf('pub fn end('))
  const stop = quit.indexOf('Call::EngineStop')
  assert.match(quit.slice(0, stop), /if !drafts_saved\(&app\).await \{\s+return;/)
  const yes = quit.slice(quit.indexOf('if yes {'), quit.indexOf('} else {', quit.indexOf('if yes {')))
  assert.match(yes, /if drafts_saved\(&done\).await \{\s+end\(&done\);/)
  assert.match(quit.slice(quit.indexOf('reply =>')), /if !drafts_saved\(&app\).await \{\s+return;[\s\S]*end\(&app\)/)
  const check = shell.slice(shell.indexOf('async fn drafts_saved('), shell.indexOf('fn quit('))
  assert.match(check, /spawn_blocking[\s\S]*update::windows_drafts[\s\S]*unwrap_or\(QuitDrafts::Unknown\)/)
  assert.match(check, /QUITTING.cancel\(\)/)
  assert.match(updates, /pub fn windows_drafts[\s\S]*\.typed\(app\)/)
})

test('Mac quit gives WebKit the time to write the last words to disk, and nothing can keep it from ending', () => {
  const dock = source('mac_quit'), shell = source('shell')
  const ms = Number(/const WRITES: Duration = Duration::from_millis\((\d+)\)/.exec(dock)[1])
  // WebKit writes 500 ms after a change.
  assert.ok(ms > 500 && ms < 1000, `${ms} ms`)
  assert.match(shell, /pub fn end\([^}]*#\[cfg\(target_os = "macos"\)\]\s+crate::mac_quit::leave\(app\);/)
  const leave = dock.slice(dock.indexOf('pub fn leave('), dock.indexOf('fn should_end('))
  assert.match(leave, /window\.hide\(\)[\s\S]*thread::sleep\(WRITES\);\s+ends\.exit\(0\);[\s\S]*is_err\(\) \{\s+app\.exit\(0\);/)
  assert.doesNotMatch(leave, /recv|join\(|await|lock\(/)
  // The end of the session waits only for what is left of that time.
  assert.match(dock, /sleep\(WRITES\.saturating_sub\(saved\.elapsed\(\)\)\)\.await;\s+return reply\(true\);/)
})

test('Quit in the Dock and the end of the session get an answer from Savrion', () => {
  const main = source('main'), dock = source('mac_quit'), shell = source('shell')
  assert.match(main, /#\[cfg\(target_os = "macos"\)\]\s+mac_quit::begin\(app\.handle\(\)\)/)
  assert.match(dock, /sel!\(applicationShouldTerminate:\)/)
  assert.match(dock, /Answer::No if !session => crate::shell::act\(app, "quit\|"\)/)
  // Whatever happens to the question, macOS hears yes in time.
  assert.match(dock, /thread::sleep\(PATIENCE\);\s+reply\(true\);/)
  assert.match(shell, /pub fn end\(app: &AppHandle\) \{\s+#\[cfg\(target_os = "macos"\)\]\s+crate::mac_quit::ends\(\);/)
})
