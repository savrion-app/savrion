# Your first task in Savrion

Use a spare project without passwords, customer data or private keys. Open Savrion as a regular Windows user. Running it as administrator can give agents extra access.

## 1. Get ready

You need Windows 10 version 1809 or newer (x64) and Microsoft Edge WebView2. On Mac or Linux, follow the [install steps](../../README.md#install) instead.

[Download Savrion 0.1.2 beta for Windows x64](https://github.com/savrion-app/savrion/releases/download/v0.1.2/Savrion-0.1.2-setup.exe). [Check the download](faq.md#why-does-windows-say-the-publisher-is-unknown) before opening `Savrion-0.1.2-setup.exe`. Keep the suggested installation folder or choose an empty private folder. If WebView2 is missing, use the Microsoft page the installer offers. After installation, open Savrion from **Start**.

**Coming from 0.1.0?** [Read this before upgrading](what-changed.md#before-you-upgrade-from-010).

Building from source? [Back up first](what-changed.md#before-you-upgrade-from-010), then [launch with separate chats](../../README.md#build-on-windows).

If Savrion finds older chats, choose **Start empty** to skip importing.

You land on the message box. If your agent needs something, one line on the box says what, with one button:

- **It isn’t installed.** Choose **Get Claude Code** or **Get Codex** and follow the instructions for your system. A desktop chat app alone may lack the command-line agent. When you come back to Savrion, it checks again by itself.
- **It needs an update.** Your Claude Code is too old for Savrion. Choose **Get Claude Code** and update it with that guide.
- **It isn’t signed in.** Choose the sign-in button. Your browser opens for it.
- **It doesn’t answer.** Choose **Check again**. The first start of an agent can be slow.

You can already send your first message. It waits in its own chat and goes when the agent is ready, as long as Savrion is open.

**Other agents** lists the rest. **What each needs** in there compares installation, sign-in, models and payment. If an agent stays missing, see [Set up a coding agent](agents.md).

A first chat needs no folder or Git. Projects and Undo need Git 2.45.1 or newer. The Git of Ubuntu 24.04 works too, once its updates are installed. If Savrion offers **Get Git**, install it from there.

## 2. Pick the folder and permissions

**Full access** lets an agent run commands and change files outside your project without asking.

![The first task screen defaults to Full access. Choose Ask me before opening a folder.](first-task.png)

*Full access is selected by default. Choose Ask me before opening a folder.*

Under the message box, open the folder menu (**No folder**), select **Choose a folder**, then your spare project. Savrion may ask **Do you trust this folder?** twice for different reasons.

- **Another Windows account owns the folder.** If you’re unsure, choose **Don’t trust it** and pick another folder. **Trust this folder** adds it to Git’s trusted folders for your Windows account, including outside Savrion.
- **Git can run programs from this project.** Read the list. Choose **Restrict Git** to open the project with those programs turned off, or **Cancel** to stop. Choose **Trust this folder** only if you trust the listed programs.

These choices affect Git. They don’t limit what an agent can do.

## 3. Send a task

Open the button with the model. Pick Claude Code or Codex, then **Ask me**. Type “Find where this app starts. Explain it without changing files.” Press Enter. Read requests before approving anything.

Without a folder, try one of the examples under the box. Selecting one puts its words in the box.

While the agent works, you can send more. Those messages wait at the end of the chat, where you can edit or cancel them.

Type **/** in the box to see commands and skills you can use. A command such as `/review` that you send together with an issue, a file’s text or a page note can reach the agent as ordinary words. Send the command alone to run it.

An automation with such a command gives the agent ordinary words when it starts at news on GitHub, at changed files or after another task, or when a command of yours looks first. Started at a time or by hand, with nothing added, it still runs the command. This goes for every agent.

Pictures an agent makes show in the chat. Documents, sheets, sound and video get **Open** and **Save as** under the answer.

Code in an answer has **Copy** and **Open in your editor**. Select words in an answer and choose **Ask about this** to quote them in your next message.

Keep secrets out of the box, even while drafting. Savrion saves [unsent text on this computer](faq.md#who-can-read-my-chats). If a draft reappears after an interruption, check the chat before sending it again.

For an edit, choose **New task** and check the folder. Below the box, switch **In the folder itself** to **In its own copy**. This separates project edits. The agent can still access other folders. Try “Add one sentence to the README explaining where the app starts.”

Choose **Read the changes** when it finishes. To ask for changes, comment on a line (**C**), then choose **Send back**. The agent gets all comments as one message. **See the message** shows the exact text first. **Get a second opinion** lets an agent of your choice look for mistakes. It only reads.

A check marked **earlier** ran before the latest edit. Merge only if you want the change in your project. After **Merge**, a short countdown lets you choose **Undo**.

**Overview** shows every task. Point at a finished task to **Read the changes**, **Merge** or **Open** it. A task with a question offers **Answer**.

[Common questions](faq.md) · [Back to Savrion](../../README.md)
