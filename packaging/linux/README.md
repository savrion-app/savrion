# Savrion for Linux x86-64

Linux is a preview. The files here build two things from the same programs:

- **Test downloads** (`bundle.sh`, `AppRun`, `menu.sh`, `manifest.mjs`): an AppImage, a `.deb`, a `.rpm` and a `.tar.gz`, built by the workflow [`linux-build.yml`](../../.github/workflows/linux-build.yml). How to try them on a real Ubuntu or Fedora computer: [TESTING.md](TESTING.md).
- **A private trial folder** (`package.py`, `smoke_*.py`): an offline X11 and Wayland start check on disposable VMs. See the [Linux desktop trial checklist](NATIVE.md).

None of them installs anything on the build machine, starts the window or the engine, changes desktop settings or registers an updater. `test-start.sh` does start them, only inside a container that is thrown away. The workflow uses no secrets and makes no release.

## How the downloads are made

1. `npm --prefix ui run build`, then `cargo build --release --locked -p engine -p savrion` and `node packaging/speech.mjs build` (the program for speech, which needs CMake) in a container of Ubuntu 22.04.
2. [`package.py`](package.py) assembles the folder: the three programs, the 256-pixel icon, `LICENSE.txt`, `THIRD_PARTY.md` and `third-party.txt`. It refuses unreviewed licences and checks that the programs are x86-64 Linux executables. Details below.
3. [`bundle.sh`](bundle.sh) packs that folder four ways and writes `SHA256SUMS.txt`. Every file time is `SOURCE_DATE_EPOCH` (the commit time), so the same programs give the same bytes (not checked for the `.rpm`).
4. [`manifest.mjs`](manifest.mjs) writes `linux-x64.unsigned.json`, the body of a future update list. It has the keys of `windows-x64.txt`: `what` is `savrion linux-x64`, `file` is the `.tar.gz`. It is unsigned. The signed lists that the updater reads are made as in [docs/RELEASE.md](../../docs/RELEASE.md#sign-every-platform-at-once).

| File | Where Savrion goes | Notes |
| --- | --- | --- |
| `Savrion-linux-x64.AppImage` | wherever you put the file | Uses the system's WebKitGTK 4.1 and GTK 3; they are not inside. `AppRun` keeps the AppImage open while its engine still runs, because the engine outlives the window. Start with Windows (autostart) is off for AppImages. `--add-to-menu` puts it in the menu of your desktop and `--remove-from-menu` takes it out. |
| `savrion_<version>_amd64.deb` | `/opt/savrion`, with `/usr/bin/savrion`, a menu entry and an icon | Depends are what `dpkg-shlibdeps` found on Ubuntu 22.04, so it is meant for Ubuntu 22.04 and Debian 12, and newer. Recommends the AppIndicator library for the tray, Git, `libnotify-bin` (`notify-send`, only where the desktop has no notification service on D-Bus), curl, which the Codex approval hook and updates need, and pkexec, which asks for the password when Savrion installs a new .deb. |
| `Savrion-linux-x64.tar.gz` | a folder `Savrion/` you unpack anywhere | `Savrion/add-to-menu` ([`menu.sh`](menu.sh)) makes a menu entry, `add-to-menu --remove` takes it away. The file the update list points at, as on Mac. |
| `savrion-<version>-1.x86_64.rpm` | the same places as the `.deb` | For Fedora. It asks for libraries by their own names. Not signed. It has no update list: Savrion says when there is a new version, and you install that `.rpm` yourself. |

The window finds its engine beside its own program ([link.rs](../../apps/desktop/src/link.rs)), so they always sit in one folder. The program for speech is found the same way; without it Savrion has no microphone button.

The AppImage runtime is the type2 runtime of [AppImage/type2-runtime](https://github.com/AppImage/type2-runtime), release `20251108`. The workflow fetches it and checks its SHA-256 first. It is copied in front of the packed files and never run during the build.

All of them are built against glibc 2.35 (Ubuntu 22.04). Older systems, such as Debian 11, can't start them. After a build, [`test-start.sh`](test-start.sh) installs and starts them in containers of Ubuntu 22.04 and 24.04, Debian 12 and 13 and the newest Fedora, on a virtual screen, and keeps a picture of each. Version 0.1.1 was still built on Ubuntu 24.04 and needs glibc 2.39.

There is no download for ARM: the updater ([release.rs](../../apps/desktop/src/update/release.rs)) has no list for it, so an ARM copy would look for the x64 one.

## What `package.py` puts in

- Three x86-64 ELF executables, the 256-pixel Savrion PNG and a desktop entry. The packager checks that the program header table and loadable segments fit in each file and that the entry point falls inside executable bytes. The desktop entry passes no URLs or file arguments and requests no terminal. It names the folder it was made in, so `bundle.sh` leaves it out and writes its own.
- `LICENSE.txt`, the reviewed dependency list `THIRD_PARTY.md` and `third-party.txt`. The latter includes asset notices, interface licences, fonts and normal Rust dependencies reachable from the desktop, engine and program for speech in the supplied Linux metadata. It adds source links and uses the reviewed attribution files for known missing licence texts. Keep those mappings aligned with [the existing generator](../licences.mjs). No build metadata is copied.
- Missing notices, an unreviewed external crate, stale UI packages and ambiguous desktop entry paths block packaging. Existing destinations are refused.

## Check the scripts without Linux

```sh
node --test packaging/linux/test-manifest.mjs
python3 -I -B -S -m unittest discover -s packaging/linux -p 'test_*.py'
```

`bundle.sh` needs Linux with `dpkg-deb`, `dpkg-shlibdeps` (dpkg-dev), `mksquashfs` (squashfs-tools), `rpmbuild` (rpm) and `desktop-file-validate` (desktop-file-utils).

## Limits

Nothing here has started on a Linux desktop yet. The test downloads are unsigned. What is still Windows-only is listed in [docs/GAPS.md](../../docs/GAPS.md). Verify the generated notices and try the downloads on a real machine before any release claim.
