// Makes a table from the lines of examples/acp-probe.rs: `node agents-table.mjs results-*.jsonl`.
import { readFileSync } from 'node:fs';

const rows = [];
for (const file of process.argv.slice(2)) {
  let text = '';
  try {
    text = readFileSync(file, 'utf8');
  } catch {
    continue;
  }
  for (const line of text.split('\n')) {
    try {
      rows.push(JSON.parse(line));
    } catch {
      // Not one of ours.
    }
  }
}

const cell = (v) => String(v ?? '').replace(/\|/g, '\\|').replace(/\s+/g, ' ').slice(0, 300);
const yes = (v) => (v === true ? 'yes' : v === false ? 'no' : '');
const list = (a) => (Array.isArray(a) && a.length ? `${a.length}: ${a.slice(0, 6).join(', ')}${a.length > 6 ? ', ...' : ''}` : '');

console.log('| Agent | OS | Detected | Handshake | Modes | Models | Sign-in needed | Result | Notes |');
console.log('| --- | --- | --- | --- | --- | --- | --- | --- | --- |');
rows.sort((a, b) => `${a.agent}${a.os}`.localeCompare(`${b.agent}${b.os}`));
for (const r of rows) {
  const h = r.handshake ?? {};
  const s = r.session ?? {};
  const shake = h.protocolVersion != null
    ? `v${h.protocolVersion} ${h.agent?.name ?? ''} ${h.agent?.version ?? ''}`.trim()
    : h.error ? `no: ${JSON.stringify(h.error)}` : r.savrion?.version ? `version ${r.savrion.version}` : '';
  const signIn = s.ok ? 'no' : s.signIn != null ? yes(s.signIn) : yes(r.savrion?.signedIn === false ? true : r.savrion?.signedIn === true ? false : undefined);
  const notes = [
    r.notes,
    r.program?.missing,
    r.savrion?.trouble && `Savrion: ${r.savrion.trouble}`,
    s.error && `session/new: ${JSON.stringify(s.error)}`,
    h.authMethods?.length && `auth: ${h.authMethods.map((m) => m.id).join(', ')}`,
  ].filter(Boolean).join('; ');
  console.log(`| ${cell(r.agent)} | ${cell(r.os)} | ${yes(r.detected)} | ${cell(shake)} | ${cell(list(s.modes))} | ${cell(list(s.models ?? r.savrion?.models))} | ${signIn} | ${r.ok ? 'pass' : 'FAIL'} | ${cell(notes)} |`);
}
if (!rows.length) console.log('| (no results) | | | | | | | | |');
