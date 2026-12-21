"""Synthetic X11 recovery. A process launch fails the test."""
from pathlib import Path
import subprocess
import unittest
from unittest.mock import Mock, patch

import smoke_x11 as x


class Recovery(unittest.TestCase):
    def setUp(self):
        guard = patch.object(subprocess, 'Popen', side_effect=AssertionError('unexpected process'))
        self.addCleanup(guard.stop)
        self.addCleanup(guard.start().assert_not_called)

    def test_only_the_original_savrion_window_is_queried(self):
        reply = subprocess.CompletedProcess([], 0, b'724\n', b'')
        with patch.object(x.sp, 'run', return_value=reply) as query:
            settings = dict(env={}, cwd=Path('/test'))
            self.assertTrue(x.mapped(37, settings))
            self.assertEqual(query.call_args.args[0], [
                '/usr/bin/xdotool', 'search', '--all', '--onlyvisible', '--pid', '37', '--name', '(^| - )Savrion$'])
            self.assertEqual(query.call_args.kwargs['timeout'], 4)
            reply.returncode, reply.stdout = 1, b''
            self.assertFalse(x.mapped(37, settings))
            for code, output, error in [(1,b'',b'connection failed'), (0,b'',b''), (0,b'1 2',b''),
                                        (0,b'bad',b''), (2,b'',b'')]:
                reply.returncode, reply.stdout, reply.stderr = code, output, error
                with self.assertRaises(x.Stop):
                    x.mapped(37, settings)

    def test_relaunch_order_and_quiet_launch_stays_hidden(self):
        child = Mock(pid=31)
        folder = Path('/test')
        with patch.object(x, 'wait') as wait, patch.object(x.sp, 'run') as run:
            x.recover(folder, child, {}, ())
        self.assertEqual([c.args[-1] for c in wait.call_args_list], [False, False, True])
        self.assertTrue(all(c.args[0] is child for c in wait.call_args_list))
        self.assertEqual([c.args[0] for c in run.call_args_list],
                         [[folder/'savrion','--fake','--tray'], [folder/'savrion','--fake']])
        self.assertTrue(all(c.kwargs['check'] and c.kwargs['timeout'] == 10 for c in run.call_args_list))

    def test_initially_visible_or_dead_children_fail(self):
        child = Mock(pid=42)
        child.poll.return_value = None
        with patch.object(x, 'mapped', return_value=True), patch.object(x, 'attached', return_value=True):
            with self.assertRaises(x.Stop):
                x.wait(child, {}, (), False)
            display = Mock()
            display.poll.return_value = 1
            with self.assertRaises(x.Stop):
                x.wait(child, {}, (display,), True)
            child.poll.return_value = 1
            with self.assertRaises(x.Stop):
                x.wait(child, {}, (), True)

    def test_visible_timer_resets_when_engine_disconnects(self):
        child = Mock(pid=42)
        child.poll.return_value = None
        with patch.object(x, 'mapped', return_value=True), \
                patch.object(x, 'attached', side_effect=[True,False,True,True,True,True,True,True]) as connected, \
                patch.object(x.time, 'monotonic', side_effect=range(16)), patch.object(x.time, 'sleep'):
            x.wait(child, {}, (), True)
        self.assertEqual(connected.call_count, 8)

    def test_no_connection_times_out(self):
        child = Mock(pid=42)
        child.poll.return_value = None
        with patch.object(x, 'mapped', return_value=False), patch.object(x, 'attached', return_value=False), \
                patch.object(x.time, 'monotonic', side_effect=[0, 1, 90]), patch.object(x.time, 'sleep'):
            with self.assertRaises(x.Stop):
                x.wait(child, {}, (), False)

    def test_private_environment_and_cleanup_on_failure(self):
        child, display, bus = Mock(), Mock(), Mock()
        home, folder = Path('/tmp/synthetic'), Path('/package')
        with patch.object(Path, 'mkdir'), patch.object(x, 'private_display', return_value=(
                {'DISPLAY': ':99', 'SAVRION_DATA': str(home/'profile')}, display, bus)) as private, \
                patch.object(x.sp, 'Popen', return_value=child) as launch, \
                patch.object(x, 'recover', side_effect=x.Stop('failed')), \
                patch.object(x, 'stop') as stop, patch.object(x.sp, 'run') as run:
            with self.assertRaises(x.Stop):
                x.first_open(folder, home)
        env = private.call_args.args[2]
        self.assertFalse(set(env) & {'DISPLAY','SWAYSOCK','WAYLAND_DISPLAY','DBUS_SESSION_BUS_ADDRESS'})
        self.assertEqual(env['SAVRION_DATA'], str(home/'profile'))
        self.assertEqual(env['SAVRION_POS'], '-6000,60')
        self.assertEqual(launch.call_args.args[0], [folder/'savrion','--fake','--tray'])
        stop.assert_called_once_with(child)
        self.assertEqual(run.call_args.args[0], [folder/'savrion-engine','--stop'])
        self.assertEqual(run.call_args.kwargs['env'], launch.call_args.kwargs['env'])

    def test_explicit_trial_and_common_guard_required(self):
        with patch.object(x, 'first_open') as start:
            for args in ([], ['/tmp/app'], ['--disposable-offline-vm', '/tmp/app']):
                with self.assertRaises(x.Stop):
                    x.main(args)
            start.assert_not_called()
        with patch.object(x, 'trial') as trial:
            x.main(['request'])
            trial.assert_called_once_with(['request'], x.first_open, ('Xvfb', 'dbus-daemon', 'xdotool'))

    def test_private_display_uses_fresh_authority_and_no_tcp(self):
        home, stack = Path('/tmp/fixture'), Mock()
        screen, bus = Mock(), Mock()
        screen.stdout.fileno.return_value = 31
        with patch.object(x, 'service', side_effect=[screen, bus]) as service, \
                patch.object(x.secrets, 'token_bytes', return_value=b'0'*16), \
                patch.object(Path, 'write_bytes') as authority, patch.object(Path, 'is_socket', return_value=True), \
                patch.object(x.selectors, 'DefaultSelector'), patch.object(x.os, 'read', return_value=b'84\n'):
            env, server, private_bus = x.private_display(stack, home, x.environment(home))
        authority.assert_called_once()
        self.assertIs(server, screen)
        self.assertIs(private_bus, bus)
        self.assertEqual(env['DISPLAY'], ':84')
        self.assertEqual(env['XAUTHORITY'], str(home/'display'))
        self.assertEqual(env['DBUS_SESSION_BUS_ADDRESS'], 'unix:path=' + str(home/'bus'))
        args = service.call_args_list[0].args[3]
        self.assertEqual(args[args.index('-nolisten') + 1], 'tcp')
        self.assertEqual(args[args.index('-auth') + 1], home/'display')
        self.assertNotIn('-ac', args)
