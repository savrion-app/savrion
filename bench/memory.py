# memory.py born <pid>                       when a process began, in ms
# memory.py <pid> <engine pids> <seconds>    the private working set of each part of the app, the middle of about one look a second. Agents apart.
import json, sys, time, psutil
if sys.argv[1] == 'born': print(psutil.Process(int(sys.argv[2])).create_time() * 1000); sys.exit()
roots = [int(sys.argv[1])] + [int(x) for x in sys.argv[2].split(',') if x]; secs = float(sys.argv[3]); kinds = {}
def kind(p):
    if p.pid not in kinds:
        n = p.name().lower()
        kinds[p.pid] = 'webview ' + next((a.split('=')[1] for a in p.cmdline() if a.startswith('--type=')), 'main') if n == 'msedgewebview2.exe' else 'agents' if n in ('node.exe', 'conhost.exe') else n
    return kinds[p.pid]
def look():
    o = {}; seen = set()
    for r in roots:
        try: l = [psutil.Process(r)] + psutil.Process(r).children(recursive=True)
        except psutil.Error: continue
        for p in l:
            if p.pid in seen: continue
            seen.add(p.pid)
            try: k = kind(p); o[k] = o.get(k, 0) + p.memory_full_info().uss / 1e6
            except psutil.Error: pass
    return o
rows = []; end = time.time() + secs
while time.time() < end: rows.append(look()); time.sleep(.8)
med = lambda l: round(sorted(l)[len(l) // 2], 1)
names = {k for r in rows for k in r}
print(json.dumps({'app_mb': med([sum(v for k, v in r.items() if k != 'agents') for r in rows]), 'parts': {k: med([r.get(k, 0) for r in rows]) for k in sorted(names)}, 'looks': len(rows)}))
