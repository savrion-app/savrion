#!/usr/bin/env bash
# Whether the sign-in of Claude Code and Codex opens the browser on Linux, and what they start for it. Nobody signs in.
set -uo pipefail
OUT="$PWD/out"; mkdir -p "$OUT"
sudo apt-get update -qq; sudo apt-get install --yes --no-install-recommends xvfb xauth openbox xdotool imagemagick dbus strace xdg-utils > /dev/null
for n in google-chrome google-chrome-stable chromium chromium-browser microsoft-edge microsoft-edge-stable; do [ -e /usr/bin/$n ] && sudo mv /usr/bin/$n /usr/bin/$n.away; done
curl -fsSL https://claude.ai/install.sh | bash; curl -fsSL https://chatgpt.com/codex/install.sh | sh
XDG_RUNTIME_DIR=$(mktemp -d); export XDG_RUNTIME_DIR OUT
cat > "$RUNNER_TEMP/in.sh" <<'IN'
openbox & sleep 2
plain() { env -i HOME="$HOME" USER="$USER" LOGNAME="$USER" LANG=C.UTF-8 DISPLAY="$DISPLAY" XAUTHORITY="${XAUTHORITY:-}" XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR" DBUS_SESSION_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS" SHELL=/bin/bash PATH="$HOME/.local/bin:/usr/local/bin:/usr/bin:/bin:/snap/bin" "$@"; }
windows() { xdotool search --onlyvisible --class firefox 2>/dev/null | while read -r w; do xdotool getwindowname "$w"; done | sort -u | tr '\n' '|'; }
one() { # title, then the command
  local t=$1; shift; echo "=== $t"
  sleep 60 | plain timeout 45 strace -f -qq -s 60 -e trace=execve,exit_group -o "$OUT/$t.trace" "$@" > "$OUT/$t.said" 2>&1 &
  for s in 5 10 20 30; do sleep $((s == 5 ? 5 : s == 10 ? 5 : 10)); echo "after $s s: $(windows)"; done
  import -window root "$OUT/$t.png"; sed 's/?.*//' "$OUT/$t.said" | head -12
  echo "started:"; grep execve "$OUT/$t.trace" | grep -v ENOENT | sed 's/?[^"]*//' | grep -v 'grep\|sed\|/tr"\|cut' | tail -25 | cut -c1-200
  pkill firefox; sleep 3
}
# As on a computer where Firefox is the browser of the person. The runner names Chrome, which is out of sight here.
plain xdg-settings set default-web-browser firefox.desktop; echo "default: $(plain xdg-settings get default-web-browser)"
one opener xdg-open https://claude.ai/login
one claude claude auth login
one codex codex login
echo "mime: $(plain xdg-settings get default-web-browser)"; ls -l /etc/alternatives/x-www-browser /usr/bin/x-www-browser /usr/bin/firefox 2>&1
IN
xvfb-run --auto-servernum --server-args='-screen 0 1600x1000x24' dbus-run-session -- bash "$RUNNER_TEMP/in.sh" 2>&1 | tee "$OUT/browser.txt"
exit 0
