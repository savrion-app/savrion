import type { More } from './plugs'

/// What the page of one shows beyond what the engine sends today: version, who made it, where it comes from, and what it brings
/// by name. Demo only, to show the design: the engine doesn't read these yet (docs/GAPS.md). Keys are the keys of plugs.ts.
const browser = ['browser_navigate', 'browser_click', 'browser_type', 'browser_snapshot', 'browser_take_screenshot', 'browser_fill_form', 'browser_press_key', 'browser_wait_for', 'browser_evaluate', 'browser_console_messages', 'browser_network_requests', 'browser_tabs', 'browser_hover', 'browser_drag', 'browser_select_option', 'browser_file_upload', 'browser_handle_dialog', 'browser_navigate_back', 'browser_resize', 'browser_close']
export const more: Record<string, More> = {
  'plugin:frontend-design': { version: '1.4.0', maker: 'Anthropic', from: 'claude-plugins-official, a plugin marketplace', does: [
    { kind: 'skill', name: 'design', about: 'Chooses colours and type before it writes a page' },
    { kind: 'skill', name: 'page-check', about: 'Looks at a finished page and lists what looks off' },
    { kind: 'server', name: 'browser', about: 'Opens the page in a browser, so the agent sees what it made' },
  ] },
  'plugin:commit-commands': { version: '1.0.2', maker: 'Anthropic', from: 'claude-plugins-official, a plugin marketplace', does: [
    { kind: 'command', name: 'commit', about: 'Writes a commit message from the changes and commits' },
    { kind: 'command', name: 'commit-push-pr', about: 'Commits, pushes and opens a pull request' },
    { kind: 'command', name: 'clean_gone', about: 'Deletes local branches that are gone on GitHub' },
    { kind: 'hook', name: 'before-commit', about: 'Checks the message before each commit' },
  ] },
  'server:playwright': { version: 'The newest each time', maker: 'Microsoft', from: 'npm, @playwright/mcp', tools: browser },
  'server:sentry': { maker: 'Sentry' },
  'server:postgres': { maker: 'Crystal DBA', from: 'PyPI, postgres-mcp', tools: ['list_schemas', 'list_objects', 'get_object_details', 'execute_sql', 'explain_query', 'analyze_db_health', 'get_top_queries', 'analyze_query_indexes'] },
  'server:claude.ai gmail': { maker: 'Anthropic', tools: ['search_threads', 'get_thread', 'list_labels', 'create_draft', 'list_drafts', 'label_thread'] },
  'skill:frontend-design:design': { version: '1.4.0', maker: 'Anthropic' },
}
