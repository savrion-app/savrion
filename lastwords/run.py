# Only on a test branch: run.py <folder with the programs> <rounds>
import os, subprocess, sys, tempfile, threading, time
from pathlib import Path
if os.getenv("GITHUB_ACTIONS") != "true": raise SystemExit("Only on a machine of GitHub.")
folder, rounds, name = Path(sys.argv[1]).resolve(), int(sys.argv[2]), sys.argv[3]; KILL = "kill" in name
lost1 = lost2 = lost3 = lost4 = seen = 0; bad = []; took = []
with tempfile.TemporaryDirectory(dir="/private/tmp" if sys.platform == "darwin" else "/tmp", prefix="lw-") as temp:
    data = Path(temp) / "data"; data.mkdir(mode=0o700)
    env = dict(HOME=temp, TMPDIR=temp + "/", PATH="/usr/bin:/bin:/usr/sbin:/sbin", SAVRION_DATA=str(data), SAVRION_POS="20,20",
               GIT_CONFIG_GLOBAL="/dev/null", GIT_CONFIG_NOSYSTEM="1", GIT_TERMINAL_PROMPT="0", **{k: v for k, v in os.environ.items() if k in ("DISPLAY", "WAYLAND_DISPLAY", "GDK_BACKEND", "XAUTHORITY", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS")})
    before = None
    for i in range(rounds + 1):
        word = f"w{i}"; lines = []; at = {}
        p = subprocess.Popen([folder / "savrion", "--fake"], start_new_session=True, cwd=temp, env={**env, "LAST_WORD": word}, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
        def read():
            for l in p.stderr:
                if l.startswith("last-words "): lines.append(l.strip()); at[l.split()[1]] = time.monotonic(); KILL and "quit" in at and os.killpg(p.pid, 9)
        t = threading.Thread(target=read, daemon=True); t.start()
        try: p.wait(timeout=90)
        except subprocess.TimeoutExpired: p.kill(); p.wait(); lines.append("STOPPED after 90 s")
        ended = time.monotonic(); t.join(timeout=3)
        found = next((l.split(" ", 2)[2].strip('"') for l in lines if l.startswith("last-words found")), None)
        if "quit" in at: took.append(ended - at["quit"])
        print(i, lines, f"exit {p.returncode}", f"{took[-1]:.2f} s" if took else "", flush=True)
        if "quit" not in at or (p.returncode != 0 and not KILL): bad.append(i)
        if before is not None and found is not None:
            one, two = (found.split(" ") + ["", ""])[:2]; seen += 1
            three, four = (next((l.split(" ", 2)[2].strip('"') for l in lines if l.startswith("last-words files")), "").split(" ") + ["", ""])[:2]; lost3 += three != before; lost4 += not four.startswith(before + ":") or four == before + ":1"
            lost1 += one != before; lost2 += not two.startswith(before + ":") or two == before + ":1"
        before = word if "quit" in at else None
    subprocess.run([folder / "savrion-engine", "--stop"], cwd=temp, env=env, timeout=30)
    said = data / "outside.txt"
    if said.exists(): print("outside:", sorted(set(said.read_text().splitlines()))[:12])
took.sort()
print(f"RESULT {name}: {seen} restarts, first word lost {lost1}, last word lost {lost2}, file written before Quit lost {lost3}, file written while Quit asks lost {lost4}, starts that went wrong {bad}, from Quit to gone {took[0]:.2f} to {took[-1]:.2f} s, middle {took[len(took)//2]:.2f} s" if took else f"RESULT {name}: nothing ran, {bad}")
