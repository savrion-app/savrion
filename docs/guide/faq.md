# Common questions

### Why does Windows say the publisher is unknown?

The beta installer lacks a Windows publisher signature. Windows can’t verify who made it. Leave Windows protections on and cancel if you’re unsure.

Get `Savrion-0.1.0-setup.exe` from the [official 0.1.0 release](https://github.com/savrion-app/savrion/releases/tag/v0.1.0). To check your copy, compare its SHA-256 with the `sha256` value in [windows-x64.txt](https://github.com/savrion-app/savrion/releases/download/v0.1.0/windows-x64.txt). If they differ, don’t run it. Savrion’s automatic update checks don’t cover the first installer you download yourself.

### Which systems work?

This beta needs Windows 10 version 1809 or newer (x64) and Microsoft Edge WebView2. If setup reports missing WebView2, use the Microsoft page it offers to get the runtime. Mac and Linux are in preview: see [Install](../../README.md#install).

### Does Savrion include an AI subscription?

No. Sign in to Claude Code or Codex CLI with your provider. Your plan, usage limits and any charges apply. See [Set up a coding agent](agents.md) for installation, sign-in and experimental agents.

### Can I use a model on my own computer?

You can try [Ollama or LM Studio through OpenCode](agents.md#local-models-with-ollama-or-lm-studio). This setup is experimental. Check which provider and model are selected before sending code.

### Why can’t I open a project?

Projects and Undo need Git 2.45 or newer. Use **Get Git** if offered and then **Check again**. A chat without a folder works without Git.

### How do I see GitHub issues and pull requests?

Open a project connected to github.com and choose **Overview**, then **Issues** or **Pull requests**. You need GitHub CLI. If prompted, sign in through your browser. Review the permissions before accepting. They can include changing GitHub workflows. Keep sign-in codes private.

### Can an agent change other files?

Yes. **Full access** is selected at first start. Use **Ask me** and read each request. Commands can access other folders and the internet. Some added agents can skip permission prompts. Keep a separate backup of important work.

### Who can read my chats?

Savrion saves chats, attachments and drafts on your computer without encryption. Anyone using your Windows account could read them. Even an unsent draft can contain a password you pasted. Keep secrets out of the message box.

### What can leave my computer?

Agents may contact their providers at startup to check usage limits. When you send a task or an automation runs, the agent may send messages, code and command output to its provider. Commands can use the internet, even with a local model. Git and GitHub actions can send project data to your hosting service.

Installed copies also check GitHub once a day and download new versions by default. To turn this off, open **Settings → General → Look for new versions**. See **Settings → Privacy** for storage and connection details.

Sign-in codes you type in Savrion, and passwords inside Git addresses, pass through Savrion. Keep credentials out of Git addresses.

### How do updates work?

When a new version is ready, the bottom of the sidebar says **Restart to update**. Choose it to see what’s new and restart, or keep working. If agents are still busy, Savrion waits for them before it restarts. **Settings → General** shows the version, **Check now** and what went wrong if an update failed, with one step to fix it.

### What if Savrion closes while I send a message?

If Savrion can’t confirm that a message arrived, it keeps a copy under the message box when you open it again. The card says whether the message started a task. It offers one next step, such as **Open task** or **Put back in the box**. Check the chat before sending it again.

### How do I find a task, file or setting?

Press **Ctrl K** and type. Search looks through tasks, files, chats, commands and settings. Use the arrow keys and press Enter.

### Can I use Savrion with only a keyboard?

Yes. Tab and the arrow keys move through lists, menus and dialogs, and a violet glow shows where you are. Press **Ctrl /** for all shortcuts. You can change them in **Settings → Shortcuts**. Savrion’s screens are checked with automated accessibility tests. Use with a screen reader such as Narrator hasn’t been tested yet.

### Why won’t my iPhone photo open?

HEIC support is off for the beta. Export a copy as JPEG or PNG.

### Does closing the window stop a task?

Savrion may stay in the Windows tray. Stop active tasks in the app first. To exit, right-click its tray icon and choose **Quit Savrion**.

[First task guide](start.md) · [Get help](../../CONTRIBUTING.md) · [Back to Savrion](../../README.md)
