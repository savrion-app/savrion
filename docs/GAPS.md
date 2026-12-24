# Known limitations and test coverage

Savrion is a Windows beta. Automated tests use temporary projects and simulated services. Checks with a command-line agent and a simulated model verify the integration, but cannot predict what a live model will do.

On one busy Windows PC, opening a chat file took about 2 ms each, and the first start with 5,000 simulated chats and no index took a median of 24.7 s until the message box was ready, against 5.3 s with 5 chats. The start no longer opens chat files: it now takes 4.7 s with 5,000 chats and 4.9 s with 5 on the same PC. That PC was so busy that 5 chats also missed 2.5 s, so the goal of 2.5 s with 5,000 chats is unproven. Returning to a task took a median of 150 to 165 ms with 5,000 chats and 60 to 90 ms with 5, before and after the change. The hidden Windows accessibility test walks the whole window for each step, so part of that difference can be the test. Idle memory stayed about 288 MB with 5,000 chats. Some Windows accessibility calls during startup took about half a second, so the measurements include time spent waiting for Windows. Histories with many deletions still need timing because each removal shifts the later entries. The hidden Windows accessibility test also spends about two seconds invoking each task button. A direct click in that window is much faster. Screen reader behavior on a visible desktop remains unverified.

Soak test of the engine with the pretend agent, 21 December 2026: open chat files stay at 64 at most, and `engine.stop` ends the process in under a second (was about 40 s after 150 deleted tasks). Memory still grows while it runs, about 50 KB per deleted task (was about 120 KB), and is back after a restart: what still holds it is not found yet. `task.delete` replies within about 1 s on average, but can wait up to about 6 s behind a Git job of the same task that already runs.

The private Windows build missed the startup and switching goals on a test PC. See [measurements for small and large chat histories](guide/what-changed.md#starting-with-many-chats). The installer verification workflow still needs a hosted run. Native macOS and Linux trials remain unverified.

One screen-size run reported overlapping subagent rows in the chat at 1280 × 720 with 200% text. Six repeat runs with enlarged text and another full check of that screen passed. The cause remains unknown.

The Windows upgrade rehearsal used a pretend agent and a temporary signing key. It checked cancellation and a draft in a separate chat. The revised restart prompt and the sidebar message have automated coverage and still need a native check in a build containing those changes.

The headless editor test covers an invalid file entry alongside a good one and a malformed list. It checks confirmation and reopening. It does not cover broken JSON or a missing file on disk.

Draft recovery tests simulate overlapping additions, edits and removals, failed storage and slow window discovery. Browser tests reopen an incomplete list and restore a storage snapshot taken before a first reply. They check a changed account and edited text. On Windows, a headless Edge test crashes the renderer before confirmation and again after refusing a text or attachment write. It checks two reopens with no automatic resend. The browser stays running. This does not cover a full native crash, loss of power or a failed rollback. If storage fills or the app stops between writes, the two messages can still appear together or more than once. Simultaneous native window writes and crashes during a save still need testing. Another window may need to reopen to see a change. The compatibility list stores a second copy, so storage can fill sooner. Older versions can show stale text after a conflict. Older drafts without revision keys still rely on the shared list. Test native window handoff and recovery on disposable data before upgrading. Keep copies of externally attached files and project folders alongside your backup.

Hosted Linux and macOS checks passed on `daad340`. The built-in browser and automatic updates still require Windows. Desktop use and installation on Mac and Linux remain unverified. Offline Linux tests check the X11 and Wayland trial scripts with simulated inputs. Both still need a disconnected Linux test machine. Linux package tests cover temporary inputs, including the three workspace licence fallbacks. Check the full notice file with the real Linux dependency graph before distribution. The picture bridge has synthetic coverage on Windows, Linux and Mac. Test real image drops, pastes and restored previews after reopening the app on WebKit. The Mac dependency collector has synthetic coverage. Review the real per-architecture output and the upstream objc2 Apple SDK warning before distribution.

Notifications on Linux go through the desktop's notification service on D-Bus (`org.freedesktop.Notifications`), on Mac through the notification centre. Both have Allow and Decline where Windows has them, and a click opens the task. A button answers only the question it was shown with, once: tests on every system cover the words, the buttons, a question that was replaced at the moment of the click, a second click and a question that was taken back (`news::tests`). Nothing was shown on a real Linux desktop or Mac yet. Untested: GNOME, KDE and other services showing the buttons, a click on Wayland bringing the window forward (GNOME may only say that Savrion is ready), and whether macOS lets an ad-hoc signed bundle notify at all. When it doesn't, or there is no service, the old plain notification (`notify-send`, `osascript`) comes instead, without buttons. When the user says no on a Mac, or didn't answer yet, nothing shows (`news::Asked`); which error and status macOS gives after a no and to an ad-hoc signed bundle is from its documentation, not seen on a Mac. Notification sounds stay Windows-only.

A .deb copy installs a new .deb after a click on Restart and the computer's password (docs/RELEASE.md). The part that runs as root checks the signature itself and installs its own copy of the file. That check, the detection and the command have tests on every system. The real flow (password window, apt-get, opening again) was not run on a Linux desktop. The first update that can use it is the one after 0.1.1, and only when `linux-x64-deb.txt` is signed with `sign-all`: without that list a .deb copy doesn't hear of a new version.

The first start shows one line above the box for the agent of the box when it needs you (install, sign in, check again), with every other agent behind Other agents, and examples under the box. A first message sent before that agent is ready stands in a chat of its own and goes by itself once it is ready. Only the window keeps it until then, on this computer: after a restart that chat is there again and goes on waiting, but the message doesn't go while Savrion is closed, and it has no window of its own. Headless demo tests cover it, but not a real window with real agents. The install links and the sign-in and payment facts per agent were not checked against the providers' current pages. The line about being offline comes from Windows' own network state, and whether a message waits from the engine (see below).

**Run Savrion as a standard user.** Agents and programs they start can use your Windows permissions. Keep a separate backup, review unfamiliar projects before running code, and use Ask me when you want to approve steps. See [Permissions](#how-much-an-agent-may-decide) and [Folder trust](#a-project-that-brings-its-own-git-settings).

## Next update under development

Overview checks cover keyboard navigation, pointer targeting and the browser accessibility tree with simulated helpers. Spoken output with Windows Narrator and updates from real providers still need a manual check.

`ui/test/a11y.mjs` checks every screen of the demo with axe (dark, light, 200% text) and walks each with Tab alone. Windows high contrast was only emulated in Edge. Overview rows are still read with the status before the title, and a toast with Retry goes after 10 seconds with no key of its own.

See [what changed since the Windows beta](guide/what-changed.md) for the steps to try and precautions before upgrading.

- Scheduled first messages for real accounts need your review at send time. Attachments require immediate sending. A recovered message may need a new time and destination. Test sleep and restart with real accounts before relying on delivery.
- Only the simulated agent supports choosing a subagent model so far.
- Pull request edits and closures finish on GitHub. Cancellation can stop a pending check but cannot recall a link already passed to the browser. Draft edits in Savrion last until the window closes. Review comments are saved separately by login and repository. Check the signed-in GitHub account before posting, especially after switching it outside Savrion.
- A repeated automation pause can make another sound. Tests inspect the Windows notification instructions for scheduled replies and reconnects. Actual sound playback and native notification settings still need testing.
- On Mac, Quit in the Dock asks the same questions as Command-Q, and signing out or shutting down waits at most 25 seconds for an answer. Written for the first update; a real sign-out hasn't been tried.
- The automatic backup before the format change is tested on temporary folders. Not yet tried: the window waiting for a long real backup and closing after a failed one, Savrion running elevated (the owner check then also accepts the Administrators group), and on Windows a link named like a backup, because making one there needs extra rights in the test.


## Charts and visuals in answers
- Tested in headless Edge with the policy of the real window. For the real window of all three systems there is a flow (`ui/test/e2e/visuals.mjs`, workflow Real window), which hasn't run yet. On Mac and Linux a heavy drawing may share the program of the app's page, so it could slow the app down; on Edge the frame has its own.
- No live agent was asked for a chart or a visual yet. Agents other than Claude Code and Codex only hear about it in Full access, and Codex on another computer or in the cloud never does.
- A copied answer has a chart as its data, not as a picture or a table. **Copy the numbers** on the chart gives a table. Find in the chat finds the title of a chart or visual, not the words in it.
- A page in an answer is as high as the agent said, or 320 pixels. It scrolls, and **Make it larger** gives it more room.

## Windows integration
- Browser tests cover delayed chat controls, a restart during handoff and failed browser storage writes. Repeat these checks in native windows. If storage is full, copy unsaved changes somewhere safe before closing. A recovered draft may include a message that already went through. Check the conversation before sending again. The recovery card finds the task by its send ID. Copies from older versions, or tasks from an engine without send IDs, go by title and time: such a task renamed before you look, or a copy without a time, shows “Not confirmed as sent” without a task. Only tested with the pretend engine and the demo, not across a native crash.
- Older unsent drafts lack project and account details. Check the destination before sending. A simulated file read covers switching projects and accounts mid-paste. Check slow storage and separate native windows before releasing. Verify Windows tray Quit and a waiting installer with both a full disk and an unresponsive chat.
- The local preview tests cover encoded number signs in file URLs. A raw relative path still treats a number sign as a fragment.
- Retest opening the first HTML file of a new chat with a real agent. The launcher fix covers an override equal to Savrion’s main WebView2 folder. Other overrides and managed Windows policies remain unverified.
- Compare the model picker with the visible models offered by the same Codex CLI account. Claude can omit plan percentages. Check the first reading, stopped tasks and switching accounts with real plans.
- Windows x64 builds need testing on a separate PC with no developer tools, with old and current Git versions, and with a desktop chat app but no command-line agent. Discovery tests use temporary programs. An executable header check cannot establish that an agent starts or can sign in.
- Save as writes the complete file before replacement. If another program edits that destination during the save, its changes may still be lost.
1. The browser's menu on right click is switched off, but not yet checked in the real window. (The keys are proven.)
2. Notifications, the number on the taskbar and the tray are built and tested through a seam. Not yet seen on a real screen: the look of a notification, Allow from it, the tray menu and the number.
3. The maximise button has a snap target. Opening the Windows snap menu with a physical mouse still needs verification.

## Motion
`ui/test/motion.mjs` checks the shooting star, sparks, rolling count, sunrise and pointer animation. Touch, graphics performance and the full range of window sizes need checks in the desktop app. The first sunrise animation can drop a frame in headless Edge.

## Waiting for Codex
1. Tests with Codex 0.144.4 and a simulated model cover a delayed answer after more than ten minutes and a cancelled question. Whether a live model waits for a long-running script is unverified. The integration uses experimental calls that can change between versions.
2. Codex searches the web only with Automatic (saved pages) and Full access (live), because nobody can be asked about a search. “Searching the web” under Settings, Permissions, Runs without asking doesn't turn it on for Codex in Ask me. Tested with made-up messages: a real search, what the plan counts for it, and whether every account has it need a real account.
3. Away from Windows nothing looks whether a hook still runs, so there a question that Codex gave up stays until the end of the turn.

## Questions of tools (MCP), busy servers and no credit
Tests cover simulated requests for information from tools and simulated provider errors. Live MCP servers, overload and exhausted credit remain unverified. Codex does not report a retry time.

## Agent versions and billing

- The integration tests cover Claude Code 2.1.206 and Codex 0.144.4 with simulated services. Support for later versions relies in part on documented interfaces. Check the version shown in Settings if behaviour differs.
- Codex keeps some of its models out of its own list. Savrion shows those with a version number last, without a remark. One of them may be unavailable to your account. We tested the list with simulated replies. We have not sent a live request to those models.
- Live subscription usage compared with a terminal session has not been measured. Claude's choice between a plan and an API key has not been verified with a paid account. Codex manages billing through its own settings.
- Savrion switches Claude Code's tool search off (`ENABLE_TOOL_SEARCH=false`), so the descriptions of every tool of every MCP server go with each request. With many servers that costs tokens and makes the first word come later. Switching it on needs a test with a real agent first.
- The first turn of Claude Code waits at most 2 seconds for MCP servers that are still starting; tools of slower servers come later in the chat. That needs Claude Code 2.1.274 or newer: older versions can wait up to 30 seconds. This follows its documentation and has not been measured with a real agent.
- Newer Claude versions may ask for permission to read results from background commands. Project instructions on network shares may omit imported files.
- Earlier Codex versions can begin a step when a permission request fails. Stopping the step afterwards may be too late to prevent changes. Prefer a version with hook failure handling.
- Version warnings compare against tested versions. They do not check for the latest release online.

## Claude Code

- The brief status line uses simulated messages. A summary can be mistaken for an update, and the note before a question may appear only after the answer.
- Savrion supplies plan mode and skills directly. How well a live model uses these instructions over long conversations is unverified.
- Plan first asks Claude to write its plan as an answer. That was tested with the real Claude Code and a pretend model only: whether a live model follows it is unverified. When it writes its own plan file instead, or gives the plan in the question, that plan shows. When neither has a plan, you can ask for it again. One rare case can still show an older plan: Claude already has a plan file, gives a new plan only in the question, and its answer comes in one piece instead of bit by bit, for example after a broken connection. Claude Code then hands over the old plan, and Savrion can't see that there is a newer one. What you see is still what Start approves, so read the plan before you start it.

## Suggested messages, questions on the side and going on after a restart
- Tested with the test agent only. With a real account still has to be seen: that a copy of a long chat really starts from the cache, what one question costs, that Claude Code and Codex leave no trace of the copy in their lists, and that a copy works while the chat itself is busy.
- Claude Code makes no suggestions in the way Savrion starts it. Turning them on costs an extra request after each turn, so that is a choice for later.
- A question on the side that is asked long after the last answer reads the whole chat again at the full price, because the agent's company has forgotten it by then.
- When Codex says that another program writes in the chat, or the chat is archived there, the copy can't be made. Then the whole chat goes along as text, which costs more. Whether Codex says that about a chat that Savrion itself has open still has to be seen.
- A copy starts the tool servers of the user a second time, because taking them away would make the whole chat count at the full price. Their tools are refused, but a server that needs one fixed port can get in the way.
- The answers on the side are gone when the window closes. Files that you added to the chat don't go along with the text of a turn that still goes on.
- Going on after a restart needs the agent's own file of the chat, to see that it has your last message. Savrion knows those of Claude Code and Codex. Work of every other agent waits until you press Continue, also when the setting is on. So does a message with a value from an `.env` file in it, because Savrion's own chat has that value hidden and can't compare. Tested with made-up files and the test agent, not with a real crash of Claude Code or Codex.
- After a crash on macOS the agent itself can still be running, and on Linux something it started (see "After an engine crash" in PARTS.md). With going on after a restart switched on, the two could work in the same folder for a moment.

## A second opinion by an agent
The tests use the test agent only: whether Claude, Codex and OpenCode keep to the list, how good their findings are, and what a look costs of a plan need real accounts. Settings, Usage counts a look by another agent or account than the task's only in your own limits, and after a restart not there either: the line about use in a chat doesn't say whose it is. The last opinion about a task is gone from the engine after a restart, and stays in the window that asked for it.

Write it for me in the Commit window asks the agent of the task. Whether a real one keeps to the length and leaves out everything around the message needs a real account. The text for a pull request and for a merge is still only made from the chat.

## Updating an agent
`claude update` and `codex update` ran for real on clean machines of GitHub, from npm and from their own installers (`packaging/test-agent-updates.mjs`), started by Savrion itself and not by the button. `opencode upgrade` was never run by a test. To see by hand for the button, and for what comes from WinGet or Scoop: whether it needs an answer or more rights (it gets no input, and then ends or waits until you stop it), whether it waits for its own program to close, and what WinGet installs say. The button only shows for a version older than what Savrion was tried with. After a click, a program of the agent that you started outside Savrion isn't looked for, and can be in the way. Agents that you added yourself have no known command.

Agents that update themselves were tried with real ones on 22 and 23 December 2026: Claude Code 2.1.340 to 2.1.356 and Codex 0.177.4 to 0.179.0, from npm and from their own installers, on Windows Server 2022, Ubuntu 24.04 and an Intel Mac. Both waited while the user had them open. After a broken new version and a download that was cut (npm, both agents), and after a cut download and an engine that was stopped halfway (own installer, Claude Code only), the old version worked. Not tried: a Mac with Apple Silicon, those last two with Codex's own installer, an agent that is signed in, and an update from npm while a virus scanner holds the new program. On Windows, starting a completely empty `claude.exe` through the command prompt hangs. No window with a title was seen then, but that doesn't rule out a message of Windows itself. Savrion puts the old version back all the same. After Quit, or when Savrion stays closed for days, nothing is updated until Savrion is open again. WinGet, Homebrew, Scoop, pnpm, Yarn, Bun and Volta are only reported. An old Claude Code that runs in Node isn't seen as busy on a Mac.

## Queued messages

Removal, restart and timed release have simulated coverage. Real provider behavior during cancellation, sleep and changes of account needs manual verification. Older versions do not understand pending removal markers.
Messages that wait stand at the end of the chat as calmer bubbles of yours (`queue.tsx`), with when they go and Cancel beside them. Move, Send now and Edit come on hover and focus. More than four fold: the next two and the newest show. Scrolled up, the line above the box says how many wait. A waiting message keeps its id and its name in the list (`Chat.keys`), so the same bubble becomes the sent one. Cancel puts the words back in an empty box; otherwise it has Undo, one for all that you cancelled within 10 seconds of each other. Undo (`queue.back`) puts the same message back where it was and never starts an agent: when nothing works anymore, it waits for you. The engine keeps cancelled messages only until it stops, and one with a review never: then Undo puts the words in the box. After the Undo is gone, the words are still there with the arrow up in the empty box (`cancelled:<task>` in the page's storage, the newest 50 of each task). Words that were a message are never the answer to the open question by themselves; the box says so.

A message sent without internet waits too, in the chat and after a restart, and goes by itself (`net.rs`, `task/offline.rs`, `Queued::offline`). Windows' "yes" counts at once. Its "no" only counts when there is no way out at all, or when the agent's own company (or the proxy from the environment) can't be reached. Only for an agent that surely needs the internet: Claude and Codex without an address of their own in the environment or their settings, OpenRouter, and agents whose model names a known company. For any other the message goes, as before. Send anyway is beside it. What is left:
- A network that Windows calls fine but that leads nowhere counts as internet until Windows notices, often within a minute. Then the agent starts and fails as before. A sign-in page of a hotel can answer in place of the company.
- On macOS and Linux only a missing way out counts as offline. That part passed no test there.
- An address of its own that only stands in the settings of one project isn't seen: then use Send anyway.
- A message for a set time (Send later for a new task), Continue, Try again, a review by an agent, a question on the side and work that goes on by itself after a restart still start without internet. An automation does wait.
- With internet back, it takes up to 3 seconds, and up to 15 when only Windows still says that there is none.
- No real agent and no real loss of the network were tried: the tests pretend it.

A message that couldn't be saved by the engine (not one with a time) stays in the chat under your words, with the reason, how often it was tried, Retry, Edit, Copy and Remove. It is kept on this computer (`notsent:<chat>` in the page's storage) until you send, edit or remove it, also after a restart. It isn't shared with a chat in its own window until that window opens the chat again.

When Savrion's engine restarts in the middle of a send, no answer comes. The card then says "Not confirmed as sent" instead of claiming the agent didn't get it. A follow-up has a number too (`once.ts`, `send` in `task.send`) when the engine says that it knows numbers (`World::once`). It's the ID of the message in the queue and in the chat, so only that ID finds it again, and Retry sends it at once: the engine never sends one number twice (`task/sent.rs`). It refuses the number with other words, a message that you took back, one that went back to the box because the agent never read it, and one that is only in a version of the chat that you went back from. What has no card, such as your comments or a message with a time, asks once more by itself after the restart. With an older engine there is no number: the card goes once a reading of the chat shows the same words after the last event that was there when you sent it, the words came back to the box, or they wait in the queue. A reading that began after the failure and doesn't have them turns the card into an ordinary "Couldn't send". Retry reads the chat first and sends only then. A first message that got no answer is kept under New task as after a crash ("Still starting", then found by its send ID or "wasn't sent"). Comments on the changes keep their number with them until the engine answers, also when the window closes. A failed check, a second opinion and a start from GitHub keep it for 20 seconds in memory only: when the window closes too, a new press can send them twice. A follow-up that is still on its way is only written down by the window when it failed, so when the window and the engine both stop before the engine saved it, its words are gone. Tested with the demo only, not across a native engine crash.

## Subagents

Mixed tasks show the agent that launched each helper when the history identifies it. Real handoffs and native desktop rendering still need checking. Unknown launchers remain unlabelled.
Built from the official types of the Claude Agent SDK, the schema of codex.exe and the open source of Codex, and tested with the fake agent and made-up messages. Not yet seen with a real agent:
1. Whether Claude's `stop_task` also stops a subagent that Claude waits for. The documentation only speaks of a running task. If it doesn't, the button stays on "Stopping".
2. What a subagent used: Claude gives its own total, Codex the fresh input and the output. The two can't be compared.
3. A message to one running subagent isn't possible, because neither agent lets us. A message with "Now" stops the turn, and with it Claude's subagents.
4. Only the simulated agent offers **Default for new subagents**. Real agents choose their own subagent models. There is no control for how many subagents run at once.
5. Older conversations may lack the role, question or end state of a subagent.
6. For other agents (ACP) the work of a subagent isn't shown: what comes from another conversation inside the agent is left out (`acp/talk.rs`).
7. The engine reads the chat to build the initial list. Large-chat loading and rendering under heavy activity have only limited test coverage.

## Going on after a merge
- Headless browser tests cover scrolling, sending, streaming, folding and resizing. A long chat kept its spacing at 135 window heights with a slowed CPU. That case, touch, direct scrollbar dragging and middle-button scrolling still need desktop testing.
- Savrion tells the agent when a merge refreshes its files. The response of a live Claude or Codex session has not been verified.

## Working in your own folder, and chats without one

A disk failure or concurrent change during a move can leave some files at the destination. Check both folders before retrying.
The screens work in the demo, in Edge (test/folder.mjs, test/sizes.mjs), and with the real engine and its test agent (a script in Edge, not the app itself). Still open:
- The line in a chat after bringing files back says "Brought back" only in the window where you did it: `files.undone` doesn't say which moment it went to. With a `from` in that event it would be right everywhere.
- When Git doesn't know your name, the Commit window asks for it (`git.name`). A merge that stops on the same problem still only says so.
- Not yet with a real Claude or Codex, and not seen in the real window: dropping a folder on it, the window of Save as, and a page that opens in the browser. The rules for what may open are tested.
- Copying a picture and Save as for one are tested in Edge with the answers that the window gives, not in the real window. Copying a picture on macOS and Linux is untested.
- A file that Git ignores gets no card with Open and Save as in a project.
- A copy can't be turned into "in the folder itself" from its menu: that would go around Review and Merge.
- Review's Run it and the new Overview buttons are tried in the demo in Edge (test/review-keys.mjs), not with the real engine. Run it can't start a program the task did not start itself: there is no command for that yet.
- The lines for `keeping` and `step.unkept`, and the Undo window for files that can be yours, are only tried in the demo, not with the real engine. A file outside the folder can't be opened from Review in an editor.
- "Use its own copy" on a task that already runs stops the agent for a moment, moves the task and goes on (`inplace.tsx`). If the window closes in between, the task stays stopped, and Continue goes on.

What Undo in your own folder can't do:
- Give a file its old name back when something else has that name by now. It keeps the new name, and Undo says so.
- Bring back a file that has no copy: more than 100 MB, only online, held by another program, or kept by Git LFS, and the largest files that nobody touched once a folder has more than 300 MB of them (or a twentieth of the free space). Before a command that can write, the chat and the agent hear once which files those are, `task.lost` says so too, and `no_undo` after. An edit that names such a file keeps it first, up to 100 MB.
- Bring back what `.gitignore` leaves out when the file is over 10 MB or its folder has more than 2,000 files: such a change is only listed, and with more than 100 of them as one line for the folder. In a folder with more than 20,000 ignored files nothing is listed. Packages, logs and build output aren't listed either.
- Reliably distinguish edits made concurrently by a command, a background program and a person. Check files marked “maybe” before using Undo everything. Save a separate copy of your own edits first.
- Keep what a *command* writes outside the folder, or an edit outside it by a task in its own copy. An edit outside by a task in the folder, or a chat without one, does come back, but not a file that can hold keys. After such a task moves to a copy, its edits outside are no longer in Undo.
- Put back a database that the project leaves out and that a command changed without naming it: that can be your own running program. It's in the list, and comes back when you choose it by name.
- After a crash of the app in the middle of a command Savrion isn't always sure who changed a file, and says "maybe".
- Say for sure who changed a file when its time means nothing: on a drive of another computer whose clock is ahead or behind, or after the clock of this computer went back. What an agent edits by itself mostly does come back. What a command did then stands under what stayed, together with what you changed yourself in that time, and so can a file that the agent edited twice right after each other. Those come back when you choose them by name. On a Mac, and on some drives of Linux, Savrion only notices a clock that is ahead, at the first edit of an agent; when it's behind, Undo can still miss what a command did without saying so. Only tried with times that a test made, not with a real network drive.
- Bring back an empty folder. On a Mac and Linux a script that comes back can start again, but a change of only that mark (`chmod`) isn't seen, so it isn't undone either.
- Nothing of this was tried with a disk that is really full, a power cut, or real OneDrive files: those were imitated.
- A commit from there runs no hooks and isn't signed. A file of Git LFS doesn't go into a pull request from the folder.
- After a crash in the middle of moving a task to another place, its work can be in both places.
- Programs of tasks that share a folder are shown with one of them in Storage and memory.
- A first scan or backup of a large folder can delay a message or the first command that writes files. Subsequent commands can still wait for a scan.
- Finished tasks move to Earlier after a change of day and at least eight hours. The interval is fixed.

## Work on another computer and in the cloud

Never tried with a real computer, a real WSL, a real agent there or the real cloud of Codex.

- There is no Undo, no list of changes, no copy of its own, no checks and no terminal for such a task. You can't hand it to another agent, branch it, go back in it, plan it for later, ask something on the side or let another agent review it either. After a restart it waits for Continue, also when other work goes on by itself.
- Codex can't ask before a step there. Claude Code can.
- Codex there keeps what it may do until its turn ends. When you choose less access, Savrion stops the turn and goes on with less, as with Plan first. The step that ran is cut off halfway, and a command of it can go on there for a moment with the access it had. In the cloud your choice of access has no effect.
- A link in a folder there that leads somewhere else can't be seen from here. In Automatic, Claude Code can then read or change what it leads to without a question.
- After Stop or a lost connection, a command that already ran there can go on for a moment. Codex in the cloud goes on until it's done: it has no way to stop it from here. When you press Stop in the first seconds, before Codex says that it began, Savrion gives your words back as if nobody got them, while the cloud may already work on them. Look on chatgpt.com/codex before you send them again.
- When the connection was lost, the chat goes on with the next message. What the agent said in between can be missing from the chat.
- A computer needs Linux or a Mac and a plain `sh`. Windows works only through WSL. A key with a password has to be in ssh-agent.
- The agent and its models are chosen from what is on this computer. An agent that is only on the other one can't be chosen, and a model that the other one doesn't have gives an error of the agent.
- What Codex or Claude uses there counts in the usage of Savrion, but the limits of an account there aren't shown.
- Files you add go along only as text of at most 200 KB, and pictures only with Claude Code there and with the cloud.
- A question of Codex in the cloud can only be answered on chatgpt.com/codex. Savrion says so.
- `codex exec --cloud` is in the release notes and the source of Codex, but not on its documentation pages yet, so it can change.

## Missing tools and unavailable drives
Tested with a Git that is hidden by a test (`SAVRION_NO_GIT`), files held open by a test, and the demo. Still open:
- Missing Git, inaccessible drives and antivirus interference have only been simulated.
- Git LFS and submodules from a real server: not tried. A test only counts placeholders. Submodules inside submodules stay empty.
- Git’s warning about folders belonging to another Windows account has only been simulated.
- Finding agents from pnpm, Volta, Yarn, Bun, Scoop and WinGet is tested with made-up folders, not with those programs. The folders of pnpm and Yarn 1 come from their documentation and source. A `global-dir` of pnpm that you chose yourself is only found through its command, in PATH or in the usual folder.
- When you stop Git, Savrion tries to clean up its own locks. It cannot reliably identify every Git process, particularly across operating systems or embedded tools. Check that no other operation is active before dealing with a lock.
- Changes made manually in a task copy may appear only after the next task action. A merge or push can refuse stale changes and refresh the list.
- Work outside Git that hangs, such as reading a folder on a dead network drive, can't be stopped.
- A project that is a part of a larger repository has no branch, so no pull request and no "merge into": a merge puts the files back.
- A project that was added before this as the whole repository stays that. Take it off the list and add the folder you want.

## Project setup, checks and settings
1. From GitHub, Start from nothing, held messages, Move and the plan parts are in the window and tested with the fake agent; not yet seen with a real GitHub clone or a real Claude plan.
2. Review, checks: what the agent ran itself comes as `task.checks`, and the engine runs the user's own checks in the copy on their click (`project.checks`, `project.checks.set`, `task.checks.run`, `task.checks.stop`, tested with the fake agent). The window has the list (Set up checks in Review, Checks before merging on the page of the project), Run checks and Stop in Review and next to Merge, and the checks as quiet steps in the chat; tested in Edge with the demo (test/chat.mjs, test/sizes.mjs). Still waiting: a run with the real engine in the real window.
   Getting a new copy ready: built, tested with real small projects and the fake agent, not with a real agent. Open:
   - Commands run without a sandbox, with the user's rights. There is no trial run before the first task.
   - Secret detection is incomplete. Keep credentials out of the copy where possible and review all changes before sharing.
   - What a command starts (a server, a database) ends with that command.
   - Only eligible `npm ci` projects can reuse a prepared dependency folder. Other package managers use their own caches. Live tests with pnpm, Yarn, Bun, Go and uv are incomplete.
   - Approval checks cover directly identified scripts. Review dependencies and project changes before rerunning a command.
   - With very long names the question leaves less than 120 px of the chat at 1024x768 and 1280x720, because every command and file name stays in view before a yes.
3. Questions, a picture per answer: the engine fills `answer.picture` (only a picture really inside the copy) and `answer.preview` (Claude's text preview); Codex gives neither. Not yet seen with a real Claude question in the real window.
4. Open in editor: the editors are found in the usual places too (tested with made-up folders) and chosen in Settings, General. Not yet seen with a real editor. Only the known ones can be chosen, not a program of your own. Visual Studio and JetBrains don't get project files.
5. Some settings are unavailable, including language, device management, agent version selection and theme sharing. The existing settings have these limitations.
   - Under **Settings → General → Notification sounds**, you can choose which alerts may play the Windows sound. Tests check the saved choices and notification instructions silently. Real playback, system mute and changes across open windows still need checking. That also goes for the sound of a message inside the window, which plays by itself and doesn't know about Do not disturb.
   - The page with help in Settings offers GitHub and feedback buttons when a repository is configured.
   - Saved resets: Codex tells them to Savrion (its count from 0.141, each one from 0.143), so they show and can be used here. Tested with a pretend Codex only: no real reset was ever used, so what OpenAI really answers, how fast its new numbers come and which limits one reset starts again still need a real account. Someone who gets one while Savrion is open sees it after a restart, Check again, a chat that reaches its limit, or opening the question.
     Claude Code gives other programs no way to see or use a saved reset ([Anthropic's help page](https://support.claude.com/en/articles/17007452-what-is-a-limit-reset)), so for Claude there is only a button to claude.ai. Savrion can't say whether you have one there. When you come back from that page it asks Claude Code for its limits once; not tested with a real Claude account.
   - Usage: no API prices. Use outside Savrion is only in the plan's own percentage. The numbers come from the chats: before the first change of model in a chat, its model isn't known.
   - Models: no public tests. A task that moved to another agent counts for the last one. Passed checks are from the last run, not the first.
   - Storage and memory: no limits, sleep is always after 5 minutes, and copies of merged tasks can't be removed there. Memory and processor on a Mac and Linux are new and haven't run there yet. On a Mac the parts of WebKit that draw the window are found with a function that Apple doesn't document; without it they aren't counted.
   - Privacy: no connection log, no offline switch and no amounts per connection. Chats can't be exported or all deleted at once.
   - Rules: an agent gets them as text in front of a message, so it can miss one. Savrion doesn't count how often one was broken and suggests none. Automations get them too. Not tested with the real Claude and Codex.
   - A project: its name, main branch, env files, account and the place of its copies are only shown or not there. What its new tasks start with is kept in the window, so a task that starts elsewhere (an automation) doesn't use it.
   - Glass effects were tested in a headless browser. Battery behaviour needs hardware testing.
   - Windows may cache shortcut icons. Changes to the taskbar, tray and pinned icons still need testing on Windows, including changes in scaling and system colours.
   The sidebar on the right is built and tested in Edge (test/sizes.mjs, test/motion.mjs); not yet seen in the real window: the snap menu over the maximise button in the sidebar, and dragging the window by the sidebar's top.
6. The title-bar clock now asks the window whether it is really full screen (`window.onFullScreen`). Not yet seen in the real window with a maximised window and a hidden taskbar.

## How much an agent may decide
Full access is the default. Choose Ask me for individual approvals or Plan first to review a proposed plan before work begins. After approval, the task returns to its configured mode. Permissions have been tested with simulated requests and the pretend agent.

Agents can't change Savrion's own files, such as the list of what may run without a question. This stops edits and commands that name those files in a recognisable way, not everything: a script that an agent made, a tool server, an agent that doesn't ask before it writes, and Codex with Full access in a Linux on this computer don't come by that check.

- **Commands run with your permissions.** Automatic and saved rules use the command text and selected project files. They cannot isolate a program, determine everything it will run or prevent access to sensitive data. Use a separate environment for code you do not trust.
- **Review permissions when a project changes.** Savrion can ask again when a recognised input changes. Related settings and dependencies may fall outside that check. Undoing removal of a rule is available until Savrion closes.
- **Keep an independent backup.** Savrion tries to move files aside before a recognised deletion. It cannot recover every overwrite, indirect change, change by an external program, deletion outside the project or loss of Git history. Generated and ignored files have limited coverage.
- An uncertain operation can be refused, and a file may already have been set aside when the command fails. Look under Settings → Storage and memory → Rescued files. These files use disk space until you remove them. They are separate from the Windows Recycle Bin.
- Shell behaviour varies. Automated comparisons covered Windows PowerShell 5.1. Behaviour with PowerShell 7 needs further testing.
- Question countdowns appear in the chat. A live agent’s handling of automatic choices and “Left for you” has not been verified.

## When something breaks, and keyboards
- A page that hangs without crashing isn't noticed. Only a crash is. When all of WebView2 stops, what was typed in the last minutes can be gone, and it can open on New task instead of on your chat, because the browser writes those down later.
- Shortcuts were tested with the signs that Russian, Ukrainian, Greek, Hebrew and Arabic keyboards send, not with such a keyboard.
- `\(` and `$` formulas: a formula that can't be read shows as it was written. Macros of your own aren't there.
- A table was not pasted in a real Excel or chat app.
- `ui/test/back.mjs` (part "hand") fails on `claude/sidebar` too: Search ranks "Bring chats over" above "Hand over to another agent…" for the words "Hand over".
- `ui/test/search-sidebar.mjs` ("narrower at 900") fails on `claude/sidebar` too.
- "Try again" in the small words is checked in the demo only (`?refuse`, renaming a task). A failure that comes from the engine itself was not tried.

## Signing in to an agent
- Sign-in tests simulate the agent's login flow. Opening a browser, entering a code and completing login with a live account are unverified.
- Use the agent’s own tools to sign out and manage credentials.

## Connections (apps with a key of your own)

- Nothing here was tried with a real key. The shapes of the answers come from the official descriptions of 21 December 2026.
- On Windows every program that runs as you can ask Credential Manager for a key. That is how Windows works. Only a separate Windows account shuts them out.
- An agent with Full access can read your files, but it finds no key in them. It could still ask Credential Manager as any program can.
- A chat with Codex from before the first connection doesn't get the tools: Codex takes them only when a chat begins. Start a new chat.
- Models of OpenRouter work in OpenCode, Codex and Goose. In Qwen Code a model in your own settings can win over them, and OpenRouter only vouches for Claude Code with the models of Anthropic, so Savrion doesn't offer them there. Codex still wants its own sign-in first.
- The price of a picture of OpenAI is counted by Savrion from its published prices: OpenAI doesn't say it. ElevenLabs says credits, not money.
- OpenAI shows a picture twice on its way, and each time costs about 0.3 cents more. Whether its newest models really send those is to be seen with a real key.
- Try again under a picture that didn't come asks the service itself. The agent doesn't hear that it is there now.
- A limit stops what begins after it. A request that already runs, or several at the same time, can go over it.
- What has no known price can't count for a limit. An answer of OpenRouter says its price at its very end, so one that is stopped before that has none, and neither has a picture that was stopped or thrown away, a sound without a price in its answer, or a picture model of OpenAI whose price Savrion doesn't know. The service can still bill it. Savrion counts how many there were and says so under the limit. OpenRouter has an address that tells the price of an answer afterwards; whether it's certain for one that was stopped couldn't be tried without a real key, so it isn't used.
- The keyrings of macOS and Linux were compiled and not tried on those systems. A Linux desktop without a keyring can't keep a key, and says so.
- Behind the proxy of a company, `curl` only uses the proxy in the environment, not the one in the settings of Windows.

## Agents through ACP
- A malformed reply can leave the outcome of an action unknown. Check the working folder before retrying. The automated checks use simulated agent responses.
- The [setup guide](guide/agents.md) lists 35 agents that Savrion finds on disk and turns on with one click, next to OpenCode. OpenCode, Goose, Qwen Code, Kimi Code, Mistral Vibe, Cline and Aider had real turns through Savrion's own code on GitHub's Windows and Linux machines on 21 December 2026, with a small local model in Ollama: a file written, a file read, a step refused, a long answer stopped and one more turn. For the other 29 the commands, and mostly also whether they ask first, come from the makers' documents; some had real turns on Linux only, none passed on both. For all of them real sign-in, paid models, model choices and chats resumed after a restart still need verification. On a Mac no agent finished these turns. The window still marks added agents as Experimental, also the supported ones. The LM Studio route through OpenCode also needs a real test.
- Finding an agent only looks for its program name. A desktop app with the same name as the command-line program (Goose) is found too, and only fails when it's turned on. A `.cmd` that isn't a plain npm, pnpm, Yarn or Bun launcher, or Cursor CLI's own, counts as not found.
- Aider is driven through its `--message-file` mode. The real Aider 0.86.2 had turns with a local model on Windows and Linux; its other questions were only tried with `pretend-aider.rs`. The question texts and the `Applied edit to` line are read as Aider 0.86 prints them; another version can word them differently, and then a question gets a no. Edits of files already in its chat aren't held, and steps have no diff. Its model and keys stay in Aider's own settings.
- The 15 presets added on 21 December 2026 (Hermes Agent to Harn) were only checked against their documentation and the ACP registry, not run.
- Whether a known agent asks first is what its makers say, until it does a step without asking while Ask me or Automatic is on. Savrion notices that only when the step ends, so that first step wasn't held. A step that only reads isn't counted, and neither is a command from a short list, such as `ls` or `cat notes.txt`. A harmless command outside that list, such as `git status`, does count. Savrion goes by what the agent tells of its step: one that calls a step reading, or tells another command than it ran, isn't noticed.
- codex-acp works only in Full access, unless Codex itself is set to a read-only or workspace sandbox. Its other modes run commands in a sandbox without asking, so none of them fits Ask me. The built-in Codex connection does ask.
- Switching out of a mode that skips questions goes by the words in the mode's name. A mode named otherwise isn't recognised. When an agent stays in a recognised one under Ask me or Automatic, because it has no mode that asks or refused the switch, Savrion sends nothing and asks for Full access or another agent. Tested with simulated replies only.
- Real turns used a small local model only. Never a real key, a paid plan or a maker's own model.
- `.github/workflows/agents-real.yml` installs Gemini CLI, Copilot CLI, OpenCode, Goose, Qwen Code, Kimi Code, Cline, Cursor CLI, Amp (through amp-acp), Mistral Vibe, Claude Code, Codex and the ACP adapters for Claude and Codex at fixed versions on Windows, Linux and Mac, without signing in. `examples/acp-probe.rs` finds each as the app does, starts it, says hello and asks for a chat: that only proves finding, starting, the handshake and the sign-in answer. The real turns are described above.
- An intermittent OpenCode test failure under load remains unexplained. Longer waits do not establish the cause.
- An agent that the user added and that doesn't ask first: what it changes outside the project, files that can't have a copy (too large, only online) and what its commands do elsewhere can't be brought back. In a task with its own copy the project itself stays as it was.
- While such an agent works, what the user changes in the same folder counts as "maybe" the agent's, for the whole turn.
- Keys and sign-ins for OpenRouter and others are set in OpenCode itself (`opencode auth login`). Savrion has no screen for them, and Savrion's own sign-in button isn't there for these agents.
- OpenCode: its helpers are off, because their questions never arrive. Something the user forbade in OpenCode's own settings asks instead. Tools of its own MCP servers ask, but weren't tried.
- The protocol tells no tokens per message that can be trusted, so Settings, Usage counts nothing for these agents. No limits, no Compact.
- A message while the agent works waits for the end of the turn. One helper can't be stopped alone.
- The list of models of an added agent is asked once for each start of the engine, with an empty chat that some agents may keep in their own list.

## Message box
Works in the demo, in Edge (test/box.mjs) and with the fake agent. Still open:
- Live handling of quoted paths, unusual characters, skill selection and input methods remains unverified.
- Skills and commands are known once an agent has started in the project. Before that the list has none. Codex's app-server has no list of commands, so for Codex only its skills and Savrion's own items are there, and the names of its other commands are written in `prompt.tsx`, taken from `codex-rs/tui/src/slash_command.rs` in December 2026: `does` has the ones that Savrion does itself (such as `/rename`, `/archive`, `/fork`, `/usage`), `CODEX_ELSE` says where to find it, and `CODEX_ONLY` says that only Codex's own apps have it. With words behind it only `/rename` is taken; other names with words go to the agent as a message, and Codex reads that as plain words. `/review` finds **Read the changes** and, once files changed, **Get a second opinion**; Codex's own review isn't used.
- `/goal` doesn't work. Claude Code refuses it while `disableAllHooks` is set, which Savrion sets so that no hook of the user answers a question before the user does. Claude only sends `active_goal` with `CLAUDE_CODE_REMOTE`. Codex has `thread/goal/*` and `thread/goal/updated`, but its `goals` feature is off (`OFF` in `codex.rs`) because a goal starts turns by itself. Both show one line instead.
- Claude's commands list was read from Claude Code 2.1.206 itself (`initialize` gives `commands`, `commands_changed` changes them); no test with the real program yet.
- The memory card does not break down token usage by file or message.
- A first message can be scheduled in the message box. For real accounts, review it again when it is due. Overview flags due reviews in Scheduled. The sidebar does not count them as questions. File references in sent messages are plain text.
- The first file search reads names from disk and can take several seconds on large projects. Later searches reuse those names.
- `@` begins with the files that were written last, by their time on disk. So what isn’t committed yet comes first when you changed it in the last two weeks; older uncommitted work only comes when you type its name. For a new task in its own copy there is no such order.
- Saved prompts belong to the local window profile. Sharing across projects or devices is limited.

## Speaking a message
- `savrion-dictation` is in every installer, but only the Windows one was built, on one computer (22 December 2026): 4.6 MB, and it makes the installer 1.4 MB larger. The builds for Mac and Linux, the signature on a Mac, and an install, update and uninstall with the third program haven't run yet. The workflows do that, all but the start of the Intel program on a Mac.
- On a Mac nobody has seen yet whether the system asks for the microphone, and whether it asks again after an update: the app has no Apple certificate, so each version is a new app to macOS.
- Going back to a version from before speech leaves `savrion-dictation.exe` in the program folder. The old uninstaller doesn't know it.
- To check in a real window: WebView2 asks for the microphone at every press, also after a restart (`SavesInProfile` is false), and pressing it in a second window closes the microphone of the first: the sign of Windows in the taskbar goes. While you speak, close the window, press F5, end its page in Task Manager, and quit Savrion: `savrion-dictation.exe` is gone from Task Manager each time.
- Not yet run with a real model, a real voice or a real microphone on any system. The numbers for speed and mistakes are those of the makers.
- A download that broke off starts again from the beginning.
- The words come when you stop, not while you speak. Text of a long message is already being written down meanwhile.
- One language for a message with Whisper. Parakeet hears by itself which of its languages it is, and can choose the wrong one for a few words.
- There is no choice between several microphones: it uses the one the system has as its default.

## GitHub

Tests for new tasks and existing chats use a pretend GitHub provider. Try real account switches and a new commit arriving during review. A quote is checked when the message enters the queue. A later change on GitHub does not recall a queued message. After restarting the engine, reopen the GitHub preview before sending it.
Tests use a simulated `gh` and local repositories. Live device sign-in, lists, comments, pull requests and merges still need verification on a test repository.
- Only the project's remote on github.com. No GitHub Enterprise, no names of an ssh config, no GitLab, no Linear.
- A task that works in your own folder can become a pull request too. After it's merged on GitHub, its changes are still in your folder without a commit, so a pull there can stop on them. A task from GitHub always gets its own copy.
- Rescued files (Settings, Storage and memory): one thing at a time, so emptying it all means a confirmation for each. Put back in the chat only says it when something else has the name now; another name is offered in Settings. What is on a drive that isn't connected isn't in the list until it is. A size can be too low with hundreds of very large folders. The uninstaller leaves these files unless the second box is ticked; its page was tried with stand-ins for the programs, not with a real install.
- Savrion’s GitHub commits are unsigned and do not run project commit hooks.
- After "Put mine after that one and push" no tests run by themselves. The page says so.
- Merging on GitHub leaves your local branch and task copy unchanged.
- Merge when CI passes has been checked with simulated required checks and dependent jobs. If a check cannot be verified, the merge waits. A window needs to be open.
- A new name on GitHub: your own remote keeps the old name. A fork that got another name isn't recognised. Not seen with the real GitHub.
- Use a clean clone address and Git’s normal sign-in mechanism. Savrion rejects unsupported sign-in formats and removes recognised credentials from the remote. Existing repositories and old partial clones may still contain sensitive addresses. Check them before sharing.
- The inactivity timeout excludes submodule and large-file downloads. Those have a Stop button.
- SSH pushes and sign-in prompts have only been tested with stand-ins.
- Conflict resolution has been tested with local repositories and a simulated agent. Review the combination of both changes before merging.
- Secret checks recognise some key formats and filenames. Review every outgoing change for sensitive data.
- A team review request does not count as a personal request. Choose reviewers when opening the pull request.
- On open or draft pull requests you own or can write to, **Draft changes** and **Close on GitHub…** appear when Savrion can verify the destination. Copy edits into GitHub and save them there. Closing the Savrion window clears the draft. Confirm closure on GitHub in your browser. Check the signed-in account before either action.
- Not yet seen in the real window, and no real agent has read a quoted issue.

## Automations
- Not yet: Keep it ready to merge for a pull request.
- The start by GitHub was only tested with a pretend `gh`, never with the real GitHub. What GitHub answers about write rights, checks and reviews comes from its documentation.
- GitHub is asked every 2 minutes, and every 10 on the battery. A question that says "nothing changed" doesn't count for GitHub's limit; that too comes from its documentation. For checks only the newest commit of the branch is looked at, so one that failed between two looks and has a newer commit on top is missed.
- Who has write rights can only be seen by somebody who has those rights. Without them an automation says so, and only "Everybody" works. The person who wrote the issue decides, not the one who gave it the label. Accounts of programs (Dependabot and others) never start one.
- Posting restrictions cover recognised actions. They cannot control everything a program can do with your credentials. Avoid giving an automation more access than it needs. Concurrent activity may also be excluded from triggers.
- A run for an issue or failed check starts from your local main branch, which may be behind GitHub.
- Content from other people is marked as untrusted. A live agent may still follow instructions in it. Restrict who can trigger an automation and avoid Full access for untrusted input.
- Staying awake: Windows itself confirmed the request, and that it was gone afterwards and after a crash. Not tried: a whole night, a closed lid, and Modern Standby on the battery, where Windows can still let it sleep. A Mac (a power assertion) and Linux (`systemd-inhibit`) are new and haven't run there yet. Linux needs logind, a manual Suspend can be refused while it's held, and GNOME may not listen to it.
- They only run while the engine does. It stays on as long as one is switched on. After a restart of the computer it starts by itself only when the user chose "Start Savrion with Windows"; otherwise a missed run waits until Savrion opens, and then says why it's late.
- Start with Windows is only tested through its stand-in. Not yet tried: a real sign-in to Windows, the real Run key, starting in the tray, and the window that gets large again from there. Linux has an opt-in XDG autostart entry. Its behavior at login, including tray availability, still needs a native check. On a Mac it is a file in `~/Library/LaunchAgents`; a real sign-in still needs a check there.
- The share of the plan is what the plan itself reports, so your own work at that moment counts too. Only tested with pretend numbers.
- "Left for you" and the choices it made itself are read from what the agent writes under that heading. Whether a real agent keeps to it wasn't seen yet. The message of Windows about a run doesn't name them; the list, the run and the chat do.
- Preliminary commands run with your permissions in the project folder. Concurrent file changes may be missed.
- Automation instructions are text only. Each run uses local permissions.
- Sleep, daylight saving transitions and live model behaviour still need testing on real workloads.

## Files and Terminal tabs
- Files and Terminal tabs: the engine side is done and tested (crates/engine/tests/whole/tabs.rs, with a real hidden cmd and PowerShell). Still open:
  - Not yet used from the real window, and not with PowerShell together with the user's own profile and history.
  - Masking of terminal output is incomplete. Keep credentials out of commands, screenshots and shared output.
  - An agent can read the terminals of its own chat when you allow it. Only the values of the project's `.env` files are taken out. A key from somewhere else, one that you typed, or a value that a program shows in another form goes along, and the question says so. In Full access it isn't asked. The tool is only there where the browser tab is (Windows). Whether real agents use it at the right moment needs real accounts.
  - Programs launched outside the terminal’s process group may continue after the terminal closes. Programs you open from the terminal can display their own windows.
  - Files changed from a terminal don't mark earlier checks as old. The state of the task (Ready or Answered) does follow them, once the window asks for the changed files again.
  - In a folder with 20,000 files the marks of `.gitignore` come some 4 seconds after the names, and so does a new file there.
  - Hidden cmd and PowerShell tests passed, including Ctrl+C during heavy output. Console performance can vary under load.
  - macOS and Linux have an embedded terminal backend. Shell selection passed fixture checks. Opening, resizing, job control and cleanup need native checks. Detached jobs may survive hangup. See [the Linux checks](../packaging/linux/NATIVE.md) for startup and package verification.
  - A chat in the agent's own terminal (Claude Code and Codex) was only tried with a made-up program. Still to see with the real ones: that
    a chat made here opens there by its number with these words on the command line, their questions at the first start (trust this
    folder, full access), that they save the last turn when the terminal closes, that Codex lets go of the chat after it, and that the
    file of their newest version can still be read. When it can't be read, the terminal doesn't open. Also that Claude Code runs the hook
    that says which chat is open (it can be off in the user's settings: then the window promises less), and keeps the rules that protect
    Savrion's own files. On macOS and Linux it only passed a type check: whether the program saves when its terminal closes has a test in
    `pty_unix_tests.rs`, and what it left running in a session of its own can go on there.
  - What you say after `/clear`, `/resume` or a branch inside that terminal is in another chat of the agent and doesn't come back. For Codex
    Savrion only sees at the end that another chat in the same folder changed. In Codex with Full access nothing guards Savrion's own files. In
    there, Savrion's own rules, browser, notifications and usage count don't work, and all its changes have one Undo. After a crash of Savrion
    the last turn can be missing in the chat, while the agent still knows it.
  - Changing files by hand: `.env` files and other files with secrets can only be deleted here, not opened, made or renamed. A file above 10 MB can't be changed. There is no Replace, no copying of files, and no way to change a file without an open task.
  - A save keeps the rights, whether it's hidden and when it was made. On Windows, special rights that only this one file had (not from its folder) are lost, and so are extra streams such as the mark that it came from the internet.
  - The Recycle Bin was tried on Windows. On Linux the trash takes files on the drive of your home folder. Undo of a delete works until the engine starts again; after that, take it out of the Recycle Bin yourself. The Trash of macOS and Linux, and how they save and rename, passed a type check only.
  - Text search reads files again each time, without an index. Files that aren't UTF-8 or UTF-16 are read as Windows-1252, so words in other old codes aren't found.
  - "Find a file" reads the project folder by folder the first time, which is slow with thousands of folders; what `.gitignore` leaves out isn't found.
  - Closing a terminal does not ask for confirmation when a program is running. Save your work first.
  - An open file above 256 KB that another program changes shows the change only after a step of the agent, output of a terminal, or coming back to the window.
  - PowerShell: after the window gets smaller and then exactly as wide as before, the first line you type can show lower on the screen than its prompt. The console of Windows and our screen agree on the row. It looks like PowerShell's own line editor remembers the old row. The next prompt is right again.
  - The name you give a terminal is kept in this window only. A terminal keeps 20,000 lines on the screen, and about 1 MB comes back after reopening.
  - Not tried with a screen reader: the output is drawn by the graphics card, and the reading mode of xterm.js is off.
  - An own `.env` never goes along with a message from Files.

## Work that doesn't fit anymore
- With very long names in a window of 1280 x 720 the card of a clash leaves less than 120 pixels of the chat.
- What the agent kept is only as good as the agent. Savrion looks at marks, at files that are missing or whole, and compares each file with both sides. It can't tell that a change was combined wrongly. That is what the checks and your own look are for.
- A list of a package manager is made again by the agent, with the command we name. Savrion sees that no mark is left in it, not that it fits the list of packages.
- A repository inside the project (a submodule) keeps the version of the project. To take the one of the task, change it yourself.
- Between looks, and when no window is open, nothing is looked at. With a window open it looks every 30 seconds and after each turn, and only at tasks with files in a copy.
- A folder without Git: files that you changed yourself are found when you merge, not before.
- Two tasks: when the first is merged on GitHub and not here, the other doesn't begin by itself. With three tasks at the same lines there is one question for each two.
- "Get what's new from GitHub" is all or nothing. When it clashes with your own commits or with files you didn't commit, you get the list, and bringing it together is for you, with Git. No agent does that in your own folder yet. New versions of links and repositories inside the project are refused there too.
- Review shows the result of combining changes. Once the files are in the copy, you can stop the agent and finish editing there.

## Where a task stands, and Done when
- `Task::head` and `Task::behind` (see PARTS, "Where a task stands") are tested with temporary repositories and the pretend agent, not yet in the real window. A branch switched outside Savrion shows within 30 seconds, or at once when the window sends `git.look`. A copy that began more than 5,000 commits ago, or from a pull request, has no count. The count is of commits on the project's branch, not whether they touch the same files: clashes say that.
- The window (`ui/src/stands.ts`) shows the branch in the title of a chat and, at the top of Changes, how far a copy is behind and whether it merges. "Merges cleanly" stands only when the copy is 0 behind. A copy that is behind and has no clash found says nothing about merging: a clean clash check sends no word, so the window can't tell whether it ran for this state. A proposal: the engine keeps the `seq` and newest commit the check was for (`Task::checked`), and the window shows "Checking…" until they match. Tested in the demo (`test/gitfacts.mjs`), not yet against the real engine.
- Ticks for the "Done when" points of a plan don't exist yet. `PlanParts::done_when` is the plan's own text, and the agent's own steps (`todo` with `open`, `doing`, `done`) aren't linked to those points, so nothing can say which point is met without guessing. A proposal: when a plan is approved, split `done_when` into points (`PlanParts::points: Vec<String>`, one per list item), and tell the agent in the plan's approval to report each one with the existing todo list, using the point's text as the item. The engine then sets `Task::met: Vec<bool>` from todo items whose text matches a point exactly and whose state is `done`. A check the user runs (`task.checks.run`) could tick a point that names that command. Until then the panel shows the points without ticks.

## Chats: bringing them over, searching, and Later
- Import tests use sample histories from simulated sessions and constructed examples. Coverage of older or unusual chat formats is incomplete.
- Imports use Claude Code and Codex session files. Conversations stored only in third-party app indexes are unavailable.
- Doesn't come along: what a subagent did, pictures above 2 MB, sign-ins, settings, and Codex files that are packed as `.jsonl.zst`.
- Some older changes of Codex were saved without line numbers. Those show from line 1.
- In languages without spaces between words (Chinese, Japanese, Thai) search finds only the beginning of a run of letters.
- "Until CI is done" looks at GitHub while the engine runs. When a pull request has no CI at all, the task comes back after ten looks.
- Chats that are brought over while the same chat is busy in the other program: it gets what was saved at that moment.
- Seen in a headless Edge with made-up chats and with the engine in tests, not in the real window.
- Importing large histories runs in the background. Search omits conversations until they have been copied.
- Search can't run a project command directly: the engine has no call for one script, so a prompt or a skill goes into a new task's box, and checks only run all together. "Find in this chat" isn't offered from Search. A file found without an open task can only be mentioned in a new task, because the editor opens files of a task.
- Older, nested clashes and Search's new groups are tested in headless Edge with the demo (`test/search-sidebar.mjs`), not in the real window with 5,000 real tasks. A clash with one task under Earlier stays on top instead of in the list.

## What an agent started goes on
- A background program without a listening port or visible window normally ends with the turn. This includes many watchers and queue workers.
- There is no log in the line. Only the last line of one that the user started again is shown when it ends.
- Starting again needs a program that still has its folder. A server in a container (Docker) is of Docker: it goes on by itself, and Savrion can't stop it. The same for what a program of another account or a service starts.
- Programs managed independently by Windows may continue without appearing in Savrion.
- A server that keeps a file to itself in a copy makes Undo, Review and the next message say "... is open in another program". Press Stop in the line first.
- What ran in the sandbox of Codex starts again without one. That is why only a click does it.
- The address counts as dead when nobody listens. A server that listens and answers with an error looks fine.
- "Not running" is looked up after a turn, when you open the chat and when the window gets the focus, not all the time.
- Only Windows. Elsewhere everything still ends with the turn.
- Tests used simulated services and a headless browser. Live model responses in the desktop app remain unverified.

## Branches of a project
- Seeing, opening and making one is tested with temporary repositories and in the demo, not in the real window, and not with real Git LFS or a real server.
- The list doesn't ask the internet, so a branch that someone pushed after your last fetch isn't in it yet.
- Deleting, renaming and pushing a branch, and a stash, aren't there. A new branch starts where your folder is now; you can't pick another place for it.
- A choice of where the next task begins isn't kept when Savrion closes. An automation and a task from GitHub can't choose.
- Two branches can't be opened because Git reads their names as something else: `-` and `@`. Savrion says so. A commit from the folder (`desk/commit.rs`) still asks for the short name of the branch, so with a tag of the same name it can see `heads/<name>`.
- A name with é that two branches spell in two ways is one file on a Mac. Git is asked about it, so nothing should get lost, but it hasn't run on a Mac.
- When the power goes while another branch opens, some files can be of the new branch and some of the old one, as with Git itself. What wasn't committed is untouched.

## Going back in a chat, and branches
- Taking back an Undo in a copy: files that a command would have deleted outside the copy, and that the Undo brought back, stay there. An Undo that an older Savrion did in a copy has no snapshot after it, so taking that one back still goes over what changed since. When a renamed file changed in between, both names stay as they are now.
- When an Undo in a copy can't be finished after a crash, for example because a file is open in another program, everything goes back to how it was and the chat says so. That is only tested for a crash, not for a file that is held.
- Simulated services cover branching and resuming sessions with the supported CLIs. Live accounts remain unverified.
- What a command did outside the files (a database, a server, a package that was published) doesn't go back. The window says how many commands ran.
- When Claude summed up the chat after a message, going back to before it begins a new chat of Claude with the text. Claude puts that summary in front of the older part too, so cutting there would let it know what came later.
- Earlier versions of a chat stay until the task is deleted for good. There is no button yet to delete only one, and you can't read one without bringing it back. Search doesn't look in them.
- A branch in the same folder has the files as they are now, not as they were. The agent is told so.
- A branch of a chat without a folder gets a new folder. The old files stay where they were, and the agent is told where.
- A branch doesn't take the pull request, the checks or running programs along.
- Going on after a limit needs Savrion or its engine to run. With the computer asleep, it goes on when that wakes up.

## Title and panel of a chat
These parts show only what the engine already reports. Click tests: `node test/task-frame.mjs` (demo `?full&donewhen`, `&pair`, `&clash`, `&folder`).
- **Branch in the title.** Shown for a branch on GitHub, for your own folder only after a commit from this chat (`commit.done`), and for a copy as "copy of main". The engine doesn't report which branch is open in your folder now, and a copy has no branch of its own until it's pushed. A `branch` field on `Task` would fill this.
- **Open in editor** opens the files a task changed, one at a time, or shows the folder in Explorer. Its button stands in the bar once a file changed; before that it's in the three dots, and Ctrl Shift E works. A whole folder doesn't open as a project, because an editor can run what an agent wrote there. Not seen with a real editor yet.
- **Done when** takes the points from the last plan of the chat, and how far the work is from the agent's own list of steps. Which points are met isn't known, so they have no tick. The count says so: "2 of 4 steps", not "2 of 4". A plan in an older part of a long chat that isn't loaded doesn't show.
- **Does it fit**: other tasks are compared after every turn and every 30 seconds, so "No clash with your other tasks" can be up to 30 seconds old. Whether the branch a copy goes into has moved on is only known at the merge ("Checked against main when you merge"). "Up to date with main" needs the engine to compare the copy with the branch before that.
- **Browser** is a tab of every task in a folder, also before a website runs. Before, it came only once a page or a server was found.
- There's no "Whole task / this answer" choice above the changes yet, and a copy has no Commit of its own: it merges.

## Code in answers
- **Open in your editor** opens a block at its line (`a.ts:12` in the name, or the first changed line of a change), and a changed file at its first change. VS Code, Cursor, Windsurf and VSCodium get `--goto file:line:col`, JetBrains `--line`/`--column`, Zed and Sublime Text `file:line:col`, Notepad++ `-n`/`-c`. Visual Studio and Notepad open only the file. Only the arguments are tested (`editors.rs`); no real editor was started. Whether JetBrains counts `--column` from 1 isn't checked. A block whose name has no line opens at the top.
- A block named after a file has line numbers only when the agent said where it starts (`a.ts:12`); otherwise they could pass for the file's own. A change of several files shows each file's name in a line of its own; Open in your editor is then not offered for the block.
- **Find in the chat** finds words in the folded part of a long block, but doesn't open the fold to show them.
- **Ask about this** puts the words as a card above the box, and your message shows them above your words. Underneath they are `>` lines at the top of the message, so the agent gets plain text. `ChatQuote.png` also has a remark of its own under each quote; here one message follows all of them. A `>` line you type yourself becomes a card once an empty line follows it.
- A name in a block is a file of the project by its shape only; a file that isn't there says so when you open it.
- A long chat (`?many&codes`) spends most of a scroll on style, before this change too: about 60 ms a screen on a busy computer. Not looked into yet.

## The browser tab

Local previews filter known sensitive filenames. Keep private data outside the preview folder. Arbitrarily named files can contain secrets too.
- A connection can close after a page action has already reached the browser. Check the page before trying the action again. Forced window closure during a slow attachment save still needs testing.
- In the Windows desktop test, a page received all 50 keystrokes from the pretend agent even though the test switched tabs during typing. Live model behaviour on real projects remains unverified.
- A chat of Codex that began before this has no such tool: Codex only takes it when a chat begins. An ACP agent without http servers doesn't get it. OpenCode itself wasn't tried.
- It needs Savrion's window. With the window closed the agent hears so and goes on.
- While a page shows an `alert` or a `confirm`, the agent waits up to a minute and then hears that the page doesn't answer. Out of sight you only see such a question when you open the tab.
- It can't read frames of another site, drawings (`canvas`) other than as a picture, or play something that needs keys, dragging or hovering. A page that only listens to real clicks (`isTrusted`) ignores it.
- Full access and Automatic allow page actions without asking. These actions can affect real data. Only open trusted pages and use test accounts where possible.
- Text visible on a page may be shared with the agent or saved in a screenshot. Avoid displaying secrets. Pictures of page actions stay with the chat.
- The page tool has no separate off switch.
- A page in the browser tab can use project resources and make network requests. It is not an isolated environment, unlike a page that you open from Files. Keep private data outside preview folders and review unfamiliar pages before opening them.
- Also served: 3D models (`.glb`, `.gltf`).
- Phone and tablet are only a width and a height. The page doesn't get touch, and it still says that it's a computer.
- Pointing needs a mouse. With the keyboard alone you can't choose an element.
- File and line are only found when the page says so (Svelte, Astro, Vue, React in development), or when the beginning of the tag stands once in an html file of the project.
- When the page shows a window of its own (`alert`), Windows draws that one, not we.
- The profile of a project stays on the disk after the project is removed from Savrion.
- Html files are only looked for near the top, not in folders such as `dist`. Typing the name opens any of them.
- Moving to a screen with other scaling follows `devicePixelRatio`. Not seen with two real screens.
- Only Windows. `Find in the page` needs a WebView2 of 2025 or newer.

## More accounts, limits of the user, and what a project brings
- Automated account switching tests use simulated services. Signing in to a second live account remains unverified.
- Only Claude Code and Codex can have more accounts.
- Another account in a chat always starts a new session. The agent's own memory of the chat stays in the first account.
- Plugins of Codex can't be shared between accounts, and servers with a key in their settings aren't taken along.
- The list of skills of a project in the / menu is that of the account that was heard last.
- OpenCode and agents you add yourself don't tell their use, so limits in tokens or money don't count them. The window says so.
- Money is only offered when the agent works with an API key. Codex tells tokens, no money.
- Limits in tokens count what is read and written new, not what is read again. A step that began is finished, so a task can end above its limit.
- A task that waits at a limit stays waiting when the next day or week begins. The user answers.
- When a task has its own copy and a skill in it differs from the one that got a yes, it is left out without a message.
- The commands that an approved skill runs by itself were shown before the yes. It isn't proved that they are held again in Ask me.

## Settings: Support, Models and usage meters
- Support links to GitHub Discussions, the guide in `docs/guide/start.md` and Releases of the project. Whether Discussions is switched on for the repository wasn't checked.
- Models compares only your own decided tasks. Prices and public test results aren't there, because Savrion has no such numbers.
- The meters were checked in the demo in headless Edge, not yet in the real window with a real plan running out.
- The usage graph (Settings, Usage) was checked with demo numbers in headless Edge only. With real plans the hourly numbers come from the chats (`usage.read`), so use in a terminal outside Savrion only shows up as the jump to the next number Savrion sees. Which account takes over assumes the same pace on every account; a bigger plan lasts longer than drawn. No graph for a plan without a reset time, or for limits other than 5 hours and Week. A small version in the sidebar or the model menu was left out: the ring and "out around" already say it, and a few points at 16 pixels can't be read.

## Settings: Models, Rules and a project (redone 20 December 2026)
- Models, per agent: the model and effort for new tasks are kept in the window (`agent-models`, `agent-efforts`), like the rest of the agent choices. A pick in the box where you write still wins for the next task with that agent, and the page says so. New task, Overview and GitHub starts now use that model too (before, a fresh New task box ignored it and took the agent's default); automations use it when they have no model of their own. The box's own model menu wasn't changed (another branch redesigns it).
- Models: the turn time per effort is only there once the engine has enough turns of one effort (`estimates`). Which models an extra account has isn't shown per account. Subagent models only show when the engine sends `subagent_models`.
- Rules: the CLAUDE.md and AGENTS.md of a project come from the file names the engine knows (`files.find`), so a file Git ignores isn't listed. Their text isn't shown, and they can't be opened in the editor from here: the window can only open a file of a task's copy (`openEditor` needs a task), so the page offers Show in folder. Rules in an agent's own settings (`~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md`) aren't read, so they aren't shown; only an extra account says whether it has them (`AccountHas.rules`). How often a rule was broken isn't counted, and no rule is suggested.
- A project: there is no command to rename it, so the name can't be changed here. Env files, the commit name (`git.name` only sets it) and the remote of a folder that isn't on GitHub aren't read. GitHub shows only what Savrion already knew (`github.read` with `kept`); it isn't asked for this page. Copies go where the engine keeps its data (`storage.read`, then `copies`); that place can't be chosen.
- Checked in the demo in headless Edge (test/models-shots.mjs, test/settings-click.mjs, test/model-pages.mjs), not yet in the real window with real agents and real project files.

## Plugins: skills, tool servers and plugins of the agents
- Signing in to an online server from Savrion was tried on 22 December 2026 with Claude Code 2.1.206 and Codex 0.144.4 on a pretend service on this computer: yes, no and out again, without an account or a message to a model. `crates/agents/tests/plug_sign_in.rs` does the same and is for a GitHub machine. No real service was tried, and the services were only read about.
- Claude Code doesn't say when a sign-in ended with no. Savrion notices that from the words "no active" in an answer. When Claude says it another way, a no is only noticed after five minutes.
- Each agent keeps its own sign-in, so with both you sign in twice. Another account of an agent has its own too: signing in from Savrion counts for the usual account. One that comes with a project can't be signed in to from here.
- A sign-in that the service ends itself is only noticed when an agent uses it or with Check now.
- Adding skills and plugins was written on 22 December 2026 with tests that use temporary folders and a pretend GitHub. Not tried yet: a real skill in a real Claude Code or Codex, `claude plugin install` and `codex plugin add` against current versions, and what `codex plugin list --available --json` says exactly.
- Whether a skill of somebody else changed since the yes is looked at when an agent starts. Claude Code reads its skills again by itself while it runs, so a change in the middle of a chat counts until the next start, and outside Savrion always.
- From a plugin at a link only its skills are taken, not its tool servers, hooks, subagents or commands. The window says so. A skill with hooks isn't added at all.
- A skill at a link has to be public. GitHub answers about 60 questions an hour of one computer without a sign-in; one look takes two, or up to four at a link with a version in it, and the files don't count. A branch with a `/` in its name isn't found.
- At a link with a version, Savrion asks GitHub whether that version is in the main one of the project, or is a tag of it. If it isn't, or GitHub doesn't say, the window warns and names no maker, but you can still add it. A branch of the project itself beside the main one gets the same warning. The catalogue isn't asked about: `refresh.mjs` takes its versions from the main one of each project.
- The top of a `SKILL.md` that Savrion doesn't plainly understand is refused. Some honest skills are refused with that, such as one with `allowed_tools`, a description that begins with `*` or `&`, or a tab before a line. The skills of the catalogue were all read with it on 22 December 2026, and none was refused.
- A plugin of a collection is installed by the agent in its newest version, so only a skill has the fixed version of the catalogue. The licence of something at a link is told from its first lines, and can be wrong.
- The numbers in `catalogue/skills.json` are those of the day in the file. skills.sh counts installs through its own command, and some makers seem to raise theirs; those were left out by hand.
- Another account of an agent doesn't get what is added here, unless it shares the skills of the usual one.
- The page of one shows its version, who made it, where it comes from, what a plugin brings by name and the tools of a server only in the demo (`ui/src/demo-plugmore.ts`). For what was added here the engine gives version, maker, licence and source. For the rest it doesn't read them yet: it would need the `version`, `author` and parts of `plugin.json`, the names and descriptions of the skills and commands in a plugin, and the tool list from a server's `tools/list` when it is checked. Until then the real app leaves those rows out.
- The commands under "To remove it" (`claude plugin uninstall`, `claude mcp remove`, `codex mcp remove`) weren't run against current versions of the agents.
- The services in `catalogue/services.json` were read by hand on the pages of their makers. Nothing looks yet whether an address changed. Not in it, although people ask for them: Google Drive, Gmail and Calendar, Slack, Asana, HubSpot, Zoom and Xero (they need an app or key of your own at that service), Microsoft 365 (an admin has to set it up), Canva (its address isn't in its guide), PayPal (the address in its guide doesn't answer), Spotify, Discord, WhatsApp and Reddit (nothing official for a person's own account).
- GitHub needs a token in an environment variable, because it has no sign-in in the browser for other programs.
- A skill or a server that both agents have has one switch for both. A switch for one agent needs `agent` in `plugins.switch`.
- Logos are only there for about 65 known services, matched by name or address. A logo of the server itself (its favicon) isn't fetched.
- A server that comes with a project still shows the command to type for its sign-in.
- A value that a server needs has to be an environment variable of Windows. Savrion can't keep keys for servers yet.
- Skills that come with the agents themselves aren't in the list. Connectors of the Claude account are only known after a chat.
- OpenCode and other agents through ACP aren't in the list, and don't get what is added here.
- Hooks of a plugin, and your own, don't run with Claude Code in Savrion: it starts Claude with `disableAllHooks`, and only hooks that an organisation manages can still run (its settings docs, 21 December 2026). Codex starts with hooks on and skips those of a plugin until you trust them in Codex; read in its docs, not tried with a real plugin. Turning them on is a separate safety decision.
- Tool servers may inherit sensitive environment variables, especially through Claude. Review each server and limit the credentials available to it.
- Newer versions of Codex than 0.144.4 weren't tried. The order in which rules of a company or of the user's own `deniedMcpServers` count together with ours isn't proved.
- A switch counts from the next message. While subagents work, the agent that runs keeps what it had.
- Seen in a headless Edge with made-up lists and with the engine in tests, not in the real window.

## Files beside the chat
- Only seen in a headless Edge, with a test server that sends the real rules in the place of the window. The workflow Real window checks the points below in the real window (`files.mjs` and `frames.mjs` in `ui/test/e2e`), but it hasn't run yet:
  - `http://doc.localhost` answers inside a frame: the page of a PDF, its script, fonts and WebAssembly, and a web page with its own style and pictures.
  - `see_file` gives the bytes of a PDF, and the PDF is drawn.
  - Commands from a frame (a PDF and a web page with scripts). `window.__TAURI_INTERNALS__` is probably there, but has no `postMessage`, and `window.__TAURI_INTERNALS__.invoke('data_folder')` fails. The key isn't there: put your own `fetch`, `Headers` and `window.chrome.webview.postMessage` in place first, then call `invoke`, and look for `Tauri-Invoke-Key` or `__TAURI_INVOKE_KEY__` in what they get. A `POST` to `http://ipc.localhost/data_folder` and a message with `window.ipc.postMessage` get no answer and do nothing. The page itself still works: every command, and a command after its `fetch` was refused once. (`frames.mjs` tries all of this but the last.)
  - The start script for the maximise button does nothing in a frame: a web page with a `[data-snap]` button doesn't move the snap layouts of the window. No flow does this yet.
  - A drawing that a frame is sent to (`location = 'drawing.svg'`) isn't shown and nothing is saved in Downloads. No flow does this yet.
  - A link on a page of ours that opens a new window still opens in the browser: `on_new_window` does that now, not the script of the opener plugin. Also with Ctrl and with the middle button. No flow does this yet.
  - A web page whose script never ends leaves the window working, and is closed after about 12 seconds. This needs a frame with a process of its own (`http://run.localhost`). A PDF opened right after it still works.
  - A film plays and jumps ahead from `http://doc.localhost/play/`, in parts.
  - A link in a frame opens nothing by itself, and a page that sends itself elsewhere is closed.
  - The same in a window with one chat (`chats.rs`). No flow does this yet.
- Mac and Linux were never seen: the frames for PDF and web pages, sound and film there follow the source of wry and what WebKit documents. If a frame fails there, a sentence and the file's own program stand in its place after 25 seconds (PDF).
- Linux plays what GStreamer has. A bare installation often misses H.264 and AAC, and then the player says that it can't play the file. A film over 150 MB doesn't play there, because WebKitGTK gets the whole file at once.
- MKV and MOV play when what is in them is known to the web view. AVI never does. HEVC depends on the computer. A film whose picture isn't known gives only its sound, and says so.
- A web page that is shown can't keep anything (`localStorage` forgets), can't start a download, and its forms do nothing. Files next to it count only for the kinds a web page needs, as in the browser tab.
- With scripts and the internet both allowed, a page can send what it has to any `https:` site. With scripts alone every request is refused and it can't read other files, but no rule stops a browser from connecting to a site when a script asks for it. So a site can then learn that the page was opened, and the line above the page says so. Without scripts nothing goes out: measured in Edge with ten ways to try it (hints, refresh, frames).
- A PDF that names Helvetica or Arial without bringing them is drawn with the letters of the computer. A Linux without such letters shows others.
- A PDF over 150 MB and a web page over 20 MB don't show. Forms in a PDF show and can't be filled in. Its attachments and signatures aren't named.
- Word and PowerPoint show their text, lists and tables: no pictures, charts, comments or layout. Sheets show 60,000 cells at most and no colours or merged cells. Old Office files, OpenDocument, and files with a password only get a sentence.

## Files in a message, and feedback
- The beta skips HEIC decoding. The optional decoder has only seen test files. Real iPhone photos, live photos, bursts and HDR remain untested. Sending an unread attachment after its warning can still give the agent the original path.
- Word and PowerPoint: pictures, charts, comments, headers and footers aren't in the text. The agent is told which of them are there, and where the file is.
- Excel: 5,000 rows a sheet and 200,000 cells in all. Colours, charts and comments aren't in it.
- PDF: no text is read out of a picture (OCR). A scan goes along as pictures, 20 pages at most. Tables become lines of text. Forms weren't tried.
- A Word, Excel or PowerPoint file with a password isn't opened. The chip says so.
- .doc, .xls, .ppt, Apple's and OpenDocument files only get a line with what to do.
- The text of a PDF that you opened with its password stands in Savrion's data folder, as long as its task.
- PDF page images and the optional HEIC decoder are Windows-only. A Mac makes the JPEG with macOS itself: that passed on macOS 15 and 26 with one test photo, not with real iPhone photos. Linux can't read HEIC. Codex CLI discovery was checked in simulated Windows installation folders. Real ChatGPT-only and CLI installations remain untested.
- Dropping and picking real files wasn't seen in the real window. The engine, the reader and the interface are each tested by themselves.
- Feedback is unavailable without a configured repository. If enabled, opening a prefilled issue shares its contents with GitHub before submission. Remove private information first. Live submission and image pasting are unverified.

## Installer and updates

If setup falls back to an older version, that version still uses its own startup recovery logic. The first beta cannot benefit from later startup fixes until the new binaries are in place.
- Going back to Savrion 0.1.1: a task that began at another branch than the project's own, or that runs on another computer, isn't in its list. It isn't gone. Its chat, copy and files stay, and after an update the task is back as it was. Checked with the code of 0.1.1 itself, not with an installed copy. If the newer Savrion was cut off instead of closed, 0.1.1 can remove files and pictures that such a task got since the last start.
- The tests cover waiting for work to finish and warning about a running website separately. Starting a website during the final shutdown check still needs a combined test.
- If a crash leaves an incomplete setup marker, setup can refuse to continue. Keep the staging folders until the contents have been checked. The empty-folder interval at the start and end of setup is difficult to reproduce.
- The temporary installer passed 36 checks with stand-in files. These covered missing folders, retrying an interrupted first install, preserving unrelated or changed files and retrying recovery after a locked file was released.
- The first beta passed 16 update checks with temporary app copies, simulated signing material, a local server and a pretend agent. Cancellation and typing in a detached chat passed. Retaining the automatic update setting across restarts still needs checking.
- The detached chat’s native close button still needs testing with a failed save, a frozen page and a slow paste. A forced close can discard unsaved work. The native confirmation is suppressed in automated window tests.
- The update screens were checked with the demo only. The real window still needs a look at a slow download, a failed install after a restart and being offline. The window tells failures apart by the words `update.rs` uses. A separate field for the kind of problem would be sturdier.
- When setup refuses an update, it opens the old version again, and Savrion says why. Two cases stay closed on purpose until you open Savrion yourself: a folder that setup doesn't recognize, and a previous version that couldn't be put back completely. If setup finds out about the folder within two seconds, Savrion doesn't close at all. Setup itself was only compiled on the development PC; its test runs in the hosted checks (`packaging/test.mjs`).
- Reopening Savrion while setup is replacing files can still delay or prevent an update. A normal Windows installation still needs verification, including Start menu entries, uninstall registration, startup settings, interactive setup and publisher warnings.
- Measure opening a new task, sending the first message and restoring an existing chat on the Windows release build. Browser tests under load gave mixed results after deferring the chat screen. A one-second desktop start remains a goal.
- The development build uses data format 2 to preserve scheduled messages and pending cancellations. The first beta uses format 1 and refuses to open a folder marked format 2. Before the change, Savrion backs up the data folder next to it, without project copies, Git snapshots, browser data or files moved aside. Keep a private backup of those and of your projects. The backup is tested in Rust with temporary folders: a backup made once, too little room, an interrupted copy and a restore by renaming. Seeded fuzz tests (`crates/store/tests/fuzz.rs`, `crates/engine/src/backup_fuzz.rs`) damage first-beta data in many ways and stop the change at every step that writes, as a crash would. They don't stop inside `Engine::open` or the store, only before and after it. A real disk that fills during the copy, a power cut (what the disk cache loses), the window's message and a restore with the real 0.1.0 installer still need testing. A `format.json` that is empty, zeros or cut off is written again from what the data holds: `format-copy.json` (written since this change), and for data without it the list of tasks (format 2 alone writes scheduled drafts, send IDs, pending cancellations and a few more). A copy that names a newer format always stops this version, also when `format.json` is gone or names an older one. Tested in Rust with temporary folders and the backup fuzz. When the copy is damaged too, disagrees with the list, or something can't be read, the start stops and the window shows what to do with Open data folder; that dialog hasn't been clicked in a real window yet. Data that a newer format without the copy wrote can't exist today; a future format should keep writing the copy.
- Restarting while something runs that an agent started was tested in the interface and in the engine, each by itself.
- Both public downloads for the first beta matched the verified files. Windows publisher signing, an upgrade through the public channel and proxy behavior still need verification. See [Release guide](RELEASE.md).
- A disk that gets full halfway wasn't made. Too little room beforehand is tested, and so is a write that fails, each by itself.
- Interrupting setup simulates a process crash. It does not reproduce the loss of pending disk writes during a power failure.
- Installing after Quit uses the same steps, but nothing in a test can press Quit in the tray.
- It doesn't look at whether the internet is paid by the megabyte. A download that broke off starts from the beginning.
- The buttons of a Mac window over our title bar, loading a page again after a crash, and quitting with the draft kept are tested in the real window on machines of GitHub: an Intel Mac and Ubuntu with X11 (`ui/test/e2e/mac-linux-desktop.mjs`). A double click on the bar and full screen worked there once, on the Intel Mac. Not proven: dragging a Mac window by our bar (it moved in one of two tries on GitHub). Not yet tried on a computer of a user, on macOS 26, whose buttons are drawn differently, or under Wayland. Not yet seen or heard anywhere: the sound of a notification, the number in the Dock and in Linux docks, the tray, a real sign-in that starts Savrion, and opening a file in a real editor from `/Applications`, Flatpak or Toolbox.
- Mac: Settings of Savrion doesn't see that Start at sign-in was switched off in System Settings, Login Items.
- Linux: where no panel shows icons, as on plain GNOME, closing the last window quits, after the same questions as Quit. Under Wayland a chat that is dragged out opens where the system puts it, and Stay on top gives an error.
- Mac shortcuts and browser routing passed simulated checks. Dock reopen, Command-Q while busy, Command shortcuts, detached chats and profile isolation still need a native Mac run. Custom data folders require macOS 14 or later. Moving such a folder changes its WebKit profile, so prior drafts may be unavailable.
- macOS and Linux update themselves since 21 December 2026 (`update/swap.rs`). Tested on Windows with temporary folders: finding the kind of copy, unpacking beside, a broken download or signature, the rollback when the second rename fails, and the AppImage copy. Signature checks use a key made in the test and a Node-made signature. Not yet run on a real Mac or Linux machine: the one-step swap, `codesign`, the quarantine flag, `curl`, the helper waiting for Savrion to end, the restart, and an AppImage helper. The Linux .tar.gz layout is assumed (see [Release guide](RELEASE.md#sign-every-platform-at-once)). Without `curl` Linux says there is no connection. Reopening Savrion by hand while the helper swaps is untested.
- Mac downloads: the manual workflow `mac-build.yml` builds ad-hoc signed `.dmg` and `.tar.gz` files for Apple Silicon and Intel, with `SHA256SUMS.txt` and an unsigned update list. Neither the workflow nor `packaging/mac/install.sh` has run on a Mac yet. `self-update.yml` starts the Intel build on an Intel Mac, and hasn't finished a run yet. The oldest macOS is 13.3, because the page needs the WebKit of Safari 16.4; nobody started Savrion on macOS 14 or older. The programs are made to start from macOS 11 on. On macOS 11 to 13.2 Savrion says before anything else: "Savrion needs macOS 13.3 or newer. This Mac has 12.7. It may not work well here.", with Quit and Open anyway. That is tested on a newer Mac that says it has macOS 12.7, and the names that the programs take from the system are held against Apple's headers, but no old Mac ran it. After Open anyway the window should open, but on macOS 11 to 13.2 chats most likely don't open; not tried on such a Mac. Overview, Automations and Changes most likely don't either. They all need `linked.tsx`, whose regular expression looks back, and only Safari 16.4 and newer can read that. Versions 0.1.1 and 0.1.2 have it too. Later: make that expression in a `try`, and do without the newer functions, such as `findLast` and `toSpliced`. After Quit, somebody who puts 0.1.2 back gets the new version offered again; Look for new versions in Settings → General stops that. When a later version starts only on a newer macOS, 0.2.0 looks first, keeps the version you have and says why, but only after a click on Restart. Follow `packaging/mac/TESTING.md`.
- Linux downloads: `linux-build.yml` (by hand, and on pushes to `test/next`) builds an AppImage, a `.deb`, a `.rpm` and a `.tar.gz` with `SHA256SUMS.txt` and an unsigned update list. The AppImage uses the system's WebKitGTK. Version 0.1.1 needs glibc 2.39 (Ubuntu 24.04, Fedora 40 or newer). The workflow now builds in Ubuntu 22.04 for glibc 2.35 and starts every download in containers of Ubuntu, Debian and Fedora; that hasn't run yet. None has run on a Linux desktop. The `.rpm` doesn't update itself, and there is nothing for ARM. Follow `packaging/linux/TESTING.md`. On Linux and macOS, Stop now ends what an agent started through process groups, and Codex can read in Plan first with plain POSIX commands. None of this has run on Linux or a Mac yet; the process-group tests run in the hosted checks.
- The check of a release (`packaging/check-release.mjs`) and the commands in RELEASE.md were run with made-up builds, keys and GitHub, and the check also on the files of 0.1.2. The first real release with them is 0.2.0. The check compares an installer, AppImage, `.deb`, `.rpm` or `.dmg` with the sums of its build, and does not look inside it.
- After an engine crash on a Mac, a small guard program ends the agents at once. It hasn't run on a Mac yet. When somebody ends the guard too, agents go on.
- **Programs of your shell on a Mac and Linux** (`crates/computer/src/login.rs`), not seen on a real computer yet. A shell that needs more than 5 seconds makes the first look go without it; after 20 seconds it's ended. Then only the usual places count (Homebrew, nvm, fnm, mise, asdf, Volta, `~/.npm-global`). Only PATH is taken over, no other setting. An npm folder of your own that isn't in PATH isn't found.
- After an engine crash on Linux, the next start ends the agents that Savrion had started itself (`leftovers.rs`). Only those: a browser, editor or tmux that an agent opened goes on, and so does anything the agent doesn't end when it is asked to stop. When the command of an agent is a small script around the real program (Codex from npm), the script gets the signal and has to pass it on. Needs Linux 5.3. The test with real programs runs in the hosted checks only.
- After an engine crash on Windows, every agent and check ends with it: each runs in a job that Windows closes when the engine ends. Tested by killing a test process that stands for the engine. Not reached: Git that the engine itself started, which finishes what it was doing, a program that an agent started in the moment before it got its job, and what Windows starts for an agent through WMI, the task scheduler or a service.
- `packaging/test-update.mjs` isn't part of the checks on GitHub yet, only by hand. There it needs `windows-2022`: on `windows-2025` it can't reach the page (actions/runner-images#14738), as seen on 22 December 2026.
- The Windows release build workflow (`release.yml`) hasn't run on GitHub yet. Whether two builds give the same bytes is unknown until a run with the second build. A build on a personal computer differs from the GitHub build when its Visual C++ tools, Windows SDK or NSIS differ. See [Compare two builds](RELEASE.md#compare-two-builds).
- No "skip this version": only looking can be switched off.

## Small things of a chat
- The window that asks where to save a chat, and the file it writes, weren't seen on a real computer: only the stand-in of the recording and a unit test for the name.
- Keys and passwords are found by how they look or what they're called. A password in an ordinary sentence stays in a saved chat. Read it before you share it.
- A saved chat has no pictures, only their names, and not what commands printed.
- Edit and send again was only tried on the recording, not with a real agent.
- What you changed in a message is kept until you send or cancel it. When you go back to a message before that one, it leaves the chat with your changes and comes back with **Bring the newer part back**. Until then nothing shows it, and a quiet update doesn't wait for it. If the page crashes in the moment between Send and the answer, the changed words can still be lost: the engine can't say yet whether such a message still comes, so offering it again could send it twice. That needs an ID for every send, as a new task has. Moving to a window of its own was tested with a pretend desktop window.
- On a French keyboard Ctrl 6 makes everything smaller, so the sixth chat has no key there until you change one of the two.

## Chats in their own window, and side by side
- Layout presets are unavailable. Use “Back to the main window” or “Put beside the main chat” to return a chat.
- Changes, Browser and Terminal cannot open as independent windows. The separate chat menu has no editor shortcut.
- A chat window has no sidebar. It shows a plan-limit notice once the limit is reached.
- The snap menu of Windows over the maximise button only works in the main window.
- A file goes to the chat it is held over, also when you worked in the other one. Only tried in the test browser, not with a real file from Explorer.
- Not seen by a person: dragging a chat out with a real mouse, two screens with another scaling, and a screen that is pulled out. The rules for the place are tested without a screen.

## A project that brings its own Git settings
- Savrion checks Git program settings when adding, moving or importing a project. This check covers the selected repository and cannot account for every dependency or later change. Restart active agents and terminals after changing trust settings.
- Restricted Git settings do not isolate commands. Use additional care with custom filters, submodules and Git LFS. A disabled filter can change which bytes Git stores or prevent an operation. Verify the staged versions before committing, especially in projects that rely on encryption.
- If a settings check fails, restricted mode can disable Git for that launch. In trusted mode, some protection may be unavailable. Review the repository before granting trust.
- Tests use a pretend agent and headless browser. Live Git LFS, Claude and Codex integrations still need verification.

## Drafts, recovery and privacy
- A draft can reappear if the window lost confirmation after the agent received it. Check the chat before sending again. A pop-out can close before a slow upload finishes. A returned message arriving at the same time as a window closes needs a live check.
- Concurrent edits can fall outside change detection. Avoid editing the same file while an agent writes or restores it. Cross-drive Put Back and actual power cuts remain untested.
- Masking depends on readable project settings and recognised values. Drafts are stored as plain text. Review diagnostics before sharing. Savrion leaves an older partial clone alone when it cannot identify it safely.
- The ChatGPT desktop app alone is not evidence that the standalone Codex command is available. The installation guide was checked without running an installer or using a real account.

## Windows permissions

Run Savrion without administrator privileges. It does not currently warn when started as administrator. An elevated engine can give agents and other software running under your account more access than intended. Elevated operation is untested.

### Large histories

Measure the first start without a chat index separately from later starts. The 5,000-task Windows test uses short synthetic chats. It does not cover long real projects.

- The start shows the number of the last event of each task as the index or the list has it, and the engine checks the chat files in the background, newest task first. Until then a task can show that number a few events behind: only after the index was thrown away or the engine stopped just after saving an event. Opening the task, or anything that starts its agent, checks it first.
- After a start without an index, that background check opens every chat file once, at low priority. On a slow disk this can take a minute with 5,000 chats, and Search learns the same chats at the same time.
- The first list the window gets is still about 7 MB for 5,000 tasks, and the window reads all of it.
