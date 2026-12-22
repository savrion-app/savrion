"""Offline Wayland guard tests using synthetic host and package facts."""
from contextlib import ExitStack
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import smoke_wayland as app

PACKAGE = '/opt/savrion-check/a/Savrion'
ARGS = ['--disposable-offline-vm', PACKAGE]


class Guard(unittest.TestCase):
    def setUp(self):
        stack = ExitStack()
        self.addCleanup(stack.close)
        override = lambda *a, **kw: stack.enter_context(patch.object(*a, **kw))
        spawn = override(subprocess, 'Popen', side_effect=AssertionError('unexpected process'))
        self.addCleanup(spawn.assert_not_called)
        override(sys, 'platform', 'linux')
        self.owner = override(os, 'getuid', create=True, return_value=1000)
        self.interfaces = override(os, 'listdir', return_value=['lo'])
        self.detect = override(subprocess, 'run', return_value=subprocess.CompletedProcess([], 0))
        self.temp = override(tempfile, 'TemporaryDirectory', side_effect=AssertionError('unsafe start'))
        override(os, 'environ', {})

    def test_old_command_cannot_start_on_a_host_desktop(self):
        os.environ['WAYLAND_DISPLAY'] = 'host'
        with patch.object(sys, 'argv', [app.__file__, PACKAGE]), \
                patch.object(Path, 'resolve', return_value=Path(PACKAGE)), \
                patch.object(Path, 'is_file', return_value=True), patch.object(os, 'access', return_value=True):
            with self.assertRaises(SystemExit) as caught:
                runpy.run_path(app.__file__, run_name='__main__')
            self.assertTrue(caught.exception.code)
        self.detect.assert_not_called()
        self.temp.assert_not_called()

    def test_only_explicit_expected_package(self):
        for args in ([], ARGS[:1], ARGS + ['extra'], [ARGS[0], PACKAGE + '/..'], [ARGS[0], '/tmp/app']):
            with self.assertRaises(app.Stop):
                app.main(args)
        self.detect.assert_not_called()

    def test_inherited_session_is_refused_before_vm_probe(self):
        for key in ('DISPLAY', 'WAYLAND_DISPLAY', 'SWAYSOCK', 'XAUTHORITY', 'DBUS_SESSION_BUS_ADDRESS'):
            with patch.dict(os.environ, {key: ''}), self.assertRaises(app.Stop):
                app.main(ARGS)
        self.detect.assert_not_called()

    def test_root_nonlinux_and_networked_guests_are_refused(self):
        with patch.object(sys, 'platform', 'win32'), self.assertRaises(app.Stop):
            app.main(ARGS)
        self.owner.return_value = 0
        with self.assertRaises(app.Stop):
            app.main(ARGS)
        self.owner.return_value = 1000
        for devices in ([], ['lo', 'eth0']):
            self.interfaces.return_value = devices
            with self.assertRaises(app.Stop):
                app.main(ARGS)
        self.detect.assert_not_called()

    def test_probe_failure_prevents_package_access(self):
        self.detect.return_value = subprocess.CompletedProcess([], 1)
        with patch.object(app, 'check_package') as check, self.assertRaises(app.Stop):
            app.main(ARGS)
        check.assert_not_called()
        self.assertEqual(self.detect.call_args.args[0], ['/usr/bin/systemd-detect-virt', '--vm', '--quiet'])
        self.assertEqual(self.detect.call_args.kwargs['env'], {'PATH': '/usr/bin:/bin'})

    def test_detector_unavailable_or_stalled_never_starts_sway(self):
        for error in (FileNotFoundError(), subprocess.TimeoutExpired('detector', 5)):
            self.detect.side_effect = error
            with patch.object(app, 'check_package') as check, self.assertRaises(type(error)):
                app.main(ARGS)
            check.assert_not_called()
        self.temp.assert_not_called()

    def test_package_rejection_prevents_start(self):
        with patch.object(app, 'check_package', side_effect=ValueError('bad package')) as check, \
                self.assertRaises(ValueError):
            app.main(ARGS)
        check.assert_called_once_with(Path(PACKAGE))
        self.temp.assert_not_called()

    def test_each_required_executable_must_be_present(self):
        for missing in ('savrion', 'savrion-engine', 'savrion-dictation', 'sway', 'swaymsg'):
            with patch.object(app, 'check_package'), patch.object(Path, 'is_file', return_value=True), \
                    patch.object(os, 'access', side_effect=lambda path, mode: path.name != missing), \
                    self.assertRaises(app.Stop):
                app.main(ARGS)
        self.temp.assert_not_called()

    def test_compositor_error_restores_permissions_and_closes_fixture(self):
        self.temp.side_effect = None
        self.temp.return_value.__enter__.return_value = '/tmp/invented'
        with patch.object(app, 'check_package'), patch.object(app, 'first_open', side_effect=RuntimeError()), \
                patch.object(Path, 'is_file', return_value=True), patch.object(os, 'access', return_value=True), \
                patch.object(os, 'umask', return_value=0o022) as mask, self.assertRaises(RuntimeError):
            app.main(ARGS)
        self.temp.return_value.__exit__.assert_called_once()
        self.assertEqual([x.args[0] for x in mask.call_args_list], [0o077, 0o022])

    def test_valid_vm_reaches_only_mocked_compositor(self):
        self.temp.side_effect = None
        self.temp.return_value.__enter__.return_value = '/tmp/invented'
        with patch.object(app, 'check_package') as check, patch.object(app, 'first_open') as start, \
                patch.object(Path, 'is_file', return_value=True), patch.object(os, 'access', return_value=True), \
                patch.object(os, 'umask', return_value=0o022) as mask:
            app.main(ARGS)
        check.assert_called_once_with(Path(PACKAGE))
        start.assert_called_once_with(Path(PACKAGE), Path('/tmp/invented'))
        self.temp.assert_called_once_with(dir='/tmp', prefix='sav-')
        mask.assert_called_with(0o022)
