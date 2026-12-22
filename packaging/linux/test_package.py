"""Synthetic inputs only. No package is launched or installed."""
import json
import os
import struct
from pathlib import Path
import tempfile
import unittest

from package import check_ui, dependencies, inventory, linux_texts, package

CRATES_IO = 'registry+https://github.com/rust-lang/crates.io-index'


class ThisRepository(unittest.TestCase):
    def test_the_interface_list_is_that_of_the_lock_file(self):
        root = Path(__file__).resolve().parents[2]
        reviewed = inventory((root / 'THIRD_PARTY.md').read_text(encoding='utf8'))
        check_ui(root, reviewed['Interface'])
        self.assertIn('pdfjs-dist', [name for name, _ in reviewed['Interface']])


class LinuxNotices(unittest.TestCase):
    def test_exact_locked_workspace_texts(self):
        packaging = Path(__file__).resolve().parents[1]
        dl = linux_texts(packaging, 'dlopen2 0.8.2 MIT')
        self.assertEqual(len(dl), 1)
        self.assertIn('OpenByte', dl[0])
        self.assertEqual(linux_texts(packaging, 'dlopen2_derive 0.4.3 MIT'), dl)
        mit, apache = linux_texts(packaging, 'libappindicator-sys 0.10.0 Apache-2.0 OR MIT')
        self.assertIn('Tauri Apps Contributors', mit)
        self.assertIn('Apache License', apache)
        self.assertFalse(linux_texts(packaging, 'dlopen2 0.8.3 MIT'))
        self.assertFalse(linux_texts(packaging, 'dlopen2 0.8.2 Apache-2.0'))

    def test_missing_or_changed_text_fails(self):
        with tempfile.TemporaryDirectory() as area:
            folder = Path(area)
            (folder / 'attribution').mkdir()
            with self.assertRaises(FileNotFoundError):
                linux_texts(folder, 'dlopen2 0.8.2 MIT')
            (folder / 'attribution/dlopen2.txt').write_text('different', encoding='utf8')
            with self.assertRaisesRegex(ValueError, 'Unexpected licence text'):
                linux_texts(folder, 'dlopen2 0.8.2 MIT')


class DirectoryTests(unittest.TestCase):
    def setUp(self):
        area = tempfile.TemporaryDirectory(dir=Path(__file__).resolve().parent)
        self.addCleanup(area.cleanup)
        self.root = root = Path(area.name)
        self.out = root / 'Équipe 4' / 'Savrion beta'
        self.out.parent.mkdir()
        self.bin = root / 'release'
        self.bin.mkdir()
        self.meta = root / 'metadata.json'
        self.graph = {'packages': [], 'resolve': {'nodes': []}, 'workspace_members': ['savrion', 'engine', 'dictation']}
        text = '### Rust\n\n**In the Mac and Linux app: 2**\n'
        for name in ['savrion', 'engine', 'dictation', 'webkit2gtk', 'transcribe-cpp-sys', 'test-only']:
            folder = root / (name + '-1.0.0')
            folder.mkdir()
            local = name in self.graph['workspace_members']
            self.graph['packages'].append(dict(name=name, id=name, source=None if local else CRATES_IO,
                version='1.0.0', license='MIT', manifest_path=str(folder / 'Cargo.toml')))
            deps = []
            if name == 'savrion':
                deps = [dict(pkg='webkit2gtk', dep_kinds=[dict(kind=None)]),
                        dict(pkg='test-only', dep_kinds=[dict(kind='dev')])]
            if name == 'dictation':
                deps = [dict(pkg='transcribe-cpp-sys', dep_kinds=[dict(kind=None)])]
            self.graph['resolve']['nodes'].append(dict(id=name, deps=deps))
        (root / 'webkit2gtk-1.0.0/LICENSE').write_text('Linux component', encoding='utf8')
        (root / 'LICENSE').write_text('app licence', encoding='utf8')
        for inside in ('', 'ggml', 'src/third_party/miniz', 'src/third_party/silero_vad'):
            folder = root / 'transcribe-cpp-sys-1.0.0' / inside
            folder.mkdir(parents=True, exist_ok=True)
            (folder / 'LICENSE').write_text(f'speech component {inside}', encoding='utf8')
        (root / 'packaging/attribution').mkdir(parents=True)
        (root / 'packaging/attribution/transcribe-cpp.txt').write_text('speech credits', encoding='utf8')
        (root / 'packaging/notices.txt').write_text('icon notice', encoding='utf8')
        (root / 'THIRD_PARTY.md').write_text(text + '| [webkit2gtk](example) 1.0.0 | MIT |\n'
            + '| [transcribe-cpp-sys](example) 1.0.0 | MIT |\n'
            + '### Interface\n**In the Windows app: 1**\n| [react](example) 2.0.0 | MIT |\n', encoding='utf8')
        react = root / 'ui/node_modules/react'
        react.mkdir(parents=True)
        (root / 'ui/package-lock.json').write_text(json.dumps({'packages': {
            '': {}, 'node_modules/react': {'version': '2.0.0', 'license': 'MIT'},
            'node_modules/dev': {'version': '1.0.0', 'license': 'MIT', 'dev': True},
        }}), encoding='utf8')
        (react / 'package.json').write_text('{"name":"react","version":"2.0.0"}', encoding='utf8')
        (react / 'LICENSE').write_text('interface component', encoding='utf8')
        self.icon = root / 'apps/desktop/icons/icon.png'
        self.icon.parent.mkdir(parents=True)
        self.icon.write_bytes((Path(__file__).resolve().parents[2] / 'apps/desktop/icons/icon.png').read_bytes())
        for name in ('savrion', 'savrion-engine', 'savrion-dictation'):
            h = bytearray(64)
            h[:7] = b'\x7fELF\x02\x01\x01'
            h[16:20] = b'\x03\0\x3e\0'
            struct.pack_into('<IQQ', h, 20, 1, 0x400000 + 120, 64)
            struct.pack_into('<HHH', h, 52, 64, 56, 1)
            size = 120 + len(name)
            segment = struct.pack('<IIQQQQQQ', 1, 5, 0, 0x400000, 0, size, size, 4096)
            (self.bin / name).write_bytes(h + segment + name.encode())
        (self.bin / 'private.txt').write_text('unrelated')

    def build(self):
        self.meta.write_text(json.dumps(self.graph), encoding='utf8')
        package(self.root, self.bin, self.meta, self.out)

    def test_self_contained_folder(self):
        self.build()
        self.assertEqual({f.name for f in self.out.iterdir()},
            {'savrion', 'savrion-engine', 'savrion-dictation', 'LICENSE.txt', 'third-party.txt', 'THIRD_PARTY.md',
             'dev.savrion.desktop', 'savrion.png'})
        for name in ('savrion', 'savrion-engine', 'savrion-dictation'):
            self.assertEqual((self.out / name).read_bytes(), (self.bin / name).read_bytes())
            if os.name == 'posix':
                self.assertEqual((self.out / name).stat().st_mode & 0o777, 0o755)
        entry = (self.out / 'dev.savrion.desktop').read_text(encoding='utf8').splitlines()
        self.assertIn(f'Exec="{self.out.as_posix()}/savrion"', entry)
        self.assertIn(f'Icon={self.out.as_posix()}/savrion.png', entry)
        self.assertIn('Terminal=false', entry)
        self.assertEqual((self.out / 'savrion.png').read_bytes(), self.icon.read_bytes())
        self.assertEqual((self.out / 'LICENSE.txt').read_text(), 'app licence')
        notices = (self.out / 'third-party.txt').read_text(encoding='utf8')
        for part in ('icon notice', 'Linux component', 'interface component', 'speech component ggml',
                     'speech component src/third_party/miniz', 'speech component src/third_party/silero_vad',
                     'speech credits'):
            self.assertIn(part, notices)
        self.assertNotIn(str(self.root), notices)
        self.assertNotIn('test-only', notices)

    def test_linux_workspace_licences_reach_the_package_only_for_exact_versions(self):
        labels = {
            'dlopen2 0.8.2 MIT': ('dlopen2.txt',),
            'dlopen2_derive 0.4.3 MIT': ('dlopen2.txt',),
            'libappindicator-sys 0.10.0 Apache-2.0 OR MIT': (
                'libappindicator-mit.txt', 'libappindicator-apache.txt'),
        }
        source = Path(__file__).resolve().parents[1] / 'attribution'
        copies = self.root / 'packaging/attribution'
        copies.mkdir(exist_ok=True)
        rows, expected = [], []
        for label, files in labels.items():
            name, version, licence = label.split(' ', 2)
            folder = self.root / name
            folder.mkdir()  # The published crate omits its workspace licence.
            self.graph['packages'].append(dict(name=name, id=name, source=CRATES_IO,
                version=version, license=licence, manifest_path=str(folder / 'Cargo.toml')))
            self.graph['resolve']['nodes'].append(dict(id=name, deps=[]))
            self.graph['resolve']['nodes'][0]['deps'].append(dict(pkg=name, dep_kinds=[dict(kind=None)]))
            rows.append(f'| [{name}](example) {version} | {licence} |\n')
            parts = [label, f'Source: https://crates.io/crates/{name}/{version}']
            for filename in files:
                (copies / filename).write_bytes((source / filename).read_bytes())
                parts.append((source / filename).read_text(encoding='utf8'))
            expected.append('\n\n'.join(parts))
        manifest = self.root / 'THIRD_PARTY.md'
        inventory = manifest.read_text(encoding='utf8').replace('Linux app: 2', 'Linux app: 5')
        inventory = inventory.replace('### Interface', ''.join(rows) + '### Interface')
        manifest.write_text(inventory, encoding='utf8')
        self.build()
        notices = (self.out / 'third-party.txt').read_text(encoding='utf8')
        for section in expected:
            self.assertIn(section, notices)

        # Even updating the reviewed list cannot reuse a previous release's text.
        self.out = self.out.with_name('changed')
        next(p for p in self.graph['packages'] if p['name'] == 'dlopen2')['version'] = '0.8.3'
        manifest.write_text(inventory.replace('0.8.2', '0.8.3'), encoding='utf8')
        with self.assertRaisesRegex(ValueError, r'Missing licence text for dlopen2 0\.8\.3 MIT'):
            self.build()
        self.assertFalse(self.out.exists())

    def test_engine_must_not_be_another_copy_of_the_window(self):
        (self.bin / 'savrion-engine').write_bytes((self.bin / 'savrion').read_bytes())
        with self.assertRaisesRegex(ValueError, 'identical'):
            self.build()
        self.assertFalse(self.out.exists())

    def test_speech_program_must_be_there_and_be_its_own(self):
        speech = self.bin / 'savrion-dictation'
        speech.write_bytes((self.bin / 'savrion-engine').read_bytes())
        with self.assertRaisesRegex(ValueError, 'identical'):
            self.build()
        speech.unlink()
        with self.assertRaises(FileNotFoundError):
            self.build()
        self.assertFalse(self.out.exists())

    def test_speech_needs_its_recogniser_and_the_licences_inside(self):
        (self.root / 'transcribe-cpp-sys-1.0.0/ggml/LICENSE').unlink()
        with self.assertRaisesRegex(ValueError, 'Missing licence text inside transcribe-cpp-sys'):
            self.build()
        self.graph['resolve']['nodes'][2]['deps'] = []
        with self.assertRaisesRegex(ValueError, 'recogniser'):
            self.build()
        self.assertFalse(self.out.exists())

    def test_existing_folder_untouched(self):
        self.out.mkdir()
        marker = self.out / 'savrion'
        marker.write_text('leave me')
        with self.assertRaises(FileExistsError):
            self.build()
        self.assertEqual(marker.read_text(), 'leave me')
        self.assertEqual(len(list(self.out.iterdir())), 1)

    def test_reject_unsafe_desktop_paths(self):
        for leaf in ('bad\nExec=other', 'bad%f', 'bad=path', '$HOME', '`cmd`', 'a"b'):
            self.out = self.root / leaf
            with self.assertRaises(ValueError):
                self.build()

    def test_truncated_engine_cannot_be_packaged(self):
        engine = self.bin / 'savrion-engine'
        body = engine.read_bytes()
        for length in (64, 119, len(body) - 1):
            with self.subTest(length=length):
                engine.write_bytes(body[:length])
                with self.assertRaisesRegex(ValueError, 'x86-64'):
                    self.build()
                self.assertFalse(self.out.exists())

    def test_truncated_data_segment_after_valid_entry(self):
        desktop = self.bin / 'savrion'
        body = bytearray(desktop.read_bytes())
        struct.pack_into('<H', body, 56, 2)
        struct.pack_into('<Q', body, 24, 0x400000 + 176)
        struct.pack_into('<QQ', body, 96, len(body) + 56, len(body) + 56)
        data = struct.pack('<IIQQQQQQ', 1, 6, 4096, 0x401000, 0, 8, 8, 4096)
        desktop.write_bytes(body[:120] + data + body[120:])
        with self.assertRaisesRegex(ValueError, 'x86-64'):
            self.build()
        self.assertFalse(self.out.exists())

    def test_engine_needs_executable_file_bytes_at_entry(self):
        engine = self.bin / 'savrion-engine'
        body = engine.read_bytes()
        for offset, value in ((68, 4), (24, len(body)), (56, 0)):
            with self.subTest(offset=offset):
                engine.write_bytes(body[:offset] + bytes([value]) + body[offset + 1:])
                with self.assertRaisesRegex(ValueError, 'x86-64'):
                    self.build()
                self.assertFalse(self.out.exists())

    def test_wrong_platform_or_missing_engine(self):
        engine = self.bin / 'savrion-engine'
        for body in (b'MZ', b'\x7fELF', engine.read_bytes().replace(b'\x3e\x00', b'\xb7\x00')):
            engine.write_bytes(body)
            with self.assertRaises(ValueError):
                self.build()
            self.assertFalse(self.out.exists())
        engine.unlink()
        with self.assertRaises(FileNotFoundError):
            self.build()
        self.assertFalse(self.out.exists())

    def test_reject_incomplete_licences(self):
        (self.root / 'webkit2gtk-1.0.0/LICENSE').unlink()
        with self.assertRaisesRegex(ValueError, 'webkit2gtk'):
            self.build()
        self.assertFalse(self.out.exists())

    def test_only_normal_edges_reach_the_notices_and_shared_dependencies_appear_once(self):
        desktop, engine = self.graph['resolve']['nodes'][:2]
        desktop['deps'][0]['dep_kinds'] = [dict(kind='build'), dict(kind=None)]
        desktop['deps'].append(dict(pkg='build-only', dep_kinds=[dict(kind='build')]))
        # A build-only and a dev-only edge must not pull in files from those packages.
        self.build()
        first = (self.out / 'third-party.txt').read_text(encoding='utf8')
        self.assertEqual(first.count('Linux component'), 1)
        engine['deps'].append(dict(pkg='webkit2gtk', dep_kinds=[dict(kind=None)]))
        self.out = self.out.with_name('shared')
        self.build()
        self.assertEqual(first, (self.out / 'third-party.txt').read_text(encoding='utf8'))

    def test_only_crates_io_can_receive_a_crates_io_source_link(self):
        sources = [None, 'git+https://example.invalid/repo', 'registry+https://example.invalid',
                   CRATES_IO + '/other']
        for index, source in enumerate(sources):
            with self.subTest(source=source):
                self.out = self.out.with_name(f'source-{index}')
                self.graph['packages'][3]['source'] = source
                with self.assertRaises(ValueError):
                    self.build()
                self.assertFalse(self.out.exists())

    def test_linux_graph_rejects_mixed_native_webviews_before_reading_licences(self):
        reviewed = {('webkit2gtk', '1.0.0'): 'MIT', ('transcribe-cpp-sys', '1.0.0'): 'MIT'}
        extra = dict(self.graph['packages'][3], id='extra')
        self.graph['packages'].append(extra)
        self.graph['resolve']['nodes'].append(dict(id='extra', deps=[]))
        self.graph['resolve']['nodes'][1]['deps'].append(dict(pkg='extra', dep_kinds=[dict(kind=None)]))
        for name in ['webview2-com', 'objc2-web-kit']:
            with self.subTest(name=name):
                extra['name'] = name
                reviewed[name, '1.0.0'] = 'MIT'
                with self.assertRaises(ValueError):
                    list(dependencies(self.graph, reviewed))

    def test_two_desktop_members_cannot_replace_the_engine(self):
        self.graph['packages'][1]['name'] = 'savrion'
        with self.assertRaises(ValueError):
            self.build()
        self.assertFalse(self.out.exists())

    def test_reject_other_platform_graph(self):
        self.graph['resolve']['nodes'][0]['deps'] = []
        with self.assertRaises(ValueError):
            self.build()
        self.assertFalse(self.out.exists())

    def test_reject_stale_interface_packages(self):
        (self.root / 'ui/node_modules/react/package.json').write_text('{"name":"react","version":"1"}')
        with self.assertRaisesRegex(ValueError, 'react'):
            self.build()
        self.assertFalse(self.out.exists())

    def test_reject_incomplete_package_inventory(self):
        manifest = self.root / 'THIRD_PARTY.md'
        manifest.write_text(manifest.read_text().replace('Windows app: 1', 'Windows app: 2'))
        with self.assertRaisesRegex(ValueError, 'inventory'):
            self.build()
        self.assertFalse(self.out.exists())

    def test_reject_unreviewed_rust_licence(self):
        self.graph['packages'][3]['license'] = 'unknown'
        with self.assertRaisesRegex(ValueError, 'Unreviewed Rust dependency'):
            self.build()
        self.assertFalse(self.out.exists())

    def test_reject_mismatch_between_ui_lock_and_reviewed_list(self):
        (self.root / 'ui/package-lock.json').write_text(json.dumps({'packages': {
            '': {}, 'node_modules/react': {'version': '2.0.0', 'license': 'MIT'},
            'node_modules/react-dom': {'version': '2.0.0', 'license': 'MIT'},
        }}), encoding='utf8')
        with self.assertRaisesRegex(ValueError, 'lock'):
            self.build()
        self.assertFalse(self.out.exists())

    def test_reject_broken_icon_before_creating_folder(self):
        png = self.icon.read_bytes()
        damaged = bytearray(png)
        damaged[damaged.index(b'IDAT') + 4] ^= 1
        for sample in (png[:26], png[:-12], damaged):
            with self.subTest(length=len(sample)):
                self.out = self.out.with_name(f'bad-icon-{len(sample)}')
                self.icon.write_bytes(sample)
                with self.assertRaisesRegex(ValueError, 'PNG'):
                    self.build()
                self.assertFalse(self.out.exists())

    def test_reject_missing_icon(self):
        self.icon.unlink()
        with self.assertRaises(FileNotFoundError):
            self.build()
        self.assertFalse(self.out.exists())


if __name__ == '__main__':
    unittest.main()
