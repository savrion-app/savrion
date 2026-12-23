<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/guide/wordmark-dark.svg">
    <img src="docs/guide/wordmark.svg" width="190" height="43" alt="Savrion">
  </picture>
</h1>

<p align="center"><strong>All your AI coding agents. One app.</strong><br>
Run Claude Code, Codex and about 35 other agents side by side in one calm app. Give each task its own copy of your project, then review and merge what you want to keep. Free and open source.</p>

<p align="center">
  <a href="https://github.com/savrion-app/savrion/releases/download/v0.2.0/Savrion-0.2.0-setup.exe"><img src="docs/guide/download-windows.svg" width="304" height="42" alt="Download Savrion 0.2.0 beta for Windows x64"></a><br>
  <a href="#install">Mac and Linux (preview)</a> · <a href="docs/RELEASE-NOTES-0.2.0.md">Release notes</a> · <a href="docs/guide/start.md">First task guide</a> · <a href="docs/guide/faq.md">FAQ</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/guide/task-dark.png">
    <img src="docs/guide/task-light.png" width="680" alt="Savrion showing a payment bug, the agent’s explanation and the changed lines side by side">
  </picture>
</p>

<p align="center"><img src="docs/guide/retry.gif" width="680" alt="A test agent reads the payment code, asks a question and shows a fix for review"></p>

<p align="center"><em>A 14-second simulation with an example project. The model name illustrates the interface. No live agent ran.</em></p>

## New in 0.2.0

- **Files beside the chat.** Open PDF, Word, Excel, PowerPoint, pictures, web pages, film and sound next to your chat. Change text files yourself in the **Files** tab.
- **Branches.** Open another branch or make a new one from the line under the message box.
- **A second opinion.** Let another agent look for mistakes in the changes. It gives a list and changes nothing.
- **Ask on the side.** Ask a question about a chat while Claude Code or Codex goes on.
- **Agents stay up to date.** Savrion updates Claude Code and Codex while nothing works with them. You can turn it off.
- **No internet?** Your message waits and goes when you’re online again.
- **Calmer menus**, and many repairs for Mac and Linux.

[Everything that’s new](docs/RELEASE-NOTES-0.2.0.md) · [What came with 0.1.1](docs/RELEASE-NOTES-0.1.1.md)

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
| Linux x64 | **Preview** | Ubuntu 22.04, Debian 12 or a current Fedora, or newer (glibc 2.35), WebKitGTK 4.1 |

Mac and Linux builds were tested in a real window on GitHub’s Macs (Apple Silicon and Intel) and on Ubuntu, but nobody has reported on their own Mac or Linux PC yet. Expect rough edges and please [report what you find](CONTRIBUTING.md).

**Have 0.1.1 on a Mac or Linux?** Download the newest version again yourself. In 0.1.1 the page was drawn far too large, so its update button may be out of reach. Your chats and settings stay.

Projects and Undo need Git 2.45.1 or newer. The Git of Ubuntu 24.04 works too, once its updates are installed. <!-- only if it’s in: older Git --> A first chat needs no folder or Git.

### Windows

Download [Savrion-0.2.0-setup.exe](https://github.com/savrion-app/savrion/releases/download/v0.2.0/Savrion-0.2.0-setup.exe) and run it.

The installer has no Windows publisher signature yet, so SmartScreen may say **Windows protected your PC**. Choose **More info**, check the file name, then **Run anyway**. To check your copy first, see [Why does Windows say the publisher is unknown?](docs/guide/faq.md#why-does-windows-say-the-publisher-is-unknown)

**Coming from 0.1.0?** Every version since 0.1.1 upgrades your data and makes a backup first. 0.1.0 can’t open the upgraded data. [Read this before upgrading](docs/guide/what-changed.md#before-you-upgrade-from-010).

### Mac (preview)

**This version needs macOS 13.3 or newer.**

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
- **.deb** (`savrion_0.2.0_amd64.deb`) for Ubuntu 22.04+ and Debian 12+: `sudo apt install ./savrion_0.2.0_amd64.deb`
- **.rpm** (`savrion-0.2.0-1.x86_64.rpm`) for Fedora: `sudo dnf install ./savrion-0.2.0-1.x86_64.rpm`. It doesn’t update itself: Savrion says when there is a new version, and you install it.
- **.tar.gz** (`Savrion-linux-x64.tar.gz`): unpack anywhere and run `Savrion/savrion`.

The AppImage and .tar.gz use the system’s WebKitGTK 4.1 and GTK 3:

```sh
sudo apt install libwebkit2gtk-4.1-0 libgtk-3-0t64 libayatana-appindicator3-1 libxdo3 git     # Ubuntu 24.04+, Debian 13+
sudo apt install libwebkit2gtk-4.1-0 libgtk-3-0 libayatana-appindicator3-1 libxdo3 git        # Ubuntu 22.04, Debian 12
sudo dnf install webkit2gtk4.1 gtk3 libayatana-appindicator-gtk3 libxdo fuse3 git            # Fedora
```

The Git that comes with Ubuntu 22.04 and Debian 12 is too old. To get a newer one:

- **Ubuntu 22.04:** `sudo add-apt-repository ppa:git-core/ppa && sudo apt update && sudo apt install git`
- **Debian 12:** Git’s own site has no ready package with a newer version, so [build it from source](https://git-scm.com/install/source).

Systems older than Ubuntu 22.04 and Debian 12 can’t start these builds.

Every release has a `SHA256SUMS.txt` to check your download against.

## Your first task

**Full access is selected on first start.** An agent can then run commands, read private files and change files outside your project without asking. A project copy keeps edits apart but doesn’t isolate the agent.

1. Open Savrion. Choose **Start empty** if it offers to bring older chats over.
2. You land on the message box. If your agent needs something, a line on the box says what, with one button such as **Get Claude Code** or **Sign in to Claude**. **Other agents** lists the rest.
3. Open the button with the model and pick **Ask me**. Try an example under the message box, or choose a spare project without secrets and ask “Find where this app starts. Explain it without changing files.”

More in the [first task guide](docs/guide/start.md).

## Privacy and updates

Savrion keeps chats, attachments and settings on your computer without encrypting them. Your agent can send prompts, files and command output to its provider. GitHub features use the internet. See **Settings → Privacy**.

Savrion checks GitHub once a day for a new version, signed with an offline key. On Windows, on a Mac and in an AppImage or .tar.gz folder, it installs the update when you choose to restart, when you quit Savrion, or after its windows have been closed for about ten minutes. It never does so while an agent works. A .deb copy only installs it after you choose to restart and enter your computer’s password. An .rpm copy doesn’t update itself. Turn this off in **Settings → General → Look for new versions**.

Savrion also keeps Claude Code and Codex up to date. It asks npm once a day which version is newest. This happens while Savrion is open and for about a minute after its last window closes, not after you quit it. [How it works](docs/guide/agents.md#staying-up-to-date).

## Good to know

- An earlier 0.1.1 test build used about **208 MB** of memory at idle, on one Windows PC with a simulated agent. We haven’t measured 0.2.0 yet. [How we measured](docs/guide/performance.md).
- Many chats? The first start after updating from 0.1.0 makes a backup and can take a while. [How long it took with 5,000 chats](docs/guide/what-changed.md#starting-with-many-chats).
- The built-in browser tab works on Windows only.
- HEIC photos need converting to JPEG or PNG.
- Everything we haven’t verified yet is listed in [Known limitations](docs/GAPS.md).

[Report a problem](CONTRIBUTING.md) · [Report a security concern privately](SECURITY.md)

## Build on Windows

<!-- Waits for the owner's yes to speaking a message: "it includes the Windows SDK and the CMake that the program for speech needs". -->

Use Git 2.45.1 or newer, Node.js 24 (releases use the version in `.node-version`), Rust 1.97 (rustup picks the version in `rust-toolchain.toml` by itself), Build Tools for Visual Studio with the **Desktop development with C++** workload (it includes the Windows SDK) and Microsoft Edge WebView2. Run these commands in the project folder.

```powershell
npm --prefix ui ci
npm --prefix ui run build
cargo build --release --locked -j 4 -p engine -p savrion
```

**Before opening a source build**, [back up your data](docs/guide/what-changed.md#before-you-upgrade-from-010). Opening a build of 0.1.1 or newer with your usual data folder upgrades that folder and prevents 0.1.0 from reading it.

Quit Savrion from the tray. To try the build with separate chats, run the following in a fresh PowerShell window from the project folder. Use the same command each time you launch this build. Double-clicking the executable skips this setting.

```powershell
$env:SAVRION_DATA = Join-Path $env:LOCALAPPDATA 'Savrion-Development'
if ($env:SAVRION_DATA) { .\target\release\savrion.exe }
```

Keep `savrion-engine.exe` beside the app. A separate data folder still gives agents access to any projects you choose. Use a spare project.

Mac and Linux builds: see [packaging/mac](packaging/mac/README.md) and [packaging/linux](packaging/linux/README.md).

Savrion is made by Dan ([Dandr1s](https://github.com/Dandr1s)). It’s an independent project, not made or endorsed by the makers of the agents it runs.

[Contributing](CONTRIBUTING.md) · [Apache 2.0 license](LICENSE)
