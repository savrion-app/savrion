# Processes on Windows for speed.mjs, as JSON. Without words: id, parent, program, processor time in ms and what a part of WebView2 does, of
# every process. With ids: bytes of each that no other process shares (uss), that it asked for (private) and that are in memory (rss).
import json, sys, psutil
out = []
if len(sys.argv) > 1:
    for i in sys.argv[1].split(','):
        try: m = psutil.Process(int(i)).memory_full_info(); out.append({'pid': int(i), 'uss': m.uss, 'private': m.private, 'rss': m.rss})
        except psutil.Error: pass
else:
    for p in psutil.process_iter(['pid', 'ppid', 'name']):
        try:
            t = p.cpu_times(); path = p.exe() or p.info['name']; does = ''
            if p.info['name'].lower() == 'msedgewebview2.exe':
                words = p.cmdline(); does = next((w[7:] for w in words if w.startswith('--type=')), 'browser') + ' ' + next((w for w in words if w.startswith('--utility-sub-type=')), '')
        except psutil.AccessDenied: path, does = p.info['name'], ''
        except psutil.Error: continue
        out.append({'pid': p.info['pid'], 'parent': p.info['ppid'], 'path': path, 'cpu': (t.user + t.system) * 1000, 'does': does})
print(json.dumps(out))
