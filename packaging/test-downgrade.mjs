// Silent setup skips the interactive warning. Check its wording without opening a window.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const script = readFileSync(new URL('./setup.nsi', import.meta.url), 'utf8')
const page = script.split('Function StartPage')[1].split('FunctionEnd')[0]
const warning = page.split('${If} $Older = 1')[1].split('${Else}')[0]
assert.match(warning, /may not open any of your chats/i)
assert.match(warning, /back up the entire Savrion data folder/i)
assert.match(warning, /reinstall the newer version/i)
assert.match(page, /\$\{NSD_CreateLabel\} .* \$0/)
