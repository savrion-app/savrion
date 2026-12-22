# sleep-watch.py <window pid> <engine pids> <seconds> <out.json>: what the whole process tree does, once a second.
# "agents" are the pretend agents with what belongs to them, "app" is everything else: the window, its browser parts and the engine.
import json, sys, time, psutil
roots, secs, out = [int(sys.argv[1])] + [int(x) for x in sys.argv[2].split(',') if x], float(sys.argv[3]), sys.argv[4]
def name(p):
    try: return p.name().lower()
    except psutil.Error: return ''
def tree():
    app, agents, all = {}, {}, {}
    for r in roots:
        try: root = psutil.Process(r); all.update({p.pid: p for p in [root, *root.children(recursive=True)]})
        except psutil.Error: pass
    names = {i: name(p) for i, p in all.items()}
    for i, p in all.items():
        mine = names[i] == 'claude.exe'
        # Windows gives each program without a window a conhost.exe.
        if names[i] == 'conhost.exe':
            try: mine = names.get(p.ppid()) == 'claude.exe'
            except psutil.Error: pass
        (agents if mine else app)[i] = p
    return app, agents, sum(n == 'claude.exe' for n in names.values())
def spent(group, last):
    s = 0
    for i, p in group.items():
        try: c, key = p.cpu_times(), (i, p.create_time())
        except psutil.Error: continue
        # One that is new since the last look counts whole.
        now = c.user + c.system; s += now - last.get(key, 0); last[key] = now
    return s
def memory(group):
    s = 0
    for p in group.values():
        try: s += p.memory_full_info().uss
        except psutil.Error: pass
    return round(s / 1e6, 1)
rows, last, began, i = [], {}, time.time(), 0
app, agents, _ = tree(); spent({**app, **agents}, last)
while time.time() - began < secs:
    i += 1; time.sleep(max(0, began + i - time.time())); app, agents, claudes = tree()
    row = {'at': round(time.time() - began, 2), 'app_cpu_s': spent(app, last), 'agents_cpu_s': spent(agents, last), 'claudes': claudes, 'agent_processes': len(agents), 'app_processes': len(app)}
    # Asking for memory costs time itself, so not each second.
    if i % 10 == 0 or i > secs - 5: row['app_mb'], row['agents_mb'] = memory(app), memory(agents)
    rows.append(row)
json.dump(rows, open(out, 'w'))
