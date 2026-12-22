// A pretend online service with a tool server and a sign-in, for tests. It runs on this computer only and knows nobody.
// OAuth as the MCP rules have it: a client registers itself, PKCE with S256, and a code that works once.
// `node service.mjs [no | short]`: `no` refuses at the sign-in page, `short` gives a sign-in that ends at once.
// It prints `{ "port": … }` first, then one line for each thing that happened, never a code or a token.
import { createServer } from 'node:http'
import { createHash, randomBytes } from 'node:crypto'

const how = process.argv[2] ?? 'yes', codes = new Map(), tokens = new Set(), say = (o) => process.stdout.write(JSON.stringify(o) + '\n')
const word = () => randomBytes(16).toString('hex')
const body = (q) => new Promise((ok) => { let t = ''; q.on('data', (d) => { t += d }).on('end', () => ok(t)) })

const server = createServer(async (q, r) => {
  const at = `http://127.0.0.1:${server.address().port}`, u = new URL(q.url, at), json = (n, o, h = {}) => { r.writeHead(n, { 'content-type': 'application/json', ...h }); r.end(o === null ? '' : JSON.stringify(o)) }
  if (u.pathname.startsWith('/.well-known/oauth-protected-resource')) return json(200, { resource: `${at}/mcp`, authorization_servers: [at] })
  if (u.pathname.startsWith('/.well-known/oauth-authorization-server')) return json(200, { issuer: at, authorization_endpoint: `${at}/authorize`, token_endpoint: `${at}/token`, registration_endpoint: `${at}/register`, response_types_supported: ['code'], grant_types_supported: ['authorization_code', 'refresh_token'], code_challenge_methods_supported: ['S256'], token_endpoint_auth_methods_supported: ['none'] })
  if (u.pathname === '/register') { const o = JSON.parse(await body(q)); say({ did: 'register', name: o.client_name }); return json(201, { ...o, client_id: 'pretend', token_endpoint_auth_method: 'none' }) }
  if (u.pathname === '/authorize') {
    const p = u.searchParams, back = new URL(p.get('redirect_uri'))
    // Only back to this computer.
    if (!['127.0.0.1', 'localhost'].includes(back.hostname)) return json(400, { error: 'invalid_request' })
    say({ did: 'page', pkce: p.get('code_challenge_method'), state: !!p.get('state') })
    if (p.get('state')) back.searchParams.set('state', p.get('state'))
    if (how === 'no') { back.searchParams.set('error', 'access_denied'); back.searchParams.set('error_description', 'You said no') } else { const c = word(); codes.set(c, p.get('code_challenge')); back.searchParams.set('code', c) }
    r.writeHead(302, { location: back.href }); return r.end()
  }
  if (u.pathname === '/token') {
    const p = new URLSearchParams(await body(q)), want = codes.get(p.get('code')), got = createHash('sha256').update(p.get('code_verifier') ?? '').digest('base64url')
    codes.delete(p.get('code'))
    if (!want || want !== got) { say({ did: 'token', ok: false }); return json(400, { error: 'invalid_grant' }) }
    const t = word(); if (how !== 'short') tokens.add(t); say({ did: 'token', ok: true })
    return json(200, { access_token: t, token_type: 'Bearer', expires_in: 3600 })
  }
  if (u.pathname !== '/mcp') return json(404, {})
  const t = await body(q)
  if (!tokens.has((q.headers.authorization ?? '').replace(/^Bearer /i, ''))) return json(401, { error: 'invalid_token' }, { 'www-authenticate': `Bearer resource_metadata="${at}/.well-known/oauth-protected-resource/mcp"` })
  if (q.method !== 'POST') return json(405, {})
  const m = JSON.parse(t); if (m.id === undefined) { r.writeHead(202); return r.end() }
  say({ did: m.method })
  json(200, { jsonrpc: '2.0', id: m.id, result: m.method === 'initialize' ? { protocolVersion: m.params.protocolVersion, capabilities: { tools: {} }, serverInfo: { name: 'pretend', version: '1' } } : m.method === 'tools/list' ? { tools: [{ name: 'hi', description: 'Says hi', inputSchema: { type: 'object', properties: {} } }] } : {} })
})
server.listen(0, '127.0.0.1', () => say({ port: server.address().port }))
process.stdin.on('end', () => process.exit(0)).resume()
