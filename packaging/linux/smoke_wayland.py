"""Opt-in native Wayland smoke for an offline disposable Linux VM.

Run python3 -I -B -S smoke_wayland.py --disposable-offline-vm /opt/savrion-check/a/Savrion
from a clean guest console. This checks mapping and attachment, not WebKit interactivity.
"""
import json
import os
from pathlib import Path
import re
import stat
import subprocess as sp
import sys
import tempfile
import time


FILES = ('savrion', 'savrion-engine', 'savrion-dictation', 'LICENSE.txt', 'third-party.txt', 'THIRD_PARTY.md',
         'savrion.png', 'dev.savrion.desktop')


class Stop(Exception):
    pass


def require(ok, message):
    if not ok:
        raise Stop(message)


def guard(platform, uid, environ, interfaces):
    require(platform == 'linux' and uid > 0, 'Use an unprivileged Linux VM user.')
    require(interfaces == {'lo'}, 'Disconnect the VM network interfaces.')
    for key in ('DISPLAY', 'WAYLAND_DISPLAY', 'DBUS_SESSION_BUS_ADDRESS', 'XAUTHORITY', 'SWAYSOCK'):
        require(key not in environ, 'Use a fresh VM console without a desktop session.')


def check_vm():
    result = sp.run(['/usr/bin/systemd-detect-virt', '--vm', '--quiet'], timeout=5,
                    env={'PATH': '/usr/bin:/bin'}, cwd='/', stdin=sp.DEVNULL,
                    stdout=sp.DEVNULL, stderr=sp.DEVNULL)
    require(result.returncode == 0, 'No VM detected. Use a disposable virtual machine.')


def trusted(user, owner, mode, directory):
    correct_type = stat.S_ISDIR(mode) if directory else stat.S_ISREG(mode)
    return (correct_type and owner in (0, user) and not mode & 0o022
            and (directory or not mode & (stat.S_ISUID | stat.S_ISGID)))


def check_package(folder):
    if not folder.is_absolute() or '..' in folder.parts:
        raise ValueError('Expected an absolute package folder.')
    linux = os.name == 'posix'
    for path in [*reversed(folder.parents), folder]:
        info = path.lstat()
        if not stat.S_ISDIR(info.st_mode):
            raise ValueError('Redirected package folder.')
        if linux and not trusted(os.getuid(), info.st_uid, info.st_mode, True):
            raise ValueError('Check Linux package directory permissions.')
    if folder.resolve() != folder:
        raise ValueError('Redirected package folder.')
    if set(p.name for p in folder.iterdir()) != set(FILES):
        raise ValueError('The package file list changed.')
    for name in FILES:
        item = folder / name
        info = item.lstat()
        if not stat.S_ISREG(info.st_mode) or not info.st_size or info.st_nlink != 1:
            raise ValueError('Missing, empty or redirected package file ' + name)
        if linux and not trusted(os.getuid(), info.st_uid, info.st_mode, False):
            raise ValueError('Check Linux package file permissions.')
    # Match the exact Linux packager output. Inspect the entry as bytes, without
    # following listed paths or evaluating commands from an untrusted file.
    path = folder.as_posix()
    if re.search(r'[\x00-\x1f\x7f"\\`$%=]', path):
        raise ValueError('Choose a simpler package path.')
    expected = ('[Desktop Entry]\nType=Application\nName=Savrion\nComment=Work with coding agents\n'
                f'Exec="{path}/savrion"\nIcon={path}/savrion.png\nTerminal=false\nCategories=Development;\n').encode()
    with (folder / 'dev.savrion.desktop').open('rb') as stream:
        if stream.read(len(expected) + 1) != expected:
            raise ValueError('Repackage for this folder. The Linux desktop entry does not match.')


def environment(home):
    return dict(PATH='/usr/bin:/bin', HOME=str(home), LANG='C.UTF-8',
                XDG_RUNTIME_DIR=str(home / 'runtime'), SAVRION_DATA=str(home / 'data'),
                SAVRION_POS='-6000,60', GDK_BACKEND='wayland', LIBGL_ALWAYS_SOFTWARE='1',
                WLR_BACKENDS='headless', WLR_HEADLESS_OUTPUTS='1', WLR_RENDERER='pixman')


def visible(tree, pid):
    # https://man.archlinux.org/man/sway-ipc.7.en describes the GET_TREE fields.
    if (tree.get('pid') == pid and tree.get('name') == 'Savrion'
            and tree.get('visible') is True and tree.get('shell') == 'xdg_shell'):
        return True
    return any(visible(child, pid) for key in ('nodes', 'floating_nodes')
               for child in tree.get(key, []))


def connected(rows, path):
    # A listener alone cannot establish that the window connected.
    for row in rows:
        fields = row.split()
        if len(fields) == 8 and fields[5] == b'03' and fields[7] == bytes(path):
            return True
    return False


def stop(child):
    if child.poll() is None:
        child.terminate()
        try:
            child.wait(timeout=5)
        except sp.TimeoutExpired:
            child.kill()
            child.wait(timeout=5)


def first_open(folder, home):
    runtime = home / 'runtime'
    data = home / 'data'
    for directory in (runtime, data):
        directory.mkdir(mode=0o700)
    config = home / 'sway.conf'
    config.write_text('xwayland disable\n', encoding='utf8')
    options = dict(env=environment(home), cwd=home, stdin=sp.DEVNULL,
                   stdout=sp.DEVNULL, stderr=sp.DEVNULL)
    compositor = sp.Popen(['/usr/bin/sway', '-c', config], **options)
    try:
        deadline = time.monotonic() + 15
        while compositor.poll() is None and time.monotonic() < deadline:
            display = next((p for p in runtime.glob('wayland-*') if p.is_socket()), None)
            ipc = next((p for p in runtime.glob('sway-ipc.*.sock') if p.is_socket()), None)
            if display and ipc:
                break
            time.sleep(0.1)
        else:
            raise RuntimeError('The private headless compositor failed to start.')

        # Absolute paths inside this new runtime prevent fallback to the user's display.
        options['env']['WAYLAND_DISPLAY'] = str(display)
        window = sp.Popen([folder / 'savrion', '--fake'], **options)
        try:
            deadline = time.monotonic() + 60
            stable = None
            while time.monotonic() < deadline:
                if window.poll() is not None or compositor.poll() is not None:
                    raise RuntimeError('The window or compositor exited during startup.')
                result = sp.run(['/usr/bin/swaymsg', '-s', ipc, '-t', 'get_tree', '-r'],
                                **{**options, 'stdout': sp.PIPE}, timeout=3, check=True)
                with open('/proc/net/unix', 'rb') as table:
                    ready = (visible(json.loads(result.stdout), window.pid)
                             and (data / 'window.name').is_file()
                             and connected(table, data / 'engine.sock'))
                if not ready:
                    stable = None
                elif stable is None:
                    stable = time.monotonic()
                elif time.monotonic() - stable >= 5:
                    return
                time.sleep(0.25)
            raise RuntimeError('No stable native Wayland window with a connected engine.')
        finally:
            stop(window)
            sp.run([folder / 'savrion-engine', '--stop'], **options, timeout=30, check=True)
    finally:
        stop(compositor)


def main(args):
    trial(args, first_open, ('sway', 'swaymsg'))


def trial(args, run, tools):
    require(args == ['--disposable-offline-vm', '/opt/savrion-check/a/Savrion'],
            'No launch. See NATIVE.md for the isolated guest procedure.')
    require(sys.platform == 'linux', 'Use a disposable Linux VM.')
    guard(sys.platform, os.getuid(), os.environ, set(os.listdir('/sys/class/net')))
    check_vm()
    folder = Path(args[1])
    check_package(folder)
    for binary in [folder / 'savrion', folder / 'savrion-engine', folder / 'savrion-dictation',
                   *(Path('/usr/bin') / tool for tool in tools)]:
        require(binary.is_file() and os.access(binary, os.X_OK), 'Check executables in the VM.')
    previous = os.umask(0o077)
    try:
        with tempfile.TemporaryDirectory(dir='/tmp', prefix='sav-') as name:
            run(folder, Path(name))
    finally:
        os.umask(previous)


if __name__ == '__main__':
    try:
        main(sys.argv[1:])
    except Stop as error:
        sys.exit(str(error))
    except (OSError, RuntimeError, ValueError, sp.SubprocessError):
        sys.exit('Wayland trial failed. Check VM, package, Sway and engine readiness.')
    print('A native Wayland window stayed visible with its engine connected for five seconds.')
