# Savrion 0.1.1

*22 December 2026*

**All your AI coding agents. One app.** 0.1.1 brings a calmer new look, seven more supported agents, a first preview for Mac and Linux, and many fixes to the engine and safety checks.

## Before you upgrade from 0.1.0

0.1.1 upgrades your data to a new format the first time it opens. **This is one-way: 0.1.0 can’t open the upgraded data.**

- **Savrion makes a backup first.** Before it changes anything, it copies your chats, tasks and settings to a folder next to your data, named like `Savrion-backup-2026-12-22-153000`. It leaves out project copies, browser data and your agent sign-ins, which stay where they are.
- **With many chats this takes a while.** A screen shows how far it is. With 5,000 made-up chats, the backup took 18 to 29 s and the chats were listed after 20 to 31 s, in two runs on GitHub test machines.
- **If the backup can’t be made**, for example because the disk is full, Savrion changes nothing, tells you why and closes. 0.1.0 can still open your data.
- **Keep your own backup too.** Finish active tasks, quit Savrion from the tray and copy your data folder somewhere private. Back up your project folders as well.
- **Going back to 0.1.0** is possible with the automatic backup. Chats from after the upgrade stay only in the 0.1.1 folder. Turn off **Look for new versions** in 0.1.0 right away, or it updates itself again.

Step by step: [What changes after 0.1.0](https://github.com/savrion-app/savrion/blob/main/docs/guide/what-changed.md), including [going back to 0.1.0](https://github.com/savrion-app/savrion/blob/main/docs/guide/what-changed.md#go-back-to-010).

Notification sounds are now off until you turn them on in **Settings → General → Notification sounds**.

## What’s new

**A calmer look.** The whole app was redesigned to be quieter and easier to read.
- **The message box** is simpler: model, effort and permission sit in one button.
- **Agent logos.** The agent’s brand logo shows next to the model and on its replies.
- **Settings** is one column with one line per row and clear section names. Point at a row to see more, where there is more to say. Side panels are calmer too.
- **New icons.** Bolder and rounder, the same everywhere. Projects have a folder that opens and closes.
- **Themes.** The picker in **Settings → Appearance** is clearer, and the light theme is redesigned. Light and dark still follow your system by default (**Match Windows** on Windows).
- **12 or 24 hours.** Times follow your computer. To choose **12-hour** or **24-hour**, open **Settings → Appearance → Text and layout → Clock**.
- **Smoother motion.** Menus, panels and the first send move more evenly, and what closes fades away instead of being gone at once. Your system’s reduced-motion setting stops it.

**A first start without a setup screen.** You land on the message box. If your agent isn’t installed or signed in yet, one line on the box says so, with one button, and **Other agents** lists the rest. A message you send before the agent is ready shows as a chat straight away, with **Edit message**, and goes by itself once the agent is ready.

**Waiting messages in the chat.** What you send while an agent works stands at the end of the chat as a calm bubble that says when it goes. Edit it, move it, send it now or cancel it. Cancelled messages keep their words: they go back in an empty message box, or you choose **Undo**. Later, **Up** in the empty box finds them again.

**Pictures and files in answers.**
- Pictures from an agent or its tools show in the chat. Open one large, copy it or save it.
- Documents, sheets, sound and video an agent makes in a project get **Open** and **Save as** under the answer.
- An agent’s to-do list shows in the chat when it keeps one. The newest Claude models don’t keep one by default.
- **Up** in an empty message box goes back through what you sent.

**The chat’s memory.** A small ring beside Send shows how full it is, with the number from 70%. Select it for details.

**Saved limit resets.** If your Codex plan has a saved reset, use it from **Settings → Usage**, the model menu or a task that reached its limit. Savrion asks first. Claude doesn’t let other apps do this, so for Claude there is a link to claude.ai. This was tested with a pretend Codex only: no real reset has been used yet.

**Usage forecast.** **Settings → Usage** draws a graph of your current usage window: where it goes at this pace, when you’d run out and when a second account takes over. The prediction is there from the start: first a rough one from your average, then a better one after about 10 minutes of use. It assumes the same pace on every account, so a bigger plan lasts longer than drawn.

**A page for each plugin.** Open a plugin or MCP server to see what it does, where it works, what it can reach and one button to turn it on or off.

**More agents.** Claude Code and Codex are built in. **OpenCode, Goose, Qwen Code, Kimi Code, Mistral Vibe, Cline and Aider are now supported on Windows and Linux.** Each ran real tasks through Savrion on GitHub’s machines, with a small local model. 29 more agents are found by name and can be turned on in **Settings → Agents → More agents**. They are **experimental**. Agents that ask before each step get Savrion’s normal approval card. Agents that can act without asking, such as Aider, are marked so. [Setup per agent](https://github.com/savrion-app/savrion/blob/main/docs/guide/agents.md).

**Mac and Linux preview.** Downloads for Mac (Apple Silicon and Intel, `.dmg` and `.tar.gz`, plus an install script) and Linux (AppImage, `.deb`, `.tar.gz`). See **Mac and Linux preview** below.

**Updates on every system.** Mac and Linux copies check for updates the same way as Windows: a list signed with an offline key, checked before anything is downloaded, and a SHA-256 checked before anything is installed. A `.deb` copy installs a new version only after you click **Restart now** and enter your computer’s password. What runs as administrator checks the signature itself, right before it installs.

**Your agent’s own commands.** Type **/** in the message box: next to Savrion’s own items, the list now shows the commands that Claude Code and the agents under **More agents** offer, such as `/init` or your own commands. Codex doesn’t tell its commands, so for Codex you see its skills. Names you know that Savrion does itself work too: `/rename`, `/archive`, `/fork`, `/copy`, `/usage`, `/schedule`, `/mcp`, `/theme` and more. A command that can’t work in Savrion, such as `/goal`, says why in one line.

**Find and review faster.**
- **Ctrl K** searches tasks, files, chats, commands and settings.
- In **Review**, comment on lines and **Send back** all comments as one message. **See the message** shows the exact text first.
- **Overview** lets you review, merge or answer a task right from its row.
- **Plugins** shows the MCP servers, plugins and skills of Claude Code and Codex in one list, with a switch for each, and a page for each one.
- Code in answers has file names, line numbers, **Copy** and **Open in your editor**.

**Small things that work better.**
- A number with a comma is read as you mean it: 2,50 is two and a half, not 250. A limit shows what it understood before you set it.
- The box for a time writes 21:05 or 9:05 PM, also when your computer uses another language or other digits, so changing one digit no longer empties it.
- The chat or page you press in the sidebar is marked at once, also while a slow computer still opens it.
- A chat opens where you were. If you left it at its end, it opens where the new part begins.
- Web addresses are blue, and you can open the ones in your own messages too. Savrion asks before it opens a site it doesn’t know.
- **Favourite models.** Press the star beside a model, and it stands on top of the model menu.
- **Ctrl 1** to **Ctrl 9** open the chats in the sidebar, counted from the top. **Ctrl Shift T** opens the chat you closed or archived last.
- **Enter while an agent works.** Choose in **Settings → General → Messages** whether your message goes after this step or waits until the agent is done.
- A chat that takes long to open says so.
- With **Motion** off, what already moves stops at once.
- On Windows, a project command you start in a terminal tab runs in Command Prompt. So `npm test` also works where PowerShell refuses it.
- If your Claude Code is too old for Savrion, it says **needs an update** instead of “isn’t installed”.
- **Update** is a button now for an agent that is too old: in Settings, and on a task that stopped because of it. It shows the agent’s own command and runs it after your yes. The model menu has it too when the Claude Code or Codex of your terminal is from before the newest models, and says why the list is old.
- If Codex can’t read its settings file, Savrion names the line that is wrong. That often means that a newer Codex wrote it.
- The model menu shows the exact version of Claude’s models, as far as your Claude Code tells it.
- **Automations** opens where you make one, with ready-made examples.
- **Ready when you press Send.** In a chat you go on with, Claude Code or Codex starts while you type. No message goes before you send it. A new task still starts its agent at Send.
- With Claude Code 2.1.274 or newer, the first answer waits at most 2 seconds for MCP servers that start slowly. Their tools come later in the chat.
- If an agent says nothing for 3 minutes, the chat says so, and that you can wait or stop it.
- When a chat fails, the whole reason is shown, with the way out beside it.
- **More agents:** every agent has the same row, **Get it** shows how, and trying one always ends with a result.
- Small text is as light with **Glass** off as with it on.
- Connections of your Claude account that need a sign-in have a **Sign in** button. It opens your connections on claude.ai.
- The buttons of the message box stay where they are while a new chat starts.
- If a folder’s path is too long for Windows, Savrion says so and tells you to move the project.

**Steadier engine.**
- In a long test run, open chat files stay bounded, and stopping the engine now takes under a second (it took about 40 s after 150 deleted tasks).
- The first start with 5,000 chats and no index went from a median of 24.7 s to 4.7 s on one busy test PC. That is without the backup after an upgrade.
- A merge can now clean up a lock left by a Git that was stopped halfway.
- If Savrion’s engine crashes on Mac or Linux, programs that an agent started can go on running. On Windows they end with it.
- If a power cut damages the file that says which version saved your chats, Savrion repairs it when your data makes clear what it was. Otherwise it stops, changes nothing and tells you what to do.
- If Savrion stops while you send a message, a card tells you what happened to it and offers one next step.

**Updates you can follow.** **Settings → General** shows each update step. When agents are busy, **Restart when agents finish** waits for them.

More detail: [What changes after 0.1.0](https://github.com/savrion-app/savrion/blob/main/docs/guide/what-changed.md).

## Mac and Linux preview

These builds passed automated checks on GitHub’s Mac and Linux machines. **They have not been tried on a real Mac or Linux PC yet.** Please try them on a spare account or machine and [report what you find](https://github.com/savrion-app/savrion/blob/main/CONTRIBUTING.md).

- **Mac:** macOS 11 or newer. Ad-hoc signed and not notarized by Apple, so the first open needs **Open Anyway** in **System Settings → Privacy & Security**, or use the install script. The Intel build was never started. Quitting from the Dock can skip the busy-agent warning: use **Quit Savrion** in the app menu.
- **Linux:** x64 with glibc 2.39 or newer (Ubuntu 24.04+, Fedora 40+, Debian 13+) and the system’s WebKitGTK 4.1. Ubuntu 22.04 and older can’t start it. No `.rpm` yet.
- **Not yet on Mac and Linux:** the built-in browser tab and notification sounds.
- **Notifications** have **Allow** and **Decline** for short commands, as on Windows, where your desktop supports buttons. A Mac asks once whether Savrion may notify, and may refuse because the app isn’t signed by a registered developer. Then you get a plain notification without buttons. If you choose **Don’t Allow**, you get none.
- Self-updating on Mac and Linux has only been tested with temporary folders on Windows. The `.deb` update has never run on a real Linux desktop.

Install steps: [README](https://github.com/savrion-app/savrion/blob/main/README.md#install).

## Known gaps

The full list is in [Known limitations](https://github.com/savrion-app/savrion/blob/main/docs/GAPS.md). The main ones:

- The seven supported agents were tried with a small local model, not with each maker’s own models or plans. The tests on a Mac didn’t finish. The experimental agents haven’t passed those tests on both Windows and Linux. Live subscription usage and paid plans haven’t been measured.
- The Windows installer has no publisher signature yet, so SmartScreen warns. Choose **More info → Run anyway** after checking the file.
- The list of Claude’s own commands was read from Claude Code 2.1.206 itself, and tested with a pretend Claude, not a real one.
- The automatic backup is tested on temporary folders. A disk that fills during the copy, a power cut and a restore with the real 0.1.0 installer still need testing.
- Scheduled first messages need your review at send time and can’t carry attachments. Sleep and restart with real accounts are untested.
- Only the simulated agent lets you pick a model for subagents.
- Screen reader use and Windows high contrast still need checking on a real desktop.
- The new look, the light theme, the usage graph and the plugin page were mostly checked in demo mode. The usage graph hasn’t been checked with real plans: it only sees usage that goes through Savrion. A plugin page leaves out version, maker and the plugin’s parts until the engine reads them.
- A 0.1.1 start time isn’t published: the test PC was too busy to measure it fairly. The 0.1.0 numbers are on [How fast does Savrion open?](https://github.com/savrion-app/savrion/blob/main/docs/guide/performance.md)
- Agents and the programs they start use your own permissions. Run Savrion as a standard user, keep backups and pick **Ask me** when you want to approve steps.

## Measured

The Windows installer is about **10 MB**. An earlier 0.1.1 test build used about **208 MB** of memory at idle (0.1.0: 202 MB), on one Windows PC with a simulated agent. [How we measured](https://github.com/savrion-app/savrion/blob/main/docs/guide/performance.md).

## Check your download

Every file has a SHA-256 in `SHA256SUMS.txt` on this release. Each platform also has a signed list (`windows-x64.txt`, `macos-arm64.txt`, `macos-x64.txt`, `linux-x64.txt`, `linux-x64-appimage.txt`, `linux-x64-deb.txt`) that Savrion’s updater checks.
