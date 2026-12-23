# Releasing Savrion for Windows

**v0.1.1 is an unpublished Windows x64 development candidate.** The [first Windows beta](https://github.com/savrion-app/savrion/releases/tag/v0.1.0) is v0.1.0. Keep its tag, assets and download links intact. Building and signing locally do not publish anything.

## Before building

- **Self-update** and **Real window** passed on the exact commit of the release, on every system. The first one installs the released version, updates it to this one and looks for the chats. A Mac job that never got a machine counts as not passed.
- **Self-update of this version** passed on it too. There this version updates itself to a next one that is made up in the job, signed with only a new key. The updater that does an update is the one that is already installed, so this is the only proof of the one that you are about to release.

1. Confirm the repository is `savrion-app/savrion`. Review public files, third-party rights, private vulnerability reporting and [the reporting instructions](../SECURITY.md).
2. The public verification key is already configured. Keep the matching private signing key offline with a separate backup. Keep the password separate from the key and both out of chats, Git, build logs and GitHub.
3. Check that `RELEASES` in `apps/desktop/src/update/source.rs` points to the repository’s HTTPS address followed by `/releases/latest/download/`. Check `REPO` in `ui/src/feedback-open.tsx` too. Installed copies contact GitHub for updates by default.
4. Decide on Windows publisher signing. It is separate from signing updates. Windows may warn that the publisher is unknown on an unsigned download.

## Manual desktop checks

Use **Actions → Mac desktop verification** or **Linux desktop verification** on the default branch. Each is a separate manual run on a hosted machine with read-only repository access. Neither publishes a download. The Mac launch checks require the optional hidden test setting. The Linux workflow checks the package without launching it. Follow the [Linux desktop checklist](../packaging/linux/NATIVE.md) for X11 and Wayland.

## Build and test

Start with the [Windows prerequisites](../README.md#build-on-windows), NSIS 3.13, the .NET Framework 4 C# compiler for installer tests and Python with psutil for the update tests. Set `MAKENSIS` to the full path of makensis.exe if needed.

1. Check that the workspace version in `Cargo.toml` and the workspace packages in `Cargo.lock` agree on `0.1.1`. For each subsequent release choose a higher three-part version and update the lockfile.
2. Check that the release commit passed the GitHub checks. From a clean checkout run `node packaging/build.mjs`. For a publisher-signed release, supply the approved timestamped Windows signing command with `--sign` at build time. The builder signs the programs, uninstaller and installer in order.
3. Confirm Windows shows version 0.1.1 for the candidate installer. In an isolated Windows test environment run the following checks, stopping on failure.

```powershell
node packaging/test-window-isolation.mjs
node packaging/test-release-path.mjs
node packaging/test.mjs
node packaging/test-update.mjs target/packaging/app
```

The update test repackages this build as two simulated versions. It uses a temporary key, a local server and a pretend agent. It cannot verify migration from the actual first beta.

## Build the release on GitHub

The release installer can be built by **Actions → Windows release build** (`.github/workflows/release.yml`) instead of on a personal computer. It runs only when started by hand. A pushed `v1.2.3` tag starts it too, but only after the owner sets the repository variable `SAVRION_BUILD_ON_TAG` to `true`; until then tag runs are skipped. The workflow:

- uses Rust from `rust-toolchain.toml`, Node.js from `.node-version`, `npm ci` from `ui/package-lock.json`, `cargo --locked`, NSIS 3.13 from a hash-checked zip and actions pinned by commit ID;
- uses no cache, no secrets and read-only repository access. Only the provenance job can write an attestation;
- runs `node packaging/build.mjs`, the same command as on a personal computer, then the installer tests from the Checks workflow;
- keeps the installer, the three programs, `SHA256SUMS.txt` and `build-info.txt` (the tool versions) as a workflow artifact for 30 days. It makes no GitHub release and uploads no release files;
- attests the tested installer and the three programs with GitHub build provenance, but only for a run from `main` or a tag. A run started by hand on another branch builds the same artifact without an attestation, so its installer fails the check below;
- has a switched-off placeholder job for publisher signing. See [Publisher signing later](#publisher-signing-later).

Tick **Build a second time in another folder** to build twice and fail when any file differs. See [Compare two builds](#compare-two-builds).

What the workflow does, next to the steps on a personal computer:

| On a personal computer | In release.yml |
| --- | --- |
| Clean checkout of the release commit | `actions/checkout` of the commit that started the run, without saved credentials |
| The version in `Cargo.toml` | Read the same way. A tag run stops when the tag is not `v` plus that version |
| Node.js 24, Rust 1.97 | Exactly `.node-version` and `rust-toolchain.toml`. Rustup on a personal computer also follows `rust-toolchain.toml` |
| NSIS from `MAKENSIS` or Tauri's copy | NSIS 3.13, the zip with a fixed SHA-256, set in `MAKENSIS` |
| `node packaging/build.mjs` | The same. On GitHub `CI` is set, so it always runs `npm ci` |
| – `npm --prefix ui ci`, then `run build` | same |
| – `cargo build --release --locked -j 4 -p engine -p savrion` with static C runtime, path remapping and `/Brepro` | same |
| – the same for the program for speech, `-p dictation --features dictation/speech`, with CMake | same. CMake of the runner; its version is in `build-info.txt` |
| – the program for speech has to start and answer, without a model or microphone | same |
| – checks: no Visual C++ files needed, no local path inside, licence texts, `makensis`, at most 40 MB | same |
| SHA-256 printed by `build.mjs` | `SHA256SUMS.txt` and the job summary, written before the tests |
| `test.mjs` in an isolated Windows environment | `test.mjs --real` and `test.mjs` on the runner, then a check that the files didn't change |
| – | `build-info.txt` with the tool versions, and build provenance |
| `release.mjs sign` with the offline key | Not on GitHub. See below |

### Check the artifact and sign the update list

The update key and its signing stay on the owner's trusted computer.

1. Open the finished run. Check its full commit ID and that every job passed. Copy the setup SHA-256 from the summary.
2. Download the artifact into an empty folder, from the run page or with `gh run download <run id> --repo savrion-app/savrion --name savrion-0.1.1-windows-x64-unsigned --dir <empty folder>`.
3. In that folder, replace COMMIT with the 40-character commit ID and REF with `refs/tags/v0.1.1` (or `refs/heads/main` for a run on main):

```powershell
gh attestation verify .\Savrion-0.1.1-setup.exe --repo savrion-app/savrion --signer-workflow savrion-app/savrion/.github/workflows/release.yml --source-ref REF --source-digest COMMIT --deny-self-hosted-runners
if ($LASTEXITCODE) { throw "Installer verification failed" }
Get-FileHash .\Savrion-0.1.1-setup.exe -Algorithm SHA256
Get-Content .\SHA256SUMS.txt
```

   The hash must equal the one in the run summary. `SHA256SUMS.txt` came in the same download, so the summary and the attestation are what count.
4. From a checkout of the same commit, sign the update list for exactly this file, as in [Sign the update locally](#sign-the-update-locally):

```powershell
node packaging/release.mjs sign <folder>\Savrion-0.1.1-setup.exe "E:\savrion-update.pem" news.txt --out target/packaging/release-0.1.1
```

   Check that the installer in `release-0.1.1` has the same SHA-256. Then continue with [After publication approval](#after-publication-approval). Once the installer is publisher-signed, the update list is signed for the signed installer, so this step always comes last.

### Compare two builds

`build.mjs` makes the bytes repeatable where it can. The linker writes no build time (`/Brepro`). Paths of the source, the build folder and the home folder are replaced. With `SOURCE_DATE_EPOCH` set, every file in the installer gets that time; the workflow uses the commit time.

To compare a build on your computer with a GitHub build of the same commit, in a clean checkout:

```powershell
$env:CI = '1'                                    # build.mjs then runs npm ci
$env:SOURCE_DATE_EPOCH = git log -1 --format=%ct
$env:MAKENSIS = '<folder>\makensis.exe'          # NSIS 3.13 from the same zip as the workflow
node packaging/build-info.mjs > build-info.local.txt
node packaging/build.mjs
Get-FileHash target\packaging\Savrion-0.1.1-setup.exe, target\packaging\app\savrion.exe, target\packaging\app\savrion-engine.exe, target\packaging\app\savrion-dictation.exe
```

Compare the hashes with `SHA256SUMS.txt` and the tool list with `build-info.txt` from the artifact. What can still differ:

- **Visual C++ tools and Windows SDK.** The runner image has its own versions, and they change over time. Parts written in C and the static C runtime then differ, so the programs and the installer differ. `savrion-dictation.exe` is nearly all C++, so it differs first. `build-info.txt` shows both versions. On 20 December 2026 a developer computer had tools 14.44.35207 and SDK 10.0.26100.0.
- **NSIS.** Tauri's copy on a personal computer can be older (3.11 on 20 December 2026). Use 3.13 for a comparison.
- **Folders.** The folder names are in the compiler flags. Cargo may let those flags change internal names, which changes bytes even after remapping. The second build of the workflow uses another folder and shows whether that happens.
- **Packages.** Without `CI` or a fresh `npm ci`, an older `ui/node_modules` can be used.
- **Publisher signing.** A signature includes a time, so signed files differ between builds. Compare the unsigned files.

If the programs match and only the installer differs, look at NSIS and file times. If a program differs, compare the tool lists first. A GitHub run with the second build has not happened yet, so it is unknown whether two GitHub builds match today.

### Publisher signing later

The `sign` job in `release.yml` is a switched-off placeholder for [SignPath Foundation](https://signpath.org). Before switching it on: an environment `release` with the owner as required reviewer, only for `v*` tags, holding the SignPath token; `setup.nsi` and `build.mjs` split into two rounds (programs and uninstaller first, then the installer around the signed files); the SignPath action pinned by commit ID; and provenance for the signed files. The draft policy is [CODE_SIGNING_POLICY.md](../CODE_SIGNING_POLICY.md). The update key stays off GitHub.

## Build a verifiable installer on GitHub

The Checks workflow can also keep a tested installer for three days. For an installer with [GitHub build provenance](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations), use **Actions → Checks → Run workflow** on the reviewed main commit in savrion-app/savrion. This makes a downloadable test artifact visible on GitHub. It does not create a release. The artifact expires after three days. Ordinary push and pull request runs skip this step.

Check that the run used the intended full commit ID and that all jobs passed. The Windows job records the installer hash before testing. A separate job verifies the download against that hash and attests it without running the installer. An attestation records where and how a file was built. It does not guarantee safe code or provide Windows publisher signing.

Download the windows-x64 artifact from that run and extract it in a clean folder. From that folder, use a current GitHub CLI. Replace COMMIT with the reviewed 40-character ID.

```powershell
gh attestation verify .\Savrion-0.1.1-setup.exe --repo savrion-app/savrion --signer-workflow savrion-app/savrion/.github/workflows/checks.yml --source-ref refs/heads/main --source-digest COMMIT --deny-self-hosted-runners
if ($LASTEXITCODE) { throw "Installer verification failed" }
Get-FileHash .\Savrion-0.1.1-setup.exe -Algorithm SHA256
```

Compare the result with the verification job summary. Use this same file for the upgrade checks and local update signature below, substituting its location in the command. Do not replace it with a local rebuild. Changing the installer, including adding a publisher signature later, changes the hash and requires a separate build and verification process. Keep the private update key offline.

## Check the upgrade from 0.1.0

The candidate uses **data format 2** for scheduled messages and pending cancellations. The first beta uses format 1 and refuses to open a folder marked format 2. The window and engine also need matching protocol versions. Keep them together.

1. In a disposable Windows environment, use the actual v0.1.0 installer and sample data. Create a chat, a draft and a task with changes. Quit Savrion completely and back up the entire test data folder. Keep the backup private and separate from the installation.
2. Upgrade with the exact candidate installer. Check that `Savrion-backup-<date>` appears next to the data folder and that `engine.log` says what was backed up. Verify the chat, draft, changes and update preference. Check the draft’s destination. Use the pretend agent for automated tests. Separately, a human tester can schedule a text-only task with a real account, restart and confirm the message waits for review. See [what changed](guide/what-changed.md) for limitations.
3. Separately test a clean installation, first start, project setup, a task, restart and removal. Record any unverified steps before deciding whether to proceed.

## Sign the update locally

Write `news.txt` with 1 to 12 short lines, each at most 200 characters. Mention the backup and downgrade limitation. The key holder runs this on the trusted signing computer using the existing offline key, replacing the example path. Choose an empty output folder. Enter the password at the prompt.

```powershell
node packaging/release.mjs sign target/packaging/Savrion-0.1.1-setup.exe "E:\savrion-update.pem" news.txt --out target/packaging/release-0.1.1
```

Check the signature verification succeeded, the reported version is 0.1.1 and the output installer matches the tested file byte for byte. **Stop here until publication is explicitly approved.**

## Sign every platform at once

macOS and Linux copies update themselves with the same trust model as Windows: one signed list per platform (two while [the key changes](#change-the-update-key)), signed offline with the **same** update key, checked by the app before anything is downloaded, and a SHA-256 checked before anything is installed. The key never goes to GitHub or CI. Only the public half is in `apps/desktop/src/update/source.rs`.

| List | `what` in the list | File it names | Who reads it |
| --- | --- | --- | --- |
| `windows-x64.txt` | `savrion windows-x64` | `Savrion-<version>-setup.exe` | Windows |
| `macos-arm64.txt` | `savrion macos-arm64` | `Savrion-macos-arm64.tar.gz` | Mac, Apple Silicon |
| `macos-x64.txt` | `savrion macos-x64` | `Savrion-macos-x64.tar.gz` | Mac, Intel |
| `linux-x64.txt` | `savrion linux-x64` | `Savrion-linux-x64.tar.gz` | Linux folder from the .tar.gz |
| `linux-x64-appimage.txt` | `savrion linux-x64-appimage` | `Savrion-linux-x64.AppImage` | Linux AppImage |
| `linux-x64-deb.txt` | `savrion linux-x64-deb` | `Savrion-linux-x64.deb` | Linux .deb |

Each list has the same form as `windows-x64.txt`: the signature in hex on the first line, then the signed JSON. The `what` field ties a list to its platform, so a list signed for one platform is refused by every other. One list per platform was chosen over one combined list because the Windows list and the app's reader stay exactly as they are.

Steps on the trusted signing computer, in a checkout of the release commit:

1. Put the release files in one empty folder, with exactly the names in the table above. The Linux build calls the .deb `savrion_<version>_amd64.deb`: copy it as `Savrion-linux-x64.deb`. The `.rpm` has no list and isn't signed here: attach it to the release beside the others. Leave out a platform that isn't part of this release; the tool names what it didn't find. Check each file first: the Windows installer as in [Check the artifact and sign the update list](#check-the-artifact-and-sign-the-update-list), and the Mac and Linux files against the SHA-256 in their build run's summary or `SHA256SUMS.txt`.
2. Optional for Mac: also put `macos-arm64.unsigned.json` and `macos-x64.unsigned.json` from the Mac build in that folder. The tool then refuses to sign when its own bytes differ from them, for example because `news.txt` differs.
3. Sign, and enter the key's password at the prompt:

```powershell
node packaging/release.mjs sign-all <folder> "E:\savrion-update.pem" news.txt --out target/packaging/release-0.1.1
```

4. Check that it printed the right version and every platform you expected. The output folder holds each file unchanged and its `<platform>.txt`. Attach all of them to the release, next to `SHA256SUMS.txt` and `install.sh`.

The version comes from `Cargo.toml` of the checkout; the Windows installer must say the same version. `node packaging/test-release-all.mjs` checks the tool with a key made in the test.

What each system does with a list:

- **macOS**: downloads the `.tar.gz`, checks the sum, unpacks it next to the installed `Savrion.app`, checks the bundle identifier and the ad-hoc code signature (`codesign --verify --deep --strict`), and removes the quarantine flag from this copy only, as `install.sh` does. After Savrion quits, a helper swaps the two bundles in one step and opens Savrion again. A copy on a read-only disk or in App Translocation only says that a new version is out.
- **Linux AppImage**: copies the new AppImage next to the old one, checks the copy's sum, gives it the old file's mode (so it stays executable) and renames it over the old one after Savrion quits.
- **Linux .tar.gz folder**: unpacks next to the installed folder and swaps the folders after Savrion quits. The archive holds `savrion`, `savrion-engine`, `savrion-dictation`, `LICENSE.txt` and `third-party.txt`, either at the top or in one folder. A folder without the last two counts as a build of its own and doesn't update. Files you added to that folder are not kept.
- **Linux .deb** (dpkg lists the running program as a file of the package `savrion`): downloads `Savrion-linux-x64.deb` and checks it like every other download: the list's signature first, then the size and SHA-256. Nothing installs by itself. After the user clicks **Restart now**, Savrion closes and a helper runs `pkexec /opt/savrion/savrion --install-deb`. The desktop's own password window asks first. That part, as root, checks the signed list and the file itself and gives apt-get its own copy (see below). Then Savrion opens again, new or old. A dismissed password window or a failed install leaves the old version, and Savrion says so at its next start. The same goes when pkexec can't ask, because this session has no password window: Settings then has a button to the release. Without `/usr/bin/pkexec` or `/usr/bin/apt-get`, or when somebody other than root can change `/opt/savrion/savrion`, Settings only says that the new version is out, with a button to the release, as before.
- **Another copy under `/usr` or `/opt`**, or one this user can't write: Settings says that the new version is out, with a button to the release. Download the new version and install it.
- Downloads use the system's `curl` (https only, also after a redirect, without the user's `.curlrc` and without cookies). Without `curl` Savrion says there is no connection.
- If the swap fails, the old copy goes back and opens again, and Savrion says that the new version couldn't be installed.

### The .deb update: what it trusts

A .deb is installed by root, so updating it needs the user's approval every time. What this design gives and costs:

- **Never as root without asking.** Only pkexec starts the part that runs as root, and it asks for the password in the desktop's own window. Savrion doesn't install by itself in the tray or after Quit, as the other copies do, because a password window there would come unasked. It never stores or sees the password.
- **Root checks for itself.** The download is checked as everywhere: the signed list (offline key, `savrion linux-x64-deb`), then the size and SHA-256. But it lies in the user's data folder, where any program of the user can change it at any moment. So root trusts none of that. The installed `/opt/savrion/savrion`, which only root can change, gets the signed list and the bytes through stdin, checks the signature with the key inside itself, refuses a version that isn't newer, and writes the bytes to a new folder in `/var/cache` that only root can enter. Only when their size and SHA-256 match the signed list, apt-get installs that copy.
- **Nothing from outside in a command.** The commands are fixed. Root never hears a file name or a version from the user's side, only bytes. Only `/usr/bin/pkexec` and `/usr/bin/apt-get` (or `/bin`) are used, never ones earlier in PATH, and apt-get gets a clean environment. A program of the user that starts the root part itself still needs the password, and can only install a newer version that the makers signed.
- **apt-get decides the rest.** `--yes` installs any new dependency from the system's own sources without a second question; `--no-remove` stops instead of removing another package. A .deb that apt-get refuses, or a dpkg lock held by another installer, ends as "couldn't be installed".
- **The alternative** is the old way: Settings only links to the release, and the user downloads and installs the .deb. That stays when pkexec or apt-get is missing.

## After publication approval

Draft a **regular release** at the tested commit with tag `v0.1.1`. Include the upgrade warning in the release notes. Attach every file from `target/packaging/release-0.1.1` unchanged.

- `Savrion-0.1.1-setup.exe` is the Windows installer.
- `windows-x64.txt` contains the signed version, filename, size, SHA-256 and release notes. After [a change of the key](#change-the-update-key) there is also `windows-x64.2.txt`, and so on for every platform.
- With [Sign every platform at once](#sign-every-platform-at-once): the Mac and Linux files and their lists too. A list may only be attached together with the file it names.

Leave **Set as a pre-release** unchecked and choose **Set as the latest release**. [GitHub excludes drafts and pre-releases from Latest](https://docs.github.com/en/rest/releases/releases). There is one public update channel. Everyone following it can receive this beta. Keep internal test builds off that channel.

For a GitHub-attested build, tag the exact verified commit, include the commit ID and SHA-256 in the release notes and repeat the attestation check on the downloaded release asset.

After publishing, check [both Latest downloads](https://docs.github.com/en/repositories/releasing-projects-on-github/linking-to-releases) while signed out. Compare their hashes with the signed files. In an isolated installation of v0.1.0, use **Settings → General → Check now**. Verify the offered update, restart and confirm saved work survives. Check that 0.1.1 reports no further update. Only then switch the README and guide downloads to the verified release.

### Check the built-in address and key

The tests give Savrion another address and key, because the built-in address is the release itself. So this can only be checked on the published release. Do it right after publishing. For each line: install the **new** version fresh from the release page, start it and choose **Settings → General → Check now**. Good is **No newer version was found at the last check.** Savrion only says that after it found its list at the built-in address and the built-in key opened it. A copy that was just updated says "Updated since your last start" and proves nothing here.

- **Windows**: the `-setup.exe`. Reads `windows-x64.2.txt`.
- **Mac, Apple Silicon**: the `macos-arm64` download. Reads `macos-arm64.2.txt`.
- **Mac, Intel**: the `macos-x64` download. Reads `macos-x64.2.txt`.
- **Linux folder**: the `.tar.gz`, unpacked in your home folder. Reads `linux-x64.2.txt`.
- **Linux AppImage**: the `.AppImage`, made executable. Reads `linux-x64-appimage.2.txt`.
- **Linux .deb**: the `.deb`, installed with `sudo apt install ./<file>`. Reads `linux-x64-deb.2.txt`.

"Savrion couldn’t check for updates right now" means that the list is missing at that address or has another name: attach it. "What came in wasn’t signed by the makers of Savrion" means that the list or the program has another key. Then withdraw the release at once: a copy with a wrong key can never update itself.

## If something goes wrong

Withdraw a faulty release and verify what Latest serves. This does not undo installed updates. Provide a corrected build with a higher version for upgraded users. Keep the upgraded folder intact and reinstall a compatible version. Do not remove or lower `format.json` to force the first beta to open newer data. If a rollback test needs format 1, use a separate copy of the pre-upgrade backup, or follow [Go back to 0.1.0](guide/what-changed.md#go-back-to-010) with the automatic backup. Either lacks work created after the backup.

### Change the update key

Copies up to 0.1.2 know only the first key and read `<platform>.txt`. From the version with the new key on (here called 0.1.3; use the real number) a copy knows only the new key and reads `<platform>.2.txt`. Each release has both lists for every file, with the same text and another signature, so nobody is left behind.

1. The key holder double-clicks `packaging/NEW-KEY.cmd` in a checkout and passes on the public half: one line of 128 letters and digits.
2. **Before the build of 0.1.3**, run `node packaging/release.mjs trust <public half>` and commit. It puts the new key and the new list name in `apps/desktop/src/update/source.rs`, and takes the first key out. Compare the key with `savrion-new-update-key-public.txt` of the key holder: with a wrong key here, no copy that has 0.1.3 can ever update itself. `node packaging/release.mjs which` must now say `OLD key, NEW key`.
3. Sign 0.1.3 and every release after it with both keys, and attach **both** kinds of list to the release. `node packaging/owner.mjs ready <folder>` makes the double-click file for it, see below.
4. Once hardly anyone has 0.1.2 or older, empty `OLD` in `packaging/release.mjs`. Only the new key signs then.

| Copy | `<platform>.txt`, old key | `<platform>.2.txt`, new key | Its list is missing |
| --- | --- | --- | --- |
| 0.1.2 and older | Any newer version | Doesn't read it, and refuses it | No update; a check by hand says it couldn't check |
| 0.1.3 and newer | Doesn't read it, and refuses it | Any newer version | The same |

- Somebody with the old key can still make updates for copies that never went past 0.1.2, if they can also change what those copies fetch from the GitHub release. They can do nothing to a copy that has 0.1.3.
- A release without the `.2.txt` lists stops all updates for new copies without a message, until the next good release. Check both names after publishing.
- The password is all that protects a key file that somebody finds: at least five random words. `release.mjs key` puts 2,000,000 rounds on it (PBKDF2), so each guess costs about half a second on a personal computer. A key made before 23 December 2026 has 2,048 rounds and still opens.
- Keep the new key in two places. Without it no copy with 0.1.3 or newer can update itself.

`node packaging/owner.mjs ready <folder>` puts a `SIGN.cmd` in a release folder that holds `sign-in/` (the files of [Sign every platform at once](#sign-every-platform-at-once)) and `news.txt`. The key holder double-clicks it, and for each key chooses its file and types its password; the result is in `signed/`, or nothing is. `node packaging/test-owner.mjs` checks both double-click files with keys made in the test.

To see an old copy go to the new version and that one to the next, build twice: keep `target/packaging/app` of this checkout as one folder, run `trust` with a made-up key, build again, keep that as a second folder, and put `source.rs` back. Then run `node packaging/test-update.mjs <first folder> <second folder>`.

If the private key is compromised, suspend distribution, warn users, replace the key and arrange a trusted manual installation. Existing installations may still trust the compromised key.
