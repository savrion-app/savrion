# Common questions

### Why does Windows say the publisher is unknown?

The beta installer lacks a Windows publisher signature. Windows can’t verify who made it. Leave Windows protections on and cancel if you’re unsure.

Get `Savrion-0.2.0-setup.exe` from the [official 0.2.0 release](https://github.com/savrion-app/savrion/releases/tag/v0.2.0). To check your copy, open PowerShell in your download folder and run `Get-FileHash .\Savrion-0.2.0-setup.exe`. Compare the result with the `sha256` value in [windows-x64.txt](https://github.com/savrion-app/savrion/releases/download/v0.2.0/windows-x64.txt). If they differ, don’t run it. Savrion’s automatic update checks don’t cover the first installer you download yourself.

### Which systems work?

- **Windows (beta):** Windows 10 version 1809 or newer (x64) and Microsoft Edge WebView2. If setup reports missing WebView2, use the Microsoft page it offers to get the runtime.
- **Mac (preview):** macOS 13.3 or newer, Apple Silicon or Intel. The app isn’t signed by a registered Apple developer.
- **Linux (preview):** x64 with glibc 2.35 or newer and WebKitGTK 4.1, such as Ubuntu 22.04, Debian 12 or a current Fedora, or newer versions of them.

Steps for each: [Install](../../README.md#install).

### Which agents work?

Claude Code and Codex CLI are built in. OpenCode, Goose, Qwen Code, Kimi Code, Mistral Vibe, Cline and Aider are supported on Windows and Linux. 29 more connect too, but they’re experimental. See [Set up a coding agent](agents.md).

### Does Savrion include an AI subscription?

No. Sign in to Claude Code or Codex CLI with your provider. Your plan, usage limits and any charges apply. See [Set up a coding agent](agents.md) for installation and sign-in.

### Can I use a model on my own computer?

Yes, with [Ollama or LM Studio through OpenCode](agents.md#local-models-with-ollama-or-lm-studio). We tested OpenCode with Ollama, not with LM Studio. A small model makes more mistakes. Check which provider and model are selected before sending code.

### Everything is far too large on my Mac or Linux. What can I do?

You have 0.1.1. [Download the newest version](https://github.com/savrion-app/savrion/releases/latest) again and install it over the old one. The update button of 0.1.1 may be out of reach. Your chats and settings stay.

### Why does macOS refuse to open Savrion?

The app isn’t signed by Apple. Double-click it once and choose **Done**. Then open **System Settings → Privacy & Security**, choose **Open Anyway** next to Savrion and enter your password. You do this once. [All steps](../../README.md#mac-preview).

### Why can’t I open a project?

Projects and Undo need Git 2.45.1 or newer. The Git of Ubuntu 24.04 works too, once its updates are installed. <!-- only if it’s in: older Git --> Use **Get Git** if offered and then **Check again**. A chat without a folder works without Git.

The Git that comes with Ubuntu 22.04 and Debian 12 is too old. To get a newer one:

- **Ubuntu 22.04:** `sudo add-apt-repository ppa:git-core/ppa && sudo apt update && sudo apt install git`
- **Debian 12:** Git’s own site has no ready package with a newer version, so [build it from source](https://git-scm.com/install/source).

### How do I see GitHub issues and pull requests?

Open a project connected to github.com and choose **Overview**, then **Issues** or **Pull requests**. You need GitHub CLI. If prompted, sign in through your browser. Review the permissions before accepting. They can include changing GitHub workflows. Keep sign-in codes private.

### Can an agent change other files?

Yes. **Full access** is selected at first start. Use **Ask me** and read each request. Commands can access other folders and the internet. Some added agents can skip permission prompts. Keep a separate backup of important work.

### Who can read my chats?

Savrion saves chats, attachments and drafts on your computer without encryption. Anyone using your account on this computer could read them. Even an unsent draft can contain a password you pasted. Keep secrets out of the message box.

### What can leave my computer?

Agents may contact their providers at startup to check usage limits. When you send a task or an automation runs, the agent may send messages, code and command output to its provider. Commands can use the internet, even with a local model. Git and GitHub actions can send project data to your hosting service.

With **Full access** and **Automatic**, Codex can also search the web.

Installed copies also check GitHub once a day and download new versions by default. To turn this off, open **Settings → General → Look for new versions**. If you have Claude Code or Codex, Savrion asks npm once a day for their newest version. To turn that off, open **Settings → Agents and models**.

A few things only connect when you use them: apps with your own key, such as OpenAI, a web page that you allow to use the internet, a skill you add from a link, and the speech model that you can download. See **Settings → Privacy** for storage and connection details.

Sign-in codes you type in Savrion, and passwords inside Git addresses, pass through Savrion. Keep credentials out of Git addresses.

### How do updates work?

When a new version is ready, the bottom of the sidebar says **Restart to update**. Choose it to see what’s new and restart, or keep working. If agents are still busy, Savrion waits for them before it restarts. **Settings → General** shows the version, **Check now** and what went wrong if an update failed, with one step to fix it. On Linux, a .deb copy asks for your computer’s password first.

If you don’t restart, the update is installed when you quit Savrion and no agent works. It’s also installed after all its windows have been closed for about ten minutes, if nothing is running and you have no unsent text. Savrion then stays in the background. A .deb copy does neither: it only installs an update when you choose to restart. An .rpm copy doesn’t update itself.

### Do Claude Code and Codex update by themselves?

Yes, while Savrion is open and for about a minute after its last window closes. Not after you quit it. Savrion waits until nothing on your computer works with that agent. You can turn it off in **Settings → Agents and models**. [How it works](agents.md#staying-up-to-date).

### What if I have no internet?

Your message waits in the chat and goes when you’re online again, as long as Savrion runs. **Send anyway** sends it now. A model on your own computer doesn’t wait.

### What if Savrion closes while I send a message?

If Savrion can’t confirm that a message arrived, it keeps a copy under the message box when you open it again. The card says whether the message started a task. It offers one next step, such as **Open task** or **Put back in the box**. Check the chat before sending it again.

### Can I change a message that waits?

Yes. A message you send while an agent works stands at the end of the chat. Point at it to edit it, move it or send it now, or choose **Cancel**.

### Can I use a saved limit reset?

For Codex, yes: in **Settings → Usage**, if your plan has one. We tested this with a pretend Codex only. Claude doesn’t let other apps use a reset, so Savrion links to your usage page on claude.ai.

### Can I see times as 12 or 24 hours?

Times follow your computer. To change that, open **Settings → Appearance → Text and layout → Clock**.

### How do I find a task, file or setting?

Press **Ctrl K** and type. Search looks through tasks, files, chats, commands and settings. Use the arrow keys and press Enter.

### Can I use Savrion with only a keyboard?

Yes. Tab and the arrow keys move through lists, menus and dialogs, and a violet glow shows where you are. Press **Ctrl /** for all shortcuts. You can change them in **Settings → Shortcuts**. Savrion’s screens are checked with automated accessibility tests. Use with a screen reader such as Narrator hasn’t been tested yet.

### Why won’t my iPhone photo open?

Savrion can’t open HEIC photos yet. Export a copy as JPEG or PNG.

### Does closing the window stop a task?

Not always. Savrion may stay in the tray and keep working. Stop active tasks in the app first. To exit on Windows, right-click its tray icon and choose **Quit Savrion**. On a Mac, use **Quit Savrion** in the app menu.

[First task guide](start.md) · [Get help](../../SUPPORT.md) · [Back to Savrion](../../README.md)
