# End-to-end flows

These drive the real window (`savrion.exe`) and the real engine (`savrion-engine.exe`), with the pretend agents and no AI usage. Every flow gets a fresh temporary `SAVRION_DATA` and its own copy of the programs. The window stays off screen (`SAVRION_POS=-6000,60`). Native dialogs are written to `outside.txt` and never shown. The tests talk to the page over the WebView2 debugging port (`ui/test/window/kit.mjs`).

## Run

```
npm --prefix ui run build
cargo build --release -p engine -p savrion
cargo build --release -p agents --example pretend-acp
node ui/test/e2e/run.mjs target/release                 # all flows
node ui/test/e2e/run.mjs target/release merge stop      # flows whose name contains one of these words
```

`pretend-acp.exe` is looked for next to `savrion.exe` and in its `examples` folder. You need Python with `psutil` and `Pillow` (`ui/test/window/look.py`) and Git.

Every flow has its own time limit (`limit`, else 5 minutes). A failed one leaves `ui/test/e2e/out/<flow>.png` and `<flow>.txt`, and the logs of the window and the engine (`<flow>.window.txt`, `.engine.log`, `.outside.txt`). The picture is the off-screen window, taken with `PrintWindow`; the text is what the page said. Set `E2E_OUT` to put them elsewhere.

## Flows

| File | Flow | What it proves |
| --- | --- | --- |
| `basics.mjs` | first start | An empty data folder opens on the start screen with a box and the agents, gets format 2 and no backup, and a chat without a folder answers. |
| | new task with a folder, streamed | A folder added as a project; the answer grows on screen while it streams; the edit is in the folder. |
| | stop | Stop ends the turn and nothing more happens; Continue finishes it. |
| | two agents at once | Two tasks, one with the test agent and one with the Claude stand-in, work at the same time, each in its own chat. |
| `stays.mjs` | the box, its buttons and the sidebar stay | From Enter on a first message to the first word, without a folder and in a project, every frame has the message box, its buttons, the sidebar and the buttons of the window. Away for more than 100 ms is red, with a picture of that moment. |
| `asks.mjs` | approval under Ask me | The command is allowed once and runs. Later changes are declined, and the file stays as it was. |
| | ACP agent that refuses an asking mode | `pretend-acp --stubborn` refuses every mode switch. Under Ask me the task fails with that reason, the message stays queued and nothing runs; under Full access it answers. |
| `recovery.mjs` | recovery after the engine is killed | Killed while the agent works: a new engine notes the stop and the card offers Continue. Killed while a message is on its way (the engine is suspended first): the card says it couldn't send because Savrion restarted, and Retry sends it exactly once. |
| | data of 0.1.0 is backed up | A real chat, then `format.json` is set back to `{"format":1,"by":"0.1.0"}` while the window is held. The restarted engine makes `data-backup-…` with `backup.json`, raises the format to 2, and the chat is still there. |
| `review.mjs` | review: comment, then Send back | A task in its own copy. A comment on a changed line reaches the agent with the line and its code, and the agent acts on it. |
| | merge, then undo | Undo during the 10 seconds before a merge leaves the repository alone. Merge now commits the change. |
| `autos.mjs` | automation fires | An automation made in the window, with the engine's pretend clock (`SAVRION_FAKE_CLOCK`) moved past 08:00. It starts one task, which finishes, and the run is kept. |

### On Mac and Linux too

The workflow **Real window** (`.github/workflows/real-window.yml`) runs by hand on the default branch, or with a push to `test/next`. Its part `core` runs everything above on a Mac and on Linux. Its part `systems` is for what only those two have: `mac-linux-page.mjs`, `mac-linux-desktop.mjs`, `mac-linux-engine.mjs` and `browser.mjs`. A file of these that isn't there yet is passed over. Its part `features` has the flows below, on all three systems.

With `E2E_KEEP=1`, as there, a flow that goes well leaves its picture (`<flow>.png`), its text (`<flow>.txt`) and on Mac and Linux the whole screen (`<flow>.screen.png`) too. They are the files `real-window-<part>-<system>-<attempt>` of the run.

These run with `--only`. On Mac and Linux they refuse to run anywhere else, because WebKit draws nothing in a window that nobody can see, so there the window is on the screen of the runner.

| File | Flow | What it proves |
| --- | --- | --- |
| `files.mjs` | a PDF beside the chat | Its pages are really drawn (by their colours in a picture of the window), pages and finding work, and when the agent replaces the file the new one is there at the same page. |
| | a sound and a film | Both play and jump ahead. |
| | a web page that can reach nothing | With everything off nobody connects to a listener on this computer, whatever the page tries. Windows: with scripts nothing is asked there, a page that goes elsewhere or never ends is closed, and a PDF after it works. Mac and Linux: only **Open in your browser**. With the internet on, it does arrive. |
| | an Office file and a picture | A Word file, a sheet and a PNG. |
| `visuals.mjs` | charts and visuals in an answer | Bars, a line, a drawing and a visual are drawn. Two broken ones say why and are their code. |
| `frames.mjs` | which frames can give a command | Says for each frame what it has of Tauri's start scripts (on the page of the run too). Fails when a frame has the way to send a command, when a page with scripts can read the key, or when it gets any command through. |
| `edits.mjs` | change a file and save it, with a clash | Another program changes the file meanwhile: nothing is written over before you choose, and both choices do what they say. |
| | switch branches | Another branch, a new one, and one that Git refuses, in a temporary repository. |
| `paid.mjs` | a question on the side | It knows the chat, changes nothing, and the chat doesn't hear of it. |
| | another agent looks at the changes | Its list, and **Fix this**. |
| | a paid request asks first | The made-up key goes to the real key store and nowhere else, the pretend service hears nothing before the yes or after a no, and the key is gone at the end. |
| `speak.mjs` | no button to speak without its program | |
| | speak a message | From a made-up microphone to words in the box, with a pretend recogniser. On Windows the test tells the page that there is a microphone, because the runner has none. |
| `mac-linux-desktop.mjs` | the buttons of a Mac, 1100 and 620 wide | Three native buttons in the middle of our bar, nothing of the page under them, also with the sidebar away, zoomed and in a chat. Keeps pictures of the whole screen. |
| | dragging by the bar, a double click on it, and full screen on a Mac | Three flows. The first two use the real mouse of the machine. Not passed yet, see docs/GAPS.md. |
| | a page that crashes comes back with its draft | The program of WebKit is ended: the page is back with the text. The fourth time within two minutes the plain page says so. |
| | quitting at once keeps the draft | Mac: what Quit in the Dock sends. Linux: an ordinary start, where closing the last window without a tray quits. |
| | Quit in the Dock asks when an agent works | Mac only. The window stays, and quits when the agent is done. |
| | a data folder that others can write in says why | |
| `mac-linux-engine.mjs` | programs of the user's own shell are found | Mac and Linux. Savrion starts with the short PATH of the Dock, and a home folder whose shell settings add a folder. The agent's command stands only there. |
| | a shell that never ends doesn't hold up the window | The same with settings that hang. |
| | awake while an agent works | A Mac: `pmset` lists it during the turn and not after. Linux: a pretend `systemd-inhibit` writes it down. |
| `update.mjs` | an update keeps chats, settings and drafts | The programs of 0.1.1 make them, and those of this version find them. `SAVRION_OLD` names the folder with the old ones. |

| `mac-linux-page.mjs` | the page in WebKit | Mac and Linux only. The box grows with ten lines and becomes small again; buttons can't be selected and an answer can; no text says Ctrl on a Mac or Explorer anywhere; a right click in a chat opens our menu, once. |
| | the menu of a text box | A right click in the box opens no menu of the page. On Linux WebKit's own one is on the picture of the screen. |
| `mac-typed.mjs` | what you type on a Mac stays as you type it | Mac only, with real keys. Quotes, two dashes and three dots stay as they are in the message box, in a `.txt` and in a `README.md` that are saved, and when they are pasted. A text replacement of your own still works. |

They need `pretend-services` and `pretend-dictation` next to `savrion`. How the page is driven: WebView2's debugging port on Windows, `WebKitWebDriver` on Linux, and on a Mac a small library that is loaded into our own copy of the program (`ui/test/window/mac-drive.m`), because WKWebView has nothing for it. Both give the window the focus first. When a Mac doesn't, the test tells the page that it has it and says so. On a Mac clicks and keys are events in the page and not those of the system, and what a page keeps stands in a store of its own for each flow. `things.test.mjs` tries the drivers and the tools without a window.

Not covered: one message to two agents at once. Savrion has no such feature on 21 December 2026 (`task.start` takes one agent), so "two agents at once" runs two tasks side by side instead.

## Rules for new flows

- Use only what the test started: processes by their id (`w.engines()`, `w.pid`), never by name. Leave the user's Savrion, `%LOCALAPPDATA%\Savrion`, `~/.claude` and `~/.codex` alone.
- Nothing may appear on the screen. Folder pickers are native dialogs, so flows add projects with the engine's `project.add` command (`t.folder`).
- Wait for something (`t.until` on the page, `t.wait` on the disk) rather than for a time. A card ignores clicks for 600 ms after it appears.
