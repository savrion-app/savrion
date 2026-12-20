<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/guide/wordmark-dark.svg">
    <img src="docs/guide/wordmark.svg" width="190" height="43" alt="Savrion">
  </picture>
</h1>

<p align="center"><strong>Run Claude Code and Codex in parallel.</strong><br>
Give each task its own project copy and review changes in one lightweight, open-source Windows app.</p>

<p align="center">
  <strong>1.38 s</strong> ready to type · <strong>9.39 MB</strong> installer · <strong>202 MB</strong> idle memory · <strong>0.16%</strong> idle CPU<br>
  <a href="docs/guide/performance.md">Windows 0.1.0 beta, measured on one PC with a simulated agent</a>
</p>

<p align="center">
  <a href="https://github.com/savrion-app/savrion/releases/download/v0.1.0/Savrion-0.1.0-setup.exe"><img src="docs/guide/download-windows.svg" width="304" height="42" alt="Download Savrion 0.1.0 beta for Windows x64"></a><br>
  <a href="https://github.com/savrion-app/savrion/releases/tag/v0.1.0">Release notes</a> · <a href="#build-on-windows">Build from source</a> · <a href="docs/guide/start.md">First task guide</a> · <a href="docs/guide/faq.md">FAQ</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/guide/task-dark.png">
    <img src="docs/guide/task-light.png" width="680" alt="Savrion showing a payment bug, the agent’s explanation and the changed lines side by side">
  </picture>
</p>

<p align="center"><img src="docs/guide/retry.gif" width="680" alt="A test agent reads the payment code, asks a question and shows a fix for review"></p>

<p align="center"><em>A 14-second simulation with an example project. The model name illustrates the interface. No live agent ran.</em></p>

## Why use Savrion?

Say a customer gets charged twice. Ask Claude Code to fix the payment flow while Codex writes a test that catches the bug.

- **Catch clashes before you merge.** If two tasks change the same lines in their copies, Savrion flags the clash and asks which change should go first.
- **See who needs you.** The [task overview](docs/guide/overview.png) lists every task. Answer a question, or review and merge a finished task, right from its row while other agents keep working.
- **Choose what to keep.** Read the changes beside the chat, comment on lines and send the comments back to the agent as one message. Undo a turn or merge the changes. Check GitHub issues, pull requests and test results with GitHub CLI.
- **Find anything.** Press **Ctrl K** to search tasks, files, chats, commands and settings.
- **See what your agents can use.** The **Plugins** screen shows the MCP servers, plugins and skills of Claude Code and Codex in one list, with a switch for each.
- **Use the accounts you have.** Savrion is free. Your coding agents’ prices and usage limits still apply. [See supported agents and setup steps](docs/guide/agents.md).

## Try your first task

**Windows 10 version 1809 or newer (x64)** with Microsoft Edge WebView2. Mac and Linux are planned.

**Full access is selected on first start.** An agent can run commands, read private files and change files outside your project without asking. A project copy keeps edits separate but doesn’t isolate the agent.

1. After installation, open Savrion from **Start**. For a source build, use the [separate launch instructions](#build-on-windows). Choose **Start empty** if Savrion offers to bring older chats over.
2. The first screen lists your agents. Each row says whether the agent is ready and offers one step, such as **Get Claude Code**, **Get Codex CLI**, a sign-in or **Check again**. A first chat needs no folder or Git. Projects and Undo need Git 2.45 or newer.
3. Pick **Ask me**. Try one of the examples under the message box, or choose a spare project without secrets and ask “Find where this app starts. Explain it without changing files.”

## Agents and privacy

Savrion connects to Claude Code and Codex CLI. Install the agents you want to use separately. OpenCode and other agents using the Agent Client Protocol are experimental.

Savrion keeps chats, attachments and settings on your PC without encrypting them. Agents may contact their providers when Savrion starts to check usage limits. Your agent can send prompts, files and command output to its provider. GitHub features and commands can also use the internet. See **Settings → Privacy** for details.

Installed copies check GitHub once a day and download new versions by default. An update installs when you choose **Restart now**, when you quit, or after Savrion has waited in the tray for a while. It doesn’t install while an agent is working. Turn this off in **Settings → General → Look for new versions**. Standalone builds skip the automatic check.

## Beta limits

The installer has no Windows publisher signature. [Check the download before running it](docs/guide/faq.md#why-does-windows-say-the-publisher-is-unknown). HEIC photos need conversion to JPEG or PNG. Some added agents can act without asking. [Report a problem](CONTRIBUTING.md) or [report a security concern privately](SECURITY.md).

## Build on Windows

Use Git 2.45 or newer, Node.js 24 (releases use the version in `.node-version`), Rust 1.97 (rustup picks the version in `rust-toolchain.toml` by itself), Build Tools for Visual Studio with the **Desktop development with C++** workload (it includes the Windows SDK) and Microsoft Edge WebView2. Run these commands in the project folder.

```powershell
npm --prefix ui ci
npm --prefix ui run build
cargo build --release --locked -j 4 -p engine -p savrion
```

**Before opening a source build**, [back up your beta data](docs/guide/what-changed.md). This branch builds 0.1.1. Opening it with your usual data folder upgrades that folder and prevents 0.1.0 from reading it.

Quit Savrion from the tray. To try the build with separate chats, run the following in a fresh PowerShell window from the project folder. Use the same command each time you launch this build. Double-clicking the executable skips this setting.

```powershell
$env:SAVRION_DATA = Join-Path $env:LOCALAPPDATA 'Savrion-Development'
if ($env:SAVRION_DATA) { .\target\release\savrion.exe }
```

Keep `savrion-engine.exe` beside the app. A separate data folder still gives agents access to any projects you choose. Use a spare project.

[Contributing](CONTRIBUTING.md) · [Apache 2.0 license](LICENSE)
