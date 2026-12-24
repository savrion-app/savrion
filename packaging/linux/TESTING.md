# Testing the Linux downloads on a real computer

Nothing below has run on a Linux desktop yet. The workflow and scripts were written on Windows. `bundle.sh` was tried on Ubuntu 24.04 (WSL) with stand-in programs, and the update list maker has unit tests. Record what you find in [docs/GAPS.md](../../docs/GAPS.md).

## What the build makes

**Actions → Linux downloads (test build) → Run workflow** (`.github/workflows/linux-build.yml`). It also runs on every push to `test/next`. It uses no secrets, makes no release and keeps its files as a workflow artifact for 7 days: `savrion-linux-x64-<commit>`.

| File | For |
| --- | --- |
| `Savrion-linux-x64.AppImage` | Ubuntu and Fedora: one file, no install |
| `savrion_<version>_amd64.deb` | Ubuntu 22.04 or newer, Debian 12 or newer |
| `savrion-<version>-1.x86_64.rpm` | Fedora |
| `Savrion-linux-x64.tar.gz` | any x86-64 system with glibc 2.35 or newer: unpack and run |
| `SHA256SUMS.txt` | the sums of those four |
| `linux-x64.unsigned.json` | the unsigned update list body (`what`, `version`, `file`, `size`, `sha256`, `news`). Not read by Savrion yet. |

The same run has a job **Rust and interface tests on Linux**. Check that it passed before you test the files.

## Before you start

- An x86-64 computer or VM with a desktop: **Ubuntu 24.04 or newer** (GNOME), and **Fedora 40 or newer** (GNOME) if you can. Ubuntu 22.04 and Debian 12 are the oldest that can start these builds (they need glibc 2.35).
- Best: a VM, or a new user account made only for this (`sudo useradd -m -s /bin/bash savtest && sudo passwd savtest`, then log in as `savtest`). Savrion keeps its data in `~/.savrion`. A new user starts with none.
- Quit any Savrion that already runs for that user.
- Write down the system, its version and the session type:

```sh
. /etc/os-release && echo "$PRETTY_NAME"
uname -m                      # expect x86_64
ldd --version | head -1       # expect 2.39 or higher
echo "$XDG_SESSION_TYPE"      # wayland or x11
```

- Download the artifact while signed in to GitHub (the run page → **Artifacts**), or with the GitHub CLI: `gh run download <run id> --repo savrion-app/savrion --name savrion-linux-x64-<commit> --dir ~/Downloads/savrion-linux`.

```sh
mkdir -p ~/savrion-test && cd ~/savrion-test
unzip ~/Downloads/savrion-linux-x64-*.zip -d files    # GitHub wraps artifacts in a zip; skip if gh already unpacked it
cd files
sha256sum --check --strict SHA256SUMS.txt             # expect 3 lines ending in OK
```

## 1. Libraries

Install what the window needs. Ubuntu:

```sh
sudo apt update
sudo apt install libwebkit2gtk-4.1-0 libgtk-3-0t64 libayatana-appindicator3-1 libxdo3 git
```

Fedora:

```sh
sudo dnf install webkit2gtk4.1 gtk3 libayatana-appindicator-gtk3 libxdo fuse3 git
```

Then check that nothing is missing:

```sh
mkdir -p ../tar && tar -xzf Savrion-linux-x64.tar.gz -C ../tar
ldd ../tar/Savrion/savrion ../tar/Savrion/savrion-engine ../tar/Savrion/savrion-dictation | grep 'not found'    # expect no output
```

Write down any `not found` line and the package that fixed it.

## 2. The .tar.gz

```sh
cd ~/savrion-test/tar/Savrion
ls -l                      # savrion, savrion-engine and savrion-dictation are executable (rwx)
./savrion
```

Check each, and write pass, fail or not tried:

1. The window opens within a few seconds and shows the first screen. A blank or white window: note the terminal output and `journalctl --user -b --since -5min | grep -i -E 'webkit|apparmor|bwrap'`.
2. `pgrep -a savrion-engine` shows one engine, started from the same folder.
3. Typing, scrolling, menus and the file dialog (**Open folder**) work. Try it with a project folder.
4. **The tray.** Ubuntu shows the Savrion icon at the top right. Fedora's GNOME shows it only with the *AppIndicator and KStatusNotifierItem Support* extension. Without a tray, closing the window must still leave a way back: note what happens.
5. Close the window. Start `./savrion` again: the same window comes back, and there is still one engine (`pgrep -c savrion-engine` is `1`).
6. **Agents.** With Claude Code or Codex installed for this user (`command -v claude codex`), Savrion finds them and their sign-in. Note any agent that works in a terminal but shows as missing in Savrion, and how it was installed (npm, nvm, the native installer).
7. Start a task with an agent, let it run a command, then press **Stop**. Then check `ps -ef --forest` for anything the agent started that still runs. Linux does not stop everything yet (see the gap list), so write down what is left.
8. **A terminal in a task:** it opens your shell (`echo $SHELL`), takes input, resizes with the panel, and `Ctrl+C` stops `sleep 100`.
9. **Open in editor** (with VS Code, Cursor, Zed or a JetBrains IDE installed): a file opens at the right line.
10. **The engine outlives the terminal.** Start `./savrion` from a terminal, start a task, then close that terminal window. `pgrep -a savrion-engine` in a new terminal still shows the engine, and the window still works.
11. **Start with the system** (Settings): turning it on writes `~/.config/autostart/dev.savrion.desktop`. Log out and in: Savrion starts in the tray, without a window. Turn it off: the file is gone.
12. **Quit** from the tray or the menu. With no agent working, both the window and the engine end (`pgrep savrion` shows nothing).

## 3. The .deb (Ubuntu only)

```sh
cd ~/savrion-test/files
sudo apt install ./savrion_*_amd64.deb
apt show savrion | sed -n '/^Depends/p;/^Recommends/p'
ls -l /usr/bin/savrion /opt/savrion
```

1. **Savrion** is in the app list (Activities, type "Savrion") with its icon. Opening it from there works like step 2 above.
2. Run `savrion` in a terminal: the same.
3. Repeat checks 4, 5, 11 and 12 of step 2.
4. A question of an agent (**Ask me**, a short command) while another window is in front: the notification has **Allow** and **Decline**. Allow lets the command run once. Click Allow on a question you already answered in the window, if it's still there: nothing happens.
5. The update can only be tried with a newer signed release: **Restart now** closes Savrion, the password window names `/opt/savrion/savrion`, and the new version opens. **Cancel** there: the old version opens and says the update didn't install.
6. Remove it: `sudo apt remove savrion`. `/opt/savrion` and the menu entry are gone. Your data in `~/.savrion` stays.

## 4. The AppImage (Ubuntu and Fedora)

```sh
cd ~/savrion-test/files
chmod +x Savrion-linux-x64.AppImage
./Savrion-linux-x64.AppImage
```

If it says FUSE is missing, write down the message, then install `fuse3` (Fedora: `sudo dnf install fuse3`; Ubuntu: `sudo apt install fuse3`) and try again. If it still fails, try `./Savrion-linux-x64.AppImage --appimage-extract-and-run` and note that you needed it.

1. Repeat checks 1 to 5 and 12 of step 2.
2. `mount | grep -c .mount_Savr` is `1` while Savrion runs.
3. **Quit while an agent works:** start a long task, choose Quit and **Quit the window**. The window ends, the engine keeps running (`pgrep -a savrion-engine`) and the mount stays. When the task is over and the engine ends, the mount goes within about 10 seconds. If the engine crashed instead, note it: the engine runs from that mount.
4. **Start with the system** is not offered for an AppImage (a moving mount can't be started at login). Check that Settings doesn't offer it and nothing is written to `~/.config/autostart`.

## 5. Both sessions

On Ubuntu, log out, pick **Ubuntu on Xorg** with the gear at the bottom right of the login screen, log in, and repeat checks 1, 4 and 5 of step 2. Note which session each result was in.

## 6. Clean up and report

```sh
pkill -x savrion; pkill -x savrion-engine
rm -rf ~/savrion-test ~/.savrion
sudo apt remove savrion          # Ubuntu, if the .deb is still installed
```

Or remove the test user: `sudo userdel -r savtest`.

Report: commit, system and version, session type, glibc, which file, and pass, fail or not tried for every numbered check. Leave out user names, paths of your own, tokens and screenshots of personal data. Add the result to `docs/GAPS.md`.
