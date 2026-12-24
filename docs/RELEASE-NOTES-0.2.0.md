# Savrion 0.2.0

You can now do more without leaving Savrion: read a PDF, Word file or web page beside the chat, fix a line in a text file yourself, and switch branches. You can also ask a second agent to look for mistakes, or ask a question on the side while the first one keeps working. Claude Code and Codex now stay up to date by themselves, and Mac and Linux get many repairs.

**Do you have 0.1.1 on a Mac or Linux?** Please download 0.2.0 again yourself, from the list below. In 0.1.1 the page was drawn far too large, so its update button may be out of reach. Your chats and settings stay.

Everyone else gets 0.2.0 through Savrion’s own update. It doesn’t restart by itself while an agent works. A `.deb` copy asks for your computer’s password first. Still on 0.1.0? [Read this before you upgrade](https://github.com/savrion-app/savrion/blob/main/docs/guide/what-changed.md#before-you-upgrade-from-010).

## What’s new since 0.1.3

- **Files beside the chat.** Open PDF, Word, Excel, PowerPoint, pictures, web pages, film and sound next to your chat. Word and PowerPoint show the text, not the layout. Web pages open with scripts and internet off.
- **Change a text file yourself.** Open it in **Files**, choose the pencil, then **Save**. If an agent changed the same file meanwhile, Savrion asks which text to keep.
- **Branches.** The line under the message box shows the branch in your folder. Open another one or make a new one there. Savrion refuses when you could lose work, and says why.
- **Get a second opinion.** Let another agent look for mistakes in the changes. It gives a list and changes nothing. **Fix this** sends a point to the agent of the task.
- **Ask on the side.** Ask a question about a chat while Claude Code or Codex goes on. The chat itself doesn’t hear of it.
- **No internet?** Your message waits in the chat and goes when you’re online again, as long as Savrion runs. **Send anyway** is beside it.
- **Another agent from the model menu.** Choose one there to hand the chat over.
- **Calmer menus.** Settings has nine pages instead of fifteen. **Review** is now called **Read the changes**. MCP servers are now called **Apps**, under **Plugins**.

A second opinion and a question on the side use your agent’s plan.

## Claude Code and Codex stay up to date

Savrion asks npm once a day which version is newest. If there is a newer one, it runs the agent’s own update command, but only when nothing on your computer works with that agent. If the new version doesn’t start, the old one comes back.

This happens while Savrion is open, and for about a minute after its last window closes. It doesn’t happen after you quit Savrion. It works for agents installed with their own installer or npm. For other ways, Savrion only tells you that a new version is out.

It’s on by default. Turn it off in **Settings → Agents and models**.

## What works differently

- **Codex can search the web** with **Full access** and **Automatic**. With **Ask me** and **Plan first** it can’t.
- **Aider** doesn’t start in a project with settings that Savrion doesn’t accept from a project. The message names the file and, where it can, the line.
- **A command** such as `/review` that you send together with an issue, a file’s text or a page note can reach the agent as ordinary words. Send the command alone to run it.
- **An automation** with such a command gives the agent ordinary words when it starts at news on GitHub, at changed files or after another task, or when a command of yours looks first. Started at a time or by hand, with nothing added, it still runs the command. This goes for every agent.

## Repaired

- **All systems:** an agent that keeps crashing at the start is no longer started again and again. After three times Savrion stops and offers **Try again**.
- **Windows:** when setup refuses an update, Savrion opens again in most cases and says why.
- **Mac and Linux:** after an update, the new window could go on with the old version’s engine. Now the new engine takes over once your agents are done.
- **Linux:** if Savrion’s engine crashes, the next start ends the agents that it left running.
- **Linux:** Savrion now also starts on Ubuntu 22.04 and Debian 12. There is an `.rpm` for Fedora.
- **Edited messages:** what you change in an earlier message is kept until you send or cancel it, also after a restart.
- **Undo:** it now also brings back most of an agent’s edits when the clock of your computer or of a network drive is wrong. When Savrion can’t tell who changed a file, it leaves the file as it is and names it.
- **Plan first:** you see Claude’s newest plan before Savrion asks if it can start. If no plan came with the question, you can ask for it again.
- **Your choice of agent:** a message goes to the agent you picked, also when Savrion is still looking for it after the start.
- **Delete commands with `~` in quotes:** in Bash, `rm -rf "~/old"` means a folder inside your project. Savrion took it for the one in your user folder and moved that one aside. Undo could bring it back. Now Savrion takes the right one.
- **Links in answers:** a link whose address comes later in the answer works at once.
- **Search:** a click on the question under a chat’s name opens that chat.
- **Windows:** Savrion finds an old Codex from npm and says that it’s too old. It used to say “Not installed”.
- **Linux:** Settings says how your copy gets a new version. A `.deb` waits for the Restart button. An `.rpm` you install yourself.
- **Linux:** opening many chats no longer fills the memory.
- **Frozen window:** the window no longer freezes when you scroll up while a message waits. This repair is also in 0.1.3.
- **A new agent:** when you come back to Savrion after installing one, it looks again within ten seconds, also after a quick install.
- **An old Git:** Savrion says which Git it found and what to do on your system. Apple’s own Git on a Mac can be too old, such as 2.39.5. Savrion then gives the command to install a newer one with Homebrew.
- **Mac and Linux:** Savrion takes a file name that begins with a colon as a plain name.
- **Mac:** Savrion still needs macOS 13.3 or newer. On an older Mac it now says so before it changes anything.
- **Sidebar:** a new chat that waits for its agent no longer shows twice for a moment.

## Download

| Your system | File |
| --- | --- |
| Windows 10 (1809) or newer, x64 | `Savrion-0.2.0-setup.exe` |
| Mac with Apple Silicon, macOS 13.3 or newer | `Savrion-macos-arm64.dmg` |
| Mac with Intel, macOS 13.3 or newer | `Savrion-macos-x64.dmg` |
| Ubuntu 22.04, Debian 12, or newer, x64 | `savrion_0.2.0_amd64.deb` |
| Fedora, x64 | `savrion-0.2.0-1.x86_64.rpm` (doesn’t update itself) |
| Linux without installing, x64 | `Savrion-linux-x64.AppImage` |

You don’t need the other files. Savrion’s updater and the Mac install script use them.

### Windows

Windows may say that the publisher is unknown, because the installer isn’t signed for Windows yet. Check the file name, then choose **More info** and **Run anyway**.

### Mac

**This version needs macOS 13.3 or newer.**

The app isn’t signed by Apple, so the first time takes a few more steps:

1. Drag Savrion to **Applications** and double-click it. macOS refuses. Choose **Done**.
2. Open **System Settings → Privacy & Security**, scroll down and choose **Open Anyway** next to Savrion. Enter your password.
3. Choose **Open**. After this it opens normally.

### Git

Projects and Undo need Git 2.45.1 or newer. The Git of Ubuntu 24.04 works too, once its updates are installed. A chat without a folder works without Git.

The Git that comes with Ubuntu 22.04 and Debian 12 is too old. To get a newer one:

- **Ubuntu 22.04:** `sudo add-apt-repository ppa:git-core/ppa && sudo apt update && sudo apt install git`
- **Debian 12:** Git’s own site has no ready package with a newer version, so [build it from source](https://git-scm.com/install/source).

## Good to know

- Mac and Linux are still a preview. We tested on GitHub’s machines, not on people’s own computers.
- The new features were tested with pretend agents, on Windows and Linux. They haven’t been tried on a Mac yet. The updates of Claude Code and Codex were tested with the real programs on Windows, Linux and an Intel Mac.
- The built-in browser tab works on Windows only.

Please [report what you find](https://github.com/savrion-app/savrion/issues). More detail: [what changed](https://github.com/savrion-app/savrion/blob/main/docs/guide/what-changed.md) and [known limitations](https://github.com/savrion-app/savrion/blob/main/docs/GAPS.md).

## Check your download

Every file has a SHA-256 in `SHA256SUMS.txt` on this release. Each system also has signed lists that Savrion’s updater checks.
