"""Assemble a private Linux x86-64 folder from trusted local build inputs."""
import argparse
import binascii
import filecmp
import hashlib
import itertools
import json
from pathlib import Path
import re
import shutil
import stat
import struct
import sys


def regular(path):
    info = path.lstat()
    if not stat.S_ISREG(info.st_mode) or not info.st_size:
        raise ValueError(f'Expected a nonempty regular file: {path.name}')
    return path


def text(path):
    value = regular(path).read_text(encoding='utf8')
    if not value.strip():
        raise ValueError(f'Empty text: {path.name}')
    return value


def valid_program(binary):
    h = binary.read(64)
    if (len(h) != 64 or h[:7] != b'\x7fELF\x02\x01\x01' or h[7] not in (0, 3)
            or h[16:18] not in (b'\x02\0', b'\x03\0') or h[18:20] != b'\x3e\0'
            or not any(h[24:32])):
        return False
    version, entry, table = struct.unpack_from('<IQQ', h, 20)
    header_size, stride, count = struct.unpack_from('<HHH', h, 52)
    program = struct.Struct('<IIQQQQQQ')
    size = binary.seek(0, 2)
    if (version != 1 or header_size != len(h) or stride != program.size
            or table < header_size or table + stride * count > size):
        return False
    binary.seek(table)
    executable_entry = False
    for _ in range(count):
        kind, flags, offset, address, _, length, memory, _ = program.unpack(binary.read(stride))
        if kind != 1:  # PT_LOAD
            continue
        if length > memory or offset + length > size:
            return False
        if flags & 1 and address <= entry < address + length:  # PF_X
            executable_entry = True
    return executable_entry


def check_program(path):
    with regular(path).open('rb') as binary:
        if not valid_program(binary):
            raise ValueError(f'{path.name} needs an x86-64 Linux executable')


def inventory(markdown):
    # Keep the reviewed shared UI list. For Rust use actual Linux dependencies
    # rather than assuming that everything grouped with Windows is Windows-only.
    result = {'Rust': {}, 'Interface': {}}
    expected = dict.fromkeys(result, 0)
    section = None
    for line in markdown.splitlines():
        if line.startswith('### '):
            section = line[4:]
        if line.startswith('**Only for building'):
            section = None
        if section not in result:
            continue
        count = re.fullmatch(r'\*\*In the .+ app: (\d+)\*\*', line)
        if count:
            expected[section] += int(count[1])
        row = re.fullmatch(r'\| \[([@a-zA-Z0-9_./-]+)\]\(.+\) ([^ ]+) \| (.+) \|', line)
        if row:
            name, version, license_id = row.groups()
            if not re.fullmatch(r'(?:@[\w.-]+/)?[\w-][\w.-]*', name):
                raise ValueError('Unsafe package name')
            result[section][name, version] = license_id
    if not all(result.values()) or any(len(rows) != expected[key] for key, rows in result.items()):
        raise ValueError('Incomplete package inventory')
    return result


# The fonts and PDF.js are only needed to build, but they end up in the app. The same as in ../licences.mjs.
def in_app(name, record):
    return not record.get('dev') or name.startswith('@fontsource') or name == 'pdfjs-dist'


def check_ui(root, reviewed):
    packages = json.loads(text(root / 'ui/package-lock.json'))['packages']
    locked = {}
    for location, record in packages.items():
        name = location.rsplit('node_modules/', 1)[-1]
        if location and in_app(name, record):
            locked[name, record['version']] = record.get('license')
    if reviewed != locked:
        raise ValueError('UI lock file and inventory disagree')


# What goes into the package, and the workspace members it comes from.
PROGRAMS = ('savrion', 'savrion-engine', 'savrion-dictation')
MEMBERS = ['dictation', 'engine', 'savrion']


def dependencies(graph, reviewed):
    nodes = {n['id']: n for n in graph['resolve']['nodes']}
    packages = {p['id']: p for p in graph['packages']}
    todo = [i for i in graph['workspace_members'] if packages[i]['name'] in MEMBERS]
    if sorted(packages[i]['name'] for i in todo) != MEMBERS:
        raise ValueError('Expected desktop, engine and speech metadata')
    seen = set()
    linux = speech = False
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        todo.extend(d['pkg'] for d in nodes[i]['deps'] if any(k['kind'] is None for k in d['dep_kinds']))
        p = packages[i]
        if i in graph['workspace_members']:
            continue
        name, version = p['name'], p['version']
        license_id = reviewed.get((name, version))
        # The source links and reviewed texts below refer to crates.io releases.
        if p['source'] != 'registry+https://github.com/rust-lang/crates.io-index':
            raise ValueError(f'Unreviewed Rust dependency source: {name} {version}')
        if not license_id or p['license'] != license_id:
            raise ValueError(f'Unreviewed Rust dependency: {name} {version}')
        linux |= name == 'webkit2gtk'
        speech |= name == 'transcribe-cpp-sys'
        if name in ('webview2-com', 'objc2-web-kit'):
            raise ValueError('Use Linux target metadata')
        yield name, version, license_id, Path(p['manifest_path']).parent
    if not linux:
        raise ValueError('No WebKitGTK dependency in Linux build metadata')
    if not speech:
        raise ValueError('No recogniser in the metadata. Use --features dictation/speech')


# Exact entries already reviewed in ../licences.mjs for crates missing their text.
FALLBACK = {
    'alloc-stdlib 0.3.0 BSD-3-Clause': 'alloc-stdlib',
    'ts-rs 12.0.1 MIT': 'ts-rs',
    'ts-rs-macros 12.0.1 MIT': 'ts-rs',
    'adobe-cmap-parser 0.4.1 MIT': 'pdf-parsers',
    'pdf-extract 0.12.1 MIT': 'pdf-parsers',
    'type1-encoding-parser 0.1.1 MIT': 'pdf-parsers',
    'selectors 0.41.0 MPL-2.0': 'MPL-2.0',
}


# Workspace licences at the revisions recorded in the locked crates' .cargo_vcs_info.json.
# https://github.com/OpenByteDev/dlopen2/blob/cc80e4a0a90d499b677fdf7743699b4b3a43a989/LICENSE
# https://github.com/tauri-apps/libappindicator-rs/tree/d9cfa26a20f9f1f91869d0253acd7d5adeda9999
LINUX_TEXTS = {
    'dlopen2 0.8.2 MIT': ('dlopen2.txt',),
    'dlopen2_derive 0.4.3 MIT': ('dlopen2.txt',),
    'libappindicator-sys 0.10.0 Apache-2.0 OR MIT': ('libappindicator-mit.txt', 'libappindicator-apache.txt'),
}
TEXT_HASHES = {
    'dlopen2.txt': '39fa265207450e77c62e90c5594a06c085b655d8374c7ced4bf7894b6bd95dd2',
    'libappindicator-mit.txt': 'eb227437252b2a7a9c1fc342c93ade1f3d7ce38cc6dd754f613db07d53ceff0b',
    'libappindicator-apache.txt': 'a60eea817514531668d7e00765731449fe14d059d3249e0bc93b36de45f759f2',
}


def linux_texts(packaging, label):
    result = []
    for filename in LINUX_TEXTS.get(label, ()):
        contents = text(packaging / 'attribution' / filename)
        if hashlib.sha256(contents.encode('utf8')).hexdigest() != TEXT_HASHES[filename]:
            raise ValueError(f'Unexpected licence text for {label}')
        result.append(contents)
    return result


# Folders in a package with the licence of what it brings along, and credits that only its source files have.
INSIDE = {
    'zstd-sys': ('zstd',),
    'transcribe-cpp-sys': ('ggml', 'src/third_party/miniz', 'src/third_party/silero_vad'),
    'pdfjs-dist': ('cmaps', 'iccs', 'standard_fonts', 'wasm'),
}
# These parts of PDF.js stay out of the app, see ui/pdfframe.ts.
LEFT_OUT = {'pdfjs-dist': 'QUICKJS|LIBERATION'}
ALSO = {'temml': 'temml.txt', '@xterm/xterm': 'xterm.txt', 'transcribe-cpp-sys': 'transcribe-cpp.txt'}


def notices(root, graph, reviewed):
    packaging = root / 'packaging'
    check_ui(root, reviewed['Interface'])
    entries = list(dependencies(graph, reviewed['Rust']))
    for (name, version), license_id in reviewed['Interface'].items():
        folder = root / 'ui/node_modules' / name
        package = json.loads(text(folder / 'package.json'))
        if package['name'] != name or package['version'] != version:
            raise ValueError(f'Wrong UI dependency: {name}')
        entries.append((name, version, license_id, folder))
    sections = ['Savrion uses the components below. See LICENSE.txt for Savrion itself.',
                text(packaging / 'notices.txt')]
    for name, version, license_id, folder in sorted(entries):
        label = f'{name} {version} {license_id}'
        folders = [folder, *(folder / inside for inside in INSIDE.get(name, ()))]
        found = [[p for p in sorted(d.iterdir())
                  if re.match('^(?:un)?licen[cs]e|^copying|^copyright|^notice', p.name, re.I) and not p.is_dir()
                  and not (name in LEFT_OUT and re.search(LEFT_OUT[name], p.name))]
                 for d in folders]
        if not all(found[1:]):
            raise ValueError(f'Missing licence text inside {label}')
        files = [p for some in found for p in some]
        if not files and label in FALLBACK:
            files.append(packaging / 'attribution' / (FALLBACK[label] + '.txt'))
        extra = [] if files else linux_texts(packaging, label)
        if not files and not extra:
            raise ValueError(f'Missing licence text for {label}')
        if name in ALSO:
            files.append(packaging / 'attribution' / ALSO[name])
        source = (f'https://www.npmjs.com/package/{name}/v/{version}' if (name, version) in reviewed['Interface']
                  else f'https://crates.io/crates/{name}/{version}')
        sections.extend([label, 'Source: ' + source, *(text(p) for p in files), *extra])
    return '\n\n'.join(sections) + '\n'


def valid_icon(png):
    # Check chunk boundaries and checksums before copying the trusted build asset.
    if not png.startswith(b'\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\0\0\x01\0\0\0\x01\0\x08\x06'):
        return False
    pos, image = 8, False
    while pos + 12 <= len(png):
        size = int.from_bytes(png[pos:pos + 4], 'big')
        kind = png[pos + 4:pos + 8]
        end = pos + 8 + size
        if end + 4 > len(png) or binascii.crc32(png[pos + 4:end]) != int.from_bytes(png[end:end + 4], 'big'):
            return False
        pos = end + 4
        if kind == b'IEND':
            return image and size == 0 and pos == len(png)
        if kind == b'IDAT' and size:
            image = True
    return False


def package(root, binaries, metadata, destination):
    # Desktop Exec is a field-code format, not a shell. Spaces are quoted.
    out = destination.parent.resolve(strict=True) / destination.name
    path = out.as_posix()
    if re.search(r'[\x00-\x1f\x7f"\\`$%=]', path):
        raise ValueError('Choose a simpler folder name for the desktop entry')
    programs = [binaries / name for name in PROGRAMS]
    for program in programs:
        check_program(program)
    for one, other in itertools.combinations(programs, 2):
        if filecmp.cmp(one, other, shallow=False):
            raise ValueError(f'{one.name} and {other.name} are identical')
    icon = regular(root / 'apps/desktop/icons/icon.png').read_bytes()
    if not valid_icon(icon):
        raise ValueError('Expected the complete 256 pixel RGBA Savrion PNG')
    license_file = regular(root / 'LICENSE')
    list_file = root / 'THIRD_PARTY.md'
    third_party = notices(root, json.loads(text(metadata)), inventory(text(list_file)))
    entry = ('[Desktop Entry]\nType=Application\nName=Savrion\nComment=Work with coding agents\n'
             f'Exec="{path}/savrion"\nIcon={path}/savrion.png\nTerminal=false\nCategories=Development;\n')
    out.mkdir(mode=0o700)
    (out / 'savrion.png').write_bytes(icon)
    for source, name in [(license_file, 'LICENSE.txt'), (list_file, 'THIRD_PARTY.md')]:
        shutil.copyfile(source, out / name)
    (out / 'third-party.txt').write_text(third_party, encoding='utf8', newline='\n')
    for program in programs:
        target = out / program.name
        shutil.copyfile(program, target)
        target.chmod(0o755)
    (out / 'dev.savrion.desktop').write_text(entry, encoding='utf8', newline='\n')
    return out


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binaries', type=Path)
    parser.add_argument('metadata', type=Path)
    parser.add_argument('destination', type=Path)
    args = parser.parse_args()
    if sys.platform != 'linux':
        parser.error('Create the folder on Linux so the paths and executable bits are correct.')
    try:
        print(package(Path(__file__).resolve().parents[2], args.binaries, args.metadata, args.destination))
    except (OSError, ValueError, KeyError) as error:
        parser.error(str(error))
