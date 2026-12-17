<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/guide/wordmark-dark.svg">
    <img src="docs/guide/wordmark.svg" width="190" height="43" alt="Savrion">
  </picture>
</h1>

<p align="center">Run Claude Code and Codex side by side and review their changes in one open-source Windows app.</p>

<p align="center">
  <img src="docs/guide/windows.svg" width="304" height="42" alt="Download for Windows — coming soon"><br>
  <a href="#build-on-windows">Build from source now</a> · <a href="docs/guide/start.md">First task guide</a> · <a href="docs/guide/faq.md">FAQ</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/guide/task-dark.png">
    <img src="docs/guide/task-light.png" width="680" alt="Savrion showing a payment bug, the agent’s explanation and the changed lines side by side">
  </picture>
</p>

<p align="center"><img src="docs/guide/retry.gif" width="680" alt="A test agent reads the payment code, asks a question and shows a fix for review"></p>

<p align="center"><em>A 14-second simulation with an example project. The model name illustrates the interface. No live agent ran.</em></p>

## Try your first task

**Windows 10 version 1809 or newer (x64)** with Microsoft Edge WebView2. Mac and Linux are planned.

**Full access is selected on first start.** An agent can run commands, read private files and change files outside your project without asking. A project copy keeps edits separate but doesn’t isolate the agent.

1. Open Savrion from `target\release\savrion.exe` after building. Choose **Start empty** if offered. If needed, use **Get Git** and **Get Codex CLI**. Projects and Undo need Git 2.45 or newer.
2. Select **Check again** if offered. Sign in to Codex CLI or Claude Code. Pick **Ask me**, then **Choose a folder**. Start with a spare project without secrets.
3. Pick your agent and try “Find where this app starts. Explain it without changing files.”

## Work on more than one task

- Give each task a separate copy of your project and compare the changes before merging.
- See [which tasks need you](docs/guide/overview.png), answer questions and move a chat to its own window.
- Read GitHub issues, review pull requests and check test results with GitHub CLI.

## Agents and privacy

Claude Code and Codex CLI use your existing accounts. Provider charges can apply. OpenCode and other agents using the Agent Client Protocol are experimental.

Savrion keeps chats, attachments and settings on your PC without encrypting them. Agents may contact their providers when Savrion starts to check usage limits. Your agent can send prompts, files and command output to its provider. GitHub features and commands can also use the internet. Installed copies check GitHub for updates by default. Standalone builds skip this check. See **Settings → Privacy**.

## Beta limits

The installer has no Windows publisher signature. HEIC photos need conversion to JPEG or PNG. Some added agents can act without asking. [Report a problem](CONTRIBUTING.md) or [report a security concern privately](SECURITY.md).

## Build on Windows

Use Git 2.45 or newer, Node.js 24, Rust 1.97 or newer, Visual Studio C++ Build Tools, the Windows SDK and Microsoft Edge WebView2. Run these commands in the project folder.

```powershell
npm --prefix ui ci
npm --prefix ui run build
cargo build --release --locked -j 4 -p engine -p savrion
```

Open `target\release\savrion.exe` with `savrion-engine.exe` beside it.

[Contributing](CONTRIBUTING.md) · [Apache 2.0 license](LICENSE)
