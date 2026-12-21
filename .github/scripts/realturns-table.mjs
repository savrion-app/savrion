// One table of the lines that `acp-turns` printed: node realturns-table.mjs turns-*.jsonl
import { existsSync, readFileSync } from "node:fs";

const rows = [];
for (const file of process.argv.slice(2).filter(existsSync)) {
  for (const line of readFileSync(file, "utf8").split("\n")) {
    if (!line.trim().startsWith("{")) continue;
    try {
      rows.push(JSON.parse(line));
    } catch {}
  }
}
rows.sort((a, b) => `${a.agent} ${a.os}`.localeCompare(`${b.agent} ${b.os}`));
const cell = (s) => String(s ?? "").replace(/\|/g, "/").replace(/\s+/g, " ").slice(0, 90);
const turn = (t) => (t ? `${cell(t.end)} ${Math.round((t.ms ?? 0) / 1000)}s` : "");
console.log("| Agent | OS | Real turns | Failed checks | 1 write+ls | 2 read | 3 deny | 4 stop | 5 after stop | 6 program | Marked after | Closed |");
console.log("|---|---|---|---|---|---|---|---|---|---|---|---|");
for (const r of rows) {
  const t = r.turns ?? [];
  const verdict = r.ok ? "OK" : r.start ? `no start: ${cell(r.start)}` : "partial";
  console.log(
    `| ${r.agent} | ${r.os} | ${verdict} | ${cell((r.failed ?? []).join(", "))} | ${turn(t[0])} | ${turn(t[1])} | ${turn(t[2])} | ${turn(t[3])} | ${turn(t[4])} | ${turn(t[5])}${t[5] ? (t[5].asked?.length ? ", asked" : ", not asked") : ""} | ${cell((r.marked ?? []).flatMap((m, i) => (m ? [i + 1] : [])).join(" ") || "never")} | ${cell(r.closed)} |`,
  );
}
