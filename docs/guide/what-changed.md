# What changes after the Windows 0.1.0 beta?

**0.1.1 is still in development.** The public Windows installer gives you 0.1.0.

**Back up before installing 0.1.1.** The installer selects **Start Savrion** by default. Opening 0.1.1 updates the data format even if you don’t schedule anything. The first beta won’t open the updated folder.

1. Finish active tasks. Right-click the Savrion icon in the Windows tray and choose **Quit Savrion**.
2. In File Explorer, enter `%LOCALAPPDATA%` in the address bar. Copy the entire `Savrion` folder to a separate, private location. If you set `SAVRION_DATA`, copy that folder instead.
3. Back up your project folders and any files you attached from elsewhere too. Savrion may still refer to their original locations.

### The automatic backup

Before 0.1.1 updates the data format, it copies your chats, tasks and settings to a folder next to `Savrion`, named like `Savrion-backup-2026-12-20-153000` (the time is UTC). It keeps the two newest backups and leaves them when you uninstall. To save space, it leaves out copies of your projects (`copies`, `snaps`), files kept before deletion (`aside`) and browser data (`webview`). These stay in the `Savrion` folder.

If the disk doesn’t have room for the backup, or the backup fails, Savrion doesn’t update anything and doesn’t start. It tells you why. Free up some space and open Savrion again. Until then, 0.1.0 can still open your chats.

### Go back to 0.1.0

1. Right-click the Savrion icon in the Windows tray and choose **Quit Savrion**.
2. In File Explorer, open `%LOCALAPPDATA%`. Rename `Savrion` to `Savrion-0.1.1`.
3. Rename the newest `Savrion-backup-…` folder to `Savrion`.
4. Move the folders `copies`, `snaps`, `aside` and `webview` from `Savrion-0.1.1` into `Savrion`, if they’re there.
5. Install 0.1.0. Setup asks before it installs an older version.

Chats and messages from after the backup are only in `Savrion-0.1.1`. Keep that folder: to use them again, quit Savrion, rename the folders back and install 0.1.1. Don’t edit `format.json` to make 0.1.0 open newer data. It can lose scheduled messages that way.

Check the project, account and permissions before sending an older draft. If Savrion can’t tell which GitHub account and repository an old review belongs to, open **Older local draft** to read it. Copy only what you want to post.

## Set a reminder for a new task

1. In **New task**, type `/later`, choose **Send later** and pick a time. Write your first message without attachments and press Enter.
2. Check the folder and whether edits go into a copy. Review the account, model, permissions and time. Choose **Schedule**.
3. At the chosen time, the message stays in Savrion. In **Overview → Scheduled**, open the task and choose **Review** beside the message. Check who’s signed in. Savrion sends it to your agent when you choose **Send now**.

If you see **Delivery uncertain** after an interruption, the agent may already have the message. Check the chat and any changes first. To retry, open **Review** again.

To include attachments, choose **Don’t wait** and send the message yourself. Reminders after sleep or restart still need testing with real accounts.

## Follow the work

- **Subagents** have individual planets. **Needs you** appears first when a question is waiting. The group labels tell you the status without relying on colour. Only the simulated agent lets you choose a separate model for subagents.
- **Changes** shows reported checks above the files. Select the result to open **Review**. An earlier check ran before the latest edit.
- **Settings → General → Notification sounds** lets you choose alerts for questions, completed tasks, failures, automations and the tray. Muting keeps those choices. Playback still needs testing with Windows notifications.
- **Settings → Support** links to feedback and GitHub when configured. Donations aren’t available.

### Keyboard and display

With a subagent row selected, use **Up** and **Down** to move, **Right** to expand details and **Left** to collapse them. **Esc** closes the list. In **Settings → Appearance → Text and layout**, adjust **Text size**, choose **High** contrast or set **Motion** to **Off**. The planets also respect the system’s reduced motion setting. Screen reader use still needs testing.

## Edit or close a pull request

In **Overview → Pull requests**, select an open or draft request and choose **…**. Savrion shows these options when it can verify the request and you’re the author or have write access.

- **Draft changes** lets you copy the title and description. Choose **Open on GitHub**, check the latest version, paste your changes and save there. Closing the Savrion window clears the draft.
- **Close on GitHub…** opens a confirmation step. Choose **Open on GitHub** and check the account and branch. Use **Close pull request** there only if you want to close it without merging.

The GitHub steps have been tested with simulated responses. Live accounts still need verification.

## How fast does it open?

Opening in one second is still a goal. Here’s what we saw in one private Windows 0.1.1 build on a single PC with a simulated agent and sample chats.

| Measurement | 5 chats | 5,000 chats |
| --- | ---: | ---: |
| First start with no chat index | 3.09 s | 17.79 s |
| Typical repeat start | 1.64 s | 1.53 s |
| Idle memory | 206 MB | 293 MB |
| Returning to a previously opened task | 55 ms | 78 ms |

Startup ends when the message box is ready to type. Each first start is a single measurement. Repeat starts use the median of seven launches. The memory figures are one idle sample per history. Switching uses the median of 20 return visits. Opening a task for the first time took longer. Other apps and disk activity can affect all of these numbers.

The [first beta measurements](performance.md) used fresh profiles, so they are not a direct comparison.

[Known limitations](../GAPS.md) · [Common questions](faq.md)
