# What a person does outside the page of Savrion on a Windows machine of GitHub: look at the screen, press a button of
# an ordinary window, choose a folder, bring a window to the front. Only for newcomer.mjs, which refuses to run anywhere else.
#   list                  every visible window as JSON: number, process, program, title, class, place
#   screen <file>         the whole screen
#   shot <window> <file>  one window as Windows draws it, also when something lies over it
#   words <window>        the text of everything in an ordinary window
#   press <window> <id>   presses the button with this number (1 is Next, Install or Finish; 2 is Cancel)
#   folder <window> <path>  types a path in the window that chooses a folder, and presses its button
#   front <window>        brings it to the front, as a click on it does
#   close <window>        the cross at the top
import ctypes as c, json, os, sys, time
from ctypes import wintypes as t
import psutil
from PIL import Image, ImageGrab

u, g = c.WinDLL('user32', use_last_error=True), c.WinDLL('gdi32')
u.SetProcessDpiAwarenessContext(c.c_void_p(-4))
H = c.c_void_p
for f, r, a in [(u.GetWindowDC, H, [H]), (u.ReleaseDC, c.c_int, [H, H]), (g.CreateCompatibleDC, H, [H]), (g.CreateCompatibleBitmap, H, [H, c.c_int, c.c_int]), (g.SelectObject, H, [H, H]),
                (u.PrintWindow, c.c_int, [H, H, c.c_uint]), (g.GetDIBits, c.c_int, [H, H, c.c_uint, c.c_uint, H, H, c.c_uint]), (u.GetDlgItem, H, [H, c.c_int]), (u.GetForegroundWindow, H, []),
                (u.SendMessageTimeoutW, c.c_ssize_t, [H, c.c_uint, c.c_size_t, H, c.c_uint, c.c_uint, H]), (u.PostMessageW, c.c_int, [H, c.c_uint, c.c_size_t, c.c_ssize_t]),
                (u.GetWindowTextW, c.c_int, [H, c.c_wchar_p, c.c_int]), (u.GetClassNameW, c.c_int, [H, c.c_wchar_p, c.c_int]), (u.IsWindowVisible, c.c_int, [H]), (u.IsWindowEnabled, c.c_int, [H]),
                (u.GetWindowRect, c.c_int, [H, H]), (u.GetWindowThreadProcessId, c.c_ulong, [H, H]), (u.SetForegroundWindow, c.c_int, [H]), (u.GetDlgCtrlID, c.c_int, [H]), (u.ShowWindow, c.c_int, [H, c.c_int])]:
    f.restype, f.argtypes = r, a
EACH = c.WINFUNCTYPE(c.c_int, H, H)

def name(w, of=u.GetWindowTextW):
    b = c.create_unicode_buffer(1024); of(w, b, 1024); return b.value
def place(w):
    r = t.RECT(); u.GetWindowRect(w, c.byref(r)); return [r.left, r.top, r.right - r.left, r.bottom - r.top]
def owner(w):
    p = c.c_ulong(); u.GetWindowThreadProcessId(w, c.byref(p)); return p.value
def inside(w):
    all = []
    f = EACH(lambda x, _: all.append(x) or 1); u.EnumChildWindows(H(w), f, None); return all
def message(w, what, a=0, b=None):
    out = c.c_size_t(); u.SendMessageTimeoutW(w, what, a, b, 2, 4000, c.byref(out)); return out.value
# The text of a box that is typed in is only given to a message.
def text(w):
    b = c.create_unicode_buffer(4096); message(w, 0x0D, 4096, c.cast(b, H)); return b.value

def windows():
    all = []
    f = EACH(lambda w, _: all.append(w) or 1); u.EnumWindows(f, None)
    out, front = [], u.GetForegroundWindow()
    for w in all:
        at = place(w)
        if not u.IsWindowVisible(w) or at[2] < 60 or at[3] < 40: continue
        pid = owner(w)
        try: exe = psutil.Process(pid).name()
        except psutil.Error: exe = ''
        out.append({'w': w, 'pid': pid, 'exe': exe.lower(), 'title': name(w), 'class': name(w, u.GetClassNameW), 'at': at, 'front': w == front})
    return out

def shot(w, file):
    _, _, W, Hh = place(w)
    dc = u.GetWindowDC(w); mem = g.CreateCompatibleDC(dc); bmp = g.CreateCompatibleBitmap(dc, W, Hh); g.SelectObject(mem, bmp)
    u.PrintWindow(w, mem, 2)
    head = (c.c_ubyte * 40)(); c.memmove(head, c.byref((c.c_int * 10)(40, W, -Hh, 1 | 32 << 16, 0, 0, 0, 0, 0, 0)), 40)
    buf = c.create_string_buffer(W * Hh * 4); g.GetDIBits(mem, bmp, 0, Hh, buf, head, 0); u.ReleaseDC(w, dc)
    Image.frombuffer('RGB', (W, Hh), buf, 'raw', 'BGRX', 0, 1).save(file)

def front(w):
    # Windows only gives the front to a program that just had a key, so this presses Alt once.
    for _ in range(5):
        if u.GetForegroundWindow() == w: return True
        u.keybd_event(0x12, 0, 0, 0); u.SetForegroundWindow(w); u.keybd_event(0x12, 0, 2, 0); time.sleep(0.4)
    return u.GetForegroundWindow() == w

def press(w, id):
    b = u.GetDlgItem(w, id)
    if not b or not u.IsWindowEnabled(b): raise SystemExit(f'no button {id} that can be pressed')
    said = name(b); u.PostMessageW(b, 0xF5, 0, 0); return said

if __name__ == '__main__':
    what, rest = sys.argv[1], sys.argv[2:]
    if os.environ.get('GITHUB_ACTIONS') != 'true': raise SystemExit('Only on a machine of GitHub')
    if what == 'list': print(json.dumps(windows()))
    elif what == 'screen': ImageGrab.grab(all_screens=True).save(rest[0])
    elif what == 'shot': shot(int(rest[0]), rest[1])
    elif what == 'words': print(json.dumps([{'id': u.GetDlgCtrlID(x), 'class': name(x, u.GetClassNameW), 'text': text(x), 'on': bool(u.IsWindowEnabled(x))} for x in inside(int(rest[0])) if u.IsWindowVisible(x) and text(x).strip()]))
    elif what == 'press': print(json.dumps(press(int(rest[0]), int(rest[1]))))
    elif what == 'front': print(json.dumps(front(int(rest[0]))))
    elif what == 'close': u.PostMessageW(int(rest[0]), 0x10, 0, 0); print('true')
    elif what == 'folder':
        w = int(rest[0]); box = next((x for x in inside(w) if u.GetDlgCtrlID(x) == 1152 and name(x, u.GetClassNameW) == 'Edit'), None)
        if not box: raise SystemExit('no box for the folder')
        b = c.create_unicode_buffer(rest[1]); message(box, 0x0C, 0, c.cast(b, H)); time.sleep(0.5); print(json.dumps(press(w, 1)))
