# With `front <id>`: gives the window of that program the focus. Only on a machine of GitHub.
# Processes on Windows for speed.mjs, as JSON. Without words: id, parent, program, processor time in ms and what a part of WebView2 does, of
# every process. With ids: bytes of each that no other process shares (uss), that it asked for (private) and that are in memory (rss).
import ctypes, json, os, sys, psutil
from ctypes import wintypes
kernel, user = ctypes.WinDLL('kernel32', use_last_error=True), ctypes.WinDLL('user32', use_last_error=True)
kernel.OpenProcess.restype = wintypes.HANDLE; kernel.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
kernel.CloseHandle.argtypes = [wintypes.HANDLE]; kernel.QueryProcessCycleTime.argtypes = [wintypes.HANDLE, ctypes.POINTER(ctypes.c_uint64)]
def cycles(pid):
    h = kernel.OpenProcess(0x1000, False, pid)
    if not h: return 0
    n = ctypes.c_uint64(0); kernel.QueryProcessCycleTime(h, ctypes.byref(n)); kernel.CloseHandle(h); return n.value
def front(pid):
    if os.environ.get('GITHUB_ACTIONS') != 'true': sys.exit('Only on a machine of GitHub.')
    kind = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM); found = []
    user.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]; user.IsWindowVisible.argtypes = user.SetForegroundWindow.argtypes = [wintypes.HWND]; user.GetForegroundWindow.restype = wintypes.HWND
    def look(w, _):
        p = wintypes.DWORD(); user.GetWindowThreadProcessId(w, ctypes.byref(p))
        if p.value == pid and user.IsWindowVisible(w): found.append(w)
        return True
    user.EnumWindows(kind(look), 0)
    user.SystemParametersInfoW(0x2001, 0, None, 0) # Any program may come to the front.
    for w in found: user.SetForegroundWindow(w)
    return {'windows': len(found), 'front': user.GetForegroundWindow() in found, 'blink_ms': user.GetCaretBlinkTime()}
out = []
if len(sys.argv) > 2: out = front(int(sys.argv[2]))
elif len(sys.argv) > 1:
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
        out.append({'pid': p.info['pid'], 'parent': p.info['ppid'], 'path': path, 'cpu': (t.user + t.system) * 1000, 'cycles': cycles(p.info['pid']), 'does': does})
print(json.dumps(out))
