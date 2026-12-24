<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/guide/wordmark-dark.svg">
    <img src="docs/guide/wordmark.svg" width="190" height="43" alt="Savrion">
  </picture>
</h1>

<p align="center"><strong>All your AI coding agents. One app.</strong><br>
Run Claude Code, Codex and about 35 other agents side by side in one calm app. Give each task its own copy of your project, then review and merge what you want to keep. Free and open source.</p>

<p align="center">
  <a href="https://github.com/savrion-app/savrion/releases/download/v0.1.2/Savrion-0.1.2-setup.exe"><img src="docs/guide/download-windows.svg" width="304" height="42" alt="Download Savrion 0.1.2 beta for Windows x64"></a><br>
  <a href="#install">Mac and Linux (preview)</a> · <a href="docs/RELEASE-NOTES-0.1.1.md">Release notes</a> · <a href="docs/guide/start.md">First task guide</a> · <a href="docs/guide/faq.md">FAQ</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/guide/task-dark.png">
    <img src="docs/guide/task-light.png" width="680" alt="Savrion showing a payment bug, the agent’s explanation and the changed lines side by side">
  </picture>
</p>

<p align="center"><img src="docs/guide/retry.gif" width="680" alt="A test agent reads the payment code, asks a question and shows a fix for review"></p>

<p align="center"><em>A 14-second simulation with an example project. The model name illustrates the interface. No live agent ran.</em></p>

## New in 0.1.1: a calmer look

- **A quieter message box.** Model, effort and permission sit in one button. The agent’s logo shows next to the model and on its replies, so you always see who is answering.
- **New icons, clearer themes.** The icons are bolder and rounder. The theme picker in **Settings → Appearance** is clearer, and the light theme is redesigned.
- **Start by typing.** No setup screen. If your agent still needs installing or a sign-in, one line on the message box says so, with one button. A message you send before it’s ready shows as a chat straight away and goes as soon as the agent is ready.
- **Waiting messages stay in the chat.** What you send while an agent works stands at the end of the chat as a bubble. Edit it, send it now or cancel it.
- **Pictures and files in answers.** Pictures from an agent show in the chat. Documents, sheets, sound and video it makes get **Open** and **Save as** under the answer.
- **See when you’ll run out.** A small ring beside Send shows how full the chat’s memory is. **Settings → Usage** draws where your plan goes at this pace, and lets you use a saved Codex limit reset.
- **Seven more agents supported** on Windows and Linux, and a first preview for Mac and Linux.

[Everything that’s new](docs/RELEASE-NOTES-0.1.1.md)

## What it does

Say a customer gets charged twice. Ask Claude Code to fix the payment flow while Codex writes a test that catches the bug.

- **Run agents side by side.** Each task gets its own copy of the project, so agents don’t trip over each other. Or work straight in your folder, or chat without one.
- **See who needs you.** The [task overview](docs/guide/overview.png) shows every task. Answer a question, review or merge right from its row.
- **Catch clashes before you merge.** When two tasks change the same lines, Savrion says so and asks which goes first.
- **Keep only what you want.** Read the changes beside the chat, comment on lines and send the comments back as one message. Undo a turn or merge.
- **Find anything.** **Ctrl K** searches tasks, files, chats, commands and settings.
- **Use the accounts you have.** Savrion is free. Your agents’ own prices and limits still apply.

## Which agents work

| Agent | Support |
| --- | --- |
| **Claude Code**, **Codex CLI** | Built in |
| **OpenCode**, **Goose**, **Qwen Code**, **Kimi Code**, **Mistral Vibe**, **Cline**, **Aider** | Supported on Windows and Linux |
| 29 more, such as Gemini CLI, Copilot CLI and Cursor CLI, and any agent that speaks the [Agent Client Protocol](https://agentclientprotocol.com) | Experimental: Savrion finds and connects them, but they haven’t passed our tests on both Windows and Linux |

We ran the seven supported agents for real on GitHub’s Windows and Linux machines, with a small local model. We haven’t tried them with each maker’s own models or paid plans. Aider changes files without asking first.

Install the agents you want separately. [Setup steps per agent](docs/guide/agents.md).

## Install

| System | Status | Needs |
| --- | --- | --- |
| Windows 10 1809 or newer, x64 | Beta | Microsoft Edge WebView2 |
| macOS 13.3 or newer, Apple Silicon or Intel | **Preview** | – |
| Linux x64 | **Preview** | Ubuntu 24.04+ or Fedora 40+ (glibc 2.39), WebKitGTK 4.1 |

Mac and Linux builds were tested in a real window on GitHub’s Macs (Apple Silicon and Intel) and on Ubuntu, but nobody has reported on their own Mac or Linux PC yet. Expect rough edges and please [report what you find](CONTRIBUTING.md).

Projects and Undo need Git. The one you have is probably fine: 2.45.1 or newer, or an older one from 2.34 on that has the security update of May 2024. The Git of Ubuntu 22.04, Ubuntu 24.04 and Debian 12 has it once your system is up to date, and Apple’s Git 2.39.5 works too. A first chat needs no folder or Git.

### Windows

Download [Savrion-0.1.2-setup.exe](https://github.com/savrion-app/savrion/releases/download/v0.1.2/Savrion-0.1.2-setup.exe) and run it.

The installer has no Windows publisher signature yet, so SmartScreen may say **Windows protected your PC**. Choose **More info**, check the file name, then **Run anyway**. To check your copy first, see [Why does Windows say the publisher is unknown?](docs/guide/faq.md#why-does-windows-say-the-publisher-is-unknown)

**Coming from 0.1.0?** 0.1.1 upgrades your data and makes a backup first. 0.1.0 can’t open the upgraded data. [Read this before upgrading](docs/guide/what-changed.md).

### Mac (preview)

Savrion for Mac has no Apple developer signature (it’s ad-hoc signed) and isn’t notarized, so macOS doesn’t open it with a plain double-click the first time. Pick one way:

**Terminal.** This downloads the app for your Mac, checks its SHA-256 and code signature, copies it into Applications and removes the download warning from Savrion only. It doesn’t use `sudo` or change system settings.

```sh
curl -fsSLO https://github.com/savrion-app/savrion/releases/latest/download/install.sh
less install.sh     # read it first
sh install.sh
```

**Disk image.** Download `Savrion-macos-arm64.dmg` (Apple Silicon) or `Savrion-macos-x64.dmg` (Intel) from the [latest release](https://github.com/savrion-app/savrion/releases/latest) and drag Savrion to Applications.

1. Double-click Savrion. macOS refuses to open it. Choose **Done**.
2. Open **System Settings → Privacy & Security**, scroll to **Security** and choose **Open Anyway** next to Savrion. Enter your password.
3. Choose **Open**. After this, Savrion opens normally.

If macOS says Savrion **is damaged**, don’t work around it. Delete the copy and [report it](CONTRIBUTING.md).

### Linux (preview)

Get one of these from the [latest release](https://github.com/savrion-app/savrion/releases/latest):

- **AppImage** (`Savrion-linux-x64.AppImage`): one file, no install. Make it executable (`chmod +x`) and run it.
- **.deb** (`savrion_0.1.2_amd64.deb`) for Ubuntu 24.04+ and Debian 13+: `sudo apt install ./savrion_0.1.2_amd64.deb`
- **.tar.gz** (`Savrion-linux-x64.tar.gz`): unpack anywhere and run `Savrion/savrion`.

The AppImage and .tar.gz use the system’s WebKitGTK 4.1 and GTK 3:

```sh
sudo apt install libwebkit2gtk-4.1-0 libgtk-3-0t64 libayatana-appindicator3-1 libxdo3 git     # Ubuntu
sudo dnf install webkit2gtk4.1 gtk3 libayatana-appindicator-gtk3 libxdo fuse3 git            # Fedora
```

The Git that comes with Ubuntu 22.04, Ubuntu 24.04 and Debian 12 works, once its updates are installed: `sudo apt update && sudo apt install git`.

Ubuntu 22.04 and older can’t start these builds. There is no .rpm yet: on Fedora, use the AppImage or the .tar.gz.

Every release has a `SHA256SUMS.txt` to check your download against.

## Your first task

**Full access is selected on first start.** An agent can then run commands, read private files and change files outside your project without asking. A project copy keeps edits apart but doesn’t isolate the agent.

1. Open Savrion. Choose **Start empty** if it offers to bring older chats over.
2. You land on the message box. If your agent needs something, a line on the box says what, with one button such as **Get Claude Code** or **Sign in to Claude**. **Other agents** lists the rest.
3. Open the button with the model and pick **Ask me**. Try an example under the message box, or choose a spare project without secrets and ask “Find where this app starts. Explain it without changing files.”

More in the [first task guide](docs/guide/start.md).

## Privacy and updates

Savrion keeps chats, attachments and settings on your computer without encrypting them. Your agent can send prompts, files and command output to its provider. GitHub features use the internet. See **Settings → Privacy**.

Savrion checks GitHub once a day for a new version, signed with an offline key. On Windows and in a Mac app, AppImage or .tar.gz folder it installs the update when you restart, never while an agent works. A .deb copy does so after you click Restart and enter your computer’s password. Turn this off in **Settings → General → Look for new versions**.

## Good to know

- The Windows installer is about **10 MB**. An earlier 0.1.1 test build used about **208 MB** of memory at idle, on one Windows PC with a simulated agent. We haven’t published a start time for 0.1.1 yet. [How we measured](docs/guide/performance.md).
- Many chats? The first start after updating from 0.1.0 makes a backup and can take a while. [How long it took with 5,000 chats](docs/guide/what-changed.md#starting-with-many-chats).
- The built-in browser tab and notification sounds work on Windows only.
- HEIC photos need converting to JPEG or PNG.
- Everything we haven’t verified yet is listed in [Known limitations](docs/GAPS.md).

[Report a problem](CONTRIBUTING.md) · [Report a security concern privately](SECURITY.md)

## Build on Windows

<!-- Waits for the owner's yes to speaking a message: "it includes the Windows SDK and the CMake that the program for speech needs". -->

Use Git 2.45 or newer, Node.js 24 (releases use the version in `.node-version`), Rust 1.97 (rustup picks the version in `rust-toolchain.toml` by itself), Build Tools for Visual Studio with the **Desktop development with C++** workload (it includes the Windows SDK) and Microsoft Edge WebView2. Run these commands in the project folder.

```powershell
npm --prefix ui ci
npm --prefix ui run build
cargo build --release --locked -j 4 -p engine -p savrion
```

**Before opening a source build**, [back up your data](docs/guide/what-changed.md). Opening a 0.1.1 build with your usual data folder upgrades that folder and prevents 0.1.0 from reading it.

Quit Savrion from the tray. To try the build with separate chats, run the following in a fresh PowerShell window from the project folder. Use the same command each time you launch this build. Double-clicking the executable skips this setting.

```powershell
$env:SAVRION_DATA = Join-Path $env:LOCALAPPDATA 'Savrion-Development'
if ($env:SAVRION_DATA) { .\target\release\savrion.exe }
```

Keep `savrion-engine.exe` beside the app. A separate data folder still gives agents access to any projects you choose. Use a spare project.

Mac and Linux builds: see [packaging/mac](packaging/mac/README.md) and [packaging/linux](packaging/linux/README.md).

Savrion is made by Dan ([Dandr1s](https://github.com/Dandr1s)). It’s an independent project, not made or endorsed by the makers of the agents it runs.

[Contributing](CONTRIBUTING.md) · [Apache 2.0 license](LICENSE)
