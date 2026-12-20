# Savrion: for every agent that works here

Savrion is a fast, light desktop app for Windows that runs coding agents (Claude Code, Codex and others) side by side. Rust engine (`crates/`), Tauri 2 window (`apps/desktop`), React 19 + TypeScript + plain CSS (`ui/`). It was called Astrion until 16 December 2026; the project folder can still have that name.

## Read first
1. `notes/HANDOFF.md`, if it's there: where the work stands now, what is next, what to be careful with. `notes/` is kept out of Git, so search tools such as `rg` skip it: open it by its path. If available, read `notes/DECISIONS.md` for product choices and `notes/ROADMAP.md` for priorities. Distinguish the published release from local work and prototypes.
2. `docs/PARTS.md`: how the parts talk, and what the tests taught. Long: search the heading you need.
3. `docs/GAPS.md`: what is missing or still untested. `docs/RELEASE.md`: making a release. Local history, if available, is in `notes/ROUNDS.md`.

## Build and test
```
npm --prefix ui install
npm --prefix ui run build                           # before every cargo build
cargo build --release -j 4 -p engine -p savrion      # about 7 minutes
cargo test -p <crate> <name>                         # only what you touched
npm --prefix ui test                                 # unit tests of the interface
cd ui && npx tsc                                     # types
```
- Click tests: `npx vite build --mode demo --outDir node_modules/.demo-look --emptyOutDir` in `ui`, then `SAVRION_DEMO=<that folder> node ui/test/<name>.mjs`.
- The real window, off screen, with a pretend agent: `node ui/test/window/agent.mjs "<target/release>"`.
- Engine and window understand `SAVRION_DATA=<folder>` (own data), `SAVRION_POS=-6000,60` (off screen) and `--fake` (pretend agent).

## Light and fast
This is a feature, not a later clean-up. These are goals: measure before and after a change that could touch them, and say it when one gets worse.

| What | Goal |
| --- | --- |
| Open the app, ready to type | 1 second |
| Switch between tasks | 50 ms |
| Memory of the app when idle | 200 MB (about 245 MB on 16 December 2026) |
| Processor when nothing runs | under 0.5% |
| Installer | 40 MB at most (9.4 MB on 16 December 2026) |
| With 5,000 old tasks | as fast as with 5 |

Draw only what can be seen. Nothing on a timer when an event can start it. Load heavy parts when they're first used. No new library when a few lines do the same.

## Rules
- Never open a window or terminal on the user's screen in a test. Every process starts through the shared function of the crate (`CREATE_NO_WINDOW`), browsers run headless.
- Never stop programs by name, only what you started, by its id. The user may have Savrion open: leave it and `%LOCALAPPDATA%\Savrion` alone.
- Tests use the pretend agent and no AI usage. Don't read or print tokens or sign-in files. Don't touch `~/.claude`, `~/.codex`, WSL or the global Git settings.
- Commit, push and publish only when the user asks for it.
- `ui/src/protocol.ts` is made from `crates/protocol`; don't edit it by hand.
- The first interface script stays under 150 KB gzipped. New screens load when they open.
- Use what is in `ui/src/kit` and `ui/src/style.css`; no interface libraries. No outlined frames, no orange text, real brand colours for logos, plain short English that a non-programmer understands.
- A limit exists only when the user sets one. Texts say what is true now, no "always" or "never".
- Say honestly what is untested. Put gaps in `docs/GAPS.md`, how things work in `docs/PARTS.md`, and where you stopped in `notes/HANDOFF.md`.
