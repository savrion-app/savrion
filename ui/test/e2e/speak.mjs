// Speaking a message, without a real microphone: the web view makes one up. What writes it down is the program of Savrion with a
// pretend recogniser (crates/dictation/examples/pretend-dictation.rs), so the words are only how long the sound was.
// Only on a machine of GitHub: in test mode Savrion never opens a microphone, so here it starts as for a user.
import { spawn } from 'node:child_process'
import { chmodSync, copyFileSync, existsSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { assert, exe, hosted, sleep, windows } from './lib.mjs'
import { makeWav } from './things.mjs'

const BUTTON = '.box-r .b[aria-label^="Speak your message"]'
/// The window as a user has it, with a microphone that is made up. SAVRION_FAKE_MICROPHONE: the name of the sound that the
/// machine gives as its microphone, on Linux.
const env = { ...(hosted && { SAVRION_POS: undefined }), SAVRION_DRIVE_MICROPHONE: '1', WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0 --use-fake-device-for-media-stream --use-fake-ui-for-media-stream' }
/// Windows itself counts the microphones, and this machine has none. The answer of the app gets the one of the web view.
const pretend = (t) => t.run((windows) => {
  if (windows) { const json = Response.prototype.json; Response.prototype.json = async function () { const v = await json.call(this); return v && typeof v === 'object' && 'mic' in v && 'can' in v && 'models' in v ? { ...v, mic: true } : v } }
  navigator.mediaDevices?.dispatchEvent(new Event('devicechange'))
}, windows)

export default [
  ['no button to speak without its program', async (t) => {
    assert.ok(!existsSync(join(t.w.bin, 'savrion-dictation' + exe))); await t.until(`!!${t.find('.start textarea')}`, 'the start screen')
    // The rest is there, so that only the program is missing.
    await pretend(t); await sleep(3000); assert.equal(await t.run(`!!document.querySelector(${JSON.stringify(BUTTON)})`), false)
    if (hosted) assert.ok(await t.run(`navigator.mediaDevices.enumerateDevices().then((d) => d.some((x) => x.kind === 'audioinput'))`), 'the web view has its made-up microphone')
  }, { env, limit: 90 }],

  ['speak a message', async (t) => {
    let sound = null
    try {
      if (process.platform === 'linux') { const wav = join(t.top, 'tone.wav'); writeFileSync(wav, makeWav(60)); sound = spawn('paplay', [`--device=${process.env.SAVRION_FAKE_MICROPHONE}`, wav], { stdio: 'inherit' }); sound.on('error', () => {}) }
      await t.until(`!!${t.find('.start textarea')}`, 'the start screen'); await pretend(t); await t.click(BUTTON, '', 20_000)
      await t.click('.dct-c .b', 'Start speaking'); await t.until(`!!document.querySelector('.dct-w')`, 'it listens', 20_000)
      // The bars follow the sound. A full one is written as `1`, not as `1 1`.
      await t.until(`[...document.querySelectorAll('.dct-w i')].some((i) => +i.style.scale.split(' ').at(-1) > 0.15)`, 'it hears something', 20_000); await sleep(6000)
      await t.click('.dct .b', 'Stop'); await t.until(`/Pretend words of \\d+ seconds\\./.test(${t.find('.start textarea')}.value)`, 'the words in the box', 30_000)
      const n = +/of (\d+) seconds/.exec(await t.run(`${t.find('.start textarea')}.value`))[1]; assert.ok(n >= 4 && n <= 40, `${n} seconds came through`)
      assert.equal(t.events().length, 0, 'nothing is sent by itself'); await t.until(`!!document.querySelector(${JSON.stringify(BUTTON)}) && !document.querySelector('.dct')`, 'the microphone is closed')
    } finally { sound?.kill() }
  }, {
    env, limit: 150,
    seed: ({ bin }) => {
      const from = [join(process.argv[2], 'pretend-dictation' + exe), join(process.argv[2], 'examples/pretend-dictation' + exe)].find(existsSync); assert.ok(from, 'pretend-dictation is next to savrion (cargo build --release -p dictation --example pretend-dictation)')
      const to = join(bin, 'savrion-dictation' + exe); copyFileSync(from, to); chmodSync(to, 0o755)
    },
  }],
]
