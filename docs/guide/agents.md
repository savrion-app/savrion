# Set up a coding agent

Start with **Claude Code** or **Codex CLI**: Savrion has them built in. If the agent in the message box still needs installing or a sign-in, one line on the box says so, with one button. **Other agents** lists the rest, and **What each needs** compares installation, sign-in, models and payment. **Settings → Agents and models** shows every agent with its state. Already have one? Choose **Check again**, then try a [first task](start.md).

Savrion uses the agent installed on your computer. Each provider sets its own account requirements, prices and limits. **Full access** is selected at first start. Choose **Ask me** and try a spare folder without secrets. An agent can run commands outside the folder.

## How well each agent is supported

| Agent | Support |
| --- | --- |
| Claude Code, Codex CLI | Built in |
| OpenCode, Goose, Qwen Code, Kimi Code, Mistral Vibe, Cline, Aider | Supported on Windows and Linux |
| All others on this page | Experimental |

**Supported** means that we ran the agent for real through Savrion on GitHub’s Windows and Linux machines, in December 2026. It wrote a file, was refused a step, was stopped halfway and went on. All but Aider also ran commands with permission. With Aider we only tried editing files. The model was a small local one. We haven’t tried each maker’s own models or paid plans, and the tests on a Mac didn’t finish. We used OpenCode 1.19.6, Goose 1.64.0, Qwen Code 0.30.9, Kimi Code 2.10.1, Mistral Vibe 3.2.7, Cline 3.0.77 and Aider 0.86.2.

The app shows the label **Experimental** beside an agent that hasn’t passed our tests on your system.

## Claude Code or Codex CLI

These steps are for Windows. On Mac and Linux, follow the provider’s own instructions and use your terminal instead of PowerShell.

1. Follow the instructions for [Claude Code](https://code.claude.com/docs/en/setup#install-claude-code) or [Codex CLI](https://learn.chatgpt.com/docs/codex/cli#getting-started). Install the command-line program. The desktop chat app alone may leave Savrion unable to find it.
2. Select **Check again** in Savrion. Follow the sign-in instructions beside the agent. If the agent asks you to sign in during your first task, follow its prompt.
3. If the agent is still missing, open a fresh PowerShell window and run `claude --version` or `codex --version`. If Windows can’t find it, check the provider’s installation instructions. If it prints a version, return to **Settings → Agents and models** and check again.

**What it costs.** Claude Code needs a paid Claude plan or an API account in the Claude Console. The free Claude plan doesn’t include it. The sign-in button in Savrion is for a plan. For an API account, run `claude auth login --console` in a terminal and choose **Check again**. We haven’t tried that with a real API account.

### Staying up to date

Savrion keeps Claude Code and Codex CLI up to date. Once a day it asks npm for the newest version, and runs the agent’s own update command when nothing on your computer works with that agent. This happens while Savrion is open and for about a minute after its last window closes, not after you quit it. If the new version doesn’t start, the old one comes back. Turn it off in **Settings → Agents and models**.

It does this for the agent’s own installer and for npm. If you installed it another way, such as with WinGet or Homebrew, Savrion only says that a newer version is out.

## OpenCode

**Supported on Windows and Linux.** Tested with OpenCode 1.19.6 and a local model in Ollama. We haven’t tried LM Studio or a paid provider.

1. Install the [OpenCode command-line program](https://opencode.ai/docs/) for Windows. Check that `opencode --version` works in PowerShell.
2. Set up your [provider](https://opencode.ai/docs/providers/) in OpenCode. For a provider that needs sign-in, follow its instructions in OpenCode. For a local model, use the steps below.
3. In Savrion, open **Settings → Agents and models → More agents**. Choose **Check again** if needed, then switch on the existing **OpenCode** entry. Savrion starts [OpenCode’s agent connection](https://opencode.ai/docs/cli/acp/) for you.
4. Choose a model beside OpenCode for new tasks. **Set in OpenCode** lets OpenCode choose. Check the agent and model in the message box before you send.

### Local models with Ollama or LM Studio

OpenCode connects to the model running on your computer. Pick **one** of these servers and a downloaded model that supports calling tools, which the agent needs to read and edit files.

| Server | What to do |
| --- | --- |
| [Ollama for Windows](https://docs.ollama.com/windows) | Start Ollama and download a local model. Run [`ollama ls`](https://docs.ollama.com/cli) in PowerShell to check the model name. The usual local address is `http://localhost:11434`. |
| [LM Studio](https://lmstudio.ai/docs/developer/core/server) | Load your model. In **Developer**, choose **Start server** and keep it on this computer only. OpenCode normally looks for `http://127.0.0.1:1234/v1`. |

1. Leave the server running. Open `opencode` in PowerShell and type `/models`. Look for your model under the correct local provider. If it’s missing, check [OpenCode’s provider settings](https://opencode.ai/docs/providers/) for your version and server address.
2. If you need to save settings, use [OpenCode’s user configuration](https://opencode.ai/docs/config/), usually `~/.config/opencode/opencode.json`. Savrion disables project-level OpenCode settings. A selection made with [`/models`](https://opencode.ai/docs/models/) can apply to just that session. [`ollama launch opencode`](https://docs.ollama.com/integrations/opencode) can also use temporary settings.
3. In Savrion, check again and select the local model explicitly under **OpenCode**. If it’s missing, run `opencode models --verbose` in PowerShell. Savrion uses this command to find models and filters out those marked as unable to call tools. If your version doesn’t recognize the command, Savrion may be unable to list your models.

**Check the provider before sharing code.** If the local model isn’t listed, stop and check the setup. Choosing a local model doesn’t prevent the agent, its tools or other services from using the internet.

## Agents found on this computer

Savrion knows the agents below by name. Open **Settings → Agents and models → More agents**. Each one whose program is installed appears there with a switch. Some may be under **more found on this computer**. To find them, Savrion only looks for the program name in the folders where your system keeps programs. It starts nothing until you turn the switch on. Then it starts the agent under your own account to check the connection, and the agent may create an empty chat. Install and sign in with the agent's own instructions first. **Check again** looks once more.

| Agent | Command Savrion uses | Asks before each step |
| --- | --- | --- |
| [Copilot CLI](https://docs.github.com/en/copilot/reference/acp-server) | `copilot --acp --stdio` | Yes |
| [Antigravity](https://antigravity.google/docs/cli/acp/) | `agy acp` | Yes |
| [Gemini CLI](https://geminicli.com/docs/cli/acp-mode/) (legacy) | `gemini --acp` | Yes |
| [Cursor CLI](https://cursor.com/cli) (legacy) | `cursor-agent acp` | Yes |
| [Grok Build](https://docs.grok.com/build/cli/headless-scripting) | `grok agent stdio` | Not confirmed |
| [Qwen Code](https://qwenlm.github.io/qwen-code-docs/en/users/integration-zed) | `qwen --acp` | Yes, except commands that only look, such as `ls` |
| [Kimi Code](https://www.kimi.com/code/docs/en/kimi-code-cli/reference/kimi-acp) | `kimi acp` | Yes |
| [Kiro CLI](https://kiro.dev/docs/cli/acp/) | `kiro-cli acp` | Yes |
| [Cline CLI](https://docs.cline.bot/cline-cli/acp-editor-integrations) | `cline --acp` | Yes |
| [Goose](https://goose-docs.ai/docs/getting-started/installation) | `goose acp` | Yes, in its approve mode |
| [Mistral Vibe](https://docs.mistral.ai/mistral-vibe/introduction) | `vibe-acp` | Yes, except commands that only look, such as `ls` |
| [Kilo Code CLI](https://kilo.ai/docs/cli) | `kilo acp` | No: 7.10.0 writes and runs commands without asking |
| [GitLab Duo CLI](https://docs.gitlab.com/user/gitlab_duo_cli/) | `duo acp` | Yes |
| [Auggie](https://docs.augmentcode.com/cli/acp) | `auggie --acp` | Not confirmed |
| [Factory Droid](https://docs.factory.com/integrations/zed) | `droid exec --output-format acp` | Not confirmed |
| [Junie](https://junie.jetbrains.com/docs/junie-cli-acp.html) | `junie --acp=true` | Not confirmed |
| [Devin CLI](https://docs.devin.ai/cli) | `devin acp` | Not confirmed |
| [Qoder CLI](https://docs.qoder.com/cli/acp) | `qoder --acp` | Not confirmed |
| [Amp](https://github.com/tao12345666333/amp-acp) (community adapter) | `amp-acp` | Not confirmed |
| [Muse Code](https://dev.meta.ai/docs/muse-code) | `muse acp`, with `MUSE_EXPERIMENTAL_ACP=on` that Savrion sets | Not confirmed |
| [Hermes Agent](https://hermesagent.com/docs/user-guide/features/acp) | `hermes acp` | Not confirmed (it asks before risky commands) |
| [Open Interpreter](https://www.openinterpreter.com/docs/terminal/acp) | `interpreter acp` | No: 0.0.71 runs commands in the folder without asking |
| [Cortex Code](https://docs.snowflake.com/en/user-guide/cortex-code/cortex-code-acp) (Snowflake) | `cortex acp serve` | Yes |
| [Poolside](https://docs.poolside.ai/cli/agent-client-protocol) | `pool acp` | Yes |
| [IBM Bob](https://bob.ibm.com/docs/shell/getting-started/install-and-setup) | `bob acp` | Not confirmed |
| [CodeBuddy Code](https://www.codebuddy.ai/docs/cli/acp) | `codebuddy --acp` | Not confirmed |
| [MiniMax Code](https://github.com/MiniMax-AI/minimax-code) | `mcode acp` | Not confirmed |
| [Kimchi](https://github.com/getkimchi/kimchi) | `kimchi --mode acp` | Not confirmed |
| [VT Code](https://github.com/vinhnx/VTCode) | `vtcode acp`, with `VT_ACP_ENABLED=1` and `VT_ACP_ZED_ENABLED=1` that Savrion sets | Not confirmed |
| [Stakpak](https://github.com/stakpak/agent) | `stakpak acp` | Not confirmed |
| [Autohand](https://github.com/autohandai/code-cli) | `autohand --acp` | Not confirmed |
| [Corust Agent](https://github.com/Corust-ai/corust-agent-release) | `corust-agent-acp` | Not confirmed |
| [crow-cli](https://github.com/crow-cli/crow-cli) | `crow-cli acp` | Not confirmed |
| [Harn](https://github.com/burin-labs/harn) | `harn serve acp` | Not confirmed |
| [Aider](https://aider.chat/docs/scripting.html) | `aider`: Savrion runs it for each message, see below | No, it acts without asking |

Commands as the makers documented them in December 2026. We ran the supported agents for real. The experimental ones haven’t passed those tests on both Windows and Linux, and most were only tried with Savrion’s own pretend agent. If an agent lists its models over ACP, they appear beside it after it's turned on.

Not in the list:

- **OpenHands CLI** runs only in WSL on Windows, and its makers no longer maintain it. Savrion doesn't run it there.
- **Roo Code** was shut down in May 2026.
- **Crush, Continue (`cn`), Letta Code, Every Code and Forge** have no ACP mode of their own. Letta has a separate adapter, `letta-acp`. You can try it with **Add an agent**, but Savrion hasn't checked its program name on Windows.
- **Smaller agents** that the ACP registry only starts through `npx` or `uvx` (fast-agent, pi-acp, DeepAgents, DimCode, Dirac, GLM Agent, Nova, Minion Code): Windows support isn't confirmed, and `npx` downloads code each time it starts. If one is installed as a program, add its command with **Add an agent**. siGit isn't listed because its installed command isn't documented.

### Aider

Aider has no ACP mode, so Savrion runs `aider --message-file` in the task's folder for each message and shows what Aider prints. **Supported on Windows and Linux.** Tested with Aider 0.86.2 and a local model.

1. Install Aider (`uv tool install aider-chat`) and check that `aider --version` works in PowerShell.
2. Give Aider a model and its key the way Aider reads them, in `.aider.conf.yml` or as a key variable such as `OPENAI_API_KEY`. Savrion doesn't pass a model, and Aider's models don't appear in Savrion's list.
3. Turn on **Aider** in **Settings → Agents and models → More agents**.

What to expect:

- **Permissions.** Aider is marked **Acts without asking**. It changes files that are already in its chat without asking, even with **Ask me**. When it wants to edit a file that isn't in its chat yet, or create a file, Savrion shows the usual approval card. Savrion answers yes when Aider wants to add a project file to its chat or fix its own lint errors. It answers no to every other question, such as signing in through the browser, installing packages or opening a page, and the chat says so.
- **Settings of a project.** Aider doesn’t start in a project with settings that Savrion doesn’t accept from a project. The message names the file and, where it can, the line. Take that line out, or use another agent.
- **Settings Savrion passes.** Aider doesn't commit (`--no-auto-commits`, `--no-dirty-commits`), doesn't suggest commands, doesn't fetch the links in your message, and doesn't add its files to `.gitignore`. It also doesn't check for updates and doesn't send analytics.
- **Files Aider leaves behind.** Its repository map cache, `.aider.tags.cache.v4`, can appear in the project. Aider keeps the chat history in `savrion-aider` in the Windows temporary folder, so a task can go on later.
- **Not available.** There is no list of models, no plan step and no MCP servers. Steps show the file, not the diff. Use **Changes** to see the diff.

## Add another agent

Savrion can try any other program that speaks the [Agent Client Protocol](https://agentclientprotocol.com/get-started/agents) (ACP) over standard input and output. These connections are experimental.

1. Install the agent and sign in using its own instructions. Open **Settings → Agents and models → More agents → Add an agent**.
2. Choose a preset or enter **Name** and **Command**. A preset fills in the command from the table above. It doesn't install the program. Keep keys and passwords out of this field. Savrion saves the command on disk.
3. Select **Add it** only if you trust the program. Savrion starts it under your own account to check the connection. If setup fails, correct the installation or sign-in and choose **Check again**.

An enabled agent's command can run again when Savrion starts. To stop a task in progress, use **Stop** in the task. Turning off the agent blocks new messages.

For a manual entry, use one line. If the program name is ambiguous, put the full path to its executable in double quotes, followed by its arguments. Check that you picked the command-line program, since a desktop app can have the same name, as Goose's does.

### Limits of agents other than Claude Code and Codex

- **Permissions.** An agent marked **Asks before each step** sends each edit and command to Savrion first, so **Ask me** shows Savrion's normal approval card and **Automatic** lets through what isn't risky. With these settings Savrion also moves such an agent out of a mode that skips questions, such as *yolo* or *auto*. Some agents run commands that only look, such as `ls`, without asking. The chat shows those. If an agent changes a file or runs any other command without asking, the chat says so, and from then on the agent is marked **It can do a step without asking first**. That mark also shows for agents whose asking isn't confirmed and for any command you add yourself: they can act without asking, even with **Ask me**. **In its own copy** helps separate edits. Undo can miss changes outside the project or to files Savrion couldn’t back up.
- **OpenCode.** Savrion supplies its own permission rules. A tool you blocked in OpenCode may prompt for approval here. OpenCode’s helper agents are disabled.
- **Usage.** Savrion’s token and spending limits don’t cover these agents. Check usage with your provider. Multiple accounts in Savrion are available for Claude Code and Codex only.
- **Messages.** A follow-up normally waits for the current turn to finish. If an agent fails to respond, stop the task and check the agent’s own setup before retrying.

## Apps, plugins and skills

Open **Plugins** in the sidebar to see everything your agents can use, in one list with tabs for **Apps**, **Plugins** and **Skills**. An app is a program or a website that gives an agent more tools. Most are MCP servers, and searching for “MCP” finds them. Each row shows which agents have it and a switch. Select a row for its page, with the connection, the last check and a switch for each agent where the agent supports it. Items that need a sign-in or fail to start appear first, with the step that helps.

To add an app, choose **Add from a link** and paste its address or command. Savrion shows what it will add before anything runs. Choose **Yes, add it** only if you trust it.

**OpenAI**, **OpenRouter** and **ElevenLabs** are apps with a key of your own, for pictures, more models and reading aloud. Choose **Add** and paste your key. The service bills you, not Savrion. The page of each one shows what you used, and lets you set a limit.

[First task](start.md) · [Common questions](faq.md) · [Known limitations](../GAPS.md#agents-through-acp)
