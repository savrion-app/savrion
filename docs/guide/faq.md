# Common questions

### Why does Windows say the publisher is unknown?

The beta installer lacks a Windows publisher signature. Windows can’t verify who made it. A warning tells you to check the source. It doesn’t prove the file is safe. Cancel if you’re unsure. Once the release exists, check the exact file against the release on this repository. Leave Windows protections on.

### Which systems work?

This beta needs Windows 10 version 1809 or newer (x64) and Microsoft Edge WebView2. If setup reports missing WebView2, use the Microsoft page it offers to get the runtime. Mac and Linux are planned.

### Does Savrion include an AI subscription?

No. Sign in to Claude Code or Codex CLI with your provider. Your plan, usage limits and any charges apply. See [Set up a coding agent](agents.md) for installation, sign-in and experimental agents.

### Can I use a model on my own computer?

You can try [Ollama or LM Studio through OpenCode](agents.md#local-models-with-ollama-or-lm-studio). This setup is experimental. Check which provider and model are selected before sending code.

### Why can’t I open a project?

Projects and Undo need Git 2.45 or newer. Use **Get Git** if offered and then **Check again**. A chat without a project can still work.

### How do I see GitHub issues and pull requests?

Open a project connected to github.com and choose **Overview**, then **Issues** or **Pull requests**. You need GitHub CLI. If prompted, sign in through your browser. Review the permissions before accepting. They can include changing GitHub workflows. Keep sign-in codes private.

### Can an agent change other files?

Yes. **Full access** is selected at first start. Use **Ask me** and read each request. Commands can access other folders and the internet. Some added agents can skip permission prompts. Keep a separate backup of important work.

### Who can read my chats?

Savrion stores chats and attachments locally without encryption. Anyone using your Windows account could read them. Your agent may send messages, code and command output to its provider. **Settings → Privacy** lists local storage and connections. Keep secrets out of prompts and sample projects.

Sign-in codes typed in Savrion and passwords in Git addresses pass through it. Keep credentials out of Git addresses.

### Why won’t my iPhone photo open?

HEIC support is off for the beta. Export a copy as JPEG or PNG.

### Does closing the window stop a task?

Savrion may stay in the Windows tray. Stop active tasks in the app first. To exit, right-click its tray icon and choose **Quit Savrion**.

[First task guide](start.md) · [Get help](../../CONTRIBUTING.md) · [Back to Savrion](../../README.md)
