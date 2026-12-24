# What the programs of one run use: watch.py <folder of the run> <out.jsonl> [seconds between two looks]
# A line for every look: memory, processor, threads, handles or open files of each process, and how large the data is. When `mark` is in
# the folder of the run, that name gets a look of its own: 40 seconds of processor time, in which nobody does anything.
# It ends when `watch.end` is there. Only processes that belong to this run: what the window started, what runs from its folder or has
# that folder in its command. It reads no surroundings of a process.
import ctypes, json, os, sys, time
from pathlib import Path
import psutil

top, out, every = Path(sys.argv[1]), sys.argv[2], float(sys.argv[3]) if len(sys.argv) > 3 else 60
win, words = os.name == 'nt', str(top).lower()
SHARED = {'node', 'node.exe', 'msedgewebview2.exe', 'git', 'git.exe', 'powershell.exe', 'powershell', 'conhost.exe', 'cmd.exe', 'sh', 'bash'}

def mine():
    all, names = {}, {}
    for p in psutil.process_iter(['pid', 'name', 'exe']):
        name, exe = p.info['name'] or '', p.info['exe'] or ''
        names[p.pid] = name
        try:
            if exe.lower().startswith(words): all[p.pid] = p
            elif name.lower() in SHARED and any(words in a.lower() for a in p.cmdline()): all[p.pid] = p
        except psutil.Error: pass
    for p in list(all.values()):
        try: all.update({c.pid: c for c in p.children(recursive=True)})
        except psutil.Error: pass
    all.pop(os.getpid(), None)
    return all

def role(p):
    try: name, line = p.name().lower(), p.cmdline()
    except psutil.Error: return None
    if name.startswith('savrion-engine'): return 'engine'
    if name.startswith('savrion'): return 'window'
    text = ' '.join(line)
    if 'soak.mjs' in text or 'watch.py' in text: return None
    if name.startswith('msedgewebview2'):
        kind = next((a[7:] for a in line if a.startswith('--type=')), 'browser')
        return 'web-' + (next((a.split('=')[-1].split('.')[0] for a in line if a.startswith('--utility-sub-type=')), 'utility') if kind == 'utility' else kind)
    if name.startswith('webkitweb'): return 'web-page'
    if name.startswith('webkitnet'): return 'web-network'
    if name.startswith('node'): return 'left-running' if '--stays' in line else 'agent' if 'agent.mjs' in text else 'other-node'
    return 'other-' + name.replace('.exe', '')

def screen_things(pid):
    k, u = ctypes.windll.kernel32, ctypes.windll.user32
    k.OpenProcess.restype = ctypes.c_void_p
    h = k.OpenProcess(0x400, False, pid)
    if not h: return None
    try: return [u.GetGuiResources(ctypes.c_void_p(h), 0), u.GetGuiResources(ctypes.c_void_p(h), 1)]
    finally: k.CloseHandle(ctypes.c_void_p(h))

def look(p):
    is_ = role(p)
    if not is_: return None
    try:
        with p.oneshot():
            c, m = p.cpu_times(), p.memory_info()
            r = {'pid': p.pid, 'is': is_, 'rss': m.rss, 'cpu': c.user + c.system, 'threads': p.num_threads(), 'born': p.create_time()}
        r['own'] = m.private if win else p.memory_full_info().uss
        r['handles'] = p.num_handles() if win else p.num_fds()
        if win and is_ in ('window', 'engine', 'web-browser'): r['gui'] = screen_things(p.pid)
        return r
    except (psutil.Error, OSError): return None

def data():
    parts, files, big = {}, 0, {}
    root = top / 'data'
    for folder, _, names in os.walk(root):
        part = Path(folder).relative_to(root).parts
        for n in names:
            try: size = os.stat(os.path.join(folder, n), follow_symlinks=False).st_size
            except OSError: continue
            files += 1
            key = part[0] if part else n
            parts[key] = parts.get(key, 0) + size
            if not part and size > 1000: big[n] = size
    try: said = (top / 'window.txt').stat().st_size
    except OSError: said = 0
    return {'bytes': sum(parts.values()), 'files': files, 'parts': dict(sorted(parts.items(), key=lambda x: -x[1])[:16]), 'window.txt': said}

def row(last, seconds, mark=None):
    all, now = [r for r in map(look, mine().values()) if r], time.time()
    for r in all:
        was = last.get((r['pid'], r['born']))
        r['percent'] = round(100 * (r['cpu'] - (was or 0)) / seconds, 2) if seconds and (was is not None or now - r['born'] < seconds + 5) else None
    v = psutil.virtual_memory()
    x = {'at': round(now * 1000), 'mark': mark, 'seconds': round(seconds, 1), 'all': all, 'data': data(), 'machine': {'free': v.available, 'processes': len(psutil.pids())}}
    with open(out, 'a', encoding='utf8') as f: f.write(json.dumps(x) + '\n')
    return {(r['pid'], r['born']): r['cpu'] for r in all}, now

if out == '-': # Only what runs now: watch.py <folder of the run> -
    print(json.dumps([[p.pid, r, round(time.time() - p.create_time())] for p, r in ((p, role(p)) for p in mine().values()) if r]))
    sys.exit()
last, at = row({}, 0)
while not (top / 'watch.end').exists():
    mark = top / 'mark'
    if mark.exists():
        name = mark.read_text().strip()
        before = {(r['pid'], r['born']): r['cpu'] for r in (look(p) for p in mine().values()) if r}; t = time.time()
        time.sleep(40)
        last, at = row(before, time.time() - t, name)
        try: mark.unlink()
        except OSError: pass
    elif time.time() - at >= every: last, at = row(last, time.time() - at)
    time.sleep(1)
