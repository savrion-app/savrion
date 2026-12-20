# Releasing Savrion for Windows

**v0.1.1 is an unpublished Windows x64 development candidate.** The [first Windows beta](https://github.com/savrion-app/savrion/releases/tag/v0.1.0) is v0.1.0. Keep its tag, assets and download links intact. Building and signing locally do not publish anything.

## Before building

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

## Build a verifiable installer on GitHub

For an installer with [GitHub build provenance](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations), use **Actions → Checks → Run workflow** on the reviewed main commit in savrion-app/savrion. This makes a downloadable test artifact visible on GitHub. It does not create a release. The artifact expires after three days. Ordinary push and pull request runs skip this step.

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

## After publication approval

Draft a **regular release** at the tested commit with tag `v0.1.1`. Include the upgrade warning in the release notes. Attach both files from `target/packaging/release-0.1.1` unchanged.

- `Savrion-0.1.1-setup.exe` is the Windows installer.
- `windows-x64.txt` contains the signed version, filename, size, SHA-256 and release notes.

Leave **Set as a pre-release** unchecked and choose **Set as the latest release**. [GitHub excludes drafts and pre-releases from Latest](https://docs.github.com/en/rest/releases/releases). There is one public update channel. Everyone following it can receive this beta. Keep internal test builds off that channel.

For a GitHub-attested build, tag the exact verified commit, include the commit ID and SHA-256 in the release notes and repeat the attestation check on the downloaded release asset.

After publishing, check [both Latest downloads](https://docs.github.com/en/repositories/releasing-projects-on-github/linking-to-releases) while signed out. Compare their hashes with the signed files. In an isolated installation of v0.1.0, use **Settings → General → Check now**. Verify the offered update, restart and confirm saved work survives. Check that 0.1.1 reports no further update. Only then switch the README and guide downloads to the verified release.

## If something goes wrong

Withdraw a faulty release and verify what Latest serves. This does not undo installed updates. Provide a corrected build with a higher version for upgraded users. Keep the upgraded folder intact and reinstall a compatible version. Do not remove or lower `format.json` to force the first beta to open newer data. If a rollback test needs format 1, use a separate copy of the pre-upgrade backup, or follow [Go back to 0.1.0](guide/what-changed.md#go-back-to-010) with the automatic backup. Either lacks work created after the backup.

For planned key rotation, distribute a build trusting both keys, signed with the old one, before moving to the new key. If the private key is compromised, suspend distribution, warn users, replace the key and arrange a trusted manual installation. Existing installations may still trust the compromised key.
