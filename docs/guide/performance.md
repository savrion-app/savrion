# How fast does Savrion open?

On one Windows PC, Savrion typically took **1.38 seconds** to show a message box ready for typing. The table shows the median and the range across fresh profiles in the Windows x64 v0.1.0 release tested on 17 December 2026.

| What we measured | Median | Range |
| --- | ---: | ---: |
| Ready to type, seven launches | 1.38 s | 1.34–1.45 s |
| Private memory at idle, three launches | 201.61 MB | 200.42–204.96 MB |
| CPU at idle, three launches | 0.156% | 0.137–0.169% |

The Windows installer was **9.39 MB** (9,388,988 bytes). WebView2, Git and the coding agents are separate. The installed files take more space than the download.

## What the numbers mean

- **Startup** ran from starting Savrion until Windows reported an enabled, editable message box that could take focus. The test used an off-screen window and a simulated agent. It didn’t measure how long a real agent takes to reply.
- **Idle memory** includes Savrion, its engine and the WebView2 processes that display the interface. WebView2 accounted for about 95% of the private memory in this test. Windows Task Manager may show a different figure because it can count memory differently.
- **Idle CPU** is the share of the whole computer across 16 logical processors. We let the app settle for 15 seconds, measured processor use over the next 15 seconds and sampled private memory at the end.

Your results can vary with hardware, existing chats, open tabs and running agents. We haven’t measured other apps under the same conditions.

[Back to Savrion](../../README.md)
