// Fail before launching anything if a test window can act on the live desktop.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const shell = readFileSync(new URL('../apps/desktop/src/shell.rs', import.meta.url), 'utf8')
for (const effect of ['crate::toast::remove_all();', 'let _ = w.set_focus();']) {
  const pos = shell.indexOf(effect)
  assert.ok(pos > 0 && /if crate::test_place\(\)\.is_none\(\) \{\s*$/.test(shell.slice(0, pos)), 'Offscreen windows must not run ' + effect)
}

// The tray's explicit Quit path can install a ready update without using
// the normal Restart button. Check every exit, including a busy engine.
const quit = shell.slice(shell.indexOf('fn quit('), shell.indexOf('pub fn end('))
const stop = quit.indexOf('Call::EngineStop')
assert.match(quit.slice(0, stop), /if !QUITTING.begin\(\)/)
const both = /if !drafts_saved\(&app\).await \{\s*return;/
assert.match(quit.slice(0, stop), both, 'Check drafts before stopping the engine')
const reply = quit.slice(quit.indexOf('reply =>'))
assert.match(reply.slice(0, reply.indexOf('crate::update::at_quit')), both, 'Check again before updating on quit')
assert.match(quit, /if yes \{[\s\S]*if drafts_saved\(&done\).await \{\s*end\(&done\);/)
assert.doesNotMatch(quit, /if yes \{\s*end\(&done\)/, 'No system skips the second check')
const update = readFileSync(new URL('../apps/desktop/src/update.rs', import.meta.url), 'utf8')
assert.match(update, /pub fn at_quit[\s\S]*if app\.webview_windows\(\)\.is_empty\(\) \{\s*return;/)
const windows = shell.slice(shell.indexOf('async fn drafts_saved('), shell.indexOf('fn quit('))
assert.match(windows, /spawn_blocking[\s\S]*windows_drafts[\s\S]*unwrap_or\(QuitDrafts::Unknown\)/)
assert.match(windows, /crate::seam\("quit blocked by draft"\)[\s\S]*app\.dialog\(\)/)
assert.match(windows, /if discard \{\s*end\(&done\);[\s\S]*QUITTING.cancel\(\)/)
assert.doesNotMatch(windows, /at_quit\(/, 'Unconfirmed exit must not install')
const link = readFileSync(new URL('../apps/desktop/src/link.rs', import.meta.url), 'utf8')
const connection = link.slice(link.indexOf('async fn connect('))
assert.match(connection, /loop \{\s*crate::shell::wait_for_quit_decision\(\)\.await;\s*let problem = match open/, 'Do not restart the engine while checking drafts on quit')
const outgoing = link.slice(link.indexOf('Some(m) = from_page.recv()'))
assert.match(outgoing.slice(0, outgoing.indexOf('frame::write')), /if !still_requested\(own, id\) \{\s*continue;/, 'Skip expired desktop requests before writing to the next engine')
// From this line up to that one. A name that is gone fails here, instead of leaving nothing to look at.
const part = (text, from, to) => {
  const at = text.indexOf(from)
  assert.ok(at >= 0, `${from} is gone`)
  const end = text.indexOf(to, at)
  assert.ok(end > at, `${to} is gone`)
  return text.slice(at, end)
}
assert.match(part(update, 'fn install(&self', '\n    }'), /self\.restart\(&Real\(self, app\), &crate::quitting::QUITTING, request\)/, 'An update and an exit from the tray share one claim')
const restart = part(update, 'fn restart(&self', '\n    }')
assert.match(restart, /gate\.claim\(\) else[\s\S]*around\.setup\(/, 'Only one update or tray exit may start')
assert.match(part(restart, 'around.stop(', 'around.end()'), /!request\.can_exit\(around\.typed\(\)\)[\s\S]*setup\.call_off\(\);\s*return/, 'Stop the waiting installer if the final save fails')
assert.match(part(update, 'impl Helper for std::process::Child', '\n}'), /fn call_off\(&mut self\) \{[^}]*self\.kill\(\)[^}]*self\.wait\(\)/, 'Calling off ends the installer that waits')
assert.match(part(update, 'impl Around for Real', '\n}'), /fn end\(&self\) \{\s*shell::end\(self\.1\)/, 'An update ends the window as Quit does')
