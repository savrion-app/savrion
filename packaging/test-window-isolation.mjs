// Fail before launching anything if a test window can act on the live desktop.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const shell = readFileSync(new URL('../apps/desktop/src/shell.rs', import.meta.url), 'utf8')
for (const effect of ['crate::toast::remove_all();', 'let _ = w.set_focus();']) {
  const pos = shell.indexOf(effect)
  assert.ok(pos > 0 && /if crate::test_place\(\)\.is_none\(\) \{\s*$/.test(shell.slice(0, pos)), 'Offscreen windows must not run ' + effect)
}
