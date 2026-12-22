"""The menu entry that the AppImage and the .tar.gz make for one user."""
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest

HERE = Path(__file__).resolve().parent


def started(entry):
    """The program an entry starts, read as the desktop entry standard says: first the text, then the quotes."""
    line = next(x[5:] for x in entry.splitlines() if x.startswith('Exec='))
    value = re.sub(r'\\(.)', lambda m: {'s': ' ', 'n': '\n', 't': '\t', 'r': '\r'}.get(m[1], m[1]), line)
    assert value[0] == value[-1] == '"' and not re.search(r'(?<!\\)(?:\\\\)*["`$]', value[1:-1]), value
    return re.sub(r'\\(["`$\\])', r'\1', value[1:-1]).replace('%%', '%')


@unittest.skipUnless(os.name == 'posix' and shutil.which('readlink'), 'needs a Unix shell')
class Menu(unittest.TestCase):
    def setUp(self):
        self.top = Path(tempfile.mkdtemp(prefix='savrion menu '))
        self.addCleanup(shutil.rmtree, self.top)
        self.home = self.top / 'home'
        self.home.mkdir()
        self.entry = self.home / '.local/share/applications/dev.savrion.desktop'
        self.icon = self.home / '.local/share/icons/hicolor/256x256/apps/dev.savrion.png'

    def run_it(self, *command, **more):
        return subprocess.run(command, env={'HOME': str(self.home), 'PATH': os.environ['PATH'], **more},
                              stdin=subprocess.DEVNULL, capture_output=True, text=True)

    def folder(self, name):
        place = self.top / name
        place.mkdir()
        shutil.copyfile(HERE / 'menu.sh', place / 'add-to-menu')
        (place / 'savrion').write_text('#!/bin/sh\n')
        (place / 'savrion').chmod(0o755)
        (place / 'savrion.png').write_bytes(b'picture')
        return place

    def test_a_folder_with_any_name_starts_from_the_menu_and_leaves_it_again(self):
        for name in ['Savrion', 'My apps', 'a "b" $HOME `id` 100% \\ done']:
            place = self.folder(name)
            done = self.run_it('sh', str(place / 'add-to-menu'))
            self.assertEqual(done.returncode, 0, done.stderr)
            self.assertEqual(started(self.entry.read_text()), str(place / 'savrion'))
            self.assertEqual(self.icon.read_bytes(), b'picture')
            if shutil.which('desktop-file-validate'):
                self.assertEqual(self.run_it('desktop-file-validate', str(self.entry)).stdout, '')
            self.assertEqual(self.run_it('sh', str(place / 'add-to-menu'), '--remove').returncode, 0)
            self.assertFalse(self.entry.exists() or self.icon.exists())

    def test_it_writes_nothing_without_the_program_or_with_a_word_it_does_not_know(self):
        place = self.folder('Savrion')
        self.assertEqual(self.run_it('sh', str(place / 'add-to-menu'), '--help').returncode, 2)
        (place / 'savrion').unlink()
        self.assertEqual(self.run_it('sh', str(place / 'add-to-menu')).returncode, 1)
        self.assertEqual(list(self.home.iterdir()), [])

    def test_the_appimage_names_itself_and_not_its_temporary_folder(self):
        inside = self.top / 'mount'
        lib = inside / 'usr/lib/savrion'
        lib.mkdir(parents=True)
        shutil.copyfile(HERE / 'menu.sh', lib / 'add-to-menu')
        shutil.copyfile(HERE / 'AppRun', inside / 'AppRun')
        (inside / 'dev.savrion.png').write_bytes(b'picture')
        image = self.top / 'Savrion linux.AppImage'
        image.write_bytes(b'image')
        image.chmod(0o755)
        run = lambda *a, **more: self.run_it('sh', str(inside / 'AppRun'), *a, APPDIR=str(inside), **more)
        self.assertEqual(run('--add-to-menu').returncode, 1)
        done = run('--add-to-menu', APPIMAGE=str(image))
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(started(self.entry.read_text()), str(image))
        self.assertEqual(run('--remove-from-menu', APPIMAGE=str(image)).returncode, 0)
        self.assertFalse(self.entry.exists())


if __name__ == '__main__':
    unittest.main()
