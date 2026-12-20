// Source wiring checks run on Windows. Native identifier tests live in mac_profile.rs.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const desktop = file => readFileSync(new URL('../../apps/desktop/src/' + file + '.rs', import.meta.url), 'utf8')
test('the main and detached Mac windows use the same isolated store before navigation', () => {
  const main = desktop('main')
  assert.match(main, /mac_profile::Profile::new\(&data\)/)
  assert.ok(main.includes('app.manage(profile)') && main.indexOf('app.manage(profile)') < main.indexOf('let window = open('))
  for (const body of [main, desktop('chats')]) {
    const id = body.indexOf('mac_profile::Profile>().apply(window)')
    assert.ok(id >= 0 && id < body.indexOf('.on_navigation('))
  }
})
test('reopening from the Dock restores a hidden Mac window but leaves tests off screen', () => {
  const main = desktop('main')
  assert.match(main, /RunEvent::Reopen[\s\S]{1,140}test_place\(\).is_none\(\)[\s\S]{1,120}shell::show\(app\)/)
})
