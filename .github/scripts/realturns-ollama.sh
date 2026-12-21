#!/usr/bin/env bash
# Starts Ollama on this runner, with nothing but the command line program, and gets the model of the test. Needs
# OLLAMA_VERSION, MODEL, FALLBACK_MODEL and the OLLAMA_* settings of the job. When MODEL can't be had, the job goes on
# with FALLBACK_MODEL.
set -euo pipefail

base="https://github.com/ollama/ollama/releases/download/$OLLAMA_VERSION"
home="$HOME/ollama"
mkdir -p "$home"
case "$RUNNER_OS" in
  Linux)
    curl -fsSL "$base/ollama-linux-amd64.tar.zst" | tar --zstd -x -C "$home"
    exe="$home/bin/ollama"
    ;;
  macOS)
    curl -fsSL "$base/ollama-darwin.tgz" | tar -xz -C "$home"
    exe="$(find "$home" -type f -name ollama -perm -u+x | head -1)"
    ;;
  Windows)
    curl -fsSL -o "$RUNNER_TEMP/ollama.zip" "$base/ollama-windows-amd64.zip"
    7z x -bd -y "$RUNNER_TEMP/ollama.zip" -o"$home" >/dev/null
    rm -f "$RUNNER_TEMP/ollama.zip"
    exe="$(find "$home" -maxdepth 3 -name ollama.exe | head -1)"
    ;;
esac
echo "Ollama: $exe"
dir="$(dirname "$exe")"
if [ "$RUNNER_OS" = Windows ]; then cygpath -w "$dir" >> "$GITHUB_PATH"; else echo "$dir" >> "$GITHUB_PATH"; fi
export PATH="$dir:$PATH"

log="$RUNNER_TEMP/ollama.log"
if [ "$RUNNER_OS" = Windows ]; then
  # Hidden and on its own, so that it outlives this step.
  powershell -NoProfile -Command "Start-Process -WindowStyle Hidden -FilePath '$(cygpath -w "$exe")' -ArgumentList 'serve' -RedirectStandardOutput '$(cygpath -w "$log").out' -RedirectStandardError '$(cygpath -w "$log")'"
else
  nohup "$exe" serve >"$log" 2>&1 &
  disown || true
fi
up() {
  for _ in $(seq 60); do
    curl -sf http://127.0.0.1:11434/api/version && return 0
    sleep 1
  done
  return 1
}
if ! up; then
  echo "::warning::Ollama didn't answer; starting it once more from bash"
  nohup "$exe" serve >"$log" 2>&1 &
  up
fi
echo

if ! ollama pull "$MODEL"; then
  echo "::warning::$MODEL could not be pulled; using $FALLBACK_MODEL"
  MODEL="$FALLBACK_MODEL"
  echo "MODEL=$MODEL" >> "$GITHUB_ENV"
  ollama pull "$MODEL"
fi
ollama show "$MODEL" | head -30 || true
# Loaded once with the context of the job, so that the first turn doesn't wait for that too.
curl -sf -o "$RUNNER_TEMP/warm.json" http://127.0.0.1:11434/api/generate \
  -d "{\"model\":\"$MODEL\",\"prompt\":\"Say hi.\",\"stream\":false,\"options\":{\"num_predict\":8}}"
head -c 300 "$RUNNER_TEMP/warm.json"; echo
ollama ps || true
