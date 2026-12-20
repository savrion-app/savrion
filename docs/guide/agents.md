# Set up a coding agent

Start with **Claude Code** or **Codex CLI**. The first screen and **Settings → Agents** show each agent with its state and one step to get it ready. **What each needs** compares installation, sign-in, models and payment. Already have one? Choose **Check again**. If it appears under **Ready to work**, choose it in the message box and try a [first task](start.md).

Savrion uses the agent installed on your computer. Each provider sets its own account requirements, prices and limits. **Full access** is selected at first start. Choose **Ask me** and try a spare folder without secrets. An agent can run commands outside the folder.

## Claude Code or Codex CLI

1. Follow the Windows instructions for [Claude Code](https://code.claude.com/docs/en/setup) or [Codex CLI](https://developers.openai.com/codex/cli/). Install the command-line program on Windows. The desktop chat app alone may leave Savrion unable to find it.
2. Select **Check again** in Savrion. Follow the sign-in instructions beside the agent. If the agent asks you to sign in during your first task, follow its prompt.
3. If the agent is still missing, open a fresh PowerShell window and run `claude --version` or `codex --version`. If Windows can’t find it, check the provider’s installation instructions. If it prints a version, return to **Settings → Agents** and check again.

## OpenCode

**Experimental.** Savrion has been tested with OpenCode 1.19.6 using a simulated model. We haven’t verified a real provider or a local model end to end.

1. Install the [OpenCode command-line program](https://opencode.ai/docs/) for Windows. Check that `opencode --version` works in PowerShell.
2. Set up your [provider](https://opencode.ai/docs/providers/) in OpenCode. For a provider that needs sign-in, follow its instructions in OpenCode. For a local model, use the steps below.
3. In Savrion, open **Settings → Agents → More agents**. Choose **Check again** if needed, then switch on the existing **OpenCode** entry. Savrion starts [OpenCode’s agent connection](https://opencode.ai/docs/cli/acp/) for you.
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

## Add another agent

Savrion can try a Windows program that speaks the [Agent Client Protocol](https://agentclientprotocol.com/get-started/agents) (ACP) over standard input and output. These connections are experimental. A preset fills in the command. It doesn’t install the program or verify compatibility.

1. Install the agent and sign in using its own instructions. Open **Settings → Agents → More agents → Add an agent**.
2. Choose a preset or enter **Name** and **Command**. Check the command against the provider’s instructions for your version. Keep keys and passwords out of this field. Savrion saves the command on disk.
3. Select **Add it** only if you trust the program. Savrion starts it under your Windows account to check the connection. The agent can access your files and may create an empty chat. If setup fails, correct the installation or sign-in and choose **Check again**.

An enabled agent’s command can run again when Savrion starts. To stop a task in progress, use **Stop** in the task. Turning off the agent blocks new messages.

| Agent | Command from the provider |
| --- | --- |
| [Copilot CLI](https://docs.github.com/en/copilot/reference/copilot-cli-reference/acp-server) | `copilot --acp --stdio` |
| [Antigravity](https://antigravity.google/docs/changelog/) | `agy acp` |
| [Kiro CLI](https://kiro.dev/docs/cli/acp/) | `kiro-cli acp` |
| [Grok Build](https://docs.grok.com/build/cli/headless-scripting) | `grok agent stdio` |
| [Gemini CLI](https://geminicli.com/docs/cli/acp-mode/) (legacy) | `gemini --acp` |

For a manual entry, use one line. If the program name is ambiguous, put the full path to its executable in double quotes, followed by its arguments. For example, [Goose CLI](https://goose-docs.ai/docs/guides/goose-cli-commands/) uses `acp` after the path to the command-line program. Check that you picked the CLI executable, since the desktop app can have the same name.

### Limits of experimental agents

- **Permissions.** An added agent can act without asking, even with **Ask me**. **In its own copy** helps separate edits. Undo can miss changes outside the project or to files Savrion couldn’t back up.
- **OpenCode.** Savrion supplies its own permission rules. A tool you blocked in OpenCode may prompt for approval here. OpenCode’s helper agents are disabled.
- **Usage.** Savrion’s token and spending limits don’t cover these agents. Check usage with your provider. Multiple accounts in Savrion are available for Claude Code and Codex only.
- **Messages.** A follow-up normally waits for the current turn to finish. If an agent fails to respond, stop the task and check the agent’s own setup before retrying.

## MCP servers, plugins and skills

Open **Plugins** in the sidebar to see what Claude Code and Codex can use, in one list with tabs for **MCP servers**, **Plugins** and **Skills**. Each row shows which agents have it and a switch. Select a row for its page, with the connection, the last check and a switch for each agent where the agent supports it. Items that need a sign-in or fail to start appear first, with the step that helps.

To add an MCP server, choose **Add from a link** and paste its address or command. Savrion shows what it will add before anything runs. Choose **Yes, add it** only if you trust it.

[First task](start.md) · [Common questions](faq.md) · [Known limitations](../GAPS.md#agents-through-acp)
