# Linux desktop trial checklist

Private trial for Ubuntu 24.04 x86-64 GNU/Linux. Use the same build for X11 and Wayland. Run the two display checks independently. A passing trial covers startup and engine attachment only.

## 1. Prepare two disposable guests

- [ ] Use a **build VM** with a clean copy of this revision, including hidden project files and lockfiles. Start in its root. Leave out personal files, existing build output, Windows dependencies and parent checkouts. Use a short path in a private home. The permission fixtures check every parent directory, so avoid shared paths such as /tmp.
- [ ] Have Git 2.45+, Node 24, npm, Rust 1.97.0 with rustfmt and clippy, Python 3.10+, build-essential, pkg-config, file, CA certificates, desktop-file-utils and development packages for OpenSSL, libxdo, GTK 3, WebKitGTK 4.1, librsvg and Ayatana AppIndicator. Use trusted npm and Cargo caches for this target and revision. Provision separately with approval. Stop if anything is missing.
- [ ] Use a separate **runtime VM** with the corresponding runtime libraries, software GL, Python 3.10+, systemd-detect-virt and normal access to /proc and /sys. Wayland needs sway and swaymsg. X11 needs Xvfb, dbus-daemon and xdotool. Each tool must be available under /usr/bin. Missing display tools leave that check unrun.
- [ ] Use a regular test user in each guest. Prepare a fresh private directory /opt/savrion-check owned by that user. The directory, its ancestors and package contents must belong to root or the test user with no group or other write access. Keep the executable bits. Use no links, shared folders, clipboard sharing, existing desktop session, personal accounts or credentials.
- [ ] Disconnect the guest network adapters. Only loopback may remain. Start from a clean text console. If a display or session bus is present, stop and use a clean guest. Do not clear the session variables to bypass the guards. VM detection alone cannot prove isolation.

## 2. Check the source in the build VM

Use one Bash session through step 3. Stop on any failure. The first block checks the tools and discovers all synthetic package, Wayland and X11 tests once. These fixtures use dummy data and do not open the app.

```bash
set -euo pipefail
umask 077
test "$(id -u)" -ne 0
test "$(uname -m)" = x86_64
test -z "${DISPLAY+x}${WAYLAND_DISPLAY+x}${DBUS_SESSION_BUS_ADDRESS+x}${SWAYSOCK+x}${XAUTHORITY+x}"
test "$(ls -1 /sys/class/net)" = lo
/usr/bin/systemd-detect-virt --vm --quiet
test -f packaging/linux/package.py
dpkg --compare-versions "$(git --version | awk '{print $3}')" ge 2.45
node -e 'process.exit(process.versions.node.split(".")[0] === "24" ? 0 : 1)'
npm --version
python3 -I -B -S -c 'import sys; sys.exit(sys.version_info < (3, 10))'
pkg-config --modversion webkit2gtk-4.1 gtk+-3.0 librsvg-2.0
export RUSTUP_TOOLCHAIN=1.97.0 CARGO_INCREMENTAL=0 CARGO_NET_OFFLINE=true
rustc -vV | grep -Fx 'host: x86_64-unknown-linux-gnu'
python3 -I -B -S -m unittest discover -s packaging/linux -p 'test_*.py' -v
```

- [ ] Confirm the output includes test_package, test_wayland, test_wayland_guard, test_wayland_package and test_x11. Stop on missing groups or unexpected skips.
- [ ] Continue only with approval to install project dependencies inside the fresh build VM. The UI must be built before embedding it. The examples provide pretend tools. Keep ignored child fixtures disabled.

```bash
check=$(mktemp -d)
cp ui/src/protocol.ts "$check/protocol.ts"
cargo fmt --all --check
npm --prefix ui ci --offline --no-audit --no-fund
npm --prefix ui run build
test -s ui/dist/index.html
node ui/test/math-font.mjs ui/dist
npm --prefix ui test
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --workspace --examples --locked
cargo test --workspace --locked --no-fail-fast
cmp "$check/protocol.ts" ui/src/protocol.ts
```

## 3. Assemble and verify in the build VM

- [ ] Use this exact new staging path. The launcher embeds absolute paths and both guards require the same destination. A moved package must be rebuilt at its intended location. If staging already exists, stop and prepare a fresh guest.

```bash
stage=/opt/savrion-check/a
mkdir "$stage"
test "$(realpath "$stage")" = "$stage"
cargo build --release --locked -j 4 -p engine -p savrion
node packaging/speech.mjs build    # needs CMake
cargo metadata --offline --locked --format-version 1 --features dictation/speech \
  --filter-platform x86_64-unknown-linux-gnu > "$check/metadata.json"
python3 -I -B -S packaging/linux/package.py target/release "$check/metadata.json" "$stage/Savrion"
desktop-file-validate "$stage/Savrion/dev.savrion.desktop"
for bin in savrion savrion-engine savrion-dictation; do
  test -x "$stage/Savrion/$bin"
  cmp "target/release/$bin" "$stage/Savrion/$bin"
done
cp packaging/linux/smoke_wayland.py packaging/linux/smoke_x11.py "$stage/"
(cd "$stage" && sha256sum smoke_wayland.py smoke_x11.py Savrion/*)
```

- [ ] Keep the ten hashes in a separate trusted build record. Inspect the generated third-party notices locally. Keep metadata, caches, logs and source paths private.
- [ ] Transfer just the two trusted scripts and the eight package files to the runtime VM at the same absolute paths using private offline media. Preserve modes and assign the correct guest ownership. Both scripts belong immediately beside the Savrion directory. X11 imports the guard from smoke_wayland.py. Do not add a checksum file to the package.

## 4. Verify the runtime VM before launch

Start a fresh Bash session in the runtime guest. Check the directory has exactly the two scripts and Savrion, without links or stray Python files. Verify the package contents and owners before reading them.

```bash
set -euo pipefail
umask 077
test "$(id -u)" -ne 0
test "$(uname -m)" = x86_64
cd /opt/savrion-check/a
test "$(pwd -P)" = /opt/savrion-check/a
ls -la . Savrion
```

- [ ] Check the ten files against the separately trusted hashes from step 3. Do not execute anything from the package or its scripts if an extra file, wrong path or mismatch appears.

```bash
sha256sum smoke_wayland.py smoke_x11.py Savrion/*
```

The scripts enforce the VM, session, network and package checks before creating a private virtual display. They set a temporary home and private data folder, enable the pretend agent and use an offscreen position that substitutes a simulated tray. Do not run the desktop binary directly.

## 5. Opt into the available display checks

- [ ] **Wayland** uses a private headless Sway compositor with Xwayland disabled. Expect a visible native window belonging to the original process with a connected engine for five seconds.

```bash
python3 -I -B -S smoke_wayland.py --disposable-offline-vm /opt/savrion-check/a/Savrion
```

- [ ] **X11** uses a private Xvfb server and session bus. Both quiet launches should leave the original window hidden. A normal relaunch should reveal the same process, connected for five seconds. Sway is unnecessary here.

```bash
python3 -I -B -S smoke_x11.py --disposable-offline-vm /opt/savrion-check/a/Savrion
```

## 6. Record results privately

- [ ] Record revision, OS, architecture, tool versions, test counts, hash comparison and a separate pass, fail or unrun for packaging, X11 and Wayland. A timeout is a failure. A missing prerequisite is unrun. Stop on an unexpected failure and discard the guest before another attempt. Keep the report free of logs, paths, clipboard contents, screenshots, profiles and secrets.
- [ ] Discard the disposable guests after recording results. No publishing or desktop registration is part of this trial.

The hosted checks and local synthetic tests cannot confirm these native results. A mapped window does not verify rendering, keyboard input, tray visibility, closing, multiple profiles, login, sleep, real shells, file dialogs, browser integration, updates, signing or distribution.
