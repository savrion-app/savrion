# What changed in Savrion

This page describes **0.2.0**. [Release notes of 0.2.0](../RELEASE-NOTES-0.2.0.md) · [Release notes of 0.1.1](../RELEASE-NOTES-0.1.1.md)

- **Coming from 0.1.1, 0.1.2 or 0.1.3?** Read [New in 0.2.0](#new-in-020). Your data keeps the same format.
- **Still on 0.1.1 on a Mac or Linux?** [Download the newest version](https://github.com/savrion-app/savrion/releases/latest) again yourself. In 0.1.1 the page was drawn far too large, so its update button may be out of reach.
- **Coming from the Windows 0.1.0 beta?** First read [Before you upgrade from 0.1.0](#before-you-upgrade-from-010).

## New in 0.2.0

This is what changed since 0.1.3.

### Files and branches

- **Open** under an answer, or a file in the **Files** tab, shows it beside the chat: PDF, Word, Excel, PowerPoint, CSV, pictures, web pages, film and sound. Word and PowerPoint show the text, lists and tables, not the layout. Film and sound play when your computer knows the format.
- A web page opens with scripts and internet off. A line above it says when the page wants more.
- The pencil, **Change this file**, lets you edit a text file of up to 10 MB. **Ctrl S** saves it. If an agent changed the file meanwhile, you choose which text to keep. Files with secrets, such as `.env`, don’t open here.
- The line under the message box shows the branch in your folder. Choose it to open another branch or make a new one. Savrion refuses when you could lose work or a task is busy there, and says why.

### Other agents, and questions

- **Get a second opinion** lets an agent of your choice look for mistakes in the changes. For each point, choose **Fix this** or **Ignore**. It uses the plan of that agent.
- **Ask on the side**, in the menu of a chat or with `/btw`, answers a question while the agent goes on. It works with Claude Code and Codex, changes nothing and uses your plan. The answers are gone when you close the window.
- Choose another agent in the model menu of a chat to hand the chat over.

### Without internet

- A message waits in the chat with **Goes when you’re online**, also after a restart. It goes when you’re online and Savrion runs. **Send anyway** and **Cancel** are beside it.
- **Continue**, **Try again** and messages planned for a set time don’t wait for the internet yet.

### Agents that stay up to date

Savrion updates Claude Code and Codex while it is open, and for about a minute after its last window closes, not after you quit it. It asks npm once a day which version is newest. [How it works, and how to turn it off](agents.md#staying-up-to-date).

### New names and places

| Before | Now |
| --- | --- |
| **Review** | **Read the changes** |
| **MCP servers** in Plugins | **Apps** |
| **Settings → Agents** and **Models** | **Settings → Agents and models** |
| **Settings → Resources** | **Settings → Storage and memory** |
| **Settings → Support** | **Settings → General → Help and support** |

The search in Settings and **Ctrl K** also find most of them by the old name.

### What works differently

- Codex can search the web with **Full access** and **Automatic**. With **Ask me** and **Plan first** it can’t. We haven’t tried a real search with an account yet.
- Aider doesn’t start in a project with settings that Savrion doesn’t accept from a project. The message names the file and, where it can, the line. [What to do](agents.md#aider).
- A command such as `/review` that you send together with an issue, a file’s text or a page note can reach the agent as ordinary words. Send the command alone to run it.
- An automation with such a command gives the agent ordinary words when it starts at news on GitHub, at changed files or after another task, or when a command of yours looks first. Started at a time or by hand, with nothing added, it still runs the command. This goes for every agent.
- Projects and Undo need Git 2.45.1 or newer. The Git of Ubuntu 24.04 works too, once its updates are installed.
- The Linux downloads work from Ubuntu 22.04 and Debian 12 on.

### Repaired

- What you change in an earlier message is kept until you send or cancel it, also after a restart or in a window of its own.
- Undo now also brings back most of an agent’s edits when the clock of your computer or of a network drive is wrong. When Savrion can’t tell who changed a file, the file stays as it is and Savrion names it. You can still choose it by name. On a Mac, and on some drives of Linux, Undo can still miss what a command did when the clock of a drive is behind. [Known limitations](../GAPS.md).
- With **Plan first** you see Claude’s newest plan before Savrion asks if it can start. If no plan came, choose **Ask for the plan again**. In one rare case an older plan can still show, so read the plan before you start it.
- A message goes to the agent you picked, also when Savrion is still looking for it after the start.
- In Bash, quotes around a name that starts with `~`, as in `rm -rf "~/old"`, mean a folder inside your project. Savrion took it for the one in your user folder and moved that one aside. Undo could bring it back. Now Savrion takes the right one.
- A link whose address comes later in the answer works at once.
- In the search, a click on the question under a chat’s name opens that chat.
- On Windows, Savrion finds an old Codex from npm and says that it’s too old. It used to say “Not installed”.
- On Linux, **Settings → General → Look for new versions** says how your copy gets a new version: a .deb waits for the Restart button, and an .rpm you install yourself.
- On Linux, opening many chats no longer fills the memory.
- The repair of 0.1.3, below, is in 0.2.0 too.
- When you come back to Savrion after installing an agent, it looks again within ten seconds, also after a quick install.
- If your Git is too old, Savrion says which one it found and what to do on your system. Apple’s own Git on a Mac can be too old, such as 2.39.5. Savrion then gives the command to install a newer one with Homebrew.
- On Mac and Linux, Savrion takes a file name that begins with a colon as a plain name.
- Savrion still needs macOS 13.3 or newer. On an older Mac it now says so before it changes anything.
- A new chat that waits for its agent no longer shows twice in the sidebar for a moment.

## New in 0.1.3

One repair: the window no longer freezes when you scroll up in a chat while a message waits. [Release notes of 0.1.3](https://github.com/savrion-app/savrion/releases/tag/v0.1.3).

## Before you upgrade from 0.1.0

This part is only for people who still have 0.1.0. It counts for every version since 0.1.1.

**Back up first.** The installer selects **Start Savrion** by default. Opening the new version updates the data format even if you don’t schedule anything. The first beta won’t open the updated folder.

1. Finish active tasks. Right-click the Savrion icon in the Windows tray and choose **Quit Savrion**.
2. In File Explorer, enter `%LOCALAPPDATA%` in the address bar. Copy the entire `Savrion` folder to a separate, private location. If you set `SAVRION_DATA`, copy that folder instead. Leave out the `accounts` folder inside it: it holds the sign-ins of your agent accounts. You sign in again after a restore.
3. Back up your project folders and any files you attached from elsewhere too. Savrion may still refer to their original locations.

### The automatic backup

Before Savrion updates the data format, it copies your chats, tasks and settings to a folder next to `Savrion`, named like `Savrion-backup-2026-12-22-153000` (the time is UTC). It keeps the newest backup and, if it made more than one, the first, and leaves them when you uninstall. To save space, it leaves out copies of your projects and the Git data they share (`copies`, `snaps`, `mirrors`), files kept before deletion (`aside`), browser data (`webview`, `browser`) and things Savrion makes again (`ready`, `trash`, `update`). These stay in the `Savrion` folder. It also leaves out your sign-ins (`accounts`), so no copy of them stays behind when you remove an account or uninstall Savrion.

Savrion only replaces or removes backups that it made itself of this `Savrion` folder, for your Windows account. It leaves any other folder with a similar name alone.

A large backup can take a while. A screen shows how far it is, and Savrion opens when it’s done. If the disk doesn’t have room for the backup, or the backup fails, Savrion doesn’t update anything and doesn’t start. It tells you why and closes when you close that message. Free up some space and open Savrion again. Until then, 0.1.0 can still open your chats.

### Go back to 0.1.0

1. Right-click the Savrion icon in the Windows tray and choose **Quit Savrion**.
2. In File Explorer, open `%LOCALAPPDATA%`. Rename `Savrion` to `Savrion-new`.
3. Rename the newest `Savrion-backup-…` folder to `Savrion`.
4. Move the folders `copies`, `snaps`, `mirrors`, `aside`, `webview` and `browser` from `Savrion-new` into `Savrion`, if they’re there. Copies of your projects need `mirrors` to work.
5. Install 0.1.0. Setup asks before it installs an older version.
6. Open Savrion and turn off **Settings → General → Look for new versions** right away. Otherwise 0.1.0 updates itself to the newest version again.
7. The backup has no sign-ins. Sign in to each of your agent accounts again in Savrion.

Chats and messages from after the backup are only in `Savrion-new`. Keep that folder: to use them again, quit Savrion, rename the folders back and install the newest version. Don’t edit `format.json` to make 0.1.0 open newer data. It can lose scheduled messages that way.

Check the project, account and permissions before sending an older draft. If Savrion can’t tell which GitHub account and repository an old review belongs to, open **Older local draft** to read it. Copy only what you want to post.

**Notification sounds are off** until you turn them on in **Settings → General → Notification sounds**. 0.1.0 played the usual Windows sound.

---

The rest of this page is what came since 0.1.0, as it works in 0.2.0.

## First start

You land on the message box. If your agent needs something, one line on the box says what, with one button such as **Get Claude Code**, **Get Codex**, a sign-in or **Check again**. **Other agents** lists the rest. **What each needs** in there compares installation, sign-in, models and payment. A first chat needs no folder or Git. Three examples under the message box show what to try.

## Look

- **Settings** is calmer: one line per row and clear section names. Point at a row to see more, where there is more to say.
- Icons are bolder and rounder, and project names stand out from their chats.
- **Settings → Appearance** has a clearer theme picker and a redesigned light theme.
- **Settings → Appearance → Text and layout → Clock** switches between 12 and 24 hours. **Automatic** follows your computer. The box for a time works in every language.
- A number with a comma is read as you mean it: 2,50 is two and a half.

## Find and switch

- **Ctrl K** searches tasks, files, chats, commands and settings. **Ctrl Enter** opens a task beside the current one, or a file in your editor.
- **Ctrl 1** to **Ctrl 9** open the chats in the sidebar, counted from the top. **Ctrl Shift T** opens the chat you closed or archived last.
- Each project in the sidebar shows its newest tasks. The rest fold under **Older**. Questions, failures, work in progress and clashes never fold.
- **Plugins** in the sidebar opens a screen with your apps (MCP servers), plugins and skills. A plugin that both Claude Code and Codex have is one row, with a switch for each agent on its page.

## In a chat

- Web addresses are blue, and you can open the ones in your own messages too. Savrion asks before it opens a site it doesn’t know.
- Press the star beside a model to keep it on top of the model menu.
- **Settings → General → Messages** sets what **Enter** does while an agent works: send after this step, or wait until it’s done. **Alt Enter** does the other.
- Messages you send while an agent works wait at the end of the chat as bubbles. Edit, move, send now or cancel them there. Cancelled messages keep their words: they go back in an empty message box, or you choose **Undo**.
- A chat opens where you were, or where the new part begins if you left it at its end. A chat that takes long to open says so. The row you press in the sidebar is marked at once.
- Pictures from an agent show in the chat. Documents, sheets, sound and video it makes in a project get **Open** and **Save as**.
- A small ring beside Send shows how full the chat’s memory is. From 70% it shows the number. Select it for details.
- On Windows, a project command you start in a terminal tab runs in Command Prompt, so `npm test` also works where PowerShell refuses it.
- If a folder’s path is too long for Windows, Savrion says so. Move the project to a folder with a shorter path.
- Code in answers has a file name, line numbers, **Copy** and **Open in your editor**. Changes show added and removed lines. Long blocks fold.
- Select words in an answer and choose **Ask about this** to quote them above the message box.
- The title shows the project and branch, with **Open in editor** once files changed (**Ctrl Shift E**), and how many tasks need you. The side panel shows the task’s **Done when** points, its changes and whether it clashes with your other tasks.

## Reading the changes, and Overview

- In **Read the changes**, comment on lines (**C**). The comments collect under the files. **Send back** gives them to the agent as one message. **See the message** shows the exact text first. A comment marked **Only an answer** asks the agent not to change code.
- **Get a second opinion** lets an agent of your choice look for mistakes in the changes. It gives a list and changes nothing.
- **Run it** opens the page of a program the task started, in the browser next to the chat.
- That page has keys for files (**J**, **K**), changes (**N**, **P**) and comments (**Shift N**). Change them in **Settings → Shortcuts**.
- In **Overview**, point at a finished task to **Read the changes**, **Merge** or **Open** it. A task with a question offers **Answer**. A task that clashes with main has no **Merge** on its row.

## If a send isn’t confirmed

If Savrion stops while you send a message, it keeps a copy as a card under the message box. The card says whether the message started a task and where it was going. It offers one next step: **Open task**, **Put back in the box**, **Search your chats** or **Add to the task**. **Copy** and **Discard** are always there.

## Updates

**Settings → General** shows each step of an update: checking, downloading, ready and installing. When a version is ready, the sidebar says **Restart to update**. If agents are still busy, **Restart when agents finish** waits for them, and **Don’t restart** cancels it. Without a restart, the update is installed when you quit, or after the windows have been closed for about ten minutes and nothing is running. A .deb copy only installs it when you choose to restart. If an update fails, Settings says why and offers one step, such as **Try again** or **Check again**. **Check now** says when it couldn’t check, instead of saying you’re up to date.

## Set a reminder for a new task

1. In **New task**, type `/later`, choose **Send later** and pick a time. Write your first message without attachments and press Enter.
2. Check the folder and whether edits go into a copy. Review the account, model, permissions and time. Choose **Schedule**.
3. At the chosen time, the message stays in Savrion. In **Overview → Scheduled**, open the task and choose **Review** beside the message. Check who’s signed in. Savrion sends it to your agent when you choose **Send now**.

If you see **Delivery uncertain** after an interruption, the agent may already have the message. Check the chat and any changes first. To retry, open **Review** again.

To include attachments, choose **Don’t wait** and send the message yourself. Reminders after sleep or restart still need testing with real accounts.

## Follow the work

- **Subagents** have individual planets. **Needs you** appears first when a question is waiting. The group labels tell you the status without relying on colour. Only the simulated agent lets you choose a separate model for subagents.
- **Changes** shows reported checks above the files. Select the result to read the changes. An earlier check ran before the latest edit.
- **Automations** shows the agent, what it’s allowed to do and the project for each automation. Each run has its own shape, so a failure doesn’t rely on colour.
- Usage meters show how much of a plan is used and when it starts again, with the same words in the sidebar, **Settings → Agents and models** and **Usage**.
- **Settings → Usage** draws where your plan goes at this pace, with a rough prediction from the start. If your Codex plan has a saved limit reset, you can use it there. For Claude there is a link to claude.ai. To set a limit of your own, choose **Add a limit** beside **Accounts**. Once you have one, that button stands beside **Your limits**.
- **Settings → General → Notification sounds** lets you choose alerts for questions, completed tasks, failures, automations and the tray. The first time you turn it on, questions, completed tasks and failures are chosen.
- **Settings → General → Help and support** has links to report a problem or read the guide, and the versions of Savrion and your agents with **Copy**.

### Keyboard and display

Keyboard focus shows as a violet glow. Press **Ctrl /** for all shortcuts. With a subagent row selected, use **Up** and **Down** to move, **Right** to expand details and **Left** to collapse them. **Esc** closes the list. In **Settings → Appearance → Text and layout**, adjust **Text size**, choose **High** contrast or set **Motion** to **Off**. The interface also respects the system’s reduced motion setting. Screen reader use still needs testing.

## Edit or close a pull request

In **Overview → Pull requests**, select an open or draft request and choose **…**. Savrion shows these options when it can verify the request and you’re the author or have write access.

- **Draft changes** lets you copy the title and description. Choose **Open on GitHub**, check the latest version, paste your changes and save there. Closing the Savrion window clears the draft.
- **Close on GitHub…** opens a confirmation step. Choose **Open on GitHub** and check the account and branch. Use **Close pull request** there only if you want to close it without merging.

The GitHub steps have been tested with simulated responses. Live accounts still need verification.

## Starting with many chats

The start no longer opens every chat file. On one busy Windows PC, the first start with 5,000 simulated chats and no chat index took a median of 24.7 s until the message box was ready. With a test build of 0.1.1 it took 4.7 s on the same PC, and 4.9 s with 5 chats. We haven’t measured 0.2.0. That PC was so busy that a start in 2.5 s, the goal, is not proven yet. See [Known limitations](../GAPS.md).

The first start after updating from 0.1.0 takes longer, because Savrion makes a backup first. In two runs on GitHub test machines with 5,000 made-up chats, the backup took 18 to 29 s and the chats were listed after 20 to 31 s.

<!-- Waits for the owner's yes, so nobody sees it on the page. After a yes: move the lines to the heading that is named and take them
out of here. After a no: delete them, and the heading of that feature in ../GAPS.md. README.md has the same kind of note at Build on Windows.

In a chat (charts and visuals):
- Charts and small visuals in answers are drawn. Point at a chart for its values, show it as a table or copy the numbers. Visuals can't run scripts or reach the internet; one that needs to is shown as code.
-->

[Known limitations](../GAPS.md) · [Common questions](faq.md)
