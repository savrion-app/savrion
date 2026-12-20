"""Use the adjacent trial harness copy, refusing process starts throughout."""
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import smoke_wayland as workflow


def entry(folder):
    return ('[Desktop Entry]\nType=Application\nName=Savrion\nComment=Work with coding agents\n'
            f'Exec="{folder.as_posix()}/savrion"\nIcon={folder.as_posix()}/savrion.png\n'
            'Terminal=false\nCategories=Development;\n').encode()


class PackagePaths(unittest.TestCase):
    def setUp(self):
        guard = patch.object(subprocess, 'Popen', side_effect=AssertionError('unexpected process'))
        self.addCleanup(guard.stop)
        self.addCleanup(guard.start().assert_not_called)
        tmp = tempfile.TemporaryDirectory(dir=Path(__file__).parent)
        self.addCleanup(tmp.cleanup)
        self.folder = Path(tmp.name).resolve() / 'Équipe 4'
        self.folder.mkdir()
        for name in workflow.FILES:
            (self.folder / name).write_bytes(b'fixture')
        self.desktop = self.folder / 'dev.savrion.desktop'
        self.desktop.write_bytes(entry(self.folder))

    def test_existing_paths_work(self):
        workflow.check_package(self.folder)

    def test_relocated_package_is_refused(self):
        self.desktop.write_bytes(entry(self.folder.parent / 'old'))
        with self.assertRaises(ValueError):
            workflow.check_package(self.folder)

    def test_wrong_icon_duplicate_action_and_oversize_are_refused(self):
        original = entry(self.folder)
        for value in (original.replace(b'/savrion.png', b'/old.png'),
                      original + b'Exec=other\n', original + b' ' * 65536):
            self.desktop.write_bytes(value)
            with self.assertRaises(ValueError):
                workflow.check_package(self.folder)

    def test_extra_file_blocks_the_package(self):
        (self.folder / 'unexpected.txt').write_bytes(b'fixture')
        with self.assertRaises(ValueError):
            workflow.check_package(self.folder)

    def test_shared_directories_and_special_files_are_refused(self):
        for uid, mode, directory, accepted in (
            (10, 0o40700, True, True), (0, 0o40755, True, True),
            (10, 0o40775, True, False), (20, 0o40755, True, False),
            (10, 0o120777, True, False), (10, 0o100755, False, True),
            (0, 0o104755, False, False), (10, 0o102755, False, False),
            (10, 0o100777, False, False), (10, 0o120777, False, False)):
            self.assertEqual(workflow.trusted(10, uid, mode, directory), accepted)
