# For the tests of the real window: what Windows draws of it, how much memory its browsers take, and ending what a test started.
#   look.py shot <pid> <file.png>     look.py memory <user data folder>     look.py end <SAVRION_DATA>
#   look.py engines <SAVRION_DATA>     look.py suspend|resume <SAVRION_DATA> <pid>
import ctypes as c, json, sys, tempfile
from pathlib import Path
import psutil

def shot(pid, file):
    from PIL import Image
    u, g = c.windll.user32, c.windll.gdi32
    u.SetProcessDpiAwarenessContext(c.c_void_p(-4))
    for f, r, a in [(u.GetWindowDC, c.c_void_p, [c.c_void_p]), (g.CreateCompatibleDC, c.c_void_p, [c.c_void_p]), (g.CreateCompatibleBitmap, c.c_void_p, [c.c_void_p, c.c_int, c.c_int]),
                    (g.SelectObject, c.c_void_p, [c.c_void_p, c.c_void_p]), (u.PrintWindow, c.c_int, [c.c_void_p, c.c_void_p, c.c_uint]), (g.GetDIBits, c.c_int, [c.c_void_p, c.c_void_p, c.c_uint, c.c_uint, c.c_void_p, c.c_void_p, c.c_uint])]:
        f.restype, f.argtypes = r, a
    found = []
    class R(c.Structure): _fields_ = [(n, c.c_long) for n in 'ltrb']
    @c.WINFUNCTYPE(c.c_bool, c.c_void_p, c.c_void_p)
    def each(w, _):
        p, r = c.c_ulong(), R()
        u.GetWindowThreadProcessId(c.c_void_p(w), c.byref(p))
        if p.value == pid and u.IsWindowVisible(c.c_void_p(w)):
            u.GetWindowRect(c.c_void_p(w), c.byref(r)); found.append(((r.r - r.l) * (r.b - r.t), w, r.r - r.l, r.b - r.t))
        return True
    u.EnumWindows(each, None)
    _, w, W, H = max(found)
    dc = u.GetWindowDC(w); mem = g.CreateCompatibleDC(dc); bmp = g.CreateCompatibleBitmap(dc, W, H); g.SelectObject(mem, bmp)
    u.PrintWindow(w, mem, 2)
    head = (c.c_ubyte * 40)(); c.memmove(head, c.byref((c.c_int * 10)(40, W, -H, 1 | 32 << 16, 0, 0, 0, 0, 0, 0)), 40)
    buf = c.create_string_buffer(W * H * 4); g.GetDIBits(mem, bmp, 0, H, buf, head, 0)
    Image.frombuffer('RGB', (W, H), buf, 'raw', 'BGRX', 0, 1).save(file)

def memory(folder):
    all = []
    for p in psutil.process_iter(['name', 'pid']):
        if p.info['name'] != 'msedgewebview2.exe': continue
        try:
            if any(folder.lower() in a.lower() for a in p.cmdline() if 'user-data-dir' in a): all.append(p.memory_info().private)
        except psutil.Error: pass
    print(json.dumps({'processes': len(all), 'mb': round(sum(all) / 2**20)}))

def ours(data):
    # Only the binaries copied into this test's unique temporary directory.
    # Don't read another process's environment, even to identify it.
    base = Path(data).absolute().parent
    if base.parent != Path(tempfile.gettempdir()).absolute() or Path(data).name != 'data':
        raise ValueError('not a test folder')
    if base.name.startswith('savrion-window-'):
        folder = base / 'bin'
    elif base.name.startswith('savrion-update-'):
        folder = base / 'program é & b'
    else:
        raise ValueError('unknown test folder')
    return folder

def mine(data, names=('savrion.exe', 'savrion-engine.exe')):
    exes = {ours(data) / n for n in names}
    for p in psutil.process_iter(['pid', 'exe']):
        try:
            if p.info['exe'] and Path(p.info['exe']) in exes and p.is_running(): yield p
        except psutil.Error: pass

def end(data):
    for p in mine(data):
        try: p.kill()
        except psutil.Error: pass

def engines(data):
    print(json.dumps([p.pid for p in mine(data, ('savrion-engine.exe',))]))

def pause(how):
    def go(data, pid):
        p = next(p for p in mine(data) if p.pid == int(pid))
        p.suspend() if how == 'suspend' else p.resume()
    return go

if __name__ == '__main__':
    if sys.argv[1] == 'shot': shot(int(sys.argv[2]), sys.argv[3])
    elif sys.argv[1] in ('suspend', 'resume'): pause(sys.argv[1])(sys.argv[2], sys.argv[3])
    else: {'memory': memory, 'end': end, 'engines': engines}[sys.argv[1]](sys.argv[2])
