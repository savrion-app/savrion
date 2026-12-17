# Your first task in Savrion

Use a spare project without passwords, customer data or private keys. Try a question before letting an agent make changes.

## 1. Get ready

You need Windows 10 version 1809 or newer (x64) and Microsoft Edge WebView2.

[Download Savrion 0.1.0 beta for Windows x64](https://github.com/savrion-app/savrion/releases/download/v0.1.0/Savrion-0.1.0-setup.exe). [Check the download](faq.md#why-does-windows-say-the-publisher-is-unknown) before opening `Savrion-0.1.0-setup.exe`. Keep the suggested installation folder or choose an empty private folder. If WebView2 is missing, use the Microsoft page the installer offers. After installation, open Savrion from **Start**.

You can also [build from source](../../README.md#build-on-windows) and open `target\release\savrion.exe`.

If Savrion finds older chats, choose **Start empty** to skip importing.

- If you don’t have Git, choose **Get Git**. Install Git 2.45 or newer for projects and Undo.
- If you don’t have a coding agent, choose **Get Codex CLI** and follow the Windows instructions, or install Claude Code. A desktop chat app alone may lack the command-line agent.
- Return to Savrion, choose **Check again** if offered and sign in to your agent.

## 2. Pick the folder and permissions

**Full access** lets an agent run commands and change files outside your project without asking.

![The first task screen defaults to Full access. Choose Ask me before opening a folder.](first-task.png)

*Full access is selected by default. Choose Ask me before opening a folder.*

Select **Choose a folder**, then your spare project. Savrion may ask **Do you trust this folder?** twice for different reasons.

- **Another Windows account owns the folder.** If you’re unsure, choose **Don’t trust it** and pick another folder. **Trust this folder** adds it to Git’s trusted folders for your Windows account, including outside Savrion.
- **Git can run programs from this project.** Read the list. Choose **Restrict Git** to open the project with those programs turned off, or **Cancel** to stop. Choose **Trust this folder** only if you trust the listed programs.

These choices affect Git. They don’t limit what an agent can do.

## 3. Send a task

Pick the agent in the message box and check it says **Ask me**. Type “Find where this app starts. Explain it without changing files.” Press Enter. Read requests before approving anything.

For an edit, choose **New task** and check the folder. Below the box, switch **In the folder itself** to **In its own copy**. Try “Add one sentence to the README explaining where the app starts.” Open **Review** when it finishes. Merge only if you want the change in your project.

[Common questions](faq.md) · [Back to Savrion](../../README.md)
