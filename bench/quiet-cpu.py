# quiet-cpu.py born <pid>   when a process began, in ms
# quiet-cpu.py <pid> <pid,pid> <seconds>   what each part used in that time: processor (ms a second, and cycles, which are exact), page
# faults, reads and writes. Memory (private working set) once at the end, so that looking costs nothing meanwhile. Agents are left out.
import ctypes, json, sys, time, psutil
if sys.argv[1] == 'born': print(psutil.Process(int(sys.argv[2])).create_time() * 1000); sys.exit()
k = ctypes.windll.kernel32; k.OpenProcess.restype = ctypes.c_void_p
roots = [int(sys.argv[1])] + [int(x) for x in sys.argv[2].split(',') if x]; secs = float(sys.argv[3])
def every():
    app = {}
    def walk(p):
        if p.pid in app: return
        try:
            n = p.name().lower()
            if n in ('node.exe', 'conhost.exe'): return
            if n == 'msedgewebview2.exe': n = next((a.split('=')[1] for a in p.cmdline() if a.startswith('--type=')), 'main')
            if n == 'utility': n = 'utility ' + next((a.split('=')[1].split('.')[0] for a in p.cmdline() if a.startswith('--utility-sub-type=')), '')
            app[p.pid] = (p, n)
            for c in p.children(): walk(c)
        except psutil.Error: pass
    for r in roots:
        try: walk(psutil.Process(r))
        except psutil.Error: pass
    return app
app = every(); hs = {i: k.OpenProcess(0x1000, 0, i) for i in app}
def cyc(i):
    v = ctypes.c_ulonglong(); return v.value if k.QueryProcessCycleTime(ctypes.c_void_p(hs[i]), ctypes.byref(v)) else 0
def look():
    o = {}
    for i, (p, n) in app.items():
        try: c = p.cpu_times(); io = p.io_counters(); o[i] = (c.user + c.system, cyc(i), io.write_bytes, io.write_count, io.read_count + io.other_count)
        except psutil.Error: pass
    return o
a, t0 = look(), time.perf_counter(); idle0 = psutil.cpu_times().idle; time.sleep(secs); b, wall = look(), time.perf_counter() - t0
busy = 100 - 100 * (psutil.cpu_times().idle - idle0) / wall / psutil.cpu_count()
by = {}
for i in b:
    if i not in a: continue
    d = [y - x for x, y in zip(a[i], b[i])]; o = by.setdefault(app[i][1], [0] * 5); by[app[i][1]] = [x + y for x, y in zip(o, d)]
mem = {}
for p, n in app.values():
    try: mem[n] = mem.get(n, 0) + p.memory_full_info().uss / 1e6
    except psutil.Error: pass
s = lambda j: sum(v[j] for v in by.values())
print(json.dumps({'cpu': round(100 * s(0) / wall, 2), 'mcyc': round(s(1) / wall / 1e6, 1), 'write_kb': round(s(2) / wall / 1e3, 2), 'writes': round(s(3) / wall, 1), 'mb': round(sum(mem.values()), 1), 'pc_busy': round(busy, 1),
  'parts': {n: {'cpu': round(100 * v[0] / wall, 2), 'mcyc': round(v[1] / wall / 1e6, 2), 'write_kb': round(v[2] / wall / 1e3, 2), 'writes': round(v[3] / wall, 1), 'mb': round(mem.get(n, 0), 1)} for n, v in by.items()}}))
