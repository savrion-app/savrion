# What the memory of one program on Linux is made of: maps.py <pid>. Only what is its own (private), in MB.
import json, re, sys
out, big, name, cur = {}, [], None, None
def close():
    if cur and cur['own']: out[cur['is']] = out.get(cur['is'], 0) + cur['own']; big.append([round(cur['own'] / 1024, 1), round(cur['size'] / 1024, 1), cur['perms'], cur['name'][:70]])
for line in open(f'/proc/{int(sys.argv[1])}/smaps'):
    m = re.match(r'^([0-9a-f]+)-([0-9a-f]+) (\S+) \S+ \S+ \S+ *(.*)$', line)
    if m:
        close(); perms, name = m[3], m[4].strip()
        if not name or name.startswith('[anon'): is_ = 'compiled scripts' if 'x' in perms else (name or 'anonymous')
        elif name.startswith('['): is_ = name
        elif 'memfd' in name or '/dev/shm' in name or 'SYSV' in name: is_ = 'shared pictures: ' + re.sub(r'[\d-]+', '#', name)[:40]
        elif '/dev/dri' in name or 'dmabuf' in name: is_ = 'graphics card'
        elif re.search(r'LLVM|gallium|swrast|libGL|EGL|mesa', name): is_ = 'drawing library (Mesa, LLVM)'
        elif '.so' in name: is_ = 'other libraries'
        else: is_ = 'files'
        cur = {'is': is_, 'own': 0, 'size': (int(m[2], 16) - int(m[1], 16)) / 1024, 'perms': perms, 'name': name}
    elif line.startswith(('Private_Clean:', 'Private_Dirty:', 'Swap:')): cur['own'] += int(line.split()[1])
close()
print(json.dumps({'all': round(sum(out.values()) / 1024, 1), 'parts': {k: round(v / 1024, 1) for k, v in sorted(out.items(), key=lambda x: -x[1])}, 'big': sorted(big, reverse=True)[:14]}))
