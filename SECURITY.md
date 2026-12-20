# Security

## Report a security problem privately

Please keep security details out of public issues, discussions and pull requests. Instead, [report a vulnerability privately](https://github.com/savrion-app/savrion/security/advisories/new) on GitHub, or open the repository’s **Security** tab and choose **Report a vulnerability**. Only you and the maintainers can see the report.

Include your Savrion and Windows versions, the agent and permission setting, what could happen and steps using a harmless example. Omit real keys, sign-in codes, chat history and private code. Test only with projects and accounts you control.

We welcome reports about permission prompts being bypassed, secrets in output, unsafe file changes, another process controlling the engine or unexpected installer and update behavior. Report problems in third-party tools to their makers too.

## What happens next

Savrion is a small project with a very small team, so a first reply can take a while, longer during holidays. We confirm the problem, work on a fix in a private advisory and agree with you when to publish the details. Please give us a reasonable time to release a fix before sharing them. We credit you in the advisory if you want.

## Before you run an agent

- **Full access** is selected on first start. It lets agents run commands and change files with your rights without asking. Agents can reach files outside a task’s project copy.
- Choose **Ask me** and read each request. Only add agents and tools you trust. Some agents may act without prompting.
- Local chats and attachments are unencrypted. Agents may send code and output to a provider. Keep backups separate from your project.

## Downloads and fixes

The beta installer lacks a Windows publisher signature. If you have doubts about where an installer came from, cancel. See the [download FAQ](docs/guide/faq.md).

For automatic updates, Savrion checks a separate signature on the release information and verifies that the download matches it. This check doesn’t cover the first installer you download yourself.

Security fixes target the newest release. There is no paid bounty program.
