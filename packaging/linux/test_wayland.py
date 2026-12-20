"""Synthetic compositor and kernel records only. No desktop or process is launched."""
import unittest
from unittest.mock import patch
from pathlib import Path, PurePosixPath

from smoke_wayland import connected, environment, visible


class FirstOpen(unittest.TestCase):
    def test_require_the_native_savrion_window_including_floating_layouts(self):
        view = dict(pid=42, name='Savrion', visible=True, shell='xdg_shell')
        tree = {'nodes': [{'floating_nodes': [view]}]}
        self.assertTrue(visible(tree, 42))
        for field, value in [('pid', 12), ('name', 'Dialog'), ('visible', False),
                             ('shell', 'xwayland'), ('shell', None)]:
            with self.subTest(field=field):
                self.assertFalse(visible({'nodes': [{**view, field: value}]}, 42))

    def test_address_must_be_connected_in_this_profile(self):
        key = PurePosixPath('/tmp/test/data/engine.sock')
        row = b'123: 2 0 0 0001 03 111 /tmp/test/data/engine.sock'
        self.assertTrue(connected([row], key))
        self.assertFalse(connected([row.replace(b' 03 ', b' 01 '), row + b'2', b''], key))

    def test_no_access_to_existing_displays_or_user_directories(self):
        home = Path('/tmp/isolated')
        with patch.dict('os.environ', dict(DISPLAY=':0', WAYLAND_DISPLAY='existing',
                                          SWAYSOCK='host', HOME='/home/real',
                                          DBUS_SESSION_BUS_ADDRESS='host')):
            env = environment(home)
        for name in ['DISPLAY', 'WAYLAND_DISPLAY', 'SWAYSOCK', 'DBUS_SESSION_BUS_ADDRESS']:
            self.assertNotIn(name, env)
        self.assertEqual(env['HOME'], str(home))
        self.assertEqual(env['SAVRION_DATA'], str(home / 'data'))
        self.assertEqual(env['XDG_RUNTIME_DIR'], str(home / 'runtime'))
        self.assertEqual(env['GDK_BACKEND'], 'wayland')
        self.assertEqual(env['WLR_BACKENDS'], 'headless')


if __name__ == '__main__':
    unittest.main()
