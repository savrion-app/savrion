# The parts and how they fit

## Desktop platform checks

Linux account folders use device and inode identity when both exist. An absolute Linux path keeps its trailing spaces. Migration checks the expected file and folder types for accounts, recovery and automations. **Finding programs there** (`crates/computer/src/login.rs`): from the Dock or a menu PATH is short, so the engine asks the user's shell once for its PATH (`computer::begin`), and again when its settings changed (`computer::refresh` looks at their times). Nobody waits but `computer::settle`, 5 seconds at most, and `agents::ready` before an agent is looked for or started. The PATH of our own process never changes: `computer::folders` gives the merged one, and `computer::equip` gives it to every program we start, so a new place that starts programs has to call that. The order is that of the shell, unless a terminal started Savrion. `keep_out` holds for all that is added. The manual packaging trials live in packaging/mac and packaging/linux.

## Starting an agent

The agent launcher creates a single command for each invocation. On macOS a recognised Node wrapper can use a resolved interpreter with the wrapper path as its first argument. Windows still uses the shared hidden process flags.

**It starts while the user types.** The first time you type in a chat, and every 20 seconds while you go on, the window sends `task.warm`. If the agent of that chat isn't running, its worker starts it (`crates/engine/src/task/ahead.rs`). No message goes, so nothing of a plan is used, and nothing shows it. Send then finds the agent there, or waits for that same start. It goes to sleep as usual when nothing is sent. Only opening a chat starts nothing.

**An agent that ends before it gets its message** is started again, because a single crash passes. After three in a row the task fails with a message, and Try again sends the message that still waits (`ended_early` in `task.rs`). Before that there was no end to it: the look at the files comes before the message, and an agent that ended during that look left nothing to show.

Nothing starts ahead for a chat that works, waits, has a problem, is merged, put away, archived or deleted, for an agent that is known to be signed out or missing, while a limit in money counts, or for agents through ACP: those can open a browser when they start. A start that fails says nothing and isn't tried again until the next message, which goes as if nobody had typed. A setting or model that changes during the start ends it, and one starts with the new choice.

New task does the same with `agent.warm` (`crates/engine/src/spare.rs`), only for a task that works in the project's folder. One agent at most is kept, for exactly the choices on screen. The task takes it when its own `Start` is equal in every part: folder, account, model, effort, setting, plugins and environment. Otherwise it's closed and the task starts its own. Another choice, 2 minutes without typing, or the end of the engine closes it too. A task with a second agent, a model for its helpers or a time doesn't ask for one.

Tests: `crates/engine/tests/whole/ahead.rs` and `ui/test/typing-starts.mjs`. `cargo test -p engine --test whole ahead::how -- --ignored --nocapture` says what it saves.

## Agents that stay up to date by themselves

Claude Code and Codex, on until the user turns it off in Settings > Agents (`agents-new.json`). `crates/engine/src/self_update.rs` decides, `updates.rs` does it, the same way as after a click on Update.

1. Two minutes after the engine starts, and then once a day, it asks `registry.npmjs.org` for the `latest` version (`connect::latest`, no key, nothing of the user). Also for who has the agent's own installer: both companies give out the same numbers there.
2. `agents::before::parts` says how the agent was installed: its own installer or npm. Anything else (WinGet, Homebrew, Scoop, pnpm, Yarn, Bun, Volta, a loose program) gives None, and then Settings only says that a newer one is out. So does an agent whose own settings turn updates off (`DISABLE_AUTOUPDATER`, `DISABLE_UPDATES`, `check_for_update_on_startup = false`).
3. It waits while a task with that agent works or asks, and while a program with its name runs on this computer (`outside.rs`), also one that sleeps in an open chat. The desktop apps don't count: they have a copy of their own. Then it looks every 5 minutes, and once when the last window closes.
4. The agent is copied whole to `before-update/<agent>` in the data folder, then its own command runs, 15 minutes at most. If the program doesn't say its version afterwards, or a failed command left a part away, the copy comes back. The folder is there only during an update, so one that is there when the engine starts is of an update that was cut off, and is settled before a task starts an agent.
5. A version that failed is tried again after a day. `Change::AgentsNew` tells the windows; `ui/src/agents-new.tsx` says a success once in the main window, and Settings shows a failure as one line.

**When Savrion is closed:** the engine stays about a minute after the last window, or as long as something works, and an update that began holds it until it's done. The system gets no task of its own, so uninstalling leaves nothing behind. Quit ends the engine at once.

A click on Update has the way back too when the installer is known. Tests: `crates/engine/tests/whole/self_update.rs` (`SAVRION_FAKE_NEWEST` says the newest version, `SAVRION_FAKE_INSTALL` makes the installer unknown), `before.rs`, `outside.rs` and `ui/test/agents-new.mjs`.

With real agents, only on a clean machine of GitHub and never in the normal checks: `packaging/test-agent-updates.mjs <engine> [npm|own|all]`. It installs older versions with the official commands and lets the engine update them with a short clock (`SAVRION_AGENTS_EVERY`, in ms, only in a debug build of the engine): busy, updated, a broken new version, a download cut halfway, and the computer going off. It refuses to start anywhere else.

## What a new task starts with

A new task takes the agent from your last pick (`choice` in local storage), or else the first ready one. Its model is the one picked in the box; without that, the one set in Settings > Agents and models (`agent-models`), or else the agent's own default. Its effort comes the same way: the box, then Settings > Agents and models (`agent-efforts`, through `startEffort` in `ui/src/store.ts`), then High when the model has it. A project's own start (`project-starts`) comes before all of these. Settings > Agents and models shows the result on the row of each agent (`ui/src/set-start.tsx`, with helpers in `ui/src/start-of.ts`), kept out of the first script.

## Opening a terminal from the keyboard

On the first visit, the terminal panel focuses its Open button before the browser paints the panel. Enter then opens the terminal. The test checks focus when the button appears and verifies the keyboard shortcuts inside the simulated terminal.

## Local preview paths

For file URLs, the browser removes the query and fragment before decoding the filename. A number sign encoded as %23 stays part of that name. Page source hints still use URL syntax. Both paths use the same project and secret-file checks.

## Waiting for a restart

The restart prompt follows the engine’s task states, including a question in another window, a merge, running checks and project setup. The engine has the final say when the user clicks. While the user types, the updater refreshes the list of unfinished tasks so the sidebar can explain why it is still waiting.

## Drafts across windows

The editor separates readable attachment paths from damaged entries. It keeps the original list when saving the destination on open. The user can check the remaining files and confirm before sending or scheduling. The page annotation tool counts only readable paths. Pasted files are saved by the attachment module.

The main window subscribes to window changes before asking which chats are detached. A live list takes precedence over the startup reply, even if the reply arrives while the window code loads. A file read or save failure cancels a waiting send and any move already waiting for that chat. Page annotations enter the draft only when every picture and text file is saved.

If a different window replaces a scheduled draft, local edits can be recovered separately in New task. When writing recovery copies, Savrion applies the changes since the last successful save to the latest list on disk. Each new recovery copy has a stable ID. Each edit gets its own storage key before the shared list changes. Reopening also checks for keys missing from the list, so an overlapping write cannot hide a new copy. Removing a copy retires only the revision you saw. The previous list format stays readable. The recovery data loads with the editor. Each copy is one card (`recovery-card.tsx`, loaded only when a copy exists) that says what wasn't confirmed, where it was going and one next step. A first message stores its time and destination, so the card can look for a task whose title is its first line, created from a minute before. Found: Open task, and that chat shows a strip to discard the copy. Not found: Put back in the box, in front of what you typed since. Nothing is sent by itself. Discard has Undo. A follow-up remembers its task and can be added to it. When a copy can't be saved, the card says it is only in this window. The folder menus load on demand. The current choice stays visible when selecting a folder. A malformed attachment path gets a placeholder so the remaining text and files stay accessible.

While an ordinary first message waits for confirmation, Savrion saves the original text, follow-up and destination details in a temporary local record. On restart, the main window checks the text, file list, destination and scheduling state. If they match, it saves the original and file paths under Earlier draft before putting just the follow-up in the editor. A retry checks the send ID, original text and attachment paths before reusing a saved copy. If clearing an attachment fails, the editor tries to restore the previous draft before opening. Check whether the task started before sending again. A new task or different account takes priority. The editor loads this code on the first send or when it finds an interrupted send. Each first send gets its own send ID (`send` in `task.start` and `task.schedule`). The engine keeps it on the task (`Task::send`, part of data format 2, absent in older data), and the saved copy keeps it as its `id`, so the recovery card finds the task by ID, also after a rename. The engine starts one task per send ID (`once.rs`): the same ID again, also from two windows at once or after a restart, gets that task back, and the same ID with other words or files is refused, unless the task is of 0.2.0 or older or had a hidden value in its words. Another agent, model, folder or time with the same words gives the first task back too, because a waiting message chooses its model anew at each try. Only a saved task counts, so after a full disk the same ID can still start. A branch of a task doesn't take the ID along. Copies and tasks without an ID still go by folder, agent, first words and time; a task with another send's ID never counts. A first send that got no answer because the engine restarted (`engine_restarted`, made by the window for every open request) is kept aside the same way, not put back in the box: the card says Still starting until the task is found or surely isn't there. A follow-up in a chat gets a "Not confirmed as sent" card instead; see Queued messages in GAPS.

## Subagent lists and saved pictures

Each task assigns planets in creation order. The overview keeps up to three planets in place as the row controls appear. Each planet describes its current step on hover and in the accessibility tree. Helpers waiting for an answer come first and omit the previous step. Clicking a planet opens the task. Adding a helper updates the colour choices and agent badges without walking the full history again. Reading a replacement list rebuilds both. A correction to the reported agent can remove a badge. The list and open helper chat also follow the display name for the reported model as the agent updates its model list.

The desktop asks Tauri for the local picture origin. Windows uses http://pic.localhost and WebKit uses pic://localhost. The path validator encodes each part once. The image policy allows those origins only for images. The answer names our own page as the only one that may read what is in a picture, which copying needs.

**Pictures in an answer** (`ui/src/answerpic.tsx`): `![chart](chart.png)` shows when `answerpath.ts` finds the path below the task's folder, and `picture` in `apps/desktop/src/files.rs` judges it again. A path that leaves the folder, another computer, a device such as `COM1.png` or anything behind a link or junction gives nothing. Links are refused before the file is opened, because opening one to another computer already tells it. A picture from the internet stays a link. An SVG is only ever drawn in an `<img>`, with a policy that allows no program and no address. Copy and Save as (`picdo.ts`) are in the large view and the right click. `save_picture` takes the address of the picture and asks for the place itself.

**Files to use that were made in a project** (`ui/src/made.tsx`): PDFs, documents, sheets, presentations, pictures, sound and video get Open and Save as under the last answer that changed them. Code, Markdown, web pages and what tools keep in folders such as `.next/` get none. A picture that the answer shows gets none either. One that the agent sent into its answer is another file, so there the cards compare what is in them. Git leaves ignored files out of the list, so a PDF in an ignored folder has no card.

**Every kind of file beside the chat** (`preview.tsx` chooses, `see.tsx` has the list and what the viewers share). Each viewer comes in a file of its own the first time it's needed:

| Kind | Viewer | How it's kept apart |
| --- | --- | --- |
| Picture | `picview.tsx`, and `viewer.tsx` for a large one. Zoom, wheel, drag and keys are in `zoom.tsx` | An `<img>` runs nothing |
| PDF | `pdfview.tsx`, with PDF.js in the frame `pdf/frame.html` | A frame with `sandbox="allow-scripts"`: no origin, no way out. The window reads the bytes (`see_file`) and hands them over a port. The part of PDF.js that runs scripts of a PDF isn't in the app |
| Web page | `pageview.tsx` | The same kind of frame. Its rules are `apps/desktop/src/see/policy.txt`, filled in by `see.rs` |
| Sound, film | `playview.tsx`, our own buttons on a `<video>` | The web view plays it. `see.rs` gives it in parts of 4 MB. Linux gets it as a whole, because WebKitGTK doesn't play from our own address |
| Word, Excel, PowerPoint, CSV | `docview.tsx`, from `task.document` | Read by the second program with limits (`look.rs`), which gets the opened file and not its path |

- **The address `doc`** (`http://doc.localhost` on Windows, `doc://localhost` on WebKit) has the frame of a PDF, web pages and films. A web page whose scripts run stands at `run` instead (Windows only), so that a script that never ends can’t hold up anything else. The page of the app may only frame those addresses, so a page that sends itself elsewhere goes nowhere, and `pageview.tsx` closes it. A web page stands at an address with a word nobody can guess; what the user allowed belongs to that word, so a page can't give itself more by going to another address.
- **A frame can't use commands**, by three things that each hold without the others. *No key*: Tauri means its start scripts for the main frame only, but wry 0.58 gives them to every frame on Windows (`with_initialization_script_for_main_only` says so), and one of them holds the key. So `build.rs` makes that script from Tauri's own files with a condition around it, and `main.rs` hands it over with `invoke_system`; our own `SNAP` has the same condition. A frame still has `__TAURI_INTERNALS__`, without the key and without a way to send. *No origin*: Tauri refuses a command without one. This has to stay, because Tauri counts every address we register, so `doc.localhost` and `run.localhost` too, as our own page. *The rules*: `connect-src` never has the address for commands. A new start script of ours or of a plugin runs in frames as well, so it needs the same condition. The one of the opener plugin is off for that reason: it took the click on a link before `see/page.js`.
- **Web pages begin without scripts and without the internet.** Our own small script (`see/page.js`) goes first and tells what was held back, and the line above the page offers exactly that. Nothing it says is trusted: with scripts on, a link always asks first. Scripts only run where a frame has a program of its own (WebView2). WebKit runs it together with the app, so there the button opens the browser.
- **Only a page fills the frame.** `see/page.js` stops every link, also one whose address it can't read, and everything that isn't HTML comes with `Content-Disposition: attachment`: as a part of a page that means nothing, as a page of its own it isn't shown. A web page with scripts that sends more than 200 messages in a second is closed, and only the answer to a question of ours shows that it still works.
- **Another version of a PDF gets a new frame**, at the place where you were (`Place` in `pdf/said.ts`).
- **When something writes the open file again**, the engine says so (`task.file.watch`, `useFileAt` in `tree.ts`), and every viewer reads it anew. A file that isn't open is watched by nobody.
- **`frame-src`, `media-src` and the rules of `doc` belong together.** `ui/test/see.mjs` reads the real rules from these files and tries to get out in Edge.
- The frame of a PDF is built apart (`ui/pdfframe.ts`), because a page without an origin can't load modules.

**What Open does** (`opening` in `files.rs`): sound and video play in the program that belongs to them, when what is in the file isn't a program or a list for a player. The last ending decides, so `song.mp3.exe` and `song.mp3.lnk` are only shown in their folder. So is a zip: opening one runs nothing, but a program inside it would start with one more click and without the question that Windows asks about downloads.

Pictures that the user didn't give come as `Body::Pictures`: from a tool or tool server, in an answer over ACP, or made by Savrion itself. `crates/agents/src/picture.rs` finds them in every shape, and `Out::Pictures` hands them to the engine. `crates/engine/src/picture.rs` looks at the bytes (PNG, JPEG, GIF or WebP, at most 25 MB and 40 million dots; what they're said to be doesn't count) and saves them in `files/<id>/`, as for what the user pasted. They go with the last chat that shows them. An address is never followed, and the chat says why a picture isn't shown. Something new that makes pictures calls `picture::keep` and adds the event: `step` for one of a step, none for one in the answer. The window draws both in `ui/src/shots.tsx`. `picsOf` in `ui/src/pictures.tsx` names those of one step or row, and `allPictures` in `answerpic.tsx` puts all of a chat in order for the viewer.

## Review: comments, Run it and the keys

In these notes and in the code "Review" is the page with the changes (`review.tsx`). People don't meet that word for it: the way there is called **Read the changes**, and an agent that looks at them is **Get a second opinion**. "Review" stays where GitHub uses it, and for a planned message you look at before it goes. Searching for "review" (Ctrl K, or `/review` in the box) finds both.

Line comments that are not sent yet collect under the files in Review (`Tray` in `review.tsx`). One click on Send back sends them as one message with `task.send`: each comment starts with its file and line, and the code there when it is short. "See the message" shows that text before it goes. While the agent is busy the message waits for the end of its step, as before. Run it (`review-run.tsx`) shows only when the task has something to open: a program it started with an address, the last page of its browser, or an HTML file it changed. It opens that in the browser next to the chat, else in your own browser. Its picture is the last one the task's browser kept (`page.last`). Discard goes through the same Delete window and Undo as the sidebar. In Review J and K go to the next and previous file, N and P to the next and previous change, Shift N to the next comment. These are in the shortcut list and can be changed there.

## Overview rows

Each task row shows its state, the agent's logo, the lines added and taken away, and the time. Pointing at a row or reaching it with the keyboard shows what you can do: Answer when it asks something, Read the changes when it changed files, Merge when it is ready, Try again when it failed, and Open. Merge from Overview reads the files of the task first (`task.files`) and merges that state, with the same 10 seconds to undo. A conflict opens the chat, and a missing Git name opens Review. The buttons are in their own column, so the row keeps its size and place when they show. With less room they show as icons.

## Drafts during startup and restart

The waiting box accepts follow-up text while a new task starts. It keeps that text for the next turn. If another window takes over the task, New task holds a separate recovery copy. Closing a detached window waits for a queued edit to be saved or cancelled. A file read can finish after the account, model or project changes. The composer checks the current destination before sending and holds a late attachment separately if its original destination has changed.

Once the engine accepts a task, the waiting box saves further typing against the new chat ID. The New task box is then free to send another task while the first chat loads. A separate text key protects a follow-up when writing its normal key fails. A successful save retires the extra copy. If neither key accepts the transfer, keep the existing saved text and warn before the user sends again.

Search checks for a draft before starting a task from a query. Overview and New task share an editor key. When an Overview send is still waiting, writing a second task keeps the earlier text and files in a separate recovery copy. A late reply cannot change the screen after another navigation request.

Overview and chat use the same scheduled message labels. One deadline wakes the filtered Overview list. Due reviews move Scheduled above In progress and suppress the all-clear. A clock marks automatic delivery still waiting. A yellow question mark means the user must review.

Scheduled drafts pair the saved text and time with their project, account, model and work location. Review checks that pair again on confirmation, including when the delay was removed. When storage refuses to replace a scheduled message, the retry remembers which saved revision it is replacing. A new task does not inherit the previous time. An optional helper model also has to match the currently advertised version and capabilities.

A new-task draft stores the permission choice shown in its editor. If a folder changes with a saved attachment, the agent and account stay with the file. A missing account or model choice requires review. The stored permission choice and folder default are compared so a folder move cannot grant extra access to an attached draft.

The edit and close dialogs check the pull again before opening GitHub. Cancelling or receiving a conflicting account, repository or pull update invalidates an outstanding lookup even if the old values return.

Pull review drafts include the project, repository, GitHub login and pull number. Replies also include the original comment ID. Older local text is available on request in a read-only area. A late successful post checks the saved copy and any edits made while posting before clearing it.

The composer can load independently of the history rows. A failed history import offers a retry without replacing the editor. Settings displays a loading status until its selected page arrives.

On Windows the tray and updater share one quit decision. The main and detached windows confirm draft saves before the engine stops and again before exiting. While quitting, a stopped engine waits to reconnect until cancellation. The desktop discards expired internal calls before writing to a new engine. A page that cannot answer can be closed explicitly without updating.

## Mac package notices

The Mac bundle builder and checker accept `--reviewed` to collect locked runtime dependencies for the architectures in the desktop and engine. Both commands use offline Cargo metadata and check the reviewed Rust and interface inventory. The objc2 workspace notice and linked MIT terms are pinned for the reviewed versions. A basic bundle without this flag is for local testing only.

## Linux package notices

The Linux packager reads the exact dependency versions and licences from the reviewed build graph. When the dlopen2, dlopen2_derive or libappindicator-sys archive lacks its workspace licence files, the packager checks the package name, version and licence before including the matching files from packaging/attribution. A missing file, changed text or unknown version stops packaging. Run `python3 -B -E -s -S packaging/linux/test_package.py` to exercise the notice output with temporary inputs.

## Windows beta builds

Projects require Git 2.45.1 or newer, or an older one from 2.34 on that has the security update of May 2024, such as the updated Git of Ubuntu 22.04 and 24.04 and of Debian 12. The update brought `GIT_NO_LAZY_FETCH` in the form that keeps every command in a partial clone from contacting a remote, and with it from starting a program that the folder names. The version doesn’t show it, so `stays_offline` in `crates/git/src/run.rs` asks Git itself, with a small partial clone of our own whose remote can’t be reached. Before 2.43 `git merge-tree` can’t do what a merge here needs. There `crates/git/src/oldmerge.rs` lets `git merge` do it in an empty folder of our own, with the rules of the user’s branch, and gives the marks the same names as a newer Git. `Programs::at_least` says which way to go; `SAVRION_GIT_AS=2.34` makes a test use a new Git like an old one. A Git that fails this is refused as a whole; nothing is checked per project, so a folder can’t change the answer later. `packaging/linux/older-git.sh` tests all of this in containers with the distribution’s own Git. The first matching Git on the search path determines the result. Agent discovery skips clearly broken Windows executables and allows app execution aliases. The setup prompts link to Git and Codex CLI installation instructions. The desktop chat client alone does not confirm that the CLI is available.

The interface uses the system math font for formulas. The Vite build excludes Temml’s font file. After a production build, `node ui/test/math-font.mjs ui/dist` checks the assets and styles. The package check also verifies that licence texts are available for the Windows distribution. See [Third-party notices](../THIRD_PARTY.md) and the [release guide](RELEASE.md).

```
window (React in Tauri)  <->  engine  <->  agents  <->  claude, codex
                                |
                          store, git
```

| Folder | Responsibility |
| --- | --- |
| `crates/protocol` | Messages and events. Generates `ui/src/protocol.ts`. |
| `crates/agents` | Launches agents and translates their messages. |
| `crates/store` | Chat files, event history and search index. |
| `crates/git` | Project copies, snapshots, diffs and merges. |
| `crates/github` | GitHub requests through the user’s `gh` client. |
| `crates/old` | Reads existing Claude Code and Codex chats for import. |
| `crates/computer` | Shared file operations and program discovery. |
| `crates/engine` | Tasks, permissions, queues and communication with the window. |
| `apps/desktop` | Tauri window, engine startup and system tray. |
| `ui` | React interface. |

Read [Known limitations](GAPS.md) before relying on recovery or automatic approvals. Run Savrion as a standard user. A task copy helps separate changes, but programs can still use the permissions available to your account.

## Rules for all code

- Keep the implementation simple and dependencies small.
- Comments say why, in simple English, only where the code can't.
- Rename and save files of ours only with `computer::rename` and `computer::save`, and read them with `computer::load`. Windows refuses a
  rename while a virus scanner or OneDrive has the file open, so these wait for that. A broken file is put aside, never written over.
- Find programs only with `computer::find` and `computer::git`. They know what was installed after Savrion started, and never give a
  program out of a project, a copy or the folder of a chat (`computer::keep_out`).
- Return a `protocol::Problem` with a clear message. Remove sensitive details before displaying or saving diagnostics. Handle errors from files, processes, agents and the pipe.
- Keep failures local to each task. Save completed messages before acknowledging them.
- Network activity includes agent requests, enabled integrations, browser requests and optional update checks. Review the services you enable.
- Keep sign-in credentials out of messages, logs and fixtures.
- Isolate platform-specific code with `cfg`. Windows is the primary target.
- CI checks formatting, Clippy and workspace tests. Use temporary projects and simulated services. Exclude live accounts, private chat histories and personal Git settings from tests.

## The functions between the crates

The examples below show the main interfaces. Consult the corresponding Rust types and the generated TypeScript declarations for the full definitions.

### agents

```rust
pub struct Start {
    pub cwd: PathBuf,
    pub setting: Setting,
    pub model: Option<String>,
    pub effort: Option<Effort>,
    /// The agent's own number of a chat that goes on.
    pub resume: Option<String>,
    /// With `resume`: what the agent said in the last turn, as saved. What its own chat lacks is told to it again.
    pub said: Vec<String>,
    pub env: Vec<(String, String)>,
}
pub enum In {
    Send { id: Id, text: String, files: Vec<PathBuf>, when: When },
    /// Taken back before the agent read it. Answered with `Out::Dropped` if that worked.
    Drop { id: Id },
    Allow { ask: Id },
    Deny { ask: Id, why: String },
    /// For choices and plans.
    Answer { ask: Id, given: Vec<Given> },
    Set { setting: Option<Setting>, model: Option<String>, effort: Option<Effort> },
    /// Ends the turn and every program it started. Messages that weren't read yet come back as `Out::Dropped`.
    Stop,
    /// Ends one subagent and those it started.
    StopHelper { helper: Id },
    Close,
}
pub enum Out {
    /// Save this number. It's needed to go on after a crash.
    Session { id: String },
    Body { helper: Option<Id>, body: Body },
    Delta { id: Id, kind: DeltaKind, add: String },
    /// An agent can request permission before a step. See ACP below for provider differences.
    /// The adapter classifies the location. The engine applies the permission policy.
    /// `also`: the other files of the same edit. One answer counts for all of them, so judge and show each.
    Step { ask: Id, helper: Option<Id>, step: Step, place: Place, also: Vec<(Step, Place)> },
    /// A choice or a plan.
    Ask { ask: Id, helper: Option<Id>, question: Question },
    /// A message reached the agent.
    Read { id: Id },
    Dropped { id: Id },
    /// The process is gone. Nothing comes after this.
    Gone { problem: Option<Problem> },
}
/// Where the file of a step really is, judged for exactly the path the agent uses, after links.
pub enum Place {
    Inside,
    /// In a `.git` of the copy, also through a link or as `git~1`.
    Git,
    Outside,
    /// We can't tell, or it isn't a file: commands, websites, tools. Then ask.
    Unknown,
}
pub struct Session { pub tx: UnboundedSender<In>, pub rx: UnboundedReceiver<Out> }
pub async fn start(kind: AgentKind, how: Start) -> Result<Session, Problem>;
/// Which agents there are. Never starts a conversation.
pub async fn check() -> Vec<AgentInfo>;
/// For paths that don't come from an agent, such as a file the window opens. Written exactly as it will be used, from
/// `top` or whole. Never touches anything outside `top`. An empty path is Unknown.
pub fn place(top: &Path, file: &str) -> Place;
/// `NUL`, `nul.txt`, `COM1`: a name that Windows can make a device of.
pub fn is_device(name: &str) -> bool;
```

For steps that request permission, the adapter waits for the engine’s decision. A missing answer does not grant approval. Agent support varies. See [Known limitations](GAPS.md).

What the engine can count on:

- The adapter never sends `message.user`, `question.asked`, `question.answered`, `setting.changed` or `snapshot`. Those are the engine's.
- `step.started` comes after Allow. A refused step only gets `step.done` with `ok: false` and the reason as `output`. `step.id` stays the same from `Out::Step` on.
- `step.done` has the WHOLE output in `output` and nothing in `full`. The engine shortens it and calls `put_output`.
- `turn.done` has empty `lines`. The engine fills them in from Git.
- An ask that can't be answered anymore is followed by `Body::Expired { question: ask }`. A late answer does nothing, and the engine says so to the window that sent it.
- A question may wait for hours. What the agent gave up itself gets `Body::Expired` at once, and then `step.done` with `ok: false` and why, without a `step.started`. The window shows that as "Didn't change ..., not done" and never as a step that worked or failed.
- `question.id` in `Out::Ask` is the same as `ask`. A plan has one part, the plan itself is its `line` (Markdown). The answer `start` begins, text asks for a change. Send `Set { setting }` before that answer, otherwise it goes on as Ask me.
- `Step::file` is a path from the top of the project, with `/`; the top itself is `.`. A file outside the project is the whole, real path, also when a link leads there. **No file means that nobody can tell** (a network path, a device, a pattern with `..`): then ask. Commands, websites and tools never have a file.
- Nothing outside the project is opened before the answer, not even to look whether it exists. So the diff of a file outside only shows the new text.
- A new setting counts right away. Claude takes a new effort right away and a new model from the next turn; Codex takes both with the next message. Neither can do that earlier.
- `Out::Gone` while a turn is open means that the turn ended there. No `turn.failed` comes before it.
- `When::Now` ends the running step and its programs, and goes on in the same turn.
- Plan first refuses every step that isn't reading or web by itself. Those never arrive as `Out::Step`.
- A plan of Claude comes from its answer. Claude Code only takes a plan from a file of its own: it drops one in the input of `ExitPlanMode`, or refuses it (from 2.1.352). So our note asks for the plan as an answer, with `ExitPlanMode` right after it. Later Claude Code puts its plan file in the question by itself, of any age, also over a newer plan in the input, and then it says nothing of that plan. So `Chat::plan_now` takes the newest: a plan that the model streamed as input of that same step (`plan_raw`), a file that Claude just wrote, or everything Claude said since its last step that anybody sees (`said_since`). A whole text that is newer than the file goes back to Claude once, so that the file gets the new plan. If it doesn't, both show: Start writes over that file, and only a plan that Claude wrote to its file or gave in the question may take the place of the one in there. When the user didn't see that old text, it's saved in the chat first, as a remark above the question. A few words after an older plan show together with it, and so does a plan in the input next to another one in the file that Claude just wrote. A line between them says which one came last. What shows is what Start approves: when it isn't what the file says, it goes along as `plan` in the answer, and Claude Code saves it in its file. Savrion never reads that file. Without a stream it can't know the input, so it sends the question back once, and after that the title says that the plan comes from the file. A few words alone show with Ask for the plan again beside Start. With nothing at all there is no Start.
- `Step::title` of a command is exactly the command. `Step::why` is only what the agent says. `Step::more` is ours: every other input, in plain words where we can ("Goes on in the background."), otherwise as `name: value`, also inputs we don't know.
- An edit of a notebook shows each cell as `# [kind] id` with its text, before and after, also for deleting a cell.
- Files in `In::Send` are sent by us, named: text up to 256 KB and pictures up to 5 MB whole, of anything else only the name. Claude itself attaches nothing, also not for `@path`.
- The to-do list is `Body::Todo`, always whole. `TodoWrite` tells it whole. `TaskCreate`, `TaskUpdate` and `TaskList` tell changes, so `old::Tasks` keeps the list, and a chat that goes on reads it from Claude's own file. Since 2.1.268 Claude Code only has these tools by default for Opus 4.7, Sonnet 4.6, Haiku 4.5 and older models. With a newer model there is no list, unless `CLAUDE_CODE_ENABLE_TODO_TOOLS=1` is set.
- Claude doesn't start when `CLAUDE.md`, `.claude`, its rules, or a file they import leads out of the copy through a link. The problem names that path in `detail`.
- Programs that a turn started end before `turn.done`. Helpers in the background go on, and each of their steps asks.

**Agents through ACP (Agent Client Protocol).** OpenCode, and any other that the user adds in Settings, Agents and models. Version 1 of the protocol, read from `agent-client-protocol-schema` 1.25.0 and `@agentclientprotocol/sdk` 2.15.0, tried with OpenCode 1.19.6. Claude Code and Codex keep their own connections.
- [Experimental presets](guide/agents.md) fill editable fields. Only confirming **Add it** saves and starts the chosen command. The demo test `ui/test/agent-presets.mjs` checks the commands without launching those programs.
- Known agents: `crates/agents/src/acp/known.rs` lists 35 with program, words, `AsksFirst` (yes, unconfirmed or no), install line, sign-in hint, link, `Speaks` and, for Muse Code, VT Code and Aider, environment values for that program only. `agents.known` (reply `Known`) looks for each program on PATH like `own::find` and starts nothing; with `--fake` it finds nothing. The window asks again whenever the list of agents changes and offers what is found with **Turn on**, which is `agent.add` with that command. `known::of(command)` gives `AcpInfo.preset` (for the logo in `ui/src/agent-brands.ts`, loaded lazily by `BrandLogo` in the kit). All 35 have their maker's logo, sources in `THIRD_PARTY.md`; a drawing with a gradient writes `$` in its names, and `BrandLogo` makes them unique per logo. Codex shows the OpenAI mark in the text colour.
- A custom agent's first check needs a valid chat ID. A failed check clears its ready status. Removing an agent reserves its identity so another command under the same name cannot inherit the old chats. During the same engine run, Undo restores the original ID and enabled state for the same name and command.
- `AgentKind` is `opencode` or `acp:<id>`, `AgentInfo.acp` has the name, the command, on or off and what is wrong. Calls: `agent.switch`, `agent.add`, `agent.remove`. Kept in `agents.json` (`crates/engine/src/own_agents.rs`). Nothing of an agent that is off is started; OpenCode begins off.
- Code: `crates/agents/src/acp.rs` (start and look), `acp/talk.rs` (the conversation), `acp/serve.rs` (what the agent asks of us), `acp/steps.rs` (its tool calls as steps), `acp/term.rs` (its commands, run by us), `acp/tools.rs`, `acp/harmless.rs` (which commands only look), `acp/own.rs` (the command, without a shell), `acp/opencode.rs` (its rules and models).
- Files and commands that the agent asks of us happen after the yes, by Savrion itself. A step that the agent does itself goes when its `session/request_permission` has a yes. Only `allow_once` is ever answered, never "always".
- OpenCode gets our rules through `OPENCODE_PERMISSION`: everything asks, also when the user's own settings allow it. Its rules for the project and its helpers (`task`) are off. The project's AGENTS.md or CLAUDE.md is sent as a note instead.
- Some added agents do not ask before every step. In that case `asks_first` is false and the model menu warns the user. `asks_first` is true for OpenCode and for a known agent whose makers say it asks, until it completes an edit, or a command that isn't clearly only a look, without any question while Ask me or Automatic is on (`Talk::unasked`): then a note goes in the chat once, and `agents.json` keeps `unasked` for it at once: `agents::saw_unasked` calls the hook that `Engine::open` sets (`agents::on_unasked`), which saves it and sets `asks_first` to false in the hub. With Ask me and Automatic, `Talk::choose` leaves a mode whose id or name says it skips questions (yolo, auto, bypass, full, accept, allow, skip, trust, never, brave, danger) for the first of default, ask, approve, manual, normal, smart_approve. This fails closed (`Talk::fails_open`, checked in `next` before any message goes): when the agent stays in such a mode because it has no mode that asks, or it refused the switch of its mode, nothing is sent. The turn ends with a problem that suggests Full access or another agent, and the agent counts as `unasked`. Many agents run `ls` and the like by a list of their own. Such a command is shown and doesn't count (`acp/harmless.rs`): only `ls`, `dir`, `cat`, `type`, `head`, `tail`, `wc`, `grep`, `echo`, `pwd` and `whoami`, with known letters behind `-` and plain names inside the project. Nothing is parsed: any other sign, option, input or program counts as a step without asking, also `git status` and `find`, because settings or options of those can start a program. codex-acp's mode `read-only` isn't chosen for Ask me: it asks before edits, but runs commands in its sandbox without asking. Agents without modes, OpenCode (asked to ask in its environment) and agents in a mode that asks go on as before. The words are a heuristic: a mode that skips questions under another name isn't recognised. Models told the older way (`models.availableModels`, `session/set_model`) become one more choice with the id `\0model`. `crates/engine/src/task/cover.rs` prepares backups of eligible files and treats the turn as a command. Undo coverage depends on the files and where changes occur.
- The protocol has no message for a busy agent: later messages wait for the end of the turn, and "now" stops the turn first.
- Aider (`Speaks::Aider`, `acp/aider.rs`) has no ACP. `acp::begin` gives it a `Ran` without a process of its own (`Proc::Inside`): a task that answers ACP over an in-memory pipe, so `Talk` treats it like any agent. `initialize` runs `aider --version`; each `session/prompt` runs `aider --message-file <temp> --chat-history-file %TEMP%\savrion-aider\<chat>.chat.md` with `aider::FLAGS` (no commits, no terminal input, nothing online unasked) in its own `Job`; `session/cancel` ends that job. `session/load` works while the history file is there. Output is read per line: the banner and the token counts are dropped, `Applied edit to X` becomes a finished edit, and a question (a partial line ending in `]: `) is answered on stdin: edits of files outside its chat and new files go through `session/request_permission`, `Add file to the chat?` and lint fixes are yes, all else no. `AsksFirst::No`.
- With `--fake` the recording plays OpenCode, but an agent that was added really runs. Tests: `crates/agents/examples/pretend-acp.rs` and `pretend-aider.rs` (`cargo build -p agents --example pretend-acp --example pretend-aider` first; `acp/aider_tests.rs`; `--yolo`, `--old-models`, the word `env`), `acp/tests.rs`, `acp/known.rs`, `crates/engine/tests/whole/own_agents.rs`, `ui/test/agents.mjs`, `ui/test/agent-found.mjs`, `ui/test/approval-copy.mjs`. The real OpenCode: `acp/opencode_tests.rs`, ignored. Demo: `?full&opencode`, `&ownagent`, `&ownbad`, `&noopencode`, `&manymodels`, `&knownagent`, `&nofound`.
- In the window `world.agents` leaves out what is off; `world.all` has them all, for Settings.

**An errand beside the chat** (not the question on the side, which is a copy of the chat: see below). `crates/engine/src/errand.rs`: a click of the user asks an agent one thing in a session of its own, which ends with the answer. It starts in Ask me, and the engine answers for the user: files of the task's place may be read (not those that can hold keys), everything else is refused. So only agents that ask before each step can do it. One at a time for a task, `task.aside.stop` ends it, and the engine doesn't stop for an update while it runs. It counts for the user's own limits on use. The chat gets a quiet line, and the use as well when it was the agent and the account of the task.
- **AI review**, for people "Get a second opinion": `task.review` sends the diffs (values of `.env` files taken out, files that can hold keys left out) and what the user asked, and wants JSON back. `findings` reads it, also with words around it; one broken entry makes it no list, and then the window shows the answer itself (`AiReview::text`). The last one per task is in memory (`task.review.read`), the window keeps it with what you did with each (`ui/src/ai-review.ts`, `ai-review-list.tsx`). Fix this and Fix all are ordinary messages to the agent of the task. The test agent knows the question by `agents::REVIEW`. Tests: `tests/whole/errand.rs`, `ui/test/ai-review.mjs`, `ui/test/ai-review-click.mjs` (demo: `?nolist`, `?fine`, `?slowlook`).

- **The text of a commit:** `task.commit.draft` makes one from the chat, without an agent. `task.commit.write` (Write it for me in the Commit window) asks the agent of the task, with the changes that commit would have and with its lowest effort. It may not even read files. Your own text comes back with one click, and closing the window stops it. The test agent knows it by `agents::COMMIT`.

**Searching the web (Codex).** `crates/agents/src/codex_search.rs`. OpenAI's own computers search, so no hook comes before it and nobody can be asked. So the setting decides, when Codex starts: Full access `web_search="live"`, Automatic `"cached"` (only what OpenAI saved of the web, because opening a live address asks in Automatic), Ask me and Plan first `"disabled"`. A stricter setting stops a running turn for a moment and goes on in a new process; a freer one gives the next message to a new process. A search comes in the chat as a `web` step once it's over, with what it looked for. A search while it is off ends Codex, as with every step that wasn't asked.

**One edit of several files (Codex).** One patch is one `Out::Step` with the other files in `also`. `crates/engine/src/many.rs` makes one question of it: `question.step` is the first file and `question.steps` has all of them (empty for anything else, and missing in old chats; the window uses `stepsOf` in `ui/src/plain.ts`). Each file is judged by itself: one refused file refuses the edit, and one that asks makes the whole edit ask, with that file named. A check of the risk must look at every file too. After Allow each file has a `step.started` and a `step.done` of its own. A notification never offers Allow for such an edit.

**Why Codex waits for an answer.** Newer models write a small script for their steps, and Codex tells the model after 10 seconds that the script still runs. The model then looked for another way. No setting changes that time. So for a step from a script (its id starts with `exec-`) codex.rs sends `thread/increment_elicitation` before we ask and `thread/decrement_elicitation` after the answer: in between, Codex tells the model nothing. Both are experimental calls of the app server. The advice at the start of a chat says the same in words. If the model ends its script anyway, Codex ends the hook without a word to us. The hook therefore sends its process number, and alive.rs looks twice a second whether it still runs. Claude Code has no such time limit, and says itself when it gives a question up.

**A question of a tool's own server (MCP).** `crates/agents/src/form.rs` makes a normal choice of it, for both agents: one part for each value, or one part with the address of a page to open. Each part says which tool asks. The answers `decline` (no to all of it, the window then skips the other parts), `skip` and `open-page` only exist there; an agent can't make them. A value that doesn't fit is asked again, only that one. Only `https://` pages, and the window opens them, after the whole address was shown. What can't be shown is declined, and the chat says so. Such an answer can't be taken back.

**Servers that don't answer.** Both agents try again by themselves, for minutes. From the second try on that gives `connection.waiting`. Only Claude says when it tries again. Signed out ends the turn early. Without a network Codex never ends it: older versions give up by themselves after about a minute, newer ones wait for the network and go on where they were. Claude ends at its 8th try.

**What the agents say besides their answer.** In `chat_told.rs` (Claude) and `codex_told.rs` (Codex), each with its tests in `chat_tests_told.rs` and `codex_tests_told.rs`: warnings as a quiet line (`Body::Note`), once per chat and only while a turn is open, and for every known reason to stop or not to start one plain sentence with what to do. What nobody can act on is left out.
- **A chat counts as lost only when the agent says that it's gone.** Then all of it is sent again, which costs a lot. Open in another program, archived, or a Codex that can't read it now is something else, and says so.
- **Summing up:** `context.compacting` when it begins, `context.compacted` after it. For Codex the message `/compact` becomes `thread/compact/start`. Claude's own summary of a chat that nobody uses is off (`idleCompaction` in `settings()` of `claude.rs`).
- **Claude hears our own name:** `NAME` in `claude.rs`, for `CLAUDE_CODE_ENTRYPOINT`. It isn't documented, so it may do nothing from any version on. Never another program's name.
- **An API key beside a plan:** `crates/agents/src/key.rs` leaves `ANTHROPIC_API_KEY` out for Claude while there is a plan and the user didn't choose the key. The choice is `agent.key`, kept in `agent-key.json` (`crates/engine/src/key.rs`), and `AgentInfo.key` tells the window. With `ANTHROPIC_BASE_URL` set the key is left as it is. Its value is never looked at.
- **An old version:** `OLDEST` in `crates/agents/src/lib.rs` is what the tests with the real programs ran against. `AgentInfo.old` has the program's own command to update. Savrion only runs it after a click on Update and a window that shows the command (`agent.update`, `ui/src/agent-update.tsx`). `crates/engine/src/updates.rs` refuses another text than it knows, and refuses while a task, a review or a commit text uses that agent. First it closes the programs of quiet chats of that agent (`TaskRest`), because Windows can't replace one that runs. A message that comes meanwhile waits in `start_agent`. `crates/agents/src/update.rs` runs it hidden through the shell, because the small `.cmd` of npm knows how the agent was installed and the real program doesn't. Then the version is read again: the same version counts as not updated, whatever the command says. Tests: `tests/whole/updates.rs` with `SAVRION_FAKE_OLD`, which makes the pretend Claude old until that line wrote `updated` in the data folder. Demo `?oldagent&updates`, `&badupdate`. Window: `ui/src/pays.tsx` (the line above the box and the row in Settings), `paysay.ts` (whether there is something to say), `ui/test/pays.mjs`; demo `?full&key`, `&keyonly`, `&oldagent`.
- **What each turn used, Claude:** the growth of `modelUsage`, because `usage` leaves out what helpers used.
- Codex 0.175 and later restrict command-line settings. Check the supported configuration interface when changing the adapter.

**Claude status updates.** `noteOf` in `rows.ts` selects a short note before a step. `Busy` in `chat.tsx` displays it above the message box until the next note, answer or end of turn. The transcript keeps it folded. Agent versions vary in how they label these notes.

**An answer taken back (Undo within 6 s).** Neither Claude nor Codex can answer a question again once the answer went out. So the engine does this:
- It sends `In::Stop`. The agent ends its own turn, and the program that the answer started ends with it.
- The engine records file contents before permitted edits and checks the resulting files before undoing them. If a later change is detected, it leaves that file alone. External effects of commands may persist.
- It opens the same question again. Our turn stays open, so no `turn.stopped` and no new `turn.started` appear in the chat.
- It sends the new answer as one message of the user. That message says that it replaces the earlier one and what was put back. It holds only numbers and our own words, nothing the agent wrote.
- The tests `an_answer_given_again_comes_as_one_message`, against the real programs and the pretend API, show what each one gets:
  - **Claude**, in the same chat: the step gets a `tool_result` that it was rejected, then "[Request interrupted by user for tool use]", then our message. All three are in one user message.
  - **Codex**, in the same thread: the step gets a `function_call_output` with "aborted by user", then a `<turn_aborted>` note, then our message, as a new turn.

The fake agent: `SAVRION_FAKE=fix|question|plan|fail|crash|subagents|fifty` picks a recording, otherwise a word in the first message does, otherwise `fix`. `SAVRION_FAKE_SPEED=20` plays it 20 times faster. Both also work in `Start::env`. `fixtures/shop` is a small project that fits the recordings. Other folders work too, then the files are made. With `--fake` the test agent offers two models, `fake` (no efforts) and `fake-effort` (Low to Max), and a pretend plan. `SAVRION_FAKE_LIMITS="5 hours=100@2m;Week=30"` steers that plan: a name, how much is used and, after `@`, when it starts again (`90s`, `2m`, `3h`; a bare number is minutes). While a limit is at 100, every turn of the test agent ends as a used-up plan (`plan_limit`) until that time.

### store

On startup the store applies each line of `list.jsonl` as it reads it. A temporary map points each task ID to its position. Updating a task preserves its position. Removing it shifts later positions, and recreating it adds it to the end. The map is dropped before compaction. Unknown rows survive compaction.

A task that began at another branch (`Task::from`) or runs on another computer (`Task::spot`) is saved as a row of its own kind: `placed`, and `drop_placed` when it goes. Savrion 0.1.1 has neither field and would merge such a task into the wrong branch. It keeps rows that it doesn't know and doesn't show the task. `store::placed` decides, and all other tasks are saved as before. 0.1.1 also removes attachments of tasks that it doesn't know, unless their list of owners has an empty line, so `files::hold` adds one at the start and at the end of the engine. A new field that an older version may not lose belongs in `placed` too.

The engine starts without opening any chat file. `Store::tasks_now` takes the number of each task's last event from the index, or from `list.jsonl` for a chat the index doesn't know, and remembers those chats as unchecked. On Windows opening a file can take a few milliseconds, so reading 5,000 chats took longer than everything else at the start together. Tasks that go on by themselves after a restart (busy, queued, moving, scheduled, half-done handoffs and returns) are checked before the engine is ready. `Engine::check_chats` checks the rest on up to four threads of low priority, newest first, starting two seconds after the start, and publishes a corrected number only when it differs. For a chat the index knew, a check whose file stayed closed only compares the file's length with the length the index had at the start, without waiting for the index; opening or writing a chat file drops that length. Opening a chat or starting its worker checks that chat first. A check holds the chat's lock while it publishes, so a newer number from a worker can't be overwritten. `Store::listed` gives the tasks without their numbers, for cleaning up and the resources panel. `Store::tasks` still reads every chat and is left for tests.

When the chat index is empty, `Store::tasks` reads fewer than 128 chats directly. Larger collections use four readers, rising to eight on Windows for at least 1,024 chats. A four-file queue feeds one database writer. Missing files and incomplete lines still go through the per-chat recovery path. Search (`words.db`) looks at the size of a chat file before it opens it.

At most `OPEN_CHATS` (64) chat files stay open. When another one opens, the file used longest ago is closed, unless that chat is in use at that moment; the next read or write opens it again and goes on in order. `Store::close` closes one at once: the worker of a deleted or archived task does that when it ends. A soak test before this found one more open file per chat ever opened, also for deleted tasks.

The worker of a task that is deleted or archived ends once nothing of it runs or waits (no job, agent, program, queued call or timer), and only when the task and its extra in the hub are what it has. The next call starts a new one from that, as after a restart. `task.delete` replies once the task is saved as deleted; the snapshot for Undo follows in the background. If the engine ends first there is no snapshot line, as when the snapshot fails: the copy stays for 30 days.

`engine.stop` ends the process within about a second. Before the end the engine waits for jobs counted by `engine::job` (`blocking`, and every job of a task worker from the moment it's queued): those write. Looks that only read, or save a whole file at once, run with `blocking_light` and are left: clashes, stands, awake, Git found, folder trees, CI, and the snapshot of a deleted task. Then the runtime gets 500 ms. When the wait for counted jobs takes over 2 s, `engine.log` says where they began.

`Result` is `anyhow::Result`. One engine can open a data folder at a time. Store functions can be called from any thread.

```rust
pub struct Store;
impl Store {
    pub fn open(dir: &Path) -> Result<Store>;
    /// Adds `seq` and `at`, writes the line, and only then returns. Never rewrites a line.
    /// Send the event that comes back to the window, not your own: values of `.env` are hidden in it.
    pub fn append(&self, task: &Id, chat: &Id, turn: u32, helper: Option<Id>, body: Body) -> Result<Event>;
    pub fn read(&self, chat: &Id, before: Option<u64>, limit: u32) -> Result<(Vec<Event>, bool)>;
    /// Long output. Gives back the name for `StepDone::full`.
    pub fn put_output(&self, chat: &Id, text: &str) -> Result<String>;
    pub fn output(&self, chat: &Id, name: &str) -> Result<String>;
    /// Register recognised project environment values before saving the first message or shortening its title.
    /// Load them again after restart. Masking is best effort. Keep secrets out of messages and diagnostics.
    pub fn hide(&self, chat: &Id, env: &str) -> Result<()>;
    pub fn projects(&self) -> Result<Vec<Project>>;
    pub fn put_project(&self, p: &Project) -> Result<()>;
    pub fn drop_project(&self, id: &Id) -> Result<()>;
    /// What the engine knows of a task, with private things the window doesn't see (`Extra`).
    /// `Task::seq` is always right, also after a crash.
    pub fn tasks(&self) -> Result<Vec<(Task, Extra)>>;
    /// Writes nothing when only `seq` changed. Hides in the queue too, so after a restart a message that still waits has
    /// `[hidden: NAME]` in it. When a message leaves the queue, the list is written again without its old lines.
    pub fn put_task(&self, t: &Task, x: &Extra) -> Result<()>;
    /// Takes it out of the list. The chat stays on disk.
    pub fn drop_task(&self, id: &Id) -> Result<()>;
}
pub struct Extra { pub session: Option<String>, pub copy: PathBuf, pub start: String /* commit the task began with */, pub turn: u32 }
/// This moment, as the protocol wants it.
pub fn now() -> Time;
```

### git

All functions block. The engine calls them on a worker thread. Calls about the same task or project wait for each other by themselves.

**Two kinds of projects.** `Project::base` tells them apart: copy it from `Found::base`.

- `Some(branch)`: a Git repository. A merge makes one commit on that branch.
- `None`: a folder without Git, or a repository without a commit. Also documents such as Word files. The history lives in the engine's own data, and nothing is added to the user's folder: no `.git` either. A merge writes the changed files into the folder, byte for byte.

```rust
/// `data` is the engine's own folder. Mirrors, copies and snapshots live there, never in the user's project.
pub struct Git { /* data */ }
pub struct Found { /** Top of the repository, or the folder itself. Use it as `Project::folder`. */ pub folder: PathBuf, pub base: Option<String>, /** There is a repository, maybe without a commit. */ pub git: bool }
pub struct Copy { pub folder: PathBuf, pub start: String, /** What a task of this project can't do, in plain words: links, submodules, LFS. Show it when the task begins. */ pub notes: Vec<String> }
pub struct Merged { pub commit: String, /** The branch, or the name of the folder. */ pub into: String, pub lines: Lines }
/// What `repair` found of a merge that was going on in a crash.
pub enum Repaired { Finished(Merged), PutBack }
impl Git {
    pub fn new(data: PathBuf) -> Result<Git, Problem>;
    pub fn look(&self, folder: &Path) -> Result<Found, Problem>;
    /// Called again for the same task it gives back the same copy.
    pub fn copy(&self, project: &Project, task: &Id) -> Result<Copy, Problem>;
    /// The `.env` files of the user's folder, from its top. They are never in a copy, a snapshot or a merge unless Git
    /// already tracks them. The engine decides if it puts them in the copy, and gives their text to `Store::hide`.
    pub fn env_files(&self, project: &Project) -> Result<Vec<String>, Problem>;
    /// The agent must stand still during `snapshot`, `restore`, `files`, `diff`, `can_merge` and `merge`.
    /// Nothing changed since the last one: the same commit again.
    pub fn snapshot(&self, task: &Id) -> Result<String, Problem>;
    /// Saves a snapshot first, so a restore can be restored.
    pub fn restore(&self, task: &Id, commit: &str) -> Result<(), Problem>;
    /// `from`: `Copy::start` or a snapshot. Also gives `seen`: the state that the user is looking at. Keep it for the merge.
    pub fn files(&self, task: &Id, from: &str) -> Result<(Vec<FileChange>, String), Problem>;
    pub fn diff(&self, task: &Id, from: &str, file: &str) -> Result<String, Problem>;
    /// Checks first, then one commit on the base branch of the user's folder. All or nothing. Only exactly what the user
    /// saw is merged: when the files changed since `files`, a Problem says how many. Call `can_merge` before each merge.
    pub fn can_merge(&self, project: &Project, task: &Id, from: &str, seen: &str) -> Result<(), Problem>;
    pub fn merge(&self, project: &Project, task: &Id, from: &str, seen: &str, message: &str) -> Result<Merged, Problem>;
    /// Before a merged task goes on: the copy becomes the newest code of the base branch, plus what changed in the copy after the
    /// merge. `Renewed::copy.start` is the new beginning, so `files` and the next merge only have what comes now. A copy that was
    /// cleaned up is made again. Doing it twice is fine.
    pub fn renew(&self, project: &Project, task: &Id) -> Result<Renewed, Problem>;
    /// Attempt recovery after an interrupted merge. Preserve the journal if recovery cannot safely finish.
    pub fn repair(&self, project: &Project, task: &Id) -> Result<Repaired, Problem>;
    /// The copy and all its snapshots, for good. Returns at once; the files go away in the background. Call it for
    /// tasks deleted more than 30 days ago, and again later after a Problem.
    pub fn remove(&self, task: &Id) -> Result<(), Problem>;
    /// Clone into a new temporary directory beside the requested destination, then rename it.
    /// Recognised credentials are removed from remote addresses. An unrelated directory is left alone.
    /// A recently completed clone can be reused after a failed rename when its receipt matches.
    pub fn clone_into(&self, url: &str, into: &Path, stop: &AtomicBool, heard: impl FnMut(String, Option<u8>)) -> Result<PathBuf, Problem>;
    /// A new empty folder with `git init`. `commit`: a first empty commit, only when the user agreed.
    pub fn new_folder(&self, into: &Path, name: &str, commit: bool) -> Result<PathBuf, Problem>;
}
```

### Window and engine messages

All in `crates/protocol/src/lib.rs`, and so in `ui/src/protocol.ts`. Window and engine both require protocol 2. First-beta windows lack the review step for scheduled drafts. The storage format is also 2 so older engines refuse to rewrite those drafts.

- Start screen. `project.clone { id, url, into }` accepts a web address, `git@host:path`, `account/repository` (GitHub) or a
  local folder. The reply is `Project`. While it runs, the engine emits `Change::Cloning { id, phase, percent }` (`is:
  "cloning"`). `project.clone.stop { id }`. `project.new { into, name, commit }`: `commit` only after the user agreed to
  a first empty commit. Both refuse a folder that is already there.
- What the computer lacks (`crates/protocol/src/computer.rs`, `ui/src/computer.tsx`). Problems with a way out: `git_missing`,
  `git_untrusted`, `folder_gone`; `tell` in the window opens a dialog for them.
  - `World::git` and `Change::Git { problem }`: why there is no Git. The engine starts without it and looks again every 10 seconds;
    `git.check {}` looks now. A chat without a project works then, without Undo and without its list of files (`engine/src/gitless.rs`).
  - `World::waits` and `Change::Waits { waits }`: work with Git that takes longer than 20 seconds, with `wait.stop { id }`
    (`git/src/wait.rs`, `engine/src/waits.rs`). Everything in `engine::blocking` is seen. Nothing is ended by itself. Stop is first a Ctrl+C
    for Git (`savrion-engine --end-git <pid>`, because that takes over a console), and a hard end after 3 seconds. After that only lock files
    that weren't there before the command go away, and only while no other Git works in that repository (`git/src/locks.rs`, `others.rs`).
  - `project.move { project, folder }`: the folder of a project is another one now; the tasks go along (`engine/src/moved.rs`, and
    `moved.json` for the projects whose number isn't that of their folder).
  - `project.extras { project }` (reply `Extras`) and `project.extras.get { project, id }`: large files (Git LFS) and submodules that
    a clone didn't bring, after a yes (`git/src/extras.rs`). Progress and Stop as for a clone.
  - `git.name { project, name, email, all }`: after the problem `git_name`, who commits are from, as the user typed it, in Git's own settings of
    this project or (`all`) of all of them (`git/src/called.rs`). The window of Commit asks for it (`folder.tsx`); nothing is ever guessed.
  - `git.trust { folder }`: after a yes, one `safe.directory` in the user's own Git settings.
  - `AgentInfo::found`: installed. Without `version` it didn't answer yet; `engine/src/known.rs` asks again and forgets nothing.
- A project is the folder that was chosen. Inside a larger repository (`Project::base` is null then) the agent sees only that folder, a
  copy has only that folder, and what the repository leaves out stays out (`git/src/above.rs`). `task.commit` still works there.
- Plan. `Question::plan: PlanParts | null` with `done_when: string | null` and `will_change: string[]`. Only from the
  plan's own headings ("Done when", "Verification", "Files to modify" and the like); null when it has none.
- Queued messages. `queue.back` takes back `task.unqueue` by ID: place, time and whether it goes by itself. `queue.promote` changes the saved message by ID so an earlier edit cannot replace its latest text. An invalid saved time keeps a message on hold. Bulk release follows the selected project, account and usage limit.
- Without internet. `Queued::offline`: true waits until there is internet and then goes by itself, also after a restart; `queue.hold` with both null
  sends it anyway (false). `net.rs` says which tasks need the internet and whether there is any, `task/offline.rs` holds the messages and looks
  every 3 seconds. Only a message that would start an agent waits; one for an agent at work goes to it as always. The mark is gone, and that is
  saved, before the agent gets the message. After a crash in between, the message is there once: with the agent, or for the user to send again.
  In tests, the file `pretend-offline` in the data folder of an engine with `--fake` takes the internet away.
- Removing a message already handed to an agent saves its ID in `Extra.removing` before requesting cancellation. A read or timeout reports uncertainty. Pending messages stay out of automatic delivery across restarts. A failed removal save restores the message in its original position.
- Overview usage. `Queued::until` and `Queued::limit`: a message held back until a time, or until that limit of the
  task's agent starts again, also when the agent has nothing to do. Set them with `task.send` (same two fields) or
  `queue.hold { task, queued, until, limit }`; both null lets it go. A held message still goes after a restart, not
  after Stop. `AgentInfo::estimates: Estimate[]` with `effort` (null: the model's default), `ms` and `turns`: the middle
  of this user's last turns that ended by themselves, without time spent waiting on questions. Only efforts with 5 or
  more turns are there.
- Overview, Move. `task.move { task, agent, model }` (reply `Task`): goes on with another agent in the same copy and
  chat. A working task is stopped first (an open question closes as `question.expired`) and then goes on by itself.
  The chat gets `Body::Moved` (`type: "agent.moved"`, `from`, `to`, `model`, `handover`, `notes`): show it as a quiet
  line that opens to the handover and the notes. The handover goes to the new agent with the next message; it holds
  only Savrion's words, the user's own words and numbers, and the notes (partly by the old agent) go along as a file.
  Snapshots and Restore work as before. In `--fake` mode, simulated agents play recorded responses. Use the pretend ACP example for custom agents.
- Move later. `task.move` also takes `until` (a time) or `limit` (a `Limit::name` of the task's current agent): then the
  reply is `Task` at once with `Task::moving` (`agent`, `model`, `at`, `limit`), and the move happens at that time, or
  as soon as the agent reports that limit used up (at 100%; the engine can't tell earlier). With both: whichever
  comes first. After a used-up plan the
  new agent goes on by itself. It still happens after a restart of the engine. `task.move.cancel { task }` takes it
  back. Held messages (`queue.hold`) also go after a restart now.
- Getting a new copy ready (`crates/protocol/src/setup.rs`). Only for tasks that work in a copy. `project.setup
  { project }` replies `Setup { setup: { saved, found, files, changed } }`: `saved` is the `SetupList` (`files`, then
  `steps`) the user said yes to (null: never), `found` the commands read from the project (lock files, its own setup
  scripts with their whole text), `files` the ignored files Git leaves out of a copy, with `keys` and how many `values`.
  Nothing runs for that. `project.setup.set { project, setup }` is the yes: show every command, file name and script
  first. It's kept in Savrion's data. An empty list is an answer too. Without a yes the first task asks: an ordinary
  question, with `Task::setup.ask` saying what it's about (`run`, `once`, `skip`, `never`; for a pull request of someone
  else only `once` and `skip`). With no window open, or for an automation, nothing is asked and nothing runs. A script
  that changed since the yes asks again. Order: files, commands one by one, then the agent. The chat gets
  `setup.started { step, what }`, output as `Change::Delta` with the step's id, and `setup.done { step, what, end, ms,
  note, output, full, code }`. They come before the first `message.user`, because the agent only reads that when the
  copy is ready. A step that fails stops nothing: the agent is told with its next message. `task.setup.run { task }` does
  again what isn't in `Task::setup.done` (after the agent, if it works), `task.setup.stop { task, step }` stops one step,
  or all of it with `step: null`. Values of copied files are hidden like those of `.env`, and `Git::keep_out` keeps the
  files out of commits, snapshots and merges, also when the project forgets to ignore them.
- Review checks run changed code locally without a sandbox. Start them only on the
  user's click and only from their own list. `project.checks { project }` replies `Checks { saved, suggested }`:
  `saved` is the `CheckList` the user confirmed (null: never), `suggested` is read from the project's folder
  (package.json scripts, Cargo.toml, go.mod, deno.json, pyproject, Makefile; nothing runs for it). A `CheckList` is
  `checks: OwnCheck[]` (`kind`, `command`) and `seconds`, the time limit of one check (the suggestion says 600). Show the
  whole list and let the user change it; `project.checks.set { project, checks }` keeps it in Savrion's data, never in
  the project or the copy, and replies `Checks`. A command is one line. `task.checks.run { task }` (reply `Task` at
  once) runs them in the copy one after the other: before the click, show each exact command and say plainly that it
  runs changed project code locally. It refuses when no list is saved, the list is empty, the agent works or the
  task is merging. While they run, `Task::running_checks` is `{ commands, at, began }`, messages wait in the queue,
  Merge and Restore refuse, and the engine counts as working. The chat gets `check.started { step, kind }`, output as
  `Change::Delta` (kind `output`) with the step's id, and `check.done { step, kind, ok, ms, output, full, code, ended }`
  (`ended`: our words when it didn't end by itself: "You stopped it.", the time limit, or "It couldn't start."). The
  result also goes into `Task::checks`, with `by: "user"` (the agent's own have `by: "agent"`), and `edited_after` as
  before. `task.checks.stop { task }` ends the one that runs, with everything it started; the rest doesn't run. Stop
  of the task stops them too. They run with `cmd /d /s /c`, hidden, without Git's programs, ending what they leave
  running, and keep the last 1 MB of output.
- Message box. `files.find { project, task, text, first, limit }` replies `Found { hits, fresh }`: names only, never the text of a
  file. Without `task` it's what a new task will have. `first` are names to put higher (changed, opened last). `limit: 0` only reads
  the names beforehand. `fresh: false`: ask once more in a moment. A path goes in the message as `@src/a.ts`, or as `@"a b.md"` in the
  way of JSON when it has a space or an odd sign. What an agent knows in a project comes as `Change::Skills` and in `World.skills`.
  A name that starts with `/` is a command of the agent itself: Claude's from the answer to `initialize` and from `commands_changed`
  (or only the names in `slash_commands` of `init`), without those that are also skills; every command of an ACP agent. The `/` list
  puts `/name ` at the start of the message, where the agent looks for it, and after its words Enter sends. A command that Savrion
  does itself (`OWN` in `prompt.tsx`: compact, model, effort, clear, context, permissions, plan, diff…) is left out for Savrion's own
  item. Others that it does itself (`does`: rename, archive, delete, fork, copy, usage, schedule, mcp, theme…) come only once you type
  the name at the start of the message, without words behind it (`/rename` takes the new name). One that can't work here (`noteOf`)
  shows a single line instead of being sent: `/goal`, and what only Codex's own apps have.
  Claude answers a terminal-only command by itself ("isn't available in this environment"), and that comes as its answer.
- Files tab. `task.tree { task, folder }` replies `Tree { folder, entries }`: one folder of where the task works, `folder` from
  the top with `/` and without one at the end, `""` for the top. Ask for a folder only when the user opens it, so
  `node_modules` costs nothing until then. `entries` are sorted: folders first, then files, without regard to capitals.
  `link: true` is a link or junction: show it, it can't be opened and leads nowhere here. `ignored: true` is what
  `.gitignore` leaves out: a quiet mark. `.git` is never in it. Draw only the rows that are in view: one folder can hold
  100,000 names.
  In a folder with more than 2,000 names the names come at once, and the `ignored` marks a moment later as a new list.
  From then on this window gets `Change::Tree { task, folder, entries }` (`is: "tree"`) when that folder changes: the whole
  new list, put it in place of the old one. Empty when the folder went away. Say `task.tree.close { task, folder }` when
  the user folds it; that also closes every folder inside it. When the window goes away, its folders close by
  themselves. After a new connection, ask again for what is open. An error means that the folder isn't there anymore, or
  that it isn't a real folder of the copy. Open a file with `task.read`.
- The file that is shown. `task.file.watch { task, path }` replies `FileAt { at }`, and then this window gets `Change::FileAt` when
  something wrote it again, also at the same size and with its folder closed, or took it away (`at` null), until
  `task.file.close`. The engine looks at its time and size after each step and every two seconds, in the same round as the folders
  (`tree.rs`). It reads nothing of it. A file that is put in the place of another counts as gone only when it's missing twice.
- Text in all files. `task.search { task, id, text, exact, word }` replies `Done` at once, and then this window gets `Change::Search
  { id, files, end }`: what was found, sorted by path, while the rest is still read. The last one has `end`. `id` comes from the
  window. A new search ends the last one of the same window, and so does `task.search.stop`. The names come from `Git::names`, as for
  `@`, so what `.gitignore` leaves out, `node_modules`, `.env` files and links are never opened. Half of the processor's threads
  read, 8 at most. It ends after 5,000 lines (`more`). Files above 10 MB can't be opened here and aren't read either; `large` counts
  them. Code: `crates/engine/src/search.rs`, with the crate `memchr` to find the rarest letter of the word quickly.
- Changing files by hand. `crates/engine/src/by_hand.rs`, `text.rs` and `bin.rs`.
  - `task.text { task, path }` replies `TextFile { text, state, form }`. `state` is a fingerprint (SHA-256) of the bytes, `form` how
    they lie in the file: UTF-8, UTF-16 or Windows-1252, a mark or not, and the usual line end. A file whose bytes wouldn't come back
    exactly after a save isn't given.
  - `task.write { task, path, text, form, state }` replies `Written { state }`, or `Differs { now }` when the file isn't what `state`
    says. Then nothing changed. To save over it, ask again with the state of `now`. In a file with mixed line ends each line keeps its own.
  - A save writes a whole new file next to the old one (`.savrion-….part`), puts it on the disk and then gives it the name in one step.
    Right before that step it looks once more whether the file is still what `state` says, and if not the answer is `Differs`. On
    Windows the old file is also open meanwhile in a way that lets nobody write in it, but another program can still put a new file in
    its place. No system can look and swap in one go, so the moment between the last look and the swap stays, on each of them.
  - When the whole folder of the file is gone, `task.text` says that the file isn't there anymore and `task.write` replies `Differs` without
    `now`. A save with `state: null` makes the missing folders again, inside the project and with the same checks as `task.make`.
  - `task.make`, `task.rename` (never in the place of something else), `task.remove { paths, forever }` and `task.remove.undo { back }`.
    `Removed::no_bin` are the ones the Recycle Bin can't take: nothing happened to those, and only after a question comes `forever`.
  - Each path goes through `spot`: only plain names from the top, none that Windows treats in a special way, not `.git`, never through a
    link. The folder around it stays open during the work, and on Windows nobody can rename or replace it then. `there` checks that
    the name is exactly the one on the disk. New ways out go in the list of `no_path_leads_out` in `by_hand_tests.rs`.
  - The window: `ui/src/searchtext.tsx`, `editor.tsx` (CodeMirror 6, read when you first change a file), `fileedit.tsx` (its buttons),
    `fileacts.tsx` (names, moving, deleting and their questions) and `drafts.ts`. Unsaved text is kept in the browser's own database
    (`unsaved`) 0.3 seconds after you type, so it survives closing the file and the app. `linediff.ts` compares two versions.
    `command.ts` keeps the app's shortcuts out of every editor; the ones that work there are in `ofApp` in `editor.tsx`.
- The page is built for WebView2 and for Safari 16.4, the WebKit of macOS 13.3 (`ui/vite.config.ts`). The page fills in what WebKit lacks: `idle.ts` gives it `requestIdleCallback`, and `growing.ts` gives text boxes the height of their text where `field-sizing` is unknown. In a text box WebKit shows its own menu; everywhere else `menus.tsx` does. Names of the system and its keys come from `startup-label.ts` and `command.ts`.
- On a macOS before 13.3, `older_mac.rs` asks first, in `main` before anything reads or writes data: Quit, or Open anyway, which is kept for this version of Savrion in `older-mac.txt`. The system itself shows it (`CFUserNotificationDisplayAlert`), because there is no app yet. For this the window and the engine are made for macOS 11, and nothing they always need may be newer (`packaging/mac/oldest.mjs`): put a newer call behind a look whether it's there. The program for speech is made for 13.3 and isn't started before that.
- On macOS, the main window and detached chats share a WebKit profile. An explicit `SAVRION_DATA` folder on macOS 14 or later gets a separate profile based on the folder path and creation time. The ordinary profile stays unchanged. The Dock can restore a hidden or minimized main window even if a detached chat is visible. This also works without a tray icon. The application menu and Command-Q use the same busy-agent prompt as Quit in the tray. A second quit request waits for the current decision. Dock Quit goes through the runtime’s final exit notification, where Savrion saves open chat positions before cleanup. Command activates app shortcuts while Control stays available to the terminal. Links open in the system browser.
- On macOS and Linux, the engine and window check the same private folder (`~/.savrion` or `SAVRION_DATA`) before using the local socket. Linux can start in the tray at sign-in through a user-selected XDG autostart entry. Tests redirect startup to the temporary profile.
- **The window on a Mac** (`mac_window.rs`): AppKit draws the red, yellow and green button over the page. Every bar in the top left corner has a `.lights` of 78 points (`frame.tsx`, `mac.css`), a start script says how high that bar is, and `arrange` puts the buttons in its middle. AppKit puts them back after a resize, another title or other colours, so `arrange` runs after each of these. Don't use `traffic_light_position` of Tauri beside it: that is one fixed place, and the two would pull at the same buttons.
- **Quitting** has one gate for all systems (`quitting.rs`). A Mac also asks through `applicationShouldTerminate:` (`mac_quit.rs`), which Tauri doesn't have: Quit in the Dock gets a no and then our own way out, the end of the session gets an answer within 25 seconds. On Linux the window asks at the moment it closes whether something shows its icon (`linux_tray.rs`); without that it quits instead of hiding.
- **A page that crashes** goes the same way on all systems (`crash.rs`). WebView2 says it by `ProcessFailed`, WebKitGTK by `web-process-terminated`, and a Mac through Tauri's `on_web_content_process_terminate`. Without that last one Tauri loads the page again at once and without end.
- Each terminal starts in the task’s working folder when the user requests it. It runs with the user’s permissions. Savrion keeps the terminal output separate from the chat. The terminal does not provide an isolated environment. On macOS and Linux, `pty_unix.rs` opens a pseudo-terminal. It checks system copies of bash, zsh or sh under /bin and /usr/bin. The task’s PATH cannot select the shell.
  - `term.open { task, cols, rows, runs }` replies `Term { term: TermInfo }`. More than one per task is fine. All terminals are
    in `World::terms` and come as `Change::Term`, so a new window finds them again: show them, and attach when one is on
    the screen. On Windows the shell is PowerShell 7, else Windows PowerShell, else cmd. With `runs`, for a command of the
    project that the window types first, it's cmd, where checks run too.
  - `term.attach { term }` replies `TermText { at, data }`: the last output, up to about 1 MB. **Clear the view and write it.** Your place is
    then `at` plus the length of `data`, counted in bytes of UTF-8 (`new TextEncoder().encode(data).length`). Then
    `Change::TermOutput { term, at, data }` comes to this window. If its `at` is your place, write it. If `at` is later,
    the part in between is gone because the window was far behind: clear, write it and go on from there.
  - `term.ack { term, at }` says how far you have drawn: send it after writing each piece (the callback of `write` in
    xterm.js). This keeps heavy output from filling the memory: at most 256 KB is on its way to a window, and the
    program in the terminal waits for a window that draws. After 2 seconds without an ack it goes on without that
    window, which gets the rest with its next ack. `term.ack` may go out without waiting for its reply.
  - `term.input { term, data }`: exactly what the terminal view gives (`onData`), `\r` for Enter, `\x03` for Ctrl+C. The
    reply comes when the shell has it. Several in a row keep their order. An error after the shell ended.
  - `term.resize { term, cols, rows }` when the view has another size. All windows share one size: the last one counts,
    and `Change::Term` says it.
  - The shell ends (`exit`, or it crashed): `Change::Term` with `alive: false` and `code`, also when the last output is
    still coming. All that it started ends too. Its text stays until `term.close`.
  - `term.close { term }` ends the shell and everything it started, and then `Change::TermGone { id }`. Deleting the task or
    taking out its project does the same, and so does the end of the engine. Closing the window doesn't: while a shell
    lives, the engine stays. `engine.stop` refuses while a program runs in a terminal, not for a shell that only waits.
  - Recognised project environment values appear as `[hidden: NAME]` where possible. Terminal output may still contain secrets.
  - A command in a terminal can change files, and nobody counts those by itself. Ask `task.files` again when the user goes
    from the terminal to Changes or Review: the engine then looks again.
  - A chat in the agent's own terminal: `task.terminal { task, cols, rows }` replies `Term` with `agent: true`, and `term.close` goes
    back. Only Claude Code and Codex: their documents say how to open a chat by its number, and Savrion can read the file they
    keep of it. Savrion's agent of that chat is gone first, and while the terminal is open messages wait and everything that touches
    the chat or its files is refused, because two programs in one chat lose messages. The program gets the permission mode of the chat
    (`crates/agents/src/in_terminal.rs`) and asks by itself. What was said there is read from the agent's file: each turn once it's over
    and the terminal is still, and the rest at the end (`old::later`). Nothing about it is saved. `TermInfo::same`: whether it's still this
    chat that is open there. Claude Code 2.1.139 and later say it with a `SessionStart` hook that starts the engine as
    `--chat-in-terminal <file>`, at the start and after `/clear`, `/resume` and `/branch`. No word of it, or Codex: null, and then the line in
    the window promises less. What was said in another chat gets a note at the end. On Windows and elsewhere a program that is still there
    3 seconds after its terminal closed ends by force, and our agent only begins after that. Claude Code also gets rules against changing
    Savrion's own settings and chats. Code: `crates/engine/src/task/in_terminal.rs`, `ui/src/interm-open.ts` (in the first script, so
    small), `interm-go.ts` and `interm.tsx`. Tests: `crates/engine/tests/whole/in_terminal.rs` with `pretend-terminal` as the program
    (`SAVRION_FAKE_TERMINAL`, only with `--fake`), and `ui/test/interm.mjs`.
  - Code: `crates/engine/src/terms.rs`, `tree.rs` and `dir.rs` (the Files tab), `crates/agents/src/pty.rs`. Tests:
    `crates/engine/tests/whole/tabs.rs`. `SAVRION_SHELL` (`cmd`, `powershell-plain`) picks the shell in tests.
    Every whole-engine test starts with `Place::new()`: Windows then ends all engines together with the test program, also
    when that is killed. `SAVRION_TEST_ENGINE` is another engine to test with, such as a copy while others build.
- Title bar. `Link.window.onFullScreen(f)` says whether the window is really full screen, at once and after each change,
  and gives back what ends the listening. The clock uses it in place of comparing sizes.
- With `--fake` the test agent has the models `fake` and `fake-effort` (Low to Max), and `SAVRION_FAKE_LIMITS` steers
  its pretend plan (see above).

### What keeps working when something breaks

- `apps/desktop/src/crash.rs`: the page is loaded again when its process stops, after 0, 1 and 4 seconds. After that `ui/public/stopped.html`, a page without scripts, with links to try again, quit or close. All of WebView2 gone: another `savrion.exe` takes the place (`SAVRION_AGAIN` counts). `came_back` says it once to the page.
- `ui/src/safe.tsx` `Safe`: around every screen, the sidebar, the title bar, Settings and each small part apart. A mistake in one leaves the rest. Put a new part in `Extras` or in a `Safe` of its own in `main.tsx`.
- `ui/src/latin.ts`: on a keyboard without Latin letters `e.key` is the Latin letter of that key, with Ctrl or Alt. Read `e.key` as always, never `e.code`.
- `ui/src/undo.ts`: earlier versions of a message box, for after a look at another chat.
- `apps/desktop/src/editors.rs`: which editors are here. The page only knows their ids, and keeps the choice as `editor`.
- `crates/agents/src/signin.rs`, `agent.signin`, `agent.signin.code`, `agent.signin.stop` and the change `agent_signin`: the agent's own sign-in, without a window. Only the address of the page goes to the window; the rest of what it says is thrown away, and a code is passed on and never kept. `ui/src/signin.tsx` has the button `SignB`, the line `SignHow` and the link and code `SignMore`. Take them from `signs.tsx` in the first script.
- `system::own_menu`: the right click of a text box comes from WebView2, which knows whether the word is wrong. `spelling.rs` asks Windows for better ones, in the languages of Windows.
- The message box loads separately from the scrollable history in `chat-history.tsx`. An open chat loads its history as soon as the task is ready. A new task waits until the composer or import choice has drawn before preloading it. `ui/test/startup-chat.mjs` checks the first send and reopening a task. `ui/test/startup-stall.mjs` holds the history file back and checks that typing survives both transitions.
- The chat itself (`chat.tsx`), `panel.tsx` and `md.tsx` are not in the first script. `chat-parts.ts` is, and says where they are: the first script takes a chat's pieces from there, because a plain import of one of those three from a file of the first screen brings all of it back. They are read right after the first drawing (`warmChat` in `main.tsx`). `kit/more.tsx`, `rows-read.ts`, `pictures.tsx` and `answers.ts` came out of `kit/kit.tsx`, `rows.ts`, `files.tsx` and `nav.tsx`, which still give them on under the old path.
- `?backup` in the demo plays the start of an upgrade that first copies the chats (`demo-backup.ts`, `window.fromBackup`). Test: `node test/backup-screen.mjs`.
- Files of their own, so that the first script stays small: `halt.tsx`, `notready.tsx`, `modelmenu.tsx`, `mdmore.tsx`. Also `ask-more.tsx` (plans, who asks, undoing files) and `goopen-chat.tsx`, `question.tsx` (the card of a question, with `wants.tsx`), `plan.tsx`, `merge.tsx`, `panelview.tsx`, `diffbox.tsx`, `hl.tsx` (colours of code), `quotecards.tsx` (what you ask about, above the box and in your message; `quotes.ts` reads them), `queue.tsx` (the messages that wait in a chat), `kit/menu.tsx` (every menu; the first can open a moment later), `toasts.tsx` (the small words at the bottom and a merge that counts down; their place stays in `frame.tsx`), `kit/empty.tsx` (empty states) and `themeset.ts`. They are read right after the first drawing; a chat that opens before that waits for them (`pieces` in `main.tsx`). Import them with `part` or `piece` (`part.ts`), or they are back in the first script.

### Text of an agent

`ui/src/md.tsx` draws it, `reader.ts` reads it with marked. `mathin.ts` finds formulas, `math.tsx` draws them with temml as MathML and is only loaded for the first one. `path.ts` says what is a file of the project, for an answer and for the terminal. `table.ts` copies a table. `rich.ts` puts a copied answer on the clipboard as formatted text too: made from the parsed answer with all words escaped, and the plain text stays the Markdown. While an answer arrives, `readOn` leaves out a last line of only `-` or `=`, which would make the line above it a heading. Tests: `test/words.mjs`, `test/safe.mjs` and `test/copy.mjs`. In the last paragraph it also leaves out a sign such as `**` that is the very last thing, and draws code that is still open as code.

**Web addresses.** `--lnk` in `tokens.css` is the blue of every web address (`a[href]` in `style.css`), and nothing else gets it. It doesn't follow the colour someone chose. Text that isn't Markdown goes through `Linked` in `linked.tsx`: your own message, also one that waits, what a command said, errors, a question on the side and the steps of a plan. It uses the same `Link` as an answer, so an unknown site asks first and a page of this computer opens in the browser tab. Every other sign stays as it was. Not inside a button, because a link can't stand there. Tests: `test/links.mjs` and `test/links-click.mjs`.

### Charts and small visuals in an answer

`drawnkind.ts` says which fenced blocks are drawn (` ```chart `, ` ```visual `, ` ```visual 420 ` for its height in pixels, and ` ```svg ` without a file name) and how high they will be, from their first words. `md.tsx` keeps that place while the block is being written, and reads `drawn.tsx` with the first one. What can't be drawn is shown as code with one sentence that says why.

- A chart is JSON, in one form: `{ "type": "line" | "bar" | "area" | "share", "title", "unit", "labels": [...], "series": [{ "name", "values": [...] }] }`. `title` and `unit` can stay out, one series can give `values` next to `labels`, and `null` is a value that isn't there. `chartdata.ts` reads it and makes the axis, the table, the words for a screen reader and what Copy gives; `chart.tsx` draws it. More than 8 series become a table, more than 8 parts of a whole become 7 and Other. A table shows at most 20 series, 500 rows and 4,000 numbers (`fits`) and says what it leaves out; Copy has everything.
- A visual is HTML or SVG in a frame that may do nothing (`FRAME` in `visual.ts`: an empty `sandbox`). **Never add `allow-scripts`:** on Windows the start script of the window is given to every frame that can run scripts, and that script holds the key to the engine. Nor `allow-same-origin`. Behind it stand a policy that fetches nothing (`RULES`) and a list of elements and attributes that may go in; links, forms, scripts and addresses aren't on it. A visual with a script in it is shown as code. Without scripts a page can't say how high it is, so an agent says it, or it is 320 pixels and scrolls.
- A visual that picks its own colours stands on white in every theme. One that uses `currentColor` or `var(--text)`, `--muted`, `--line`, `--surface`, `--accent` goes with the theme.
- Agents hear of it in `DRAWS` (`crates/agents/src/lib.rs`): Claude Code and Codex always, the others in Full access, where they already get a note. Claude Code on another computer hears it too; Codex there and in the cloud doesn't.
- Tests: `test/chartdata.mjs` (no browser), `test/visuals.mjs`, and `test/visual-safe.mjs`, which plays every attack without protection first and then against each layer. In the demo: `?visuals`.

### Automations

Types in `crates/protocol/src/auto.rs`, the engine in `crates/engine/src/auto/`: `when.rs` (only calculates times), `clock.rs`
(the computer's clock, or a pretend one from the file in `SAVRION_FAKE_CLOCK`: `2026-12-14T06:59:00Z 60`), `watch.rs` (changed
files), `words.rs`, `mod.rs` (the calls) and `tick.rs` (the one loop that starts, follows and ends runs).

- `World::autos`, and changes `auto` and `auto_gone`. Calls: `auto.set { id, plan, on }` (`id` null: a new one),
  `auto.on`, `auto.run`, `auto.stop`, `auto.copy` (off until you switch it on), `auto.delete`, `auto.bring_back` (30 days),
  `auto.runs { id, before, limit }`, `auto.week { project, starts }` (the next time, and what last week would have started it),
  `auto.look { project, command }` (tries the command that looks first) and `auto.look.stop`.
- A new automation starts with what the project has for new tasks, else the user's last choice, else Full access. There is no question of
  its own about that: the one warning is at the first start.
- A choice in Full access answers itself (`task/away.rs`), so the run stays `working` and calls nobody. It's `waiting` when the user keeps
  the question open, or switched that off. `AutoRun::left` is what the agent named under "Left for you", plus what couldn't be deleted
  safely. `AutoRun::decided` counts the choices it made itself.
- Everything is on the disk before it happens: `auto/list.json`, and the runs in `auto/runs/<id>.jsonl`. When that can't be
  written, nothing starts. A run that a restart cut off goes on by itself, in the same task.
- One run at a time. A time that comes meanwhile is counted (`AutoRun::skipped`), a finished task waits its turn, and changed files
  are kept together. Automations never start each other: their own tasks, their merges and what changes while one works in
  the project's own folder don't count.
- What comes from outside (the output of the command, the end of another task) goes to the agent through `agents::fenced`.
- **A new thing that starts one**: a kind in `Starts` and in `AutoWhy`, a call to `happened` in `tick.rs` when it came in (or a `Cause`
  in the queue), a line in `starts()` in `ui/src/autowords.ts`, and a choice in `When` in `ui/src/autoedit.tsx`.
- **GitHub as the start** (`Starts::GitHub`: a new issue, a new pull request, a comment or review on the user's own pull request, a
  failed check on a branch). `auto/asks.rs` is the one loop that asks, through `crates/github/src/news.rs` and the user's own `gh`. Per
  project with such an automation that is on: every 2 minutes, 10 on the battery, doubling after errors up to 30 minutes, and never
  before the moment that GitHub's limit names. One question with an ETag for a whole repository; a check needs two or three. Without such an
  automation it asks nothing. `Mark` says up to where an automation knows its repository. It's saved in one go with the queue, so an event
  starts one run at most, also after a crash. The first answer only sets the mark. Run now tries the last real event of the week.
- Who may start it: people with write rights, looked up at GitHub for each person at each event, or everybody (`anyone`). Accounts of programs (bots) never.
  What was made in the user's own name while a step of an automation's task could reach GitHub doesn't count (`speaks::reached`), and ten runs after
  each other that came from such things switch it off. Such a run always works in its own copy.
- What an agent wants to say on GitHub stands at the end of its last message under "Comment for GitHub", and becomes
  `AutoRun::comments` (`auto/posts.rs`): a draft, until `auto.post` or `auto.post.drop`. With `AutoPlan::posts` Savrion posts it
  itself. Without this permission the engine rejects recognised posting actions (`speaks::writes`, `task/allowed.rs`). This check cannot isolate a running program.
  The engine records `Posting` before sending. After a crash it marks an uncertain result as `Unsure` and waits for review.
- **Staying awake** (`crates/engine/src/awake.rs`, `awake.read` and `awake.set`, kept in `awake.json`, off by default): a power request of
  the engine's process while a task starts or works, or an automation starts within 10 minutes. Not while a task waits for an answer, and not to ask GitHub.
  A Mac has a power assertion (`pmset -g assertions`), Linux a `systemd-inhibit` that ends with a pipe of the engine (`systemd-inhibit --list`).
  Tests give the power with a file in `SAVRION_FAKE_POWER` (`power` or `battery`).
- Window: `autos.tsx` (list, latest runs), `autoedit.tsx` (new, and one automation), `autogithub.tsx` (the start by GitHub, and the comments), `autowords.ts` (words, and reading "every Friday
  at four"), `stayawake.tsx`. Tests: `crates/engine/tests/whole/autos.rs`, `autohub.rs` and `awake.rs`, `ui/test/autowords.mjs`, `ui/test/autos.mjs`; `?full&autos` has examples, `&hub` adds one that starts by GitHub.

### GitHub: pull requests, issues and CI

`crates/github` talks to GitHub and decides nothing. `trait Way { ask }` is the one door; `Gh` goes through the user's own `gh`
program (`gh api`), so no token ever passes through Savrion. A second way, such as an own sign-in, is a second `Way`. Files:
`gh.rs` (finding and starting it, the sign-in with a code), `read.rs`, `post.rs`, `log.rs` (the one useful line of a log),
`checks.rs` (if CI really passed), `risk.rs` (which files matter), `points.rs` (the list in an issue). Everything read is cached with its ETag, and a limit of GitHub
is remembered until it's over.

- Types in `crates/protocol/src/github.rs`. `github.read { project, what, age, pages }`: `kept` never goes to the internet, `looked`
  asks what changed, `again` reads all of it. A problem comes inside `GitHub`, next to the last known lists. `Change::GitHub`
  follows each time something changes. One pull request, issue, check: `github.pull`, `github.issue`, `github.why`, `github.log`.
- The interface sends `github.post`, `github.merge`, `task.pull` and `task.push` with the destination and the content the user reviewed. The engine rejects a changed target (`GithubMoved`). Automations with `AutoPlan::posts` can also publish comments. Review credentials and permissions before enabling automation.
- In the engine: `crates/engine/src/pulls/` (`mod.rs` reads and keeps `data/github/<project>.json`, `wait.rs` the 10 seconds with
  Undo and "when CI passes", always for one commit, `quote.rs` what an agent gets, `draft.rs` the first text) and `task/pull.rs`
  (commit, push, pull request). `crates/git/src/push.rs` pushes without force: commits that we don't have come back as `Theirs`.
- **No merge starts without a window.** The last window that goes ends a countdown. What waits for CI stays kept, also over a
  restart, and is looked at again when there is a window. It doesn't keep the engine on.
- **An answer that got lost isn't a failure.** After a broken push `send_off` looks at the branch itself. When that can't be reached
  either, the user reads that it isn't sure, and `arrived` settles it at the next press, also when someone pushed after it. The same
  for a pull request (`open_of`). So nothing is there twice.
- **A repository with a new name on GitHub**: `Place::repo` has the name of now and `Place::from` the one in the user's remote, which
  Git goes on with. Reading follows GitHub, a post at the old name is refused with the new name in it (`same_name` in `post.rs`).
- `reach` and `clone_into` use `Address` in `address.rs` to keep recognised credentials out of command lines and stored remote addresses. Provide a clean URL and use Git's sign-in tools. A silent transfer times out after three minutes by default. Tests can set `SAVRION_SILENT` in milliseconds.
- The page of a pull request reads itself again. Approve, Ask for changes and Merge first want a look at commits that came in by that
  (`looked` in `pull.tsx`); the engine then holds them to that one commit.
- **"When CI passes" only merges when it's sure** (`checks.rs`, `wait::look`): all checks read in all their parts, what they belong
  to is done (a job that waits for another one isn't a check yet), each check that the branch demands is there, GitHub itself says
  SUCCESS and that it can merge, and the same at two looks after each other. Otherwise it waits, and `PullMerge::says` says why.
  Both kinds of merge are for one commit into one branch. Another one ends it.
- **Text from GitHub is from strangers.** For an agent it's a file in `files/<id>/` with a marker next to it, and `Worker::give` adds it
  through `agents::fenced`, apart from the user's words. On the screen it goes through `readable` in `ui/src/github.ts` and then
  `Markdown`, which makes no HTML and loads no pictures.
- `SAVRION_GH` gives another program, and only counts together with `--fake`. `--fake` without it has no `gh` at all. The pretend one
  is `crates/github/examples/pretend-gh.rs` (the engine's tests build it as `engine-gh`); it writes down each
  call. `cargo test --test talks` alone doesn't build it again, and then the tests say so: `cargo build -p github --example pretend-gh`, or
  `-p engine --example engine-gh`.
- Window: `github.ts` (data, words, what a pull request waits for), `ghkit.tsx` (small parts, the three views, what stands in the
  way), `pulls.tsx`, `issues.tsx`, `pull.tsx` (one pull request), `topull.tsx` (from a task to a pull request), `ghstart.tsx` (a task from
  GitHub, with all that the agent gets), `ghconnect.tsx`, `numbers.tsx` (`#` in the message box), `github.css`, `demo-github.ts` (its flags stand at the top). Tests:
  `crates/github/tests/talks.rs`, `crates/git/tests/pushing.rs`, `crates/git/tests/reach.rs` (silence, lost answers, keys in an address), `crates/engine/tests/whole/pulls.rs`, `ui/test/github.mjs`, `ui/test/pulls.mjs`.

**Starting with Windows** (`apps/desktop/src/startup.rs`, `ui/src/startup.tsx`, the switch in Settings, General). Off until the user
chooses it: the first automation that starts by itself asks once. One value, `Savrion`, in the Run key of the user, with `--tray`:
Savrion then starts without a window. When the user switched it off in Windows, the switch shows off. **The uninstaller runs
`savrion.exe --uninstall` before it removes the files**: that takes the value out. With `SAVRION_DATA` or `SAVRION_POS` it's kept in
`startup.txt` in that folder instead, so a test never touches the real setting. `Link.startup()` and `Link.setStartup(on)`.

### Work that doesn't fit anymore
A task with a copy can clash with the newest code of the project, with its pull request's branch on GitHub, or with another task. `crates/git/src/solve.rs`, `marks.rs` (conflict marks) and `bring.rs` (the user's own folder), `crates/engine/src/task/solve.rs` and `clashes.rs`, `ui/src/clash.tsx`.
- `Task::solve` says it all: `found` (nothing done), `fitting` (both come into the copy), `working`, `left` (the agent says it's done, a file isn't), `solved`. `task.solve { task, text }` begins or goes on, `task.solve.back` puts the copy back as it was. Both only after a click, except for the answer about two tasks below.
- **Everything happens in the copy.** Never in the user's folder and never on their branch. Before anything comes in, the copy is kept (`tasks/<task>.solve`). A crash while both come in puts it back at the next start; a crash later leaves the copy as it was, and Continue tells the agent where it was.
- The agent gets the files with marks, every version whole in `.git/savrion/{project,task,before}`, and the commits of the other side with their message, as the words of others. A file that isn't text, a list of a package manager, a deleted or renamed file and a submodule each have their own line.
- **Savrion decides if it's solved, not the agent** (`Git::judge`): marks left, a file with `~` and a number behind its name, or one that isn't decided makes it `left`. `merge`, `task.pull` and `task.push` look once more themselves, so marks never get into a commit, also when the user puts them back.
- Then the user's own checks of the project run. Nothing merges or pushes by itself. When the project changed again meanwhile at the same place it's `found` again, with what was solved still in the copy.
- A pull request: the result is pushed as a commit with two parents, so that GitHub sees that it fits. `github.task { solve: true }` starts a task with it.
- **Two tasks** (`clashes.rs`): after each turn and every 30 seconds it looks if two tasks change the same lines, and puts one question in `World::clashes`. `clash.answer { id, first, text }`: after the user merged the first, the other is put on top of it by itself, in its copy. It never merges.
- `project.pull`: what is new on GitHub comes into the branch that is open in the user's folder, all of it or nothing.
- The pretend agent solves by keeping both. `leave the marks` and `slowly` in the words of the user change that (`fake_solve.rs`). Screens: `?full&clash`, `&solved`, `&left`, `&onpull`, `&manyfiles`, `?full&pair`, `?full&newclash` (`demo-clash.ts`), and `node test/clash.mjs`.

### Where a task works

Moving work out of a project copy checks destination conflicts before writing. If a file cannot move, keep the original copy. A chat with no project can still leave files in its original folder.

In `crates/protocol/src/folder.rs`. A task has `Task::works`:

- `folder`: in the project's own folder, the usual way. What the agent does is there at once. There is nothing to merge and
  nothing to check, so it ends as `state: "done"` (changed files) or `"answered"` (none), never as `"ready"`. `task.merge` refuses.
- `copy`: in its own copy, with Review and Merge as before. Automations always start so, unless `AutoPlan::works` says `folder`.
- `alone`: a chat without a project. `Task::project` is `""`, so `projects.get(task.project)` finds nothing: expect that
  everywhere a task's project is shown.

`Task::folder` is the whole path where a `folder` or `alone` task works, for "Show in Explorer". It's null for a copy, and for
a chat without a project as long as it made no file.

Calls and what the screen shows:

- `task.start { ..., works }`: null means what the project had last (`Project::works`, null there means `folder`). When it's
  given, the project remembers it. With `project: ""` it starts a chat without a project at once; the rest of the fields is the same.
- `task.place { task, project, works, bring }` (reply `Task`): goes on somewhere else in the same chat. Give a chat a folder:
  `project.add { folder }` first when it isn't a project yet, then `task.place` with that id. Take it away: `project: ""`,
  `works: "alone"`. Between folder and copy: the same project, the other `works`. `bring`: its files or changes come along. Nothing
  that is already there is overwritten. The chat gets `task.placed { from, to, project, folder, brought, stayed }`: one quiet line, and
  `stayed` (`path`, `why`) opens under it. It refuses while the agent works, a question is open or a merge waits.
- `task.undo { task, from, files, look }` (reply `Undo { undo }`): takes out what *this task* changed. `from` null: everything.
  `from` a `snapshot`'s `commit`: back to before that message. `files`: only these, as `FileChange::path` names them. First ask with
  `look: true` (changes nothing) and show the result, then the same with `look: false`. `undo.back`: are as they were. `undo.part`: only the
  task's part is out, later work of the user or another task in the same file stays. `undo.left` (`path`, `why`): not touched, and why.
  `undo.maybe`: files of those two that changed while a command ran that didn't name them, so it can also be what the user saved then.
  The chat gets `files.undone { undo, commit }`, and `task.undo { from: commit }` takes the Undo back. It works for a copy as well.
- **Undo in a copy** (`task/undone.rs`, `git/src/swap.rs`): the button under an older answer, "Put the files back". The plan and `commit`,
  a snapshot of its own (`Git::mark`), are saved in `Extra::going` before the first file changes, as for going back in a chat. So after a
  crash the next start finishes it, also a file that was cut off, and writes the line once. Right after the line comes a `snapshot` of how the
  files are then. Taking it back goes from that snapshot to `commit`, and only for files that are still as in the snapshot. What changed
  since, also in a file that Git leaves out, stays and is in `undo.left`. An error halfway puts everything back to how it was. `task.restore`
  still works for older windows, and the window doesn't use it anymore.
- Changes panel: `task.files` and `task.diff` as before, and they show only what this task changed, not what was already there and not
  what the user or another task did. `FileChange::maybe`: it changed while a command ran that didn't name it, or while another task
  worked there, so it can also be theirs. Say so in a few words; don't hide it. A `path` can be a whole path (a file outside the folder that
  the agent edited), or end with a `/`: over 100 changed files in a folder that `.gitignore` leaves out, as one line without a diff.
- `Task::keeping { done, of }`: a command that can write waits until every file has a copy, for longer than a second. One quiet line. Both
  0: the count isn't known yet. The event `step.unkept { step, files, count, why, ran }` comes just before a step when files have no copy
  (each is told once in a task), or with `why` when no copy could be made at all. `ran: false`: the agent got that as the answer.
- `Task::no_undo` (`path`, `why`): files it changed that Undo can't put back: larger than 100 MB, only online in OneDrive, locked by
  another program, or not kept yet. Show it with the changes, before someone counts on Undo. Small files that `.gitignore` leaves out,
  and `.env`, do come back; they never go into a commit or a pull request.
- `task.lost { task, paths }` (reply `lost`: `files`, `count`, `bytes`): the same *before* something happens. Which of these files,
  folders or patterns (`*.mov`) nobody could bring back if they went away now. Without `paths`: of the whole folder.
- `Task::keeping` is the line above the box while a command waits for copies (`chat.tsx`, Busy), and `step.unkept` a line above the work (`rows.ts`). `Undo::maybe` makes the Undo window ask which of those files were yours (`folder.tsx`, Left); for one file from the list of changes the words under its name are enough. A path with a / at the end is a folder: no diff and no Undo of its own
- `Task::beside`: tasks that were already working in this folder when this one began. Only for one quiet line that offers an own copy
  (`task.place` with `works: "copy"`); nothing is blocked.
- **Kept files.** When Savrion recognises a deletion that Undo would otherwise miss, it tries to move the files to a holding folder on the same drive. These files stay available in Put Back after the project or task is removed. See [Undo limits](GAPS.md#working-in-your-own-folder-and-chats-without-one).
  For Settings:
  - `held.read {}` (reply `held { held }`): what is there now, the newest first. `title` of the task, `path` where it was, `at`, `bytes`
    (at least that much, for a very large folder), `folder`.
  - `held.back { id, name? }`: puts it back, or with another `name` in the same folder. Never over something that is there now: then
    nothing moves and the problem is `taken`. A folder goes into the one that is there now when no name in it is taken.
  - `held.delete { id }`: for good. Ask first, with the name and the size.
  - `Storage::held` in `storage.read`: all of it together, for "Storage and memory", and for one quiet line when `Storage::free` is under 5% of
    `Storage::size`. The list is `ui/src/set-held.tsx`, its demo `demo-held.ts` (`?helds` 500, `?taken`, `?gone`, `?stuck`).
  - The uninstaller asks `savrion-engine --held` for how much there is (`crates/engine/src/leave.rs`) and leaves the folder `aside`, with its
    list, so a new install shows it again. The second box, or `/DELETEHELD` with `/DELETECHATS`, calls `--held-delete`, also for other drives.
- `task.pull` and `task.push` work for a task in the folder as well: only its own lines, on a branch of its own. The branch that is open,
  the staged files and the other changes of the user stay as they are. `PullDraft::never` says what can't go along.
- `Task::also` (`path`, `task`): files that another task in the same folder changed too. Both tasks have it. A quiet line with the other
  task's title. Nothing is locked and nobody has to wait.
- `task.commit.draft { task }` (reply `CommitDraft { draft }`) and `task.commit { task, seen: draft.state, message, leave }` (reply
  `Task`): optional, one commit of exactly this task's changes on the branch that is open. `draft.left` never goes along (keys, or a part
  that can't be told from someone else's). Savrion prepares a commit from one recorded HEAD and updates a copy of the active index. It checks the original under Git’s lock before replacing it. Conflicted entries outside the commit stay intact. If the branch moves or staging changes, review the result before retrying. The chat gets `commit.done` on success.
- `task.save { task, path, to, over }`: puts a file of the task somewhere else, for Save as. Savrion checks the open source file and stages a complete, synced copy in the chosen folder. Without `over` it refuses to replace an existing file.

How it's built:

- `crates/git/src/desk/` knows who changed what in a folder of the user (a *desk*, with a key: the project, or the task for a chat
  without one). Everything of it is in `desks/<key>/` of Savrion's data: `log` (one line per look and Undo), `steps` (when an agent's
  step began and ended), the table of the last look (time, size and the number that the disk gives each file, so files that swap names show even when they
  look the same; `names.rs` reads that with the names, without opening a file), and `store.git` with the bytes. Nothing is ever written in the user's `.git`,
  except by `task.commit`. The first look takes what it can from the user's Git index, so it doesn't read every file.
- **What is kept** (`worth.rs`): the disk is the user's. Of files that nobody touched, at most 300 MB for a folder and never more than a
  twentieth of the free space, the smallest first, and only for a second per look; the rest has `Why::Later`, and
  `desk_ready` (`ready.rs`) makes those in rounds until there are none. A file that a step names is kept just before it, up to 100 MB. Each version is there once. `Git::desks_tidy` (once a day) throws out what nothing refers to
  and packs what looks alike.
- **Things that are about to be deleted** (`aside.rs`): `Ground::rescue` moves away only what `desk_lost` names, with one rename. It's in
  `aside/<task>/`, or in `.savrion-aside` next to the folder when that is on another drive; `aside/list/` has a file for each, apart from the
  task. It also works for a task in a copy, for what lies outside that copy.
- **Undo of a new name** (`homes.rs`) is one step: the old name comes back and the new one goes, or neither, also when the file had new text as well or came over another one. When something else has the old
  name by now, the file keeps its new name and stands under what stayed, with the reason.
- **A pull request from the folder** (`send.rs`): the change of the task is put into the newest `into` branch, file by file, in our own Git
  folder of the project (`blend.rs`, which the commit uses too). `tasks/<task>.sent` has how the task had each file at the last push.
- **Before a step** (`crates/engine/src/task/keeping.rs`): a command that can write waits for `desk_ready`, without a limit in time. It
  already goes on next to the agent from the first message, so mostly nothing is left to wait for. What only reads never waits
  (`commands/plain.rs`; anything it doesn't know can write). Without a copy of a file the agent hears which and why, once, and in Full
  access nobody is asked. Stop, or the end of the turn, ends the wait, and what waited never runs.
- **Who did it**: an edit names its files (`desk_before` first keeps what the user had in them). What changes while a command runs is of
  that task, by the time of the file, with `maybe` unless the command names it. Nothing ran: the user did it. Files outside the folder that
  an edit names are in the same table under their whole path.
- **When a time can't be trusted**: what an edit did is known by how the step left the file (`names::stamp`), without a clock. For a
  command only times say it. `clock.rs` knows if the disk has a clock of its own (a network drive, the folders of Linux inside Windows) and
  learns from each edit if that is the same as ours; the word stays in `clock` in the folder of the desk. When our own clock goes back,
  `steps` gets a line that says so, and which steps ran since a look follows from the order of the lines. In all those cases a change that
  can be of a command is `maybe`, so an Undo of everything leaves it and says so. An older Savrion skips the new lines and that file.
- `undo.rs` there is the only file that writes in the folder, and only where the bytes are still what the task left, or where a merge of
  three versions fits. The log records the plan before any write so the engine can attempt recovery after a crash.
- In the engine `Ground` (`ground.rs`) is either the copy or the desk. New code asks `self.ground()` and never `e.git.files` itself.
  `task/direct.rs` has the steps, Undo, commit and Save as, `task/shift.rs` is `task.place`, `loose.rs` the folders of chats
  (`Documents\Savrion\<title>`, hidden until there is a file in it; under `SAVRION_DATA` in tests).
- `task.place` first puts everything in the new place, then saves the task there, and only then takes it from the old one. After a crash
  something can be in both places, never in none.
- A chat goes on in another folder with its whole memory: Codex takes the new folder with `thread/resume`, and Claude finds a chat from
  another folder by the path of its own file (`chat_elsewhere` in `claude.rs`). If an agent lost it, `chat_lost` tells it the chat again:
  a long one as its start and its newest part, with all of it in a file that the agent may read (`lost.rs`).
- Agents use the user's Git settings in the project folder when its programs are allowed. Copies and restricted folders use the strict Git guard. Savrion’s Git commands have separate hook and filter protections.

New words to handle in lists: `TaskState` `done`; `Body` `task.placed`, `files.undone`, `commit.done`; `Reply` `undo`, `commit_draft`,
`lost`, `held`.

### Work that runs somewhere else

A task can run on another computer of the user over SSH, in a Linux of WSL 2, or in the cloud of its agent: `Task::spot` (`crates/protocol/src/spot.rs`), with `works: "alone"` and no project. `task.start_at` is a call of its own, so an engine that doesn't know it can't start the task here instead.

- **Getting there** (`crates/computer/src/reach.rs`). The `ssh` of this computer does it, with the user's own settings and keys. Savrion reads neither. `BatchMode` and `StrictHostKeyChecking=yes` always win: a computer that ssh doesn't know, or one with another key, is refused, and nothing asks for a password. Only plain names go to `ssh`, after `--`. The shell of the sign-in there reads one fixed line (`OPEN`), and everything else goes in through the pipe as one line in which each word is quoted, for a plain `sh`. What that shell prints before our own `SAVRION go` is skipped. WSL is the same without ssh.
- **The agents** (`crates/agents/src/there.rs`). Claude Code talks as it does here (`claude_there.rs`), so its questions and Stop work. Codex uses `codex exec --json` (`codex_exec.rs`), one process for each message. That can't ask before a step, so Ask me is refused for it. It keeps its access until the turn ends, so less access stops the turn and goes on with less (`goes_too_far`). Its other drivers ask through a door on this computer, which nothing there can reach. Skills, tool servers and accounts of here don't go along.
- **Files there never mean files here.** A step has no `file`, a path is judged by its name (`there::place`), and nothing is rescued, kept or undone. What needs the files (Undo, Commit, merge, checks, a terminal, moving, going back, a question on the side, a review by an agent) is refused in words: `spot::refuses` in `crates/engine/src/spot.rs`. A new call that touches files belongs in that list.
- **The cloud** is `codex exec --cloud`, from Codex 0.175. It works from the repository on GitHub that the folder here comes from. Stop only ends our watching. Claude Code has a cloud too, but no program can start work there or follow it, so it isn't offered.
- **The list** is `computers.json`: `computers.read`, `computer.add`, `.change`, `.remove`, `.check` and `.folders`. Only `computer.check`, `computer.folders` and a task connect.
- **The window**: `spots.ts` (what is chosen, small), `spot-menu.tsx` (the menus and folders there), `set-computers.tsx` (the page in Settings, Agents and models, Other computers), `demo-spots.ts`.

Tests: `cargo build -p agents --example pretend-ssh`, then `crates/agents/tests/there.rs`. That made-up `ssh` has a made-up computer behind it. A test never gives the name of a real agent to a real `sh`: the PATH of the computer that runs the tests counts too, and then the real one starts.

### Where a task stands: the branch in the folder, and how far a copy is behind
For the title and the panel of a chat. `crates/git/src/stand.rs` (only reads, never waits for a hold), `crates/engine/src/stands.rs`.
- `Task::head: Head | null`, only for `works: "folder"`: what is open in the user's folder. `Head { branch, commit }`: `branch` is
  the name, or null when no branch is open (detached HEAD), and then `commit` is the short id. A new repository without commits
  has a branch and no commit. null: not known yet, or no Git of its own (also a project inside a larger repository).
- `Task::behind: number | null`, only for `works: "copy"`: how many commits `Project::base` (or `Task::from`) has that the copy doesn't. `0` is up to
  date. null: not known yet, merged, in the archive, a folder without Git, or a copy that didn't begin on that branch (a pull
  request). Counted from the newest commit of the project whose files are those the copy began with, or was brought up to by a
  solve or after a merge (the `clean` tree of `Extra.start`), within the last 5,000 commits.
- Only for tasks that did something since the engine started (they have a worker) and tasks a window named in
  `git.look { task }`: with 5,000 old tasks a switch of branch would otherwise be 5,000 changes. A task without a worker
  doesn't get one for this; its task in the hub changes (`Engine::stands`).
- Looked at in the round of `clashes.rs`: after each turn, when a window connects, on `git.look { task }` (reply `Done` at
  once, the answer comes later as a `task` change; send it with the open task when a chat opens or the window comes to the
  front), and otherwise every 30 seconds, only while a window is open. Per project one `symbolic-ref` when a task works in the folder, and for copies one
  `rev-list` of the history only when the newest commit or a `start` changed, plus one count per copy that is behind. A
  folder that can't be read keeps what was known. Only a change goes to the windows (`TaskStands`, internal).
- Never saved (`store` leaves both out), so after a start both are null until the first look.
- The window: `ui/src/stands.ts` turns both, with `Task::solve`, into the branch in the title and the lines at the top of Changes
  ("3 behind main", "Merges cleanly" only at 0 behind, "Would clash"); missing says "not known yet", behind without a clash found
  says nothing about merging. `task-title.tsx` sends `git.look { task }`
  when a chat opens and when the window gets the focus; a no (an older engine) is ignored. Demo (`demo-stands.ts`) with `?full`:
  `&uptodate`, `&behindwork`, `&detached`, `&unknown`, `&looking`; `node test/gitfacts.mjs`.

### Branches: where a task begins, and another one in the folder
`crates/git/src/branches.rs`, `crates/engine/src/branches.rs`, `ui/src/branches.tsx` (the menu, read with the other pieces right after the start).
- `project.branches` lists them, the newest commit first, and only reads. A branch of a remote is there with `remote`, unless it's on this computer too. It doesn't ask the internet: it's what the last fetch of the user knew.
- **Where a task begins.** `from` in `task.start` and `task.schedule`, only for a task in its own copy. `Task::from` keeps it, only when it isn't `Project::base`. That task merges into, is compared with and makes its pull request for that branch. So for a task ask `Engine::project_of(task)` and never `hub.project(&task.project).base`; what it gives is never saved. In the window that is `baseOf(task)`. A branch that is only on a remote becomes one here first, because the work has to go back to something.
- **Another branch in the folder** (`project.branch.open`, `project.branch.new`): `git switch`, never with force, no stash, and no branch is ever removed. All checks come first, and each refusal says what to do. `--no-overwrite-ignore` has to stay: without it Git writes over a file that `.gitignore` leaves out, such as `.env`, and says nothing.
- **A task that works there.** The switch holds the desks of all projects in that folder, also of one that is a part of it, and only then asks if a task is busy. A message of a task goes to its agent after a look at its desk, so none can begin meanwhile. The order is first the desks, then the project, as in `desk/send.rs`.
- **Halfway.** Git stops with part of the files written when a filter such as LFS fails (`put_back`), and goes on past a file that another program holds (`catch_up`). Only a file that is exactly what Git wrote, or exactly what was committed, is touched then. A folder of one branch can be a link in the other, so nothing is read, written or deleted behind a link (`link_before`), and an old file only goes when `git ls-files -o` says that the open branch doesn't have it (`left_over`). Not after a power cut: then it's as after any `git switch` that was cut off.
- **Names** are of other people. One is only used when `for-each-ref` said it, behind `--` or as a whole `refs/...`. Never `symbolic-ref --short`: with a tag of the same name it gives `heads/<name>`; use `open_ref`. A new name goes through `branch_name`, and on Windows two that differ in capitals are one.
- The window keeps a chosen branch for the next task only (`setBegins`, `atBranch` in `works.ts`). Demo with `?full&folder`: `&manybranches`, `&oddnames`, `&unsaved`, `&halfway`, `&taskthere`, `&detached`, `&slowbranch`, `&heldfile`; `node test/branches.mjs`.

### proxy

```rust
/// Proxy interface for clients using network rules. This does not isolate programs running with the user's permissions.
pub async fn Proxy::start(rules: Vec<Rule>, unknown: Unknown /* Ask | Refuse */, company: ...) -> Result<(Proxy, events)>;
pub fn env(&self) -> Vec<(String, String)>;   // for the agent's process
pub fn allow(&self, rule: Rule);
pub fn refuse(&self, host: &str, port: u16);
pub fn set(&self, rules: Vec<Rule>, unknown: Unknown);
```

Read the events all the time: unread events hold up the task's internet. A yes for an unusual port names the port (`a.nl:8443`).

### documents

`kind(names)` classifies a folder from file names. `read(file)` gives a document as blocks and `compare(old, new)` describes changes. See `crates/documents/src/types.rs`.

- Run these operations outside the main thread and support cancellation. Malformed files can be expensive to parse.
- `compare` needs two files on disk. Put the old version in a temporary file with the same extension.
- Split large comparisons into smaller messages for the pipe.
- `compare` knows no PDF. Changed pictures, headers, comments, charts and layout are only named.

**A file that goes with a message** (`hand.rs`, with `pdf.rs`, `photo.rs`, `pages.rs`). `hand(&Order)` gives what an agent can use: Word, Excel, PowerPoint and PDF become `<name>.md` that begins with where the original is and what is left out, with the optional decoder HEIC becomes a JPEG of at most 2000 pixels, upright and without the place and other data, and an old CSV becomes UTF-8. A PDF page without text becomes a picture, through Windows (20 at most). `cannot(name)` has the line for kinds we know and can't read. Limits: 20 seconds, 4 MB of text, 5,000 rows a sheet, 200,000 cells; the agent is told what is missing.

- **The engine's side** (`engine/src/look.rs`, call `file.look`): it starts itself once more for each file (`--read-file`), the order over stdin, so a password is in no command line, log or file. Windows ends that program at 1 GB of memory or 40 seconds, and it can start nothing. Two at a time. Nothing of a document is ever read in the engine itself.
- What is made stands in `files/<id>/` and goes with the task, like a pasted picture. `files/<id>.look` says what the window knew of it, so a draft shows the same after a restart. A message gets `give`, not the original. Converted photos omit the original path. Sending an unread file after the warning can still give its original path to the agent.
- **What reaches the agent** of a file Savrion makes nothing of (`reaches` in `look.rs`): text goes along with Claude and ACP agents, or can be read. Of sound, video, archives and other files that aren't text, every agent gets the name and the place, and the line under the box says so. An SVG is read as text.
- **In the window:** `chips.tsx` draws the chips and asks `file.look`. Enter waits for a file that is being read, and doesn't send when it turns out to be locked or unreadable: you see that first.
- **HEIC** decoding is off for the beta. The reader suggests JPEG before loading the photo. The optional Windows `heic` feature retains the decoder and tests. On a Mac ImageIO of the system does it.
- Dependencies include `pdf-extract` (MIT) and optional `zune-heic` (MIT, Apache-2.0 or Zlib).
- Test files: `crates/documents/tests/files/make_pdf.py` says how they were made.

### Send feedback

The repository setting in `ui/src/feedback-open.tsx` controls whether the feedback action appears. If enabled, `feedback.tsx` opens a prefilled GitHub issue in the browser. The URL can share its title and text with GitHub before submission. Remove private details first. Images and longer text use the clipboard. The demo flag is `?repo`.

### Chats from other programs, and what was said

`crates/old`: `list(&Places)` finds the chats and reads only a small part of each file. `read(agent, file, cwd, keep)` makes one chat into our events. `Places` holds the folders, so a test never looks at the real ones. What it reads is data: it only becomes text, steps and diffs, never an answer, a permission or something to run. Sign-ins and settings are never read.

`crates/engine/src/bring.rs`: `old.look` lists per project, `old.bring` makes the tasks at once and copies the messages after it, one at a time and as a quiet job. Opening a chat that isn't copied yet copies that one first (`need`). A chat is known by its session id, so twice makes no doubles. One that got longer over there is read again, as long as you didn't go on with it here. `OldFrom.on` says that you did.

The first message goes to the same agent in a **copy** of the session (`--fork-session`, `thread/fork`), so the file over there stays as it is. When the agent doesn't have the session anymore, or its folder is gone, a new session begins with the old chat as history, and the chat says so.

`crates/store/src/words.rs`: `Words` is a file of its own (SQLite FTS5) beside the chats, and can be made again from them at any moment. The engine learns new messages when it has time and again right before a search. Every word has to begin with what you typed. `said.find` gives the message (`seq`) and its sentence. A window opens a chat at that place with `spot.go(task, seq)` (ui/src/said.ts).

### The browser tab of a task

Local previews check the resolved path before opening a file. The same rules for hidden files and recognized sign-in filenames apply to full and partial reads.

Detached windows resolve the browser’s working folder from the task updates on their own connection. This keeps the first file usable even if the main window has yet to receive the same update.

When a chat creates its first file and asks to open it in the same turn, the engine tells the window where the file lives before sending the browser request. An empty chat still shows no folder. On Windows the main view uses `webview` and the page browser uses `browser/pages`. A launcher repeating the main profile in `WEBVIEW2_USER_DATA_FOLDER` would override both paths. At startup Savrion removes that redundant override from its process.
- Each page request belongs to one engine connection. The desktop sends its reply back on that connection. A reconnect drops any old reply and ends that wait, even when other windows remain open. The browser tracks active request IDs so a late cleanup cannot hide a page in use.
- **The page** is a WebView2 of its own (`apps/desktop/src/browser.rs`, `browser/`), never made through Tauri. So it has no command, no event and no address of ours, and its own folder (`browser/pages`) and processes. One profile for each project. One command steers it: `browser(task, project, what)` with `Do`. It tells what happens with the event `browser`.
- **It lies above the interface.** Nothing of ours can be drawn over it. `usePlace` in `ui/src/web.tsx` says where it stands, sees when a menu, window or message lies over it, puts a picture there and moves the page aside. A new kind of layer needs nothing, as long as `elementsFromPoint` finds it.
- **Navigation.** The task browser accepts local destinations (`site::is_local`). A user click can open another site in the system browser. Pages can load external resources. Preview only trusted content.
- **Html files** stand at `http://<task>.files.localhost/`, which only this tab answers. `site::answer` gives what a web page needs from the folder of the opened file and below. Never a name with a dot in front, never a list.
- **Links**: `openHere(url)`, `openHere({ path })` and `openLink(url)` in `ui/src/browse.ts`. The tab is there for every task in a folder, and for a chat without one when `hasSite(task)`. With nothing found it says how to begin and opens no page.
- **Pointing** (`webpoint.tsx`) happens on a picture, so nothing of ours is in the page. A note is `page-note-N.png` with `page-note-N.txt`, shown as one chip. In the text, all that comes from the page is JSON under a line that says it is data, not instructions.
- **Hidden pages** stay active while an agent uses them, even if a screenshot finishes after you switch tabs. When the agent finishes, the usual five-minute timeout for hidden pages applies. Savrion keeps the last picture and scroll position when it closes the page.
- **The agent uses the same page** with one tool, `page`: open, read, click, type, press, picture, errors, terminal (`crates/agents/src/page.rs`, at most 105 words). It's only told as a tool, never in a message.
  - **How each agent gets it**, without its settings and without a program or port of its own: Claude Code over its own pipe (`sdkMcpServers`, called `mcp__savrion__page`), Codex as a `dynamicTools` entry of `thread/start`. ACP agents get an http server on 127.0.0.1 with a random port and a secret for that agent, only when they say that they take http.
  - **The way**: `Out::Page` → `engine/src/page.rs` → `Push::Page` to the newest window → `browser/agent.rs` (`browser/agent.js` in a world of its own in the page) → `PageDone` → `In::Page`. The engine adds the task, the agent never names one. The window's program keeps this message to itself: the interface never sees it.
  - **The step** is `StepKind::Page`, its title in the past ("Clicked Start"). `pageLine` in `ui/src/plain.ts` turns it for one that runs, is asked or failed. Number and name both have to fit, so what the user reads is what happens. Its picture is `<data>/files/P<step>/page.jpg`, at most 1568 wide or high. The model only gets a picture when it asks for one.
  - **Asking**: Full access and Automatic go on at once. Ask me asks, also for a whole task or project (`AllowKind::Page`). Plan first asks before looking and refuses the rest.
  - **Your terminals:** `terminal` gives what the terminals that you opened in that task show. It's the same step with `Place::Outside`, and `isTerm` in `ui/src/plain.ts` knows it by its title. The engine answers it itself (`Terms::read`), so no window hears of it: the last 256 KB of the output, drawn as letters (`crates/engine/src/terms/text.rs`, so what you wiped or a program wrote over is gone), at most 18,000 signs, with the values of the `.env` files taken out before and after. It asks each time, also in Plan first and Automatic, and no rule covers it. Full access goes on at once. The step in the chat holds the text that the agent got. The agent can't type in a terminal. Screens: `?full&agentterm`.
  - Savrion labels page text as untrusted data and excludes recognised password and card fields from text extraction. Visible information may still appear in text and screenshots. Camera access and downloads require user interaction.
  - Out of sight the page draws for 20 seconds after a use and is then put away as always. The tab appears by itself (`hearPages`, `agentAt` in `browse.ts`).
  - Tests: `agents/src/real_page.rs` and `codex_more/page.rs` (installed programs, pretend servers), `acp/page_tests.rs`, `engine/tests/whole/page.rs`, `node test/window/agent.mjs` (real window, off screen). The test agent: `page: {"do":"read"}` in a message. Screens: `?full&agentpage`.
- Tests: `ui/test/web.mjs` with a pretend page (`demo-web.ts`, `?site`), and `node test/window/browser.mjs` with the real window, off screen. Its own small kit is `test/window/kit.mjs`.

### Chats in a window of their own, and side by side
- Moving a chat waits for its pending page notes. The destination uses the note numbers already in the draft to keep each picture paired with its text. A cancelled drag ignores the click from that same release.
- **One place.** A chat is open in one place: the main window, next to the main chat, or its own window. `elsewhere(id)` in `store.ts` says if it has its own window, and `go()` then brings that one to the front instead of opening the chat twice.
- **The window** is the same program, the same WebView2 (one data folder) and the same page with `?chat=<task>`: `mine` in `store.ts`. It loads no sidebar, start screen, settings or overview. What would open those goes to the main window (`away`, `windows.tsx`).
- **Desktop**: `apps/desktop/src/chats.rs`, one command `windows` with `Do`. Labels are `chat-<n>`, and `<data>/windows.json` keeps chat, place, on top and width. A place on a screen that is gone moves to one that is there. They come back after the main window was drawn.
- **Rights**: `capabilities/chats.json` is a part of what the main window may do. A new permission for the main window isn't there by itself.
- **The pipe**: every window has its own connection (`link.rs`, by label). It ends with its window. The engine answers a message and a question once, whoever asks. Events for one window go with `emit_to`, and the page listens on its own window only.
- **Closing** hides the detached chat while its page saves the message, attachments and page notes. The chat still owns the draft until its matching `done` reply. A failed save brings it back. A second failure or 15 seconds without a reply asks before discarding anything. Reopening cancels the pending close. If the main window cannot copy the draft into storage, it keeps the returned text and files in memory and warns the user.
- **Side by side**: `row` in `ui.ts` (ids, and which is active), `split.tsx` draws it, `beside.ts` puts a chat in or takes it out, `dragchat.ts` is the dragging. Every chat needs 480 px. Too narrow, then as many as fit are drawn, always with the active one, and the others come back with the room.
- **For every part inside a chat**: `const { on } = useCol()`. Only the active chat may listen to keys, fill `act` or be found by Ctrl F. Forget it, and a key works in two chats.
- **Notifications** come once, from the program, not from a window (`shell.rs`). A click opens the window that has the chat. `news.rs` makes the words and buttons once: `toast` as XML for Windows (`toast.rs`), `card` for Linux (`linux_notify.rs`, the freedesktop service over D-Bus with `zbus`) and Mac (`mac_notify.rs`, the notification centre). A click gives the same text everywhere (`open|task`, `allow|task|question`, `deny|task|question`) to `shell::act`. A button's name is the whole answer, never just `allow`, and it counts only on the card that is shown now (`news::Cards`), once: so a click never answers the next question. Linux only takes a click signal from the bus name of the service that showed the card, forgets all cards when that service starts again, and talks to it on a thread of its own. On Mac each question has its own request, and Allow needs an unlocked Mac. Without a service, or on Mac before or without permission and outside an app bundle, `notify-send` or `osascript` shows the words without buttons.
- Tests: `ui/test/windows.mjs` (demo, `window.fromWindow` plays the desktop), `node test/window/windows.mjs` (real windows, off screen), and `chats.rs`.

### Speaking a message

- **The way of the sound.** The page records (`ui/src/dictation.ts`, with `ui/public/listen.js` in the sound part of the browser), `apps/desktop/src/dictation.rs` passes it on, and `savrion-dictation` (`crates/dictation`) writes it down. It goes through memory and pipes only: no file, no network, no log. The engine isn't part of it.
- **A program of its own**, started when you press the microphone and ended when the words are there. So its memory comes back, nothing of it runs at the start, and an error in the C++ can't end the window or the engine. It runs below normal priority on half of the threads.
- **The program needs `--features speech`** and CMake: `cargo build --release -p dictation --features speech`. Without that feature only its library is built, with the tests and a pretend recogniser. `.cargo/config.toml` keeps it from being made for the processor of whoever builds it.
- **In every installer** it stands beside the engine. `packaging/speech.mjs` has the one way to build it, with flags that keep local paths out of the C++, and `node packaging/speech.mjs check <program>` starts a built one without a model or microphone. Every packaging script stops when it's missing. It's part of the installer and not a download of its own, because it adds only 1.4 MB there and then has the same version, sum and signature as the rest. The models are the large part, and those are fetched after a click. Uninstalling on Windows removes them too. The updater doesn't ask for it, so a later version can still bring it in another way.
- **The button** (`mic.can`) is there when the program stands next to the window, the processor has AVX2, FMA, F16C and BMI2 (Intel and AMD), and there is a microphone. Windows counts them, elsewhere the page does. Neither opens one.
- **Models.** Parakeet Ultra for 25 European languages, Whisper small for the others and as a smaller download. `MODELS` in `dictation.rs` has fixed versions with size and SHA-256. They come from Hugging Face after a click that shows the size, into `dictation` in the data folder. Settings shows one line with one button: the model for your language. The other one, the sizes and the makers' names (a licence asks for those) are under "Smaller model, and who made them". What is on this computer or on its way always has a line.
- **The microphone** opens only for a page where it was pressed less than 20 seconds ago (`Do::Mic`, then `allow`). WebView2 would keep that answer in its folder and never ask again, so `only_now` tells it not to. With `SAVRION_POS`, so in tests, it's always refused.
- **One run at a time.** Pressing it in another window, or removing the model, ends the run that goes on. Its page hears why (`Why::Elsewhere`, `Why::Removed`) before the program is stopped, and closes its microphone. When it hears nothing, its next piece of sound is refused, and it closes it then.
- **It goes with its page.** A window that closes, a page that is read again and a page that crashes end the program (`leave`), also when it was just starting. So does quitting (`quit`). When Savrion itself crashes, its input closes and the program ends by itself.
- **No word gets lost.** What takes the sound is ready before the microphone opens. At Stop the microphone closes at once, but the page waits for what was heard until then (`last` in `listen.js`, at most 3 seconds): on a busy page that can be a whole second of speech.
- **The words** come where the cursor is when they are done, through the same edit as typing, so Ctrl Z takes them back. When you type somewhere else by then, the cursor stays there. After you left the chat they go to its draft. Nothing is sent.
- **It stops by itself** after an hour, when the window is put away and when the microphone is unplugged. What was said until then is written down.
- Tests: `ui/test/dictation.mjs` (a made-up microphone and program), `ui/test/speak.mjs` (clicks; `src/demo-dictation.ts` makes the sound), `cargo test -p dictation`, `cargo test -p savrion dictation`.

### Windows notification sounds

- **Settings → General → Notifications.** The master switch and all five choices start off. Turning the master on while no alert is chosen also chooses questions, completed tasks and failures (`set-general.tsx`, on that click only). Choose questions, completed tasks, failures, automation alerts or the first tray reminder. Muting keeps those choices, the text and the buttons. Windows decides whether eligible alerts make a sound.
- `apps/desktop/src/sounds.rs` saves one versioned record in `notification-sounds` per profile. Missing, damaged, unreadable and old one-byte records stay quiet. A stale edit reloads the saved choices. After a failed write, sound stays off for this session until the user retries that change or mutes the master.
- `news.rs` and `news/history.rs` remember alerts before focus and mute checks. An engine reconnect can restore a visible alert silently. The desktop matches question IDs, task results by chat, state, time and sequence, and automation run IDs. The main window also reads standalone turn completions. It holds a sequence number for a known chat until the next task update, removal or reconnect. Detached chats do not produce another alert. History resets on app restart. Pauses lack a unique ID and can sound again.
- Silent tests in `ui/test/sounds-events.mjs` and `ui/test/settings-click.mjs` cover individual choices, failed saves, restart and two simulated windows. Rust fixtures cover toast buttons, reconnects and 5,000 old tasks. Actual playback and Windows mute still need a manual check.
- **While Savrion is in front** there is no notification of the system. `in_window` in `shell.rs` sends the news to the main page (`savrion-news`), and `ui/src/news.ts` shows one small message with Open. A question or a failure is said when another chat is open, a finished chat only when its row isn't in view. `news_sound` plays the sound for the same choices. In tests nothing plays. A screen reader hears the change of each task from `speak.tsx`, so that message is mute for it. Test: `ui/test/news.mjs`.

### What an agent started goes on

On Windows, `crates/agents/src/kept.rs` identifies local services and visible applications that can continue after a turn. Programs started by timed-out commands normally stop. The engine allows time for a reported local service to start.
- **Stop** ends everything of its own turn. What went on from an earlier turn stays.

It then goes on until the user stops it, the task is merged, put away, archived, deleted or moved to another folder, its project goes off the list, or Savrion ends. Undo, sleep, another agent or setting don't end it. After a restart nothing starts by itself.

- **Process tracking.** Windows job objects track programs across turns. `Out::Kept` hands a continuing program to the engine. Programs managed outside the tracked group may need to be stopped separately.
- **Agent shutdown.** Claude Code and Codex handle background commands differently. The adapters coordinate stop requests and turn completion with the engine.
- **Engine.** `crates/engine/src/task/programs.rs` exposes `Task::programs` and keeps restart details in `Extra::programs`. `task.program.start`, `.stop`, `.forget` and `.look` manage the list. Restart runs the saved command with the user’s permissions after a click. Keep credentials out of commands.
- **A dead link.** After each turn the last answer is read for local addresses. One where nobody listens gets a line "isn't running".
- **Files.** In the user's own folder, what it writes after the turn belongs to no task: it isn't counted, and Undo leaves it alone. In a copy everything counts. During an Undo it stands still (`Kept::pause`). When it keeps a file to itself the turn is still done, and a note says that the changes couldn't be counted.
- **Connections.** The engine checks process membership when handling incoming connections.
- **Screen:** `ui/src/runs.tsx` (one line each above the message box and in Review, more than two fold), a globe in the sidebar, and its memory in Settings, Storage and memory (`Load::goes_on`). Demo: `?full&runs`, see `demo-runs.ts`.
- Tests: `kept_tests.rs`, `real_goes_on.rs` (the installed Claude), `tests/codex_more/goes_on.rs` (the installed Codex), `acp/tests.rs`, `crates/engine/tests/whole/programs.rs`, `ui/test/runs.mjs`. Always a free port. The fake agent: `serve: <command> || <answer>`.

### Going back in a chat, branches, and another agent
`crates/engine/src/back.rs` (where a chat can be cut, only reads), `task/back.rs` (does it), `branch.rs`, `task/goes.rs` (limits and the summary), `Store::branch`, `Git::twin`, `ui/src/goopen.tsx` (menus), `goopen-chat.tsx` (the lines in the chat, read with the chat) and `goback.tsx` (the windows).

- **Going back** (`task.back.look`, `task.back`): the chat that goes on is a new file with the first part. The old file stays whole, as a `KeptPart` in `Task::kept`, so nothing is ever taken out of a chat. The swap is one line in the list of tasks. Then the files follow with the same code as Undo. `Extra::going` says so until that is done, so after a crash it goes on by itself. `seen` are the files the user saw: when it would be others, nothing happens. `leave`: files that the user leaves out. A task that works is stopped first. What waited goes along with the newer part, and comes back in the box.
- **Bringing it back** (`task.back.undo`): the two swap. What was said in between is kept in its place, or goes when nothing was said. Going back twice without a word in between is one newer part.
- **What the agent forgets**: `Body::Point` stands before each message with the agent's own place. Claude Code starts with `--resume --fork-session --resume-session-at`, Codex with `thread/fork` and `lastTurnId`. Others, old chats, and Claude when it summed up the chat after that message, get a new chat of the agent with what was said until there as text (`Forgets::Told`), and the window says so first.
- The files stay after a merge, after a move to another place, and when the newest code came in after that message. Commits stay in Git. The window names these before you choose.
- **A branch** (`task.branch`): a new task from a message, or from now. In a folder it works in that same folder, with the files as they are. With an own copy it gets a copy that begins at the same commit, with the files of that moment. Its first line says where it works.
- **Another agent**: `task.handover` gives the summary, `task.move { handover }` takes what the user made of it. The model menu of a chat also lists the other agents on this computer. Choosing one opens the same window, with that agent and model.
- **After a limit** (`task.goes_on`): per task, off by default. It goes on 20 seconds after the limit starts again, also after a restart. When the moment isn't known, it says so.
- The test agent answers "what do you know?" with every message it was told (`fake_memory.rs`). Tests: `crates/engine/tests/whole/back.rs`, `real_back.rs` and `codex_more/back.rs` (installed programs), `crates/git/tests/twin.rs`, `ui/test/back.mjs`. Screens: `?full`, `&backodd` (`demo-back.ts`).

### A suggested next message, a question on the side, and going on after a restart
- **A suggested next message** (`Out::Suggests`, `Change::Suggested`): only what an agent sent by itself after its turn. `hub.rs` keeps it in memory for new windows and drops it with the next message or turn. It never goes in the chat file. The message box shows it (`offer` in `composer.tsx`): Tab or a click puts it in the box. Claude Code sends `prompt_suggestion` only when it is started with `--prompt-suggestions`, and each one is an extra request on the plan of the user. Savrion doesn't add that, so with Claude Code nothing shows now. The test agent: a message with `suggest: ` and some words.
- **A question on the side** (`crates/engine/src/aside.rs`, `aside.ask`, `ui/src/aside.tsx`): a temporary copy of the agent's chat answers one question and ends. Claude Code: `--resume --fork-session --resume-session-at` with `--no-session-persistence`. Codex: `thread/fork` with `ephemeral` and `excludeTurns`. The copy ends at the last `Body::Point`, so never in a turn that goes on: what was said and done since goes along as text. When that place is gone, the whole chat goes along as text, once. Every step comes to `allows`: reading in the project, and nothing else, also with Full access. Only a web search of Codex doesn't come by there: it is on in a copy when the chat itself may search without a question (Automatic, Full access), because other tools would mean that nothing of the chat is reused. Subagents, which the adapters otherwise let through, are refused there. Model, effort and tools stay those of the chat, because the agent's company can then reuse what it still has of it. The window keeps the questions until it closes. In the chat file comes only a `Body::Usage`, so it counts for the limits and in Settings, Usage. Other agents have no documented copy like this, so `can` and `canAside` leave them out.
- **Going on after a restart** (`crates/engine/src/again.rs`, `again.set`): off by default, in `again.json`. `recover.rs` asks it for each turn that was cut off. It only goes on when the agent has the newest message of the user in its own file of the chat (`agents::told`: Claude Code's `.jsonl` and Codex's rollout, as often as it's in ours), and then with "continue where you stopped", never with the message again. That it said it read the message isn't enough: it can end before it saved it. Other agents have no file we can read, so their work waits. A first message that wasn't confirmed waits, as before. Each time is on the disk before the agent starts. Work that is cut off again within ten minutes waits for the user, and so does work after three times since the last message of the user: turns that begin by themselves don't count as new work. A Stop is kept there too, for when Savrion ends before the agent did: with the number of the turn, or of the next one when the agent hasn't begun yet. It's forgotten when the next message goes to the agent. Automations have their own way and are left out.
- Tests: `suggested.rs`, `aside.rs` and `goes_again.rs` in `crates/engine/tests/whole`, `ui/test/aside.mjs`. Screens: `?full&guess`, `&asidefails` (`demo-aside.ts`).

### More than one account, limits of the user, and what a project brings

New drafts remember their project, account, agent and model. If a choice disappears, the user can choose another before sending. Overview routes an existing draft back to New task. The reset shortcut uses the task’s account and is hidden for a mixed selection. See `ui/test/agent-disappears.mjs`, `ui/test/accounts.mjs` and `ui/test/chats.mjs`.

Live usage updates change only the reporting account. A partial report can update one meter while leaving another current reading in place. Sign-out clears the readings. Missing or invalid usage percentages cannot supply a budget check.

Codex discovery requests `includeHidden` on each page and stops at a repeated cursor. If the first request fails, it retries the ordinary list. Hidden models with a version number (`gpt-5…`) come last without a remark, the others are left out. They keep their original IDs and effort choices, and cannot replace the default. A regular entry wins if the same ID occurs in both groups.

Claude plan readings can arrive as named limits or as rows with percentages. A missing reading is shown as unavailable. When an account check finishes, a changed reading received during the check takes priority for that account unless it signed out or became unavailable.

Folder trust is separate from Git’s warning about folders belonging to another account. On add, move or import, `git/src/folder_programs.rs` reads local and worktree program settings and the shared hooks directory. Only descriptions and a fingerprint reach the dialog. `project.trust` checks the fingerprint again before atomically saving the choice under the app's data folder. Changing the folder, matching settings or regular hook contents invalidates it. A normal clone with sample hooks needs no choice. A changed or undecided project starts restricted. The engine selects the strict agent guard for terminals, agents and restarted programs. Internal Git calls keep their existing hook and filter protections and suppress named drivers. Restricted folders cannot start Git LFS or submodule downloads through Extras.

- **Accounts** (`crates/engine/src/accounts.rs`, `protocol/src/accounts.rs`, Settings, Agents and models: `ui/src/set-accounts.tsx`). An account is a name and a settings folder. Savrion starts the agent with `CLAUDE_CONFIG_DIR` or `CODEX_HOME` set to it, and the user signs in with the agent's own program. Savrion reads no sign-in. `""` is the usual account. `account.use` sets which one new tasks of a project use, `task.start` takes `account`, and `Task.account` says it. The window asks `asAccount`, `eachAccount` and `accountOf` (`ui/src/accounts.ts`).
- **Another account in a chat** is `task.move` with the same agent: a new session with the handover, and the window says so. Nothing moves by itself. `account.remove` only takes it off the list. `account.wipe` deletes the folder, and only one that Savrion made.
- **The same skills for another account** (`plugins/same.rs`): links to what the usual account has. A server with a key in its settings isn't taken along, and the window names it. Plugins of Codex can't be shared.
- **Limits of the user** (`caps.rs`, `task/capped.rs`, `ui/src/caps.tsx`). None by default. Tokens or money per task, day or week, or a percentage of a limit of the plan. `AgentInfo.counts` says what an agent really tells, and the window offers nothing else. At the limit the running step ends, the agent stops and one question comes (`Task.capped`): `more`, `free`, `other`, `stop`. `other` is never sent: the window opens the handover. Automations stop the same way.
- **What a project brings** (`plugins/brought.rs`, `ui/src/brought.tsx`). Skills in the project and servers in `.mcp.json`. Until a yes the agent starts without them. The yes is for the exact content, so one that changed asks again. `brought.read` gives what each runs, `brought.answer` sends the `stamp` of what was shown. CLAUDE.md and AGENTS.md work as before.
- Tests: `tests/whole/accounts.rs`, `tests/whole/caps.rs`, `plugins/brought_tests.rs`, `plugins/same_tests.rs`, `agents` `real_tests::accounts` and `codex brought` (the installed programs on pretend servers), `ui/test/accounts.mjs`. The demo has `?accounts`, `?caps`, `?capped`, `?brings` and `?brought`. `SAVRION_FAKE_USE=<tokens>` lets the fake agent use tokens per step.

### How full a plan is, in every place

`ui/src/usage.ts` is the one source for what a limit says. `limitNow(key, limit)` gives a state (`full`, `soon`, `fresh`, `lasts`, `used`), the colour of its meter and the words: `line` (Agents, accounts, model menu, and the sidebar on hover) and `short` (the sidebar, empty while there is room). The sentence of the Usage page comes from the same state in `usage-head.ts`, which only loads with that page. `pace()` keeps the first reading since the last reset per account (`rateKey`): after 10 minutes it either knows when the plan runs out, or that the speed so far reaches the reset ("should last"). Before that nobody promises anything: "91% used, starts again at 19:03". `planNow(agent)` is the same for the fullest limit. Tests: `ui/test/unit.mjs` ("say the same about a plan") and `ui/test/usage-meter.mjs`.

**Saved resets.** `crates/agents/src/codex_resets.rs` asks Codex's own app server: `account/rateLimits/read` has `rateLimitResetCredits` (`availableCount` from 0.141, `credits` with `id` and `expiresAt` from 0.143) and `account/rateLimitResetCredit/consume` takes `{ idempotencyKey, creditId? }` and ends with `reset`, `nothingToReset`, `noCredit` or `alreadyRedeemed` (this key had already used one). An older Codex leaves the first out and refuses the second with -32600. Any other error can come after OpenAI took it, so it counts as not known.
`crates/engine/src/resets.rs` makes one yes use one reset. `reset.look` gives an offer with a key, the same one to every window; `reset.use` takes only that key. Key and credit are in `resets.json` before Codex gets them, and leave it only with an answer that says how it ended, or when a look shows that this credit is gone. So a double click, a second window, a lost answer and a restart all end at the same key, and nothing is sent again by itself. When `resets.json` can't be read, no key is made at all. Before a use the engine looks once more: another account (its unsettled key stays for when it's back), a limit that started again meanwhile or a credit that is gone stops it. After it, the new numbers replace the old ones, and `TaskLifted` (inside the engine only) lets tasks go on that may do that by themselves, with messages held for that limit.
For Claude there is no such way, so nothing asks for it and Savrion never calls Anthropic for this: `ui/src/resets.tsx` only opens claude.ai. When you come back to the window, `reset.back` asks Claude Code once for its limits, with the same check as always, and what waited goes on when none is full anymore.
Tests: `cargo build -p agents --example pretend-codex`, then `cargo test -p engine --test whole resets`. `SAVRION_FAKE_CODEX=<that program>` gives an engine with `--fake` a pretend plan for Codex; its accounts are folders with a `pretend.json`. In the window: `node ui/test/resets.mjs` with the demo.

The graph at the top of Settings, Usage (`ui/src/usage-graph.tsx`, numbers in `burn.ts`) shows each plan's current window: the time from its start (reset minus 5 hours) to its reset, and how full it got. The line goes only through numbers that were seen: the start of the window at 0%, the highest number of each hour from `usage.read` (placed at the end of that hour; an hour that began before the window is left out), the first reading that `pace()` counts from, and the number of now. The dashed part is the pace of `pace()`, so it runs out at the same minute as the sidebar says. When the account in use runs out, the account of the same agent with the most room takes over at that pace, until the one in use reaches its reset, an account that ran out starts again, or all are used up. Before the pace is known, nothing is drawn ahead and the panel says it is too early. A plan without a reset time has no window to draw and is named under the graph. Each agent has its own panel on one shared time axis; each account has its own colour in the order of the plan rows. Hover or the arrow keys give the numbers of a moment, and the Table view lists them all. Demo: `?use=58,30@3.9,off&burn`; pictures: `ui/test/usagegraph-shots.mjs`; tests: `ui/test/unit.mjs` ("the usage graph").

`Meter` in `ui/src/kit/kit.tsx` draws how full a plan or a chat's memory is: a conic arc from a light to a deep step of one colour over a soft disc of that colour, from 85% or when it runs out a stronger step of the same accent (brighter in dark, deeper in light, never amber or orange) with the words next to it in bold, red when used up. The Codex logo is the Codex mark in its own gradient (#B1A7FF, #7A9DFF, #3941FF, from Lobe Icons). It never turns; a new number glides through the registered `--mp` property. `Ring` stays for progress that counts down or up (checklists, merges, CI).

### Plugins: everything agents can use

A screen of its own (`ui/src/plugins.tsx`, view `{ at: 'plugins', item? }`), next to the usual sidebar. What the search of Settings finds in it opens as a page of Settings (`{ at: 'settings', page: 'plugins', item? }`), so the list of Settings stays. Tabs for All, Apps, Plugins and Skills (an app is an MCP server, or one with a key of the user, below; the word MCP stays on the page of one and in the search), a search (`/`), a page for each, and a right-click menu. One row for the same thing in both agents, with a switch for everywhere and one for each project. **No file of an agent changes for a switch**: Savrion starts the agent without it.

- **Reading** (`crates/engine/src/plugins/read.rs`). Only files, so opening the page starts nothing. The homes are a setting (`Homes`): an engine with `--fake` or with `SAVRION_DATA` reads none, unless `SAVRION_PLUGS_CLAUDE` and `SAVRION_PLUGS_CODEX` name one. A broken or far too big file costs only itself. Values of environment variables, headers and arguments that could be a secret never leave this file; names do. Links inside a project aren't followed.
- **Choices** are in `plugins.json` of Savrion, what was heard about servers in `plugins-seen.json`. `Plugins::for_start` reads the files again right before each start and gives `agents::Plugs`. An agent that runs already is started again, in the same chat, with the next message after a switch (`Worker::other_plugs`), and not while its subagents work.
- **Claude Code:** `--settings` with `skillOverrides` (by the folder name, only its own skills), `enabledPlugins` and `deniedMcpServers`; added servers through `--mcp-config`, with `${NAME}` instead of a value. **Codex:** `-c skills.config=[...]` (by the name in the text) and `-c mcp_servers={...}`. Codex refuses to start when a server is switched off that it doesn't know, so only what was just read is named.
- **No switch, and the row says why:** a skill inside a plugin (only the whole plugin), connectors of the Claude account, and what a project brings until the user says yes to it. Plugins of Codex have a switch that is off until the user turns it on, so Codex starts without them by default.
- **Does it work:** `mcp_status` of Claude and `mcpServer/startupStatus/updated` of Codex, in a chat or with Check (`agents::try_servers`). Check sends no message to a model and starts only the servers that were asked for. (`allowedMcpServers` of Claude never lets a server of a plugin through, so then all others are denied by name.)
- **Signing in** (`agents/src/plugsign.rs`, `plugins/sign.rs`, `ui/src/plugsign.ts`). The agent does it and keeps what comes of it, so Savrion has no token to keep or lose. Claude Code: `mcp_authenticate` over its pipe gives the page, `mcp_status` says when it works, `mcp_clear_auth` signs out. Codex: `mcpServer/oauth/login` of `codex app-server` and `mcpServer/oauthLogin/completed`, and `codex mcp logout`. Both also do it for a server that only Savrion gives them, which `claude mcp login` can't. Both use PKCE and come back to 127.0.0.1 or localhost. The engine sends the page to the windows (`plug_signin`), and only the one that asked opens it, after a check that it is https. Nothing that a program or a service said about a sign-in is shown or kept: only our own words. `PlugSeen.sign` remembers in, expired or refused. After a sign-in an agent that runs starts again with the next message (`Plugins::signs` in its stamp). Taking out a server signs out first.
- **The services** (`catalogue/services.json`, drawn by `ui/src/findmore.tsx`). Only servers of the service itself, with the page where the address was read (`docs`) and when (`checked`), and a few of the community with their licence. Names and our own icon, no logos: those need permission. Before a release: open each `docs`, look whether the address in `add.text` is still on it, and change `checked`.
- **Adding** (`link.rs`). `plugins.look` only reads the text. `plugins.add` sends back what was shown (`runs`), and the engine refuses when the text would run something else. A text with a key in it is refused. With "The agents themselves" the shown `claude mcp add` or `codex mcp add` runs. Only what was added here can be taken out.
- **Adding a skill or a plugin** (`crates/engine/src/plugins/skills/`, `ui/src/addskill.tsx`, `skillfacts.ts`). `skills.look` gets one and keeps it in memory with a stamp; `skills.add` only takes that stamp, so what an agent gets is what was shown. Nothing of it runs on the way.
  - *From where* (`get.rs`): one of ours, the catalogue, a public GitHub project, a `SKILL.md` at an https address, or a folder. GitHub is asked for the commit and the list of files, and then for each file at that commit, with the `curl` of the system: https only, no other address followed, sizes looked at first. At a link with a version, `doubt` asks for `compare/HEAD...<commit>`: GitHub gives a commit of anybody's pull request under the name of the project, so one that isn't `behind` or `identical`, and no tag, gets a warning and no maker. At most 400 files, 15 MB together and 5 MB each, the same as in `refresh.mjs`. Links, programs, unsafe names and files that differ only in capitals are refused.
  - *What is told* (`look.rs`): commands that run by themselves, tools it allows without asking, files that can run, the licence. A top that can be read in two ways is refused, because hooks could hide in it: `top` takes only plain `key: value`, and anything else (quotes, escapes or a name around a key, everything one step deeper, a map between braces, tabs, a second top) is `ODD`. `skills/tests.rs` has the list.
  - *Where it goes*: `skills/<name>` of Claude Code, and `~/.agents/skills/<name>` for Codex. `skills-added.json` has a print of what was put there. Remove only moves a folder that still has that print, and Undo puts it back. One that was changed is the user's.
  - *Changed later*: one of somebody else that isn't what the user said yes to is off at the start of an agent until it was looked at again (`Plugins::kept_now`). Ours that the user changed just works.
  - *Plugins of a collection*: `claude plugin marketplace add` and `claude plugin install`, or `codex plugin add`. The name of the collection of Codex is read from `codex plugin list`, because it differs with the way you signed in.
- **Our own skills** (`skills/ready.rs` and `skills/ready/*.md`): eleven, each with the reason in `ready.rs` why it does more than a normal message. The list in `ui/src/demo-skills.ts` has to be the same; a test looks at that.
- **The catalogue** (`catalogue/skills.json`, `ui/src/catalogue.ts`, `findmore.tsx`): an index of skills and plugins with maker, our own line, source, licence and a fixed commit. No copies. `node catalogue/refresh.mjs` brings the numbers up to date (Anthropic's own install counts, the public page of skills.sh, stars of GitHub), and with `--versions` also the commits, after checks of size, links, hooks and permissions. Read what changed before you commit that. The app itself asks for nothing in the background. The order is by place among the same kind of number, because installs and stars can't be compared.
- **One row in the window** (`ui/src/plugs.ts`). The engine gives skills and servers one id for both agents. A plugin of Codex has an id of its own, `codex-plugin:<name>`, because Codex switches its plugins differently (all or none, off until switched on). The window puts `plugin:<name>` and `codex-plugin:<name>` together as one item with a part for each, and the page of a plugin has a switch for each agent. Skills and servers keep one switch for both.
- **The page of one** (`Detail` in `ui/src/plugins.tsx`): one column like Settings. A header with the mark, name, maker, state, description and one button (Turn on, Turn off, or Look at it for what a project brings), then What it can do, Works in (each agent, its switch when it has its own, and what a check said), What it can reach (runs here or online, the names it reads, the honest line on what goes where), Version and source, and a quiet Remove at the bottom, or how to remove it in the agent when Savrion didn't add it. Version, maker, what a plugin brings by name and the tools of a server come from `More` (`plugs.ts`), which the engine fills for what was added here (`PlugPage.skills`) and the demo for the rest (`demo-plugmore.ts`); without it those rows are left out. Pictures: `ui/test/plugpage-shots.mjs`.
- **Marks** (`ui/src/plugicon.tsx`, `brands.ts`, `marks.ts`, read with the screen): a known service by its name or address gets its logo, in all its colours when it has more than one (`marks.ts`, from the makers themselves; THIRD_PARTY.md says where). Everything else gets the quiet icon of what it is: a skill, an app or a plugin. Nothing is downloaded for a mark.
- **`/` menu:** the engine keeps the whole lists and gives the window them without what is off (`show_skills`). A skill that was just added is there at once.
- Integration tests use isolated settings folders and simulated services. See `crates/agents/src/real_plugs.rs` and `crates/agents/tests/codex_more/plugs.rs`.

### Connections: apps with a key of the user

The user adds OpenAI, OpenRouter or ElevenLabs once on the Plugins screen, and most agents here can use it (`ui/src/plugservice.tsx`: the row, the window for the key and the page with the choices, the costs and the limit). It was the page Connections of Settings; `go()` in `ui.ts` still takes that name. Aider can't: it takes no tools. The key isn't given to an agent, but any program with the rights of the user can ask the system for it.

- **The key** (`crates/connect/src/keys.rs`): in Windows Credential Manager, the macOS Keychain or the Linux Secret Service, and nowhere else. `connections.json` has the rest: what was chosen, the user's limit and what was spent each day. A key leaves the engine in one place, `web.rs`, to the fixed HTTPS address of its service. It goes to the `curl` of the system over its input, never as an argument, in a file or through a redirect.
- **What an agent gets** (`crates/agents/src/makes.rs`): the tools `make_image` and `speak`, the same way as the page in the browser tab. Claude Code gets them over its own pipe, Codex as a tool of the chat, and an agent of the ACP from an address on this computer that is only for that chat. One that takes programs and no addresses gets `savrion-engine --tools`, which passes on to that address (`acp/bridge.rs`). No setting or file of an agent changes. Without a connection none of it is told to an agent.
- **What it does** (`crates/engine/src/connect.rs`): `Out::Make` comes after the yes for the step. The engine asks the service, looks at the first bytes and the size of what comes back, saves it in `files/` of our own data and answers with `In::Made`. The words of a service are data for an agent, in a fence. Stop ends the request itself.
- **In the chat** (`ui/src/connect-made.tsx`): the event `made` comes when a request begins, with the size of the picture, and once more with the same id when it's there or didn't come. So its place is there from the beginning and nothing jumps. `connect.making` says whether it still goes on, which a chat that is opened later can't know, and gives the draft that some services send. `connect.stop` ends only this one and `connect.again` asks once more without the agent.
- **The tiles while it's made** (`tiles.ts`, `tiles-draw.ts`, `tiles-worker.ts`): waves of light run through small grey tiles, eight kinds that take turns, each with another direction and pace. When the picture is there each tile turns to its piece of it, and they close. A worker draws, about 30 times a second while waiting and every frame at the end, so the page has almost no work of it. Where a system can't do that, the same code draws in the page. Nothing is drawn off screen, in a hidden window or with less motion (then one wave stands still). It says nothing about how far it is, because no service does.
- **A yes each time** (`StepKind::Make`): Plan first refuses it, Ask me and Automatic ask, Full access lets it go. There is no "always allow", because each time costs.
- **Models of OpenRouter** (`crates/agents/src/through.rs`, `crates/connect/src/gate.rs`): OpenCode, Codex and Goose can use them by their own documented settings, given only to the program that Savrion starts. They get the address of a gate on this computer and a word for that one chat. The gate puts the key in on the way out, passes only what a model needs, and counts what it cost when the request goes away (`Bill`), because an agent can hang up right after the last event. No price is told as one too, and stands under the limit. Another program or a website gets nothing without that word. A question on the side, an AI review and a commit text go the same way (`way_of`). A task on another computer or in the cloud can't: the gate is only here.
- **To add a service**: a `Service` with its address and calls in `crates/connect`, a `ConnectService` in the protocol, and a line in `ui/src/connect-facts.tsx`.
- **Tests** use pretend services on this computer (`crates/connect/src/pretend.rs`) and a made-up key under the name "Savrion test". With `--fake`, `SAVRION_FAKE_SERVICES` says at which port they are.

### Words for users that wait for the owner's yes

What a feature without a yes needs in the guide stands in a comment, so nobody sees it on the page: at the end of `docs/guide/what-changed.md` (charts and visuals) and in `README.md` under Build on Windows (speaking). `docs/GAPS.md` has one heading for each feature, so it goes with that heading.

### Small everyday things of a chat
- **A whole chat as a file** (`chatfile.ts` makes the words, `savechat.ts` reads the chat and saves or copies it): it reads all parts from the engine itself, and says so when one can't be read, so a file never misses a piece quietly. `safe` in `chatfile.ts` takes out keys, tokens and passwords by how they look or what they're called (the engine already hides the values of `.env` files), writes the home folder as `~`, and leaves only the place in the project of a path in the task's folder or copy. The thinking of an agent and what commands printed don't go along. `save_text` in `apps/desktop/src/main.rs` opens the window of the system and writes only where the user picked. The recording has `savedTexts` for it, and `?nosave` for a user who cancels.
- **Edit and send again** (`editme.tsx`): `task.back` and then `task.send`. The files go back too unless you take the check mark away. When the second one is refused, the words are in the box. When it gets no answer because the engine restarted, they stand in the chat as "Not confirmed as sent", so they can't go twice. What you type stands in `editing` (`editkept.ts`), one for each message, because a row that scrolls out of view isn't drawn. What you changed is kept under `draft:<chat>:edit` until you send or cancel it. That name makes it go along to a window of its own, and makes a quiet update wait while its field stands in the chat (`inView`).
- **Ctrl Shift T** (`reopenKey` in `windows.tsx`) goes through `shut` in local storage: chats that were archived, put away, or closed beside another or in their own window. Deleting has Undo, so it isn't in it.
- **Ctrl 1 to 9**: `chosen.order` gives the chats as the sidebar has them, also when it's hidden. In `theme.ts` it's one shortcut with a range (`holds`), so all nine change together.
- **Enter while an agent works**: `enter` in the settings, read by `lined` in `composer.tsx`. Alt Enter does the other one. An answer to a question doesn't look at it.
- **Web addresses**: `--lnk` in `tokens.css` is the blue of every `a[href]`, and nothing else gets it. Your own message goes through `Linked` in `linked.tsx`, which uses the same `Link` as an answer. Tests: `test/links.mjs` and `test/links-click.mjs`.
- **Favourite models**: `agentPrefs.fav`, as `agent:model`. The star in the model menu, or `*` on a model.
### Menus, small words and empty states
`ui/src/kit/kit.tsx` (`Menu`, `groups`, `Empty`), `task-menu.tsx`, `side-project.tsx`, `menus.tsx` (right click), `frame.tsx` (`Toast`, `ToastSlot`), `ui.ts` (`say`, `unsay`, `unsayAs`), `ask.tsx` (`tell`).

- **Menus** are built with `groups(...)`: a quiet line between groups, no empty group, and every red item last in a group of its own. An item that can't be done now is left out, not greyed. Keys: arrows, Home, End, Enter, Esc, and a letter goes to the next item that starts with it. What few people need every day stands behind one line with a list of its own (`into` of a `MenuItem`: "Open in" and "Copy or save" in the menu of a chat). Enter or the right arrow goes in; Esc, the left arrow and the line on top go back. With one choice left, that one stands there itself (`few` in `task-menu.tsx`). The menus of the sidebar are read when the pointer or focus first comes to the sidebar, so the first right click opens at once.
- **One name per effect.** On your message: "Edit and send again" (the message becomes a field in its own place, `editme.tsx`; sending goes back to it and sends the new words), "Go back to this message…" (the chat goes back, `goBack`), "New chat from here" (`branch` from that message). "Send as a new message" is a button in that field: its words and files go to the end and the chat stays. Where the field can't open, the menu has "Edit as a new message", which puts them in the box. The whole chat: "Continue in a new chat" (`branch` from now), "Ask on the side" and "Hand over to another agent…" stand in the menu of the chat and in the right click next to its messages, not on a message.
- **Small words** stand in one `.toast-a`. In a chat it sits in the `.toast-in` slot at the top of the dock, in line, so the chat gets shorter instead of being covered; elsewhere at the bottom of the main area. It is placed again when the words change or the window resizes, not on a timer. `say(text, { undo })` adds Undo (Ctrl Z), `say(text, { act })` another button. `say(text, { bad: true })` is an error: it has a warning mark, stays 10 seconds, and an ordinary message doesn't push it out. `tell()` offers "Try again" only for commands in its `again` list, which set something or stop something; a message or a new task isn't in it, because the box keeps that text. One offer per task, automation or project: anything new sent for it takes the old offer away.
- **Empty states** use `Empty`: a title, at most one line of help, one button. Shaded inside a page with other things on it, plain (`k="page"`) for a page with nothing else, `k="low"` for a search without a result. Screens: `?full&still` (no automations), `?noplugs`, `?empty` (no projects).

### Pin, archive and Later

`Task.put` (crates/protocol/src/chats.rs) says where a task stands. `task.pin`, `task.archive`, `task.later`. `crates/engine/src/later.rs` brings tasks back: at a time, when a limit starts again, or when CI is done. A task that fails or asks something comes back by itself (`task/put.rs`). Archive stops the agent, and a message brings the task back. The window asks `shelved(task)` (ui/src/store.ts) before it shows a task in a list. The actions with their Undo are in ui/src/putaway.ts.

## Agent and Git integration

### Claude Code

- Permission requests use the agent’s callbacks and the engine’s responses. Agent behaviour varies by version.
- On Windows, job objects let the engine stop programs started during a turn. On Linux and macOS every program starts as the leader of its own process group (`crates/agents/src/job_unix.rs`). The job is that group plus what below it made a group or session of its own while a parent still linked it, found through `/proc` or `ps`. Ending sends SIGTERM, waits 400 ms, then SIGKILL. The engine ends all jobs when it stops or gets SIGTERM, SIGINT or SIGHUP. A program that left our groups and lost its parent isn't reached while the engine runs.
- **After an engine crash** (`crates/agents/src/leftovers.rs`). Windows: every agent, check and terminal has a `Job` that Windows closes with the engine, so nothing more is needed. The engine isn't in a job itself: a sign-in and Git can open the user's browser, and that must not end with Savrion. Linux: `main.rs` calls `leftovers::start` right after `engine.lock`, and it ends the agents of runs that didn't end cleanly. Only programs that Savrion started itself as an agent (`leftovers::agent`, right after each spawn), not what they started: a browser, editor or tmux that an agent opened has the same mark and the same group, and can hold unsaved work. A program ends only when all of it fits: its number and start moment stand in `started.json` with the same boot id, its own environment has `SAVRION_RUN=<random id of that run>.<disk>.<number of the data folder>`, it leads its own group, and it's a program of this user. The look and the signal go through one pidfd; without pidfd (before Linux 5.3) nothing ends. So a reused number, and a list that was changed or copied from another data folder, point at nothing. If the engine itself has an old mark, Savrion was opened by something an agent started, and nothing ends. SIGTERM, 400 ms, SIGKILL. A clean exit removes its run from the list; `started.json` isn't in backups. macOS: with the first agent the engine starts itself as `--guard-agents`. That hears the number and start moment of each agent through a pipe, and when the pipe closes without `end`, it ends those agents the same way. `PR_SET_PDEATHSIG` isn't used: it fires when the starting thread ends.
- The adapter supports delivery now, after the current step or at the end of the turn.

### Git

- Savrion maintains a project mirror. Each task copy is a shared clone of that mirror with the origin removed.
- The engine keeps snapshots outside the task copy and checks for links leading outside it.
- Merges check for overlapping edits and occupied paths, including ignored files. Before changing the branch, Savrion writes a journal, reserves HEAD and the branch with `update-ref --stdin`, refreshes the index and runs `read-tree -m -u`. A refused reservation leaves the files alone.
- Recovery stops on an unreadable journal or linked parent. Independently staged changes stay in place with their backup. A possible partial write is saved in Put Back before restoring the original. Undo saves ambiguous versions in the desk log. If recovery stops after writing the original contents, the next attempt restores the saved modification time through the same file handle. This can reset a later timestamp-only edit to those same bytes.

## Every screen size

The layout tests cover windows from 480 × 400 to 3840 × 2160, including portrait and ultrawide layouts. They check light and dark themes, scaling, enlarged text, longer translations, high contrast, clipping, overlap and target sizes. Include new screens in the size tests.

## Never a visible terminal

On Windows the shared process launcher in each crate uses `CREATE_NO_WINDOW`. Tests check direct uses of `Command::new`. Run browsers headlessly and desktop tests off screen with a temporary data folder and the pretend agent. Stop only processes started by the test and identify them by process ID.

## Component index

| Extra part | Files |
| --- | --- |
| Codex | `crates/agents/src/codex.rs`, `codex_told.rs`, `codex_waits.rs` and `alive.rs` next to it, `crates/agents/tests/codex.rs`, `fixtures/codex` |
| What an agent did, in plain words: a command that only writes files is "Writes index.html" | `ui/src/plain.ts` |
| Proxy for agents | `crates/proxy` |
| Documents: text and changes of Word, Excel, PowerPoint, CSV | `crates/documents` |
| Files tab | `ui/src/filetab.tsx` (folders, finding, menu, dragging), `searchtext.tsx` (text in all files), `fileacts.tsx` (make, rename, move, delete), `editor.tsx` and `fileedit.tsx` (change a file), `preview.tsx` (one file: text and Markdown, and the choice of viewer), `see.tsx` (what the viewers share), `tree.ts` (what is open and read, rows, finding; one `Tree` per task), `filetab.css` |
| Terminal tab | `ui/src/term.tsx` (the terminals of a task, the agent's commands), `shellview.ts` (one screen of xterm.js: colours, keys, links, acks), `term.css`. Read when the first terminal opens |
| Subagents | `crates/protocol/src/subagents.rs`, `crates/agents/src/chat_helpers.rs` (Claude), `codex_helpers.rs`, `fake_crowd.rs`, `crates/engine/src/subagents.rs` (the list, from the chat's lines) and `task/subagents.rs`; `ui/src/subagents-open.ts` (what is open, always read), `subagents.ts` (the list and its words), `subagents-line.tsx` (above the message box, and in the chat), `subagents-panel.tsx` (the list, and the chat of one), `subagents.css`, `demo-subagents.ts` |
| Changes panel | `ui/src/changes.tsx` displays the selected file and diff on demand. |
| Details of a question ("What Claude wants to do") | `ui/src/details.tsx`, read when you ask for it |
| First start: the one line on the box for the agent of the box, "Other agents", what each needs, a first message that waits | `ui/src/firstrun.tsx` and `firstrun.css` (read after the first screen: `AgentsAtStart`, `OtherAgents`, `Compare`, `Examples`), `early.tsx` (a message sent before its agent is ready: a chat with an id that begins with `~`, kept in `localStorage` under `early` until the engine takes it, which then puts its task in the same place; `early.f` in `store.ts` answers for it, because the engine doesn't know it), `firstrun-facts.ts` (install pages, commands, the texts per agent), `signin.tsx` (sign-in in the line), `start.tsx` (where the line goes), `ui/test/firstrun.mjs`, `firstrun-shots.mjs` |
| Message box: `@`, `/`, the plus, send later, own prompts, memory of the chat | `ui/src/composer.tsx` (the box itself), `prompt.tsx` and `prompt.css` (all lists, read after the first screen; class names begin with `pmt`), `mention.ts` (where `@` and `/` begin, and how a path is written), `mode.tsx` (how much it may decide), `demo-prompt.ts`, tests `ui/test/box.mjs` and `prompt.mjs`. `/` opens the whole list. The plus opens what you add to a message (`ADDS` in `prompt.tsx`) and one line for your prompts and the skills; a letter behind it searches the whole list. Engine: `crates/engine/src/find.rs` (finding), `skills.rs`, `crates/git/src/names.rs` (the names), types in `crates/protocol/src/prompt.rs` |
| How much an agent may decide, and "Always allow" | `crates/engine/src/rules.rs` (the table of the four settings), `commands.rs` and `commands/` (reads a command: what it does, what it runs, what nobody can tell), `allow.rs` (what exactly a rule covers, and the list on disk), `task/allowed.rs` (a step goes, asks or stops), types in `crates/protocol/src/allow.rs`. Window: `ui/src/first.tsx` (what new tasks begin with, the choice at the first start, the line above the box), `mode.tsx` and `modemenu.tsx` (the menu, read after the first screen), `set-allowed.tsx` (Settings, Permissions), `FromNowOn` in `wants.tsx` (the arrow next to Allow once), `demo-allowed.ts`. Tests: `commands/tests.rs` (the table of tricky commands; add a row for every new trick), `allow/tests.rs`, `crates/engine/tests/whole/allowed.rs` |
| Overview and search | `ui/src/overview.tsx`, `ui/src/palette.tsx` and their own css |
| Settings: pages, sidebar, search | `ui/src/settings.tsx` (Appearance, Shortcuts, Agents, search), `setkit.tsx` (what every page is made of), `theme.ts` (what can be chosen), `settings.css` |
| Settings, pages in their own files | `ui/src/set-general.tsx` (with `set-general.css`), `set-support.tsx` (help tiles, versions to paste via `about.ts`), `set-models.tsx`, `set-rules.tsx`, `set-usage.tsx`, `set-resources.tsx`, `set-held.tsx`, `set-privacy.tsx`, `set-project.tsx`, with `setdata.ts` (calls, numbers in words) and `setpages.css`. What new tasks of one project start with: `starts.ts`. For the demo: `setdemo.ts` |
| Where a task works, and chats without a folder (screens) | `ui/src/works.ts` (which tasks work directly, the group "Chats", names), `where.tsx` and `where.css` (folder and "In its own copy" at the box), `inplace.tsx` (read right after the start: the line under an answer, the place next to the title, the line above the box when another task works in the same folder), `folder.tsx` and `folder.css` (read when needed: the windows of Undo and Commit, files that were made, giving a chat a folder), `addproject.tsx` (clone or start from nothing), `demo-folder.ts` (`?full&folder`; `?copies` lets new demo tasks start in a copy of tidepool); test: `ui/test/folder.mjs` |
| Getting a new copy ready | `crates/engine/src/setup/` (`found.rs` reads the project, `own.rs` the ignored files, `runs.rs` what a command runs of the project, `spare.rs` keeps an installed `node_modules` ready), `crates/engine/src/task/ready.rs` (one task), `crates/git/src/ready.rs`; `ui/src/setup-list.tsx` (`SetupEditor`, the list itself), `setup.tsx` (window and question), `ready.tsx` (the row in the chat), `setup-open.tsx`, `setup.css`, `demo-setup.ts` |
| Settings, where each page is | `ui/src/settings.tsx`. The list on the left has nine pages. Four more open from a line on one of those (`in` in `nav`, settings.tsx, and `Into` in setkit.tsx): Bring chats over and Help and support on General, How each model did and Other computers on Agents and models. The search finds each page by its older names too. |
| Own pictures and glass (10% by default, saved choices take precedence) | `ui/src/look.tsx` (the choices), `picture.ts` (makes them small), `logo.tsx`, `glass.ts` (one still picture behind the app, tamed so that text keeps 4.5 : 1), `glass.css`, `battery.ts` |
| The icon in Windows | `ui/src/appicon.ts` (draws it in your colour, every size, for a dark and a light taskbar), `apps/desktop/src/icon.rs` (checks and keeps the pixels in `appicon.bin`, gives them to the window and the tray). The usual background is `icon` in `standard` (theme.ts) |
| Numbers and rules for Settings, in the engine | `crates/engine/src/house.rs` (the user's rules: `rules.read`, `rules.set`), `used.rs` (`usage.read`, from the chats), `load.rs` (`resources.read`, `storage.read`), types in `crates/protocol/src/settings.rs` |
| Installer, checks on GitHub, licences | `packaging/`, `.github/` |
| New versions of Savrion itself | `apps/desktop/src/update.rs` and `update/` (`source.rs`: where and which key, the only place; `release.rs`: the signed list; `here.rs`: fetching, sums and signatures with Windows' own parts; `unix.rs` and `portable.rs`: the same on macOS and Linux with curl and Rust; `swap.rs`: replacing the bundle, AppImage or folder there; `mend.rs`: a setup that was cut off), `crates/engine/src/calm.rs` (`engine.calm`), `crates/engine/src/format.rs` (data of a newer version), `packaging/release.mjs` (key and signature, `sign-all` for every platform), `packaging/owner.mjs` (the double-click files of the key holder: `NEW-KEY.cmd` and the `SIGN.cmd` it makes), `packaging/check-release.mjs` (whether a whole release is right, before and after signing and once it is out). Window: `ui/src/updates.ts` (state), `update.tsx` (the line and what is new), `set-updates.tsx`, `update.css`, `demo-updates.ts`. Tests: `packaging/test-update.mjs` (the real programs, the whole way), `packaging/test-owner.mjs`, `packaging/test-check-release.mjs`, `packaging/test-release-day.mjs` (the commands of RELEASE.md, from start to end), `packaging/test.mjs`, `ui/test/updates.mjs`, `ui/test/update-looks.mjs`. See [Release guide](RELEASE.md). |

## Installing and updating

An update without explicit consent to stop websites makes a final check at engine shutdown. If a website started since the earlier check, the window shows the warning again. Setup can reopen a verified installation after staging fails before a swap. Recovery preserves uncertain backups.

When free space is known, the updater checks both the download and installation drives. On Quit, setup starts only after the engine confirms shutdown. If GitHub returns 404 for the update list, Savrion treats it as no available update. If the listed installer is missing, automatic checks wait an hour before retrying. A manual check explains the missing download. Signature and integrity checks still apply.

The Windows app uses the Latest release in `savrion-app/savrion`. Only the public P-256 verification point ships with the app. A temporary local server and separate test key exercise delivery in isolated tests. Feedback opens the same repository in normal builds. Demo tests use an example repository.

Windows setup checks the destination even on a first install when both the program and data folders are missing. It checks for conflicting names, linked staging folders and an existing Savrion uninstaller. A setup marker identifies temporary files. After an interrupted first install with no backup, the same installer can resume if each program file already in place matches its copy byte for byte. Conflicting or changed files stop the retry.

An inaccessible lock stops setup. Failed restores keep the backup for another attempt. The window checks both recovery folders before cleanup and refuses to start the engine if restoring failed. Uninstall leaves recovery folders alone.

- **`node packaging/build.mjs`** makes `target/packaging/Savrion-<version>-setup.exe` (NSIS, for one user, no administrator). `--try <data folder>` makes one for tests without registry and start menu, `--version` gives that another number, `--sign` signs all four files.
- **The list** (`windows-x64.txt`, next to the setup programs; `windows-x64.2.txt` for copies with the second key, see [Change the update key](RELEASE.md#change-the-update-key)): line 1 is the signature, the rest is JSON, signed as a whole. Nothing of it is read before the signature fits. `what` keeps a list for another system out.
- **Its own version** comes from the file version of `savrion.exe` (`here::version_of`), the same number that setup compares.
- **Installed copies.** The updater checks for the uninstaller beside the application. Standalone development builds do not update themselves.
- **Automatic checks** start a minute or two after launch, while agents are idle, then run daily. A failed check retries after an hour. The switch takes effect immediately. If saving it in `update/state.json` fails, Savrion offers Retry. The old setting may return on the next launch.
- **Restarting** for an update asks the main and detached chat windows about drafts. A missing reply, a change in open windows or a pending save blocks even an immediate restart. A delayed restart also waits for a minute without typing. A quiet tray restart also requires no unsent drafts or active work. Choosing Quit follows a separate path.
- **Cancel** clears a waiting restart and invalidates late replies. Before a postponed restart, Savrion checks again for running sites and asks before stopping them. Setup waits for the window lock. If `engine.stop` refuses shutdown, Savrion stops setup.
- **An engine of an older version** (`apps/desktop/src/old_engine.rs`) can still work when a newer window opens: after an update, or when the new version was put in its place by hand. The window reads its version from `by` in `format.json`, which an engine writes before it lets a window in. Only when that is older, and nothing works, waits or starts soon, it asks `engine.stopForUpdate` and starts its own once `engine.lock` is free. A refusal counts: it uses that engine and asks again every minute. It never ends one by force. During the restart itself the window holds `QUITTING` on every system, so that it can’t start the old engine again; every way back out of `install()` lets go of it.
- **What the window shows** comes from `phaseOf` and `whyOf` in `ui/src/updates.ts`. `whyOf` goes by the `kind` that `update.rs` sends next to `problem`, and reads the words only when an older window sends no `kind` (the unit test lists both). A copy that wasn't installed gets `kind: uninstalled` without a problem, and Settings then offers Get the installer; a build with nowhere to look sends no `kind` and gets no link. Being offline, a missing installer and a broken download are calm notes that stay in Settings. Only a failed install or a restart that didn't happen comes to the sidebar, once. Each failure offers one step: look again, or try the install again when the download is still there. A download shows in the sidebar only after somebody clicked Check now. Pictures of every state: `ui/test/update-looks.mjs` with `SHOTS=<folder>`; demo `?upd=<state>`.
- **Setup** gets `/S /UPDATE /R [/TRAY] /D=<folder>` and restarts Savrion, also when it changed nothing, except for unsafe folders and failed recovery. It leaves the reason as one word in `update/refused.txt` (`Tell` in `setup.nsi`, `because` in `update.rs`), and the next start says it once. A refusal waits for the window that started setup to be gone, because a second Savrion ends at once while the first is there. If setup already ended before Savrion quits, Savrion stays open and says why. A version that failed isn't tried by itself for a day.
- **Files change in this order:** all new ones in `.savrion-new`, a second name for all old ones in `.savrion-old`, then each moved over the old one, `savrion.exe` last. As long as `.savrion-new/savrion.exe` is there, the old version counts. `mend` (at each start) and setup itself put the old ones back. The list of files stands in `setup.nsi` (`Each`) and in `mend.rs`: change both.
- **`SAVRION_DATA` in setup** is only set while setup asks the engine something. A Savrion that inherits it thinks it's in a test.
- **`format.json`** in the data folder has a number and the version that wrote it. Raise `FORMAT` when an older Savrion would lose something that the new one writes. The older one then refuses, says so and changes nothing. Data without the file is number 1. `keep` also writes `format-copy.json` with the same text, first.
- **A damaged `format.json`** (`format::repair`, in `main.rs` after `engine.lock` and before the backup). Empty, zeros, cut off or not JSON: when the data says which format it has, the engine writes the marker again and says so in `engine.log`. `format-copy.json` says the number, if it's there; without it, only versions from before the copy kept the data, so at most 2. The list of tasks decides between 1 and 2: format 2 alone writes `scheduled`, `Task::send`, `Extra::removing` and a `schedule` in a queue; a list without any of them is something format 1 holds whole. Format 1 data then gets the usual backup. A copy with a newer number than this version's always stops it, whatever `format.json` says and also when that is gone; `keep` never writes over it. A lost `format.json` is what the copy says. Nothing is guessed when the copy is damaged too or can't be read, when the copy says 1 and the list holds format-2 rows, or when the list can't be read; neither when the marker is JSON with another shape (`{}`, `"1"`, `1.0`). Then the window says what to do, with Open data folder (`format::DAMAGED`, `connect` in `link.rs`).
- **Backup before a format change** (`crates/engine/src/backup.rs`). When `format::older` says the data has a lower number, the engine copies it, after taking `engine.lock` and before `Engine::open`, to `<data>-backup-<UTC date>` next to the data folder. It copies into `….partial`, syncs the files and renames the folder at the end. Leftover `.partial` folders are removed at the next start. `backup.json` inside says from which format, by which version and of which state (the `format.json` text, size and time of `list.jsonl`), plus the random id of the data folder (`<data>/backup-id`) and the user (uid, or SID on Windows). Only a real folder right in the data folder's parent, not a link or junction, owned by this user and with a plain `backup.json` that names this id and user counts as a backup or a leftover: only those are compared, rotated or removed. A `.partial` folder gets that mark before the copy starts. No new copy when the newest backup has the same state. The first backup of the change and the newest stay: a start that stopped after its backup and before the change can have written to the data, so only the first one has the bytes from before this version first ran. Left out: `accounts` (the agents' sign-in files: a restore needs a new sign-in), `ready`, `copies`, `snaps`, `mirrors`, `aside`, `trash`, `webview`, `browser`, `update`, locks, address and `engine.log`. A file or folder that disappears during the walk (such as `windows.json.new` after its rename) is skipped. Files are synced once, after the whole copy, before the rename. While it copies, the engine rewrites `backing-up.txt` every 5 s; while that is fresh, the window doesn't say the engine doesn't answer (`format::backing_up`, `say` in `link.rs`). With less free room than the copy plus 100 MB, or when the copy fails, the format stays and the engine stops. It writes why in `backup-needed.txt`, which the window shows (`connect` in `link.rs`), also after an earlier message, and in `engine.log`. Then the window starts no engine anymore, and closes with that message: opening Savrion again tries once more, so a failing copy isn't repeated every few seconds. Restore: [Go back to 0.1.0](guide/what-changed.md#go-back-to-010).
- **Tests.** `packaging/test-update.mjs` uses temporary data, an off-screen window, a pretend agent, a local update server and synthetic signing material. See [Installer and update limits](GAPS.md#installer-and-updates).

## Subagents

The code says helper, the screen says subagent. Orbit assigns planets from helper IDs in task creation order and resolves duplicate colours within groups of ten. Search and grouping preserve those assignments. The list puts questions first. Mixed tasks show only known launchers. Replay follows handoffs and checkpoints, without guessing from model names. The sidebar retains its regular status icons. Motion stops for hidden or offscreen icons and reduced motion.

- **The engine makes the list**, only from saved lines (`Subagents::add`), so it's the same in every window and after a restart. `subagents.read` gives it, and each change comes as `Change::Subagent`. The one with the higher `seq` counts. What an agent doesn't tell is None, and then the window shows nothing. There is no total and no percentage, because no agent says how much is left.
- `Task.subagents` is how many work now, `Task.asked_by` which one asks `Task.question`.
- **The chat isn't flooded**: the window reads it with `main` (without what subagents did, except their questions), and one subagent with `helper`. `Chat` in `store.ts` does both.
- **Background ones**: the turn ends at the agent's answer, but the task stays working while one works. When the last is done the engine waits 1.5 seconds, because the agent often goes on by itself then, and only after that counts the files and gives the task its last state.
- **Stop one**: `subagent.stop`, also ends those it started. Claude gets `stop_task`, Codex `turn/interrupt` on the thread of that one. `can_stop` is false when the agent can't, and then there is no button.
- **Not possible from outside**: a message to a running subagent. Claude Code has no call for it and Codex refuses it for its workers, so the window says that the agent passes it on.
- For trying it: with the fake agent a message with the word `subagents` (seven, one asks, one fails, two go on after the answer) or `fifty`. In the demo `?full&subagents`, `&fifty`, `&background`, `&subask`, `&nostop`, `&flood`. `node ui/test/subagents.mjs speed` measures fifty that all report.

## How much an agent may decide

- **Full access is the default**, also in an installation where nobody chose yet. The last choice counts for new tasks, and a project can have its own. `OnItsOwn` in the protocol is "Full access" on the screen.
- For adapters that report permission requests, the engine can respond automatically (`full_access`, `automatic` or `rule`) or wait for the user. Changes to the permission setting also apply to pending questions.
- Automatic evaluates recognised commands and asks when it cannot classify a step. This does not isolate a program or guarantee what that program will do.
- A saved rule matches the requested action, shell, inputs and selected file fingerprints. Changing those can trigger a new question. Only an explicit approval creates a rule.
- In the project folder, Automatic also asks about Git changes and changes to ignored files. Rules for a copy do not apply there.
- Merging and publishing have separate controls. Check the permissions of any automations you enable.

## Full access while nobody is there

- The first Full access warning appears before choosing a first task or continuing imported chats. A missing agent leaves the draft in place. Get Codex CLI opens the official installation guide. The ChatGPT desktop app alone is not treated as an installed standalone CLI.
- Full access can act without approval. Plan first waits for review. Check the task’s permission setting before approving a plan.
- An approved plan goes on with what the task was on before Plan first (`Extra.before_plan`, kept over a restart). A task that begins with Plan first gets it from the window (`after_plan` of `task.start` and `github.task`, `afterPlan` in first.tsx): the project's own, else the last choice, else Full access. An automation keeps it in `AutoPlan::after_plan`.
- A stricter setting cuts a step that runs and that it would have asked about. The turn ends, and the agent goes on in a new one, where it has to ask.
- **Deletion protection.** The readers in `commands/` classify recognised file operations without running them. `task/rescue.rs` asks `Ground::rescue` to preserve eligible files before a recognised deletion. If preservation fails, the engine can refuse the action and explain why. The chat offers Put Back through `step.rescued` and `held.back`. See [Known limitations](GAPS.md#how-much-an-agent-may-decide) before relying on recovery.
- **Our own files.** `crates/engine/src/own_data.rs` refuses edits and recognisable commands in Savrion's data folder, in every setting, before anything else is decided (`decide` in `task/allowed.rs`). With one line in `allowed.json` an agent could otherwise give itself permission. Copies of tasks, folders of chats, given files and what an agent keeps in another account (without its sign-in) stay open. It works out where a file really is, also for `\\.\`, shares of this computer, short names, `../..` and `/mnt/c` of a Linux here, and refuses an edit it can't work out. Its first lines say what gets past it.
- Savrion reads Codex shell commands as PowerShell on Windows and Bash on Unix. Explicitly identified PowerShell commands keep PowerShell rules on either system. File checks also depend on the operating system. For example, a quoted `*` can be a literal filename on Unix.
- `tests/ordinary.rs` and `tests/power_desk.rs` compare the classification with expected command behaviour in temporary test folders.
- **Choices**: `task/away.rs`. After a minute the agent hears that it decides itself (`question.waits` has the moment, `by` is `away`). A key or a click in the question stops that (`question.wait`), and `away.set` turns it off. The form of a tool gets no answer instead of an invented one.
- At the start the agent hears the same (`ALONE` in `crates/agents/src/lib.rs`). `SAVRION_FAKE_AWAY` gives the test agent another wait, in milliseconds. In the demo: `?full&away`.

## Safety guidance for contributors

- Run without administrator privileges. Commands can use the current account’s permissions. Approval rules and project copies do not provide a sandbox.
- Validate paths against the target folder before reading or writing. Account for the way each tool interprets a path. Ask when the result is ambiguous.
- Check again immediately before changing files. Stop if the task is still working or the state has changed.
- Show the full action and inputs before approval. Make hidden characters and additional lines clear.
- Keep secrets out of diagnostics. If masking fails, discard the affected text.
- Treat files, tool output and messages from other people as untrusted data. Quoting helps separate that content from instructions, but a model can still act on it.

## Chat and panel behaviour

- **Continuing after a merge.** `Extra.merged` stays true until `Git::renew` finishes, including after a restart. The next message refreshes the task copy before starting the agent. The chat reports how many files changed.
- **The panel on the right** has parts: `openTab('changes' | 'files' | 'term')` and `tabs` in `ui.ts`. To show a file of a task anywhere: `showFile(task, path, line?)`, then `openTab('files')`. `act.attach(text, name)` puts text as a file in the message; the terminal uses it.
- **Output of a terminal doesn't go through the store's drawing**: `hears` in `store.ts` hands it straight to its screen. `terms` has what `World::terms` says.
- **Where a task works** is asked of the window for pictures, Explorer and the editor: `Link::task_folder` in `apps/desktop/src/link.rs`, a folder of the user or the copy. The page only ever names the task and a path in it.
- For both tabs: `ui/test/panel.mjs` (`node test/panel.mjs preview` does one part), and in the demo `?manyfiles` (a folder with 100,000 files) and `?noshell`. `demo-panel.ts` is the pretend tree and shell.
- **What is finished keeps its place in the sidebar, and goes to Earlier overnight** (`away` in `works.ts`, one rule for merged, done and answered): another day, 8 hours later, and looked at. Never while it's open, never when it needs you or was stopped. A message puts it on top of its project (`byTop`). Overview's Done leaves it out too. Pin, later and archive belong in `away`.
- **A long project folds under Older** (`sidebarLines` in `side.tsx`): from 16 tasks on, a project shows its newest 12 and puts the rest under its own Older line, closed until you open it (`older:<project>` in the kept folds means open). A question, a failure, work in progress, a clash and the open task always stay in view. Two tasks of one clash stand indented under a "Both change the same lines" line; a clash whose tasks aren't both in an open project stays on top (`PairNav`). The list only draws the rows in view, and fades at an edge where there is more to scroll. Overview shows 99+ above 99. Unless you dragged it, the sidebar narrows below about 1100 wide (244 at 900). `test/search-sidebar.mjs` and the unit test of `useLines` cover it.
- **Search** (`palette.tsx`) finds tasks, what was said in chats (`said.find`), files of the project you are in (`files.find`, in the copy of the open task when it belongs there), projects, commands of that project (programs its agent started, Run the checks again, your own prompts, the skills its agents named), settings (`settingsIndex` in `settings.tsx`, read the first time you type) and actions. What you set once for a project isn't in its menu but on its page, and here by name: its checks, getting copies ready, finding its folder. Ctrl Enter does the second thing of a row: Open beside for a task or a place in a chat, Open in editor for a file. A prompt, a skill, a file without an open task and "Start a task" only fill the box of a new task.
- **Merge from the chat** (`ReadyActs` in `merge.tsx`) takes the list as it was when the agent was done, or as Review last showed it. Changed since: only Read the changes is offered. `test/merge.mjs` plays all of this.
- **Motion** (`tokens.css`, `DUR` in `ui.ts`, `motion.ts`, `motion.css`). Three durations (`--dur-1` 120 ms for hover, press and menus; `--dur-2` 200 ms for panels, pages, tabs, switches, toasts and what comes in; `--dur-3` 320 ms for what settles or is done) and two easings (`--ease` for everything that comes, goes or moves, `--ease-io` only for what breathes). Only transform and opacity move; hover colours may fade. What closes takes 170 ms on an even curve (`OUT` in `motion.ts`): with `--ease` most of it would be gone within three frames. Anything new that opens belongs in the table `out` there, also when it's drawn in `document.body`; `leave` keeps it for the eye only, without clicks or focus. A file taken out of the box is the one thing whose width moves, so that its neighbours close up (`test/goes.mjs`). Hover and press answer at once and only letting go fades (end of `style.css`). `motion.ts` watches what React changed: lines of the sidebar glide to their new place (it keeps each line's `offsetTop`, which doesn't change when the list scrolls), the ground of `.seg`, `.tabs` and `.pl-tabs` glides from the old choice, and a mark that stops working pops when it becomes Ready, Answered or Merged. While an agent works its "thinking" words breathe and the sun of the planet glows a little (`data-alive` on `<html>`), never on the battery, in a hidden window or with less motion. The light of the planet (`light.ts`) keeps its own slower times. Left on purpose: the toast slot's height (the chat above it follows), the overview's own curves (`overview.tsx`), the height of kept-aside messages (`recovery.css`), the code box's Show more and the width of small progress bars. When motion is turned off, here or in Windows, what still moves stands in its place at the next frame (`calmed`). `test/motion-feel.mjs` measures every key movement frame by frame (normal and 4x slower processor), names layout shifts and movements of anything but transform and opacity, and with `RECORD=<folder>` keeps a GIF of each.
- **Staying at the end** (`List` in `chat.tsx`, `follow.ts`). Your own message always goes to the end. From there only you let go: `hands` knows the wheel, a finger, the scrollbar, keys and focus, and a scroll the browser made itself because the page was shorter for a moment doesn't count. Opening something holds its first line for a moment, after which the end takes hold again when it's still in view. `Glide` moves what was in view to its new place, one animation on top of the real place, so the length of the page never changes by it. Moves up to 40 px happen at once, so that Undo doesn't slide away from the mouse, with one exception: words an agent writes now (each new line glides up, added on top of what still moves, so the curve never restarts). A new message of yours settles into its place (it starts at 40% and 6 px lower). What you fold yourself is moved by `motion.ts` only, which keeps the line you pressed in its place: both at once moved the chat twice. `test/follow.mjs` writes down on every frame where the last row is. With `LATE=<folder>` every browser test that waited too long leaves a picture there.
- **Coming back to a chat.** Left higher up, it opens at that place. Left at its end, `ends` keeps its last row, how much of it you saw and your last message. When more came than fits in the view, it opens where the new part begins (`land`), with Latest as the way down. Otherwise it opens at its end. While you look at a chat it still follows its end, also when the window is behind another one. After a restart this works when that row is among the 300 newest events; if not, the chat opens at its end. `test/chat-news.mjs` covers it.
- **Files that come later** may not move the chat. `piece(load, room)` keeps the place of the panel and the line above the box until their file is there, and `pieces` in `main.tsx` are read before a chat opens: a new card in the chat belongs in that list. `useThere` keeps the chat as it was when a question comes before its card can be drawn. `p.slow(/file/)` in `edge.mjs` holds a file back.
- **A chat that is loading** (`Ghosts` in `chat-parts.ts`, `SOON` in `ui.ts`). The old screen stays for at most 200 ms after the press. Then the new chat opens with its title and grey lines, first while its files are read and then while its words are. Both count from the press (`Chat.asked`), so they don't blink in between, and a quick chat never shows them. `test/chat-loading.mjs` covers it.
- **Long chats** use the message index to give only the first row special spacing. When earlier rows scroll out of the rendered list, the next message keeps its height.
- **Code in answers** (`codebox.tsx`, read with the colours right after the start; `codeshape.ts` decides what a block is). The file comes only from what the agent wrote: after the marks (```` ```ts title="a.ts" ````, ```` ```ts:a.ts ````, ```` ```a.ts ````), from the `---`/`+++` lines of a change, or a first line that is only a name (`# scripts/seed.py`, then not drawn twice). A change counts the lines of each side from its `@@` parts. Numbers and the + and − marks are CSS (`data-n` and `::before`), so selecting and copying give only the code. Commands and output (`sh`, `console`, no language) get no numbers. More than 22 lines fold to 16 and grow open with `move`. Right click: Copy the code, Ask about this code. Selected text anywhere in a chat gets "Ask about this" and Copy above it (`chat-history.tsx`), which quotes it in the box with `act.quote`. `test/chat-code.mjs` plays all of it on `?full&codes`; `test/code-speed.mjs` measures a long chat full of code (`?many&codes`).
- **Keys of rows** have a colon (`m:12`), so that they can't be the same as the id an agent gave its answer.
- **Width.** `--wide` (code, tables, changes), `--row` (the rows) and `--box` (message box, dock) stand on `.chat`, `--box` also on `.start`. With `normal` they grow with the room from 676 to 820rem and text to 680rem, `narrow` is what normal used to be, `full` takes everything.
- **You get what you saw.** A merge, an Allow or an Undo is for exactly the state or step on the screen. If it changed, say so and show it again.
- **The question shows everything.** The change itself, and every input of the step, also ones we don't know.
- **Stop works in every state**, also when the task looks finished. Nothing of an agent goes on after its turn, except a program that the user can open and stop: see "What an agent started goes on".
- **One place judges paths.** Two judges that must agree will one day not agree.
- Include regression tests when fixing a safety issue. Use simulated services and temporary projects.

### Starting from a GitHub issue

The editor keeps custom points separate from the issue text. Rewriting a point requires approval again after an edit. A rejected shortcut leaves Start available. Before creating a new task the engine checks the current account, repository, issue or pull request and saved text against the review held in memory. A successful start uses that review once.

For an existing chat, the task worker checks that the issue or pull request belongs to that task. It runs the GitHub checks in the background. The current commit is checked separately because the pull request page can be stale. The worker checks the chat and quoted file again before accepting the message. A rejected local send can reuse the preview after a fresh check.

### Opening old chats

At the start the task list reads no chat file: see the store section. Until a chat is checked, the window can get a number of its last event that is a few events behind: when the index was thrown away, or the engine stopped just after saving an event. `Store::tasks`, which tests use, works as follows. When the event index needs rebuilding, the task list reads completed chat files one at a time and closes them. A partial last line goes through the normal repair path. The file stays authoritative. When the event index is empty, the first listing groups up to 128 chats per database transaction. Any group that cannot be indexed falls back to checking each chat separately. For 128 or more tasks, up to four readers overlap file opens while a single writer updates the database. A bounded queue keeps only four waiting files.

## Plan gauges

`Gauge` in `ui/src/kit/gauge.tsx`, styled in `gauge.css`, is the plan ring in the sidebar. It sits apart from the task marks (`Mark` in `kit.tsx`), so it can be kept or dropped by itself. Its arc has a round end on a soft gradient track. The colour is the accent, amber from 85% like the bar in Usage, and moves to red from 88% to 100%. A new number fills in over 650 ms. Pointing shows the percentage and the time until the plan starts again (`usagePeek`). When an agent with a plan has no current number (`unknownWhy` in `usage.ts`), the row stays with a grey dash and Not known. The reason is either before its first answer or after a reset that has no new number yet. `?marks` and `?use=0,40,85,100,x` in demo mode show every task state and ring. `ui/test/status-shots.mjs` takes the pictures.
