// A whole chat as a Markdown file: what it says, and what never goes along. Made-up names and keys only.
import assert from 'node:assert/strict'
import { after, test } from 'node:test'
import { createServer } from 'vite'

const keep = new Map()
Object.assign(globalThis, {
  localStorage: { getItem: (k) => keep.get(k) ?? null, setItem: (k, v) => keep.set(k, v), removeItem: (k) => keep.delete(k) },
  location: { search: '' }, document: { hidden: true, documentElement: { dataset: {}, style: { setProperty() {}, getPropertyValue: () => '' }, toggleAttribute() {} }, body: {} }, window: globalThis, innerWidth: 1440, innerHeight: 900,
  matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {}, getComputedStyle: () => ({ fontSize: '13px' }), requestAnimationFrame: (f) => setTimeout(f),
})
const vite = await createServer({ configFile: false, server: { middlewareMode: true, ws: false, watch: null }, appType: 'custom', logLevel: 'error', optimizeDeps: { noDiscovery: true } })
after(() => vite.close())
const { chatFile, closed, fileName, safe } = await vite.ssrLoadModule('/src/chatfile.ts')

const from = { title: 'Fix the login', agent: 'Claude', model: 'Opus 5.5', project: 'Tidepool', at: new Date('2026-12-22T10:00:00'), id: 'T1', folder: null, homes: ['C:\\Users\\Sam de Wit\\AppData\\Local\\Savrion'], busy: false }
const step = (kind, title, more = {}, state = 'ok') => ({ k: 'step', id: title, state, from: '', ms: 1, output: 'secret output', full: null, step: { kind, title, ...more } })
const rows = [
  { k: 'ready', key: 'r', items: [], at: '' },
  { k: 'me', key: 'm:1', id: '1', text: 'Why does it fail?', files: ['C:\\Users\\Sam de Wit\\AppData\\Local\\Savrion\\files\\K1\\screen.png'], at: '2026-12-22T09:15:00', commit: null },
  { k: 'work', key: 'w', run: false, from: '', ms: 1, end: 'done', items: [{ k: 'think', id: 't', text: 'private thinking', ms: 1, live: false }, { k: 'note', id: 'n', text: 'I look at the form.' }, step('read', 'src/login.ts'), step('command', 'npm test', { why: 'Run the tests' }, 'fail'), step('edit', 'src/login.ts', { file: 'src/login.ts' })] },
  { k: 'say', key: 's', text: 'It was **one line**.\n\n```ts\nlet a = 1', live: false },
  { k: 'line', key: 'l', icon: 'merge', soft: 'Merged into', text: 'main', at: '' },
  { k: 'foot', key: 'f', at: '', ms: 1, commit: null, files: 1 },
  { k: 'me', key: 'm:2', id: '2', text: 'Thanks', files: [], at: '2026-12-22T09:20:00', commit: null },
]
test('an old plan that Savrion kept goes along', () => {
  const kept = { k: 'line', key: 'n', icon: 'note', soft: '', text: 'The old one is kept here:', at: '', raw: '1. Sand\n2. Paint' }
  assert.ok(chatFile([kept], from).includes('*The old one is kept here:*\n\n1. Sand\n2. Paint'))
})
test('a chat becomes a file that anybody can read', () => {
  assert.equal(chatFile(rows, from), `# Fix the login

Project Tidepool, with Claude (Opus 5.5). Saved from Savrion on 22 December 2026.

---

## You, 22 December 2026 at 09:15

Why does it fail?

Files: \`screen.png\`

## Claude

I look at the form.

- Read \`src/login.ts\`
- Run the tests: Ran \`npm test\` (failed)
- Changed \`src/login.ts\`

It was **one line**.

\`\`\`ts
let a = 1
\`\`\`

*Merged into main*

---

## You, 22 December 2026 at 09:20

Thanks
`)
  assert.match(chatFile([], { ...from, project: '', busy: true }), /^# Fix the login\n\nWith Claude \(Opus 5\.5\)\. .*Claude was still working/)
})
test('a code block that was cut off ends before the next message', () => {
  for (const t of ['```\na\n```', '~~~\n```\n~~~', 'a ``` b', '````\n```\n````']) assert.equal(closed(t), t)
  assert.equal(closed('````js\n```\nx'), '````js\n```\nx\n````')
})
test('keys, tokens and passwords stay out', () => {
  const key = (a, b) => a + b // In two parts, so that no scanner takes this file for one with real keys.
  for (const s of [key('sk-', 'proj-abc123def456ghi789'), key('ghp_', 'a1b2c3d4e5f6g7h8i9j0k1l2'), key('github_pat_', '11ABCDEFG0123456789_abc'), key('AKIA', 'IOSFODNN7EXAMPLE'), key('xoxb-', '123456789-abcdef'), key('eyJ', 'hbGciOiJIUzI1.eyJzdWIiOiIx.c2ln'), key('sk_live_', '42abcdefgh')]) {
    const out = safe(`Use ${s}, then "${s}".`, from); assert.equal(out, 'Use [hidden], then "[hidden]".', s)
  }
  for (const [a, b] of [
    ['API_KEY=abc-123-def', 'API_KEY=[hidden]'], ['DB_PASSWORD="hunter2!"', 'DB_PASSWORD="[hidden]"'], ['password: hunter2', 'password: [hidden]'], ['"apiKey": "a1b2c3d4e5f6a7b8c9"', '"apiKey": "[hidden]"'],
    ['Authorization: Bearer abcdef0123456789xyz', 'Authorization: Bearer [hidden]'], ['postgres://sam:pw@db.dev/x', 'postgres://[hidden]@db.dev/x'],
    ['-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEA\nabc=\n-----END RSA PRIVATE KEY-----\nafter', '[hidden]\nafter'], ['-----BEGIN PRIVATE KEY-----\nMIIEowIBAAKCAQEA12\nand then', '[hidden]\nand then'],
  ]) assert.equal(safe(a, from), b)
  // Ordinary words and code that only names a key stay readable, and what the engine hid keeps its name.
  for (const t of ['const token = getToken(user)', 'token = process.env.API_TOKEN2', 'API_KEY=[hidden: API_KEY]', 'API_KEY=$KEY1', 'password: required', 'the primary key: user_id', 'task-management-2024-plan-x', 'commit 3f2a9c1d4b5e6f708192a3b4c5d6e7f8', 'max_tokens: 4096', 'https://a.dev/x?b=1', 'basic understanding']) assert.equal(safe(t, from), t)
})
test('the home folder is a ~, and files of the project keep only their place in it', () => {
  for (const [a, b] of [
    ['C:\\Users\\Sam de Wit\\notes.txt', '~\\notes.txt'], ['C:\\\\Users\\\\Sam de Wit\\\\notes.txt', '~\\\\notes.txt'], ['c:/users/sam de wit/x', '~/x'], ['"C:\\Users\\Sam de Wit"', '"~"'],
    ['C:\\Users\\kim\\a.txt and D:/Users/kim', '~\\a.txt and ~'], ['/c/Users/kim/a', '~/a'], ['/mnt/c/Users/kim/a', '~/a'], ['/home/kim/a', '~/a'], ['cd /Users/kim', 'cd ~'], ['file:///C:/Users/kim/a.html', 'file:///~/a.html'],
    ['C:\\Users\\Sam de Wit\\AppData\\Local\\Savrion\\copies\\T1\\src\\a.ts', 'src\\a.ts'], ['see /home/kim/.local/share/savrion/copies/T1/src/a.ts:4', 'see src/a.ts:4'],
  ]) assert.equal(safe(a, from), b)
  for (const t of ['https://a.dev/home/kim', 'C:\\Users\\Public\\x', 'src/home/page.ts', 'D:\\Work\\app\\a.ts']) assert.equal(safe(t, from), t)
  const at = { ...from, folder: 'D:\\Work\\my app' }
  assert.equal(safe('D:\\Work\\my app\\src\\a.ts, d:/work/my app/b.ts, D:\\Work\\my app', at), 'src\\a.ts, b.ts, D:\\Work\\my app')
  assert.equal(safe('/home/kim/app/src/a.ts and /home/kim/app', { ...from, folder: '/home/kim/app' }), 'src/a.ts and ~/app')
  // Nothing of the test's own user is left anywhere in a whole file.
  assert.doesNotMatch(chatFile([{ k: 'say', key: 's', live: false, text: 'In `C:\\Users\\Sam de Wit\\x` with API_KEY=abc-123-def' }], from), /Sam|abc-123/)
})
test('the name of the file fits every system', () => {
  assert.equal(fileName('Fix: "a/b" <c>?', from), 'Fix a b c.md'); assert.equal(fileName('CON', from), 'Chat CON.md'); assert.equal(fileName('...', from), 'Chat.md'); assert.equal(fileName('x'.repeat(200), from).length, 83)
})
test('a long chat is ready at once', () => {
  const many = Array.from({ length: 4000 }, (_, i) => ({ k: 'say', key: 's' + i, live: false, text: `Line ${i} of C:\\Users\\kim\\file${i}.ts with token = abc and some-long-word-${'a-b.'.repeat(20)}. `.repeat(3) }))
  const t = performance.now(); chatFile([...many, { k: 'say', key: 'z', live: false, text: 'A'.repeat(1e6) }], from); const ms = performance.now() - t
  assert.ok(ms < 4000, `${Math.round(ms)} ms`)
})
