"""Opt-in X11 tray recovery on a disposable offline Linux VM. See NATIVE.md."""
from contextlib import ExitStack
import os
from pathlib import Path
import secrets
import selectors
import subprocess as sp
import sys
import time

if __name__ == '__main__':
    sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke_wayland import Stop, connected, require, stop, trial


def environment(root):
    return dict(HOME=str(root / 'home'), PATH='/usr/bin:/bin', LANG='C.UTF-8',
                XDG_RUNTIME_DIR=str(root / 'runtime'), XDG_DATA_HOME=str(root / 'data'),
                XDG_CACHE_HOME=str(root / 'cache'), XDG_CONFIG_HOME=str(root / 'config'),
                TMPDIR=str(root / 'tmp'), SAVRION_POS='-6000,60', GDK_BACKEND='x11',
                LIBGL_ALWAYS_SOFTWARE='1', GIT_TERMINAL_PROMPT='0', GIT_CONFIG_NOSYSTEM='1')


def options(root, env):
    return dict(cwd=root, env=env, stdin=sp.DEVNULL, stderr=sp.DEVNULL)


def service(stack, root, env, args, pipe=False):
    child = sp.Popen(args, stdout=sp.PIPE if pipe else sp.DEVNULL, **options(root, env))
    stack.callback(stop, child)
    return child


def private_display(stack, root, env):
    # One fresh, test-only X11 authority record. No host display or user authority file.
    auth = root / 'display'
    def field(value):
        return len(value).to_bytes(2, 'big') + value
    auth.write_bytes(b'\xff\xff' + field(b'') + field(b'') +
                     field(b'MIT-MAGIC-COOKIE-1') + field(secrets.token_bytes(16)))
    env = dict(env, XAUTHORITY=str(auth))
    display = service(stack, root, env, ['/usr/bin/Xvfb', '-displayfd', '1', '-nolisten', 'tcp',
                                       '-noreset', '-auth', auth, '-screen', '0', '1440x900x24'], True)
    stack.callback(display.stdout.close)
    with selectors.DefaultSelector() as selector:
        selector.register(display.stdout, selectors.EVENT_READ)
        require(selector.select(10), 'Xvfb did not become ready.')
        number = os.read(display.stdout.fileno(), 32)
    require(number.endswith(b'\n') and number[:-1].isdigit(), 'Missing private display number.')
    env['DISPLAY'] = ':' + number[:-1].decode('ascii')
    address = 'unix:path=' + str(root / 'bus')
    bus = service(stack, root, env, ['/usr/bin/dbus-daemon', '--session', '--nofork',
                                    '--nopidfile', '--address=' + address])
    deadline = time.monotonic() + 10
    while not (root / 'bus').is_socket():
        require(bus.poll() is None and time.monotonic() < deadline, 'Private bus did not start.')
        time.sleep(0.1)
    env['DBUS_SESSION_BUS_ADDRESS'] = address
    return env, display, bus


def mapped(pid, settings):
    result = sp.run(['/usr/bin/xdotool', 'search', '--all', '--onlyvisible', '--pid', str(pid),
                     '--name', '(^| - )Savrion$'], timeout=4, stdout=sp.PIPE, stderr=sp.PIPE,
                    env=settings['env'], cwd=settings['cwd'], stdin=sp.DEVNULL)
    if result.returncode == 1 and not result.stdout and not result.stderr:
        return False
    require(result.returncode == 0 and result.stdout.strip().isdigit() and not result.stderr,
            'Cannot determine the original window state.')
    return True


def attached(settings):
    data = Path(settings['env']['SAVRION_DATA'])
    sock = data / 'engine.sock'
    if not ((data / 'window.name').is_file() and sock.is_socket()):
        return False
    with open('/proc/net/unix', 'rb') as table:
        return connected(table, sock)


def wait(child, settings, services, visible):
    deadline = time.monotonic() + (30 if visible else 60)
    stable = None
    while (now := time.monotonic()) < deadline:
        require(child.poll() is None and all(p.poll() is None for p in services),
                'Desktop or private session exited.')
        shown = mapped(child.pid, settings)
        require(visible or not shown, 'Quiet start unexpectedly revealed the window.')
        if shown == visible and attached(settings):
            stable = now if stable is None else stable
            if now - stable >= (5 if visible else 1):
                return
        else:
            stable = None
        time.sleep(0.25)
    raise Stop('Expected X11 mapping and engine attachment did not stabilize.')


def recover(folder, child, settings, services):
    args = [folder / 'savrion', '--fake']
    wait(child, settings, services, False)
    sp.run([*args, '--tray'], check=True, timeout=10, **settings)
    wait(child, settings, services, False)
    sp.run(args, check=True, timeout=10, **settings)
    wait(child, settings, services, True)


def first_open(folder, home):
    env = environment(home)
    env['SAVRION_DATA'] = str(home / 'profile')
    for key in ('HOME', 'XDG_RUNTIME_DIR', 'XDG_DATA_HOME', 'XDG_CACHE_HOME',
                'XDG_CONFIG_HOME', 'TMPDIR', 'SAVRION_DATA'):
        Path(env[key]).mkdir(mode=0o700)
    with ExitStack() as stack:
        env, display, bus = private_display(stack, home, env)
        settings = dict(stdout=sp.DEVNULL, **options(home, env))
        child = sp.Popen([folder / 'savrion', '--fake', '--tray'], **settings)
        try:
            recover(folder, child, settings, (display, bus))
            log = home / 'profile' / 'engine.log'
            require(not log.exists() or not log.stat().st_size, 'Engine reported a startup error.')
        finally:
            stop(child)
            sp.run([folder / 'savrion-engine', '--stop'], timeout=30, check=True, **settings)


def main(args):
    trial(args, first_open, ('Xvfb', 'dbus-daemon', 'xdotool'))


if __name__ == '__main__':
    try:
        main(sys.argv[1:])
    except Stop as error:
        sys.exit(str(error))
    except (OSError, RuntimeError, ValueError, sp.SubprocessError):
        sys.exit('X11 trial failed. Check VM, package, Xvfb and engine readiness.')
    print('Quiet launch stayed hidden. Relaunch restored the same connected X11 desktop.')
