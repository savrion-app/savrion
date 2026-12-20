/// Example catalogue for demo mode only. The engine can't read a catalogue yet, so the real app has no such list: see
/// notes/designs/claude/plugins/README.md for what it would need. `add` is what Add from a link gets, and that part is real.

export type Offer = { name: string; reach: string; about: string; add: string; why?: string; group: 'fits' | 'popular' }
export const catalog: Offer[] = [
  { group: 'fits', name: 'Stripe', reach: 'Your Stripe', about: 'Looks up payments, refunds and customers', add: 'https://mcp.stripe.com', why: 'payments/retry.ts uses it' },
  { group: 'fits', name: 'Postgres', reach: 'Your database', about: 'Reads your tables. Changes only if you allow it', add: 'npx -y @modelcontextprotocol/server-postgres', why: 'tidepool_dev runs on this computer' },
  { group: 'fits', name: 'Redis', reach: 'Your Redis', about: 'Looks at keys and memory', add: 'uvx redis-mcp-server', why: 'Move sessions to Redis adds it now' },
  { group: 'fits', name: 'Sentry', reach: 'Your Sentry', about: 'Reads errors and what led to them', add: 'https://mcp.sentry.dev/mcp', why: '@sentry/node is in package.json' },
  { group: 'popular', name: 'Figma', reach: 'Your Figma', about: 'Reads a design and builds it', add: 'https://mcp.figma.com/mcp' },
  { group: 'popular', name: 'GitHub', reach: 'Your GitHub', about: 'Repositories, issues and pull requests', add: 'https://api.githubcopilot.com/mcp/' },
  { group: 'popular', name: 'Chrome DevTools', reach: 'Chrome on this computer', about: 'Finds out why a page is slow', add: 'npx -y chrome-devtools-mcp@latest' },
  { group: 'popular', name: 'Linear', reach: 'Your Linear', about: 'Reads and updates your issues', add: 'https://mcp.linear.app/mcp' },
  { group: 'popular', name: 'Notion', reach: 'Your Notion', about: 'Finds and writes pages', add: 'https://mcp.notion.com/mcp' },
  { group: 'popular', name: 'Supabase', reach: 'Your Supabase', about: 'Your database, sign-in and files', add: 'https://mcp.supabase.com/mcp' },
]
