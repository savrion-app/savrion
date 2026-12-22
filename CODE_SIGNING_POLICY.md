# Code signing policy

> **Draft.** Savrion has not applied to SignPath Foundation yet, and no Savrion file is signed with their certificate today. Windows shows the publisher of current downloads as unknown. This page describes how signing will work once SignPath accepts the project. Until then the installer is built by GitHub Actions or by the maintainer, and [docs/RELEASE.md](docs/RELEASE.md) describes the current steps.

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

## What is signed

Only Savrion's own Windows files:

- `Savrion-<version>-setup.exe`, the installer
- `savrion.exe`, `savrion-engine.exe` and `savrion-dictation.exe`, the programs it installs
- `uninstall.exe`, the uninstaller

They are built by GitHub Actions from the public source at [github.com/savrion-app/savrion](https://github.com/savrion-app/savrion), by the workflow [`.github/workflows/release.yml`](.github/workflows/release.yml), from a version tag. Files built on a personal computer are not signed with this certificate.

Files from other projects are not signed with this certificate. Savrion does not include agents such as Claude Code, Codex and OpenCode; they are separate programs that users install themselves.

## Team roles

| Role | Who | What they do |
| --- | --- | --- |
| Committers and reviewers | Dan ([@Dandr1s](https://github.com/Dandr1s)) | Write and review changes. Every change from outside the team is reviewed before it is merged. |
| Approvers | Dan ([@Dandr1s](https://github.com/Dandr1s)) | Push release tags and approve each signing request in SignPath. |

Team members use multi-factor authentication on GitHub and on SignPath.

Contributions from people outside the team come in through pull requests. A committer reviews every pull request before merging. Workflows started by pull requests have no access to signing.

## How a release is signed

1. An approver pushes a tag `vX.Y.Z` on `main`.
2. GitHub Actions builds the installer from that tag, tests it and records [build provenance](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations). It can also build a second time and check that both builds are identical.
3. The workflow sends the unsigned files to SignPath. An approver approves the signing request, and SignPath signs the files.
4. The approver checks the signed installer and publishes it on the [releases page](https://github.com/savrion-app/savrion/releases).

Savrion's automatic updates use a separate signature on the update list (`windows-x64.txt`). Its key is kept offline by the maintainer and is not on GitHub. The update list is signed after the installer is signed, for that exact file.

## Privacy

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

Details for Savrion:

- **Update check.** When the setting is on, Savrion asks GitHub at most once a day, and when you click **Check now**, whether a newer version exists, at `github.com/savrion-app/savrion/releases`, and downloads it. The setting is on after installation. GitHub sees this like any web request, including your IP address. Savrion sends no account, project or chat data. Turn it off with **Look for new versions** in **Settings → General**.
- **Agents you start.** Savrion runs the coding agents you installed and chose, such as Claude Code or Codex. Those programs talk to their own services under their own terms. Savrion adds no data of its own.
- **GitHub features.** Only when you connect GitHub, Savrion uses your own `gh` sign-in to read and change your repositories when you ask.
- **Feedback.** Only when you choose to send feedback, Savrion opens a page on GitHub in your browser. You see and send it yourself.
- **No tracking.** Savrion has no analytics, telemetry or crash upload.

Your chats and settings stay on your computer, in `%LOCALAPPDATA%\Savrion`.

## Reporting a problem

Report a wrongly signed file or a security problem as described in [SECURITY.md](SECURITY.md).
