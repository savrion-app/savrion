# Check a local Savrion.app on a Mac

These are manual checks for the private platform copy. Native results are still pending. Use an isolated Mac test desktop with a disposable user, no personal files, accounts, credentials or other Savrion sessions. Keep network access off. Use macOS 14 or later for [separate WebKit profiles](../../apps/desktop/src/mac_profile.rs), even if the bundle lists an earlier minimum.

## Build and inspect

Start at this copy’s workspace root. Use a native shell, Apple developer tools, native Rust, Git 2.45 or later, Node 24.11 or later, matching Mac dependencies in `ui/node_modules` and a preloaded, credential-free Cargo cache. Set `SAVRION_TEST_CARGO_HOME` to its absolute path. With rustup, also export an absolute test `RUSTUP_HOME`. Stop on missing dependencies or errors. Use a fresh checkout for each architecture.

```sh
set -e
sw_vers -productVersion
uname -m
rustc -vV
export CARGO_HOME="${SAVRION_TEST_CARGO_HOME:?Set the offline test cache first}"
export CARGO_TARGET_DIR="$PWD/target"
npm --prefix ui run build
node --test --test-isolation=none --test-concurrency=1 packaging/mac/test.mjs
node --test $(grep -L "edge\.mjs" ui/test/mac-*.mjs)    # the others need Edge
cargo test --locked --offline -p savrion --bin savrion -- mac_profile::tests:: mac_menu:: quitting:: mac_quit::tests:: update::tests::mac_quit_requires_a_fresh_save_from_every_window
cargo build --offline --locked --release -j 4 -p engine -p savrion
node packaging/speech.mjs build    # needs CMake
out=$(mktemp -d "$PWD/target/mac-check.XXXXXXXX")
app="$out/Savrion.app"
node packaging/mac/bundle.mjs build --with target/release --out "$app"
node packaging/mac/bundle.mjs check --with target/release --out "$app"
plutil -lint "$app/Contents/Info.plist"
for bin in savrion savrion-engine savrion-dictation; do
  xcrun lipo -archs "$app/Contents/MacOS/$bin"
  xcrun otool -L "$app/Contents/MacOS/$bin"
  xcrun otool -l "$app/Contents/MacOS/$bin"
done
```

Check the programs for the expected architecture and dependencies unavailable on a clean Mac. Record the OS, Rust host and result separately for Apple Silicon (`arm64`, `aarch64-apple-darwin`) and Intel (`x86_64`, `x86_64-apple-darwin`). A universal header, a cross-build or Rosetta cannot establish native launch on both. The [bundle tests](test.mjs) use synthetic executables and do not launch the app.

## Manual check on the isolated desktop

Run the bundled executable directly so the test flags reach the engine. Finder opens the default profile. If macOS blocks launch, record the message and stop. Leave security settings in place.

```sh
box=$(mktemp -d /private/tmp/savrion.XXXXXXXX)
mkdir -m 700 "$box/sample"
trial() { SAVRION_DATA="$box/$1" "$app/Contents/MacOS/savrion" --fake; }
trial first
```

1. Confirm the interface loads and **Test agent** is selected. Use only the empty `$box/sample` folder. Choose **Ask me**, send a sample message and check the reply. Leave an unsent draft and check it in a detached chat.
2. Quit the test app fully. Run `trial second` in the same shell. Check that the project, chat and draft are absent. Quit and run `trial first` again. Check the original chat and draft return.
3. With the pretend agent busy, press Command-Q twice. Check for one confirmation. Cancel and check the task is still open. Choose Quit Savrion from the app menu and confirm only the window closes while work continues. Restart to check the task and detached chats return. Also close the main window while a detached chat stays visible, then reopen the main window from the Dock. Repeat after minimizing it.
4. Check Dock Quit separately while a detached chat is open. The runtime can skip both the draft check and busy-agent prompt. Use disposable text and check its contents and window position on restart.
5. Record failures without copying private paths. Discard the isolated environment after review. WebKit stores data outside the test folder. Keep the bundle local pending [licence and distribution checks](README.md).

## Separate check without developer tools

Once a distribution candidate is signed and notarized, use a separate disposable Mac with no developer tools, Homebrew, Node, Rust, Git installations or real agent credentials. Preserve quarantine on the downloaded copy. Check Gatekeeper, icon appearance, permissions and both executable signatures. Test from a folder with spaces and non-ASCII characters. Use the same isolated fake-agent procedure and start with a chat without a project. Record whether the interface loads and the engine replies without any install prompt. Opening a project can invoke system Git. Record any operating-system prompt, cancel it and check that Savrion explains the missing Git requirement. Do not remove quarantine, bypass a security warning or install tools for this check.
