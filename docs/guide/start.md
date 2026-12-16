# Your first task in Savrion

Use a spare project without passwords, customer data or private keys. Try a question before letting an agent make changes.

## 1. Get ready

The Windows beta download is pending. When available, use the setup file under **Releases → Assets** in this repository. [Why Windows may warn you](faq.md). You can also [build from source](../../README.md#build-on-windows).

Use Windows 10 version 1809 or newer (x64). If the installer says Microsoft Edge WebView2 is missing, use the Microsoft page it offers to get the runtime.

Keep the suggested installation folder or choose an empty private folder. Open Savrion from Start after installation. If it finds older chats, choose **Start empty** to skip importing.

- If you don’t have Git, choose **Get Git**. Install Git 2.45 or newer for projects and Undo.
- If you don’t have a coding agent, choose **Get Codex CLI** and follow the Windows instructions, or install Claude Code. A desktop chat app alone may lack the command-line agent.
- Return to Savrion, choose **Check again** if offered and sign in to your agent.

## 2. Pick the folder and permissions

**Full access** lets an agent run commands and change files outside your project without asking.

![The first task screen defaults to Full access. Choose Ask me before opening a folder.](first-task.png)

*Full access is selected by default. Choose Ask me before opening a folder.*

Select **Choose a folder**, then your spare project. If you see **Do you trust this folder?**, read which programs Git could run. Choose **Restrict Git** to keep those programs off or **Cancel** if unsure. This choice applies to Git. It doesn’t restrict what an agent can do.

## 3. Send a task

Pick the agent in the message box and check it says **Ask me**. Type “Find where this app starts. Explain it without changing files.” Press Enter. Read requests before approving anything.

For an edit, choose **New task** and check the folder. Below the box, switch **In the folder itself** to **In its own copy**. Try “Add one sentence to the README explaining where the app starts.” Open **Review** when it finishes. Merge only if you want the change in your project.

[Common questions](faq.md) · [Back to Savrion](../../README.md)
