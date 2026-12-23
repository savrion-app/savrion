# What changes after the Windows 0.1.0 beta?

**0.1.1 is out since 22 December 2026**, and [0.1.2](https://github.com/savrion-app/savrion/releases/tag/v0.1.2) since the same evening: it repairs the size of the window on Mac and Linux. Everything on this page is true for both. [Release notes of 0.1.1](../RELEASE-NOTES-0.1.1.md).

**Back up before installing 0.1.1.** The installer selects **Start Savrion** by default. Opening 0.1.1 updates the data format even if you don’t schedule anything. The first beta won’t open the updated folder.

1. Finish active tasks. Right-click the Savrion icon in the Windows tray and choose **Quit Savrion**.
2. In File Explorer, enter `%LOCALAPPDATA%` in the address bar. Copy the entire `Savrion` folder to a separate, private location. If you set `SAVRION_DATA`, copy that folder instead. Leave out the `accounts` folder inside it: it holds the sign-ins of your agent accounts. You sign in again after a restore.
3. Back up your project folders and any files you attached from elsewhere too. Savrion may still refer to their original locations.

### The automatic backup

Before 0.1.1 updates the data format, it copies your chats, tasks and settings to a folder next to `Savrion`, named like `Savrion-backup-2026-12-22-153000` (the time is UTC). It keeps the newest backup and, if it made more than one, the first, and leaves them when you uninstall. To save space, it leaves out copies of your projects and the Git data they share (`copies`, `snaps`, `mirrors`), files kept before deletion (`aside`), browser data (`webview`, `browser`) and things Savrion makes again (`ready`, `trash`, `update`). These stay in the `Savrion` folder. It also leaves out your sign-ins (`accounts`), so no copy of them stays behind when you remove an account or uninstall Savrion.

Savrion only replaces or removes backups that it made itself of this `Savrion` folder, for your Windows account. It leaves any other folder with a similar name alone.

A large backup can take a while. A screen shows how far it is, and Savrion opens when it’s done. If the disk doesn’t have room for the backup, or the backup fails, Savrion doesn’t update anything and doesn’t start. It tells you why and closes when you close that message. Free up some space and open Savrion again. Until then, 0.1.0 can still open your chats.

### Go back to 0.1.0

1. Right-click the Savrion icon in the Windows tray and choose **Quit Savrion**.
2. In File Explorer, open `%LOCALAPPDATA%`. Rename `Savrion` to `Savrion-0.1.1`.
3. Rename the newest `Savrion-backup-…` folder to `Savrion`.
4. Move the folders `copies`, `snaps`, `mirrors`, `aside`, `webview` and `browser` from `Savrion-0.1.1` into `Savrion`, if they’re there. Copies of your projects need `mirrors` to work.
5. Install 0.1.0. Setup asks before it installs an older version.
6. Open Savrion and turn off **Settings → General → Look for new versions** right away. Otherwise 0.1.0 updates itself to the newest version again.
7. The backup has no sign-ins. Sign in to each of your agent accounts again in Savrion.

Chats and messages from after the backup are only in `Savrion-0.1.1`. Keep that folder: to use them again, quit Savrion, rename the folders back and install 0.1.1. Don’t edit `format.json` to make 0.1.0 open newer data. It can lose scheduled messages that way.

Check the project, account and permissions before sending an older draft. If Savrion can’t tell which GitHub account and repository an old review belongs to, open **Older local draft** to read it. Copy only what you want to post.

**Notification sounds are off** until you turn them on in **Settings → General → Notification sounds**. 0.1.0 played the usual Windows sound.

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
- **Plugins** in the sidebar opens a screen with your MCP servers, plugins and skills. A plugin that both Claude Code and Codex have is one row, with a switch for each agent on its page.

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

**Settings → General** shows each step of an update: checking, downloading, ready and installing. When a version is ready, the sidebar says **Restart to update**. If agents are still busy, **Restart when agents finish** waits for them, and **Don’t restart** cancels it. If an update fails, Settings says why and offers one step, such as **Try again** or **Check again**. **Check now** says when it couldn’t check, instead of saying you’re up to date.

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
- Usage meters show how much of a plan is used and when it starts again, with the same words in the sidebar, **Settings → Agents** and **Usage**.
- **Settings → Usage** draws where your plan goes at this pace, with a rough prediction from the start. If your Codex plan has a saved limit reset, you can use it there. For Claude there is a link to claude.ai. To set a limit of your own, choose **Add a limit** beside **Accounts**. Once you have one, that button stands beside **Your limits**.
- **Settings → General → Notification sounds** lets you choose alerts for questions, completed tasks, failures, automations and the tray. The first time you turn it on, questions, completed tasks and failures are chosen.
- **Settings → Support** has links to report a problem or read the guide, and the versions of Savrion and your agents with **Copy**.

### Keyboard and display

Keyboard focus shows as a violet glow. Press **Ctrl /** for all shortcuts. With a subagent row selected, use **Up** and **Down** to move, **Right** to expand details and **Left** to collapse them. **Esc** closes the list. In **Settings → Appearance → Text and layout**, adjust **Text size**, choose **High** contrast or set **Motion** to **Off**. The interface also respects the system’s reduced motion setting. Screen reader use still needs testing.

## Edit or close a pull request

In **Overview → Pull requests**, select an open or draft request and choose **…**. Savrion shows these options when it can verify the request and you’re the author or have write access.

- **Draft changes** lets you copy the title and description. Choose **Open on GitHub**, check the latest version, paste your changes and save there. Closing the Savrion window clears the draft.
- **Close on GitHub…** opens a confirmation step. Choose **Open on GitHub** and check the account and branch. Use **Close pull request** there only if you want to close it without merging.

The GitHub steps have been tested with simulated responses. Live accounts still need verification.

## Starting with many chats

The start no longer opens every chat file. On one busy Windows PC, the first start with 5,000 simulated chats and no chat index took a median of 24.7 s until the message box was ready. It now takes 4.7 s on the same PC, and 4.9 s with 5 chats. That PC was so busy that a start in 2.5 s, the goal, is not proven yet. See [Known limitations](../GAPS.md).

The first start after updating from 0.1.0 takes longer, because Savrion makes a backup first. In two runs on GitHub test machines with 5,000 made-up chats, the backup took 18 to 29 s and the chats were listed after 20 to 31 s.

<!-- Waits for the owner's yes, so nobody sees it on the page. After a yes: move the lines to the heading that is named and take them
out of here. After a no: delete them, and the heading of that feature in ../GAPS.md. README.md has the same kind of note at Build on Windows.

In a chat (charts and visuals):
- Charts and small visuals in answers are drawn. Point at a chart for its values, show it as a table or copy the numbers. Visuals can't run scripts or reach the internet; one that needs to is shown as code.
-->

[Known limitations](../GAPS.md) · [Common questions](faq.md)
