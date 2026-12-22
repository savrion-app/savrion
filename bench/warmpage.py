# born <pid>: when a process began, in ms.   browsers <name>: ids of the WebView2 programs with a profile in the test folder of that name.
# end <name>: ends the programs of Savrion that run from that test folder.
import json, sys, psutil
if sys.argv[1] == 'born':
    print(psutil.Process(int(sys.argv[2])).create_time() * 1000)
else:
    folder, found = sys.argv[2].lower(), []
    if not folder.startswith('savrion-warm-'): sys.exit('not a test folder')
    for p in psutil.process_iter(['name', 'pid', 'exe']):
        if sys.argv[1] == 'end':
            if folder in (p.info['exe'] or '').lower():
                try: p.kill()
                except psutil.Error: pass
            continue
        if (p.info['name'] or '').lower() != 'msedgewebview2.exe': continue
        try:
            if any('user-data-dir' in a and folder in a.lower() for a in p.cmdline()): found.append(p.info['pid'])
        except psutil.Error: pass
    print(json.dumps(found))
