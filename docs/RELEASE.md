# Releasing Savrion for Windows

The repository is `savrion-app/savrion`. The first Windows x64 beta is **v0.1.0**. Downloads and automatic updates need a published release. Building from source does not publish anything.

## Before the first release

1. Confirm the repository name and review public files and third-party rights. As soon as the repository is public, enable private vulnerability reporting and check [the reporting instructions](../SECURITY.md).
2. The public verification key is already configured. Keep the matching private signing key offline with a separate backup. Keep the password separate from the key and both out of chats, Git, build logs and GitHub.
3. Check that `RELEASES` in `apps/desktop/src/update/source.rs` points to the repository’s HTTPS address followed by `/releases/latest/download/`. Check `REPO` in `ui/src/feedback-open.tsx` too. Installed copies contact GitHub for updates by default. Before publication the public downloads and feedback page may be unavailable.
4. Decide on Windows publisher signing. It is separate from signing updates. Windows may warn that the publisher is unknown on an unsigned download.

## Build and test

Start with the [Windows prerequisites](../README.md#build-on-windows), NSIS 3.13, the .NET Framework 4 C# compiler for installer tests and Python with psutil for the update tests. Set `MAKENSIS` to the full path of makensis.exe if needed.

1. Choose a higher three-part version in the workspace section of `Cargo.toml` for each subsequent release. Update the lockfile and check the version in the built installer. Use a matching tag with a leading v.
2. Check that the release commit passed the GitHub checks. From a clean checkout run `node packaging/build.mjs`. For a publisher-signed release, supply the approved timestamped Windows signing command with `--sign` at build time. The builder signs the programs, uninstaller and installer in order.
3. In an isolated Windows test environment run `node packaging/test.mjs` and `node packaging/test-update.mjs target/packaging/app`. The update test repackages the programs from this build as two simulated versions. Also install the exact candidate on a clean Windows PC. Try first start, project setup, a task, restart and removal. Check that saved work survives an upgrade.
4. Write `news.txt` with 1 to 12 short lines, each at most 200 characters. On the trusted signing computer sign the final installer into a fresh output folder.

```powershell
node packaging/release.mjs sign target/packaging/Savrion-0.1.0-setup.exe E:\savrion-update.pem news.txt --out target/packaging/release-0.1.0
```

## Publish the beta

Draft a **regular release** titled **First Windows beta** at the tested commit. Use tag `v0.1.0`. Attach both files from `target/packaging/release-0.1.0` unchanged.

- `Savrion-0.1.0-setup.exe` is the Windows installer.
- `windows-x64.txt` contains the signed version, filename, size, SHA-256 and release notes.

Leave **Set as a pre-release** unchecked and choose **Set as the latest release**. [GitHub excludes drafts and pre-releases from Latest](https://docs.github.com/en/rest/releases/releases). There is one public update channel. Everyone following it can receive this beta. Keep internal test builds off that channel.

After approval, publish and check [both Latest downloads](https://docs.github.com/en/repositories/releasing-projects-on-github/linking-to-releases) while signed out. Compare their hashes with the signed files. Only then link the README download button. Try **Settings → General → Check now** in an older configured build. On the first release, check that the current version reports no upgrade.

## If something goes wrong

Withdraw a faulty release and verify what Latest serves. Publish a corrected build with a higher version for users who already upgraded. Avoid downgrading an existing data folder without checking compatibility.

For planned key rotation, distribute a build trusting both keys, signed with the old one, before moving to the new key. If the private key is compromised, suspend distribution, warn users, replace the key and arrange a trusted manual installation. Existing installations may still trust the compromised key.
