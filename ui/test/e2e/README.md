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

A failed flow leaves `ui/test/e2e/out/<flow>.png` and `<flow>.txt`. The picture is the off-screen window, taken with `PrintWindow`; the text is what the page said. Set `E2E_OUT` to put them elsewhere.

## Flows

| File | Flow | What it proves |
| --- | --- | --- |
| `basics.mjs` | first start | An empty data folder opens on the start screen with a box and the agents, gets format 2 and no backup, and a chat without a folder answers. |
| | new task with a folder, streamed | A folder added as a project; the answer grows on screen while it streams; the edit is in the folder. |
| | stop | Stop ends the turn and nothing more happens; Continue finishes it. |
| | two agents at once | Two tasks, one with the test agent and one with the Claude stand-in, work at the same time, each in its own chat. |
| `asks.mjs` | approval under Ask me | The command is allowed once and runs. Later changes are declined, and the file stays as it was. |
| | ACP agent that refuses an asking mode | `pretend-acp --stubborn` refuses every mode switch. Under Ask me the task fails with that reason, the message stays queued and nothing runs; under Full access it answers. |
| `recovery.mjs` | recovery after the engine is killed | Killed while the agent works: a new engine notes the stop and the card offers Continue. Killed while a message is on its way (the engine is suspended first): the card says it couldn't send because Savrion restarted, and Retry sends it exactly once. |
| | data of 0.1.0 is backed up | A real chat, then `format.json` is set back to `{"format":1,"by":"0.1.0"}` while the window is held. The restarted engine makes `data-backup-…` with `backup.json`, raises the format to 2, and the chat is still there. |
| `review.mjs` | review: comment, then Send back | A task in its own copy. A comment on a changed line reaches the agent with the line and its code, and the agent acts on it. |
| | merge, then undo | Undo during the 10 seconds before a merge leaves the repository alone. Merge now commits the change. |
| `autos.mjs` | automation fires | An automation made in the window, with the engine's pretend clock (`SAVRION_FAKE_CLOCK`) moved past 08:00. It starts one task, which finishes, and the run is kept. |

Not covered: one message to two agents at once. Savrion has no such feature on 21 December 2026 (`task.start` takes one agent), so "two agents at once" runs two tasks side by side instead.

## Rules for new flows

- Use only what the test started: processes by their id (`w.engines()`, `w.pid`), never by name. Leave the user's Savrion, `%LOCALAPPDATA%\Savrion`, `~/.claude` and `~/.codex` alone.
- Nothing may appear on the screen. Folder pickers are native dialogs, so flows add projects with the engine's `project.add` command (`t.folder`).
- Wait for something (`t.until` on the page, `t.wait` on the disk) rather than for a time. A card ignores clicks for 600 ms after it appears.
