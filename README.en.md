<p align="center">
  <img src="assets/glance-badge.png" width="88" height="88" alt="A tiny pixel kitten looking up at a star">
</p>
<h1 align="center">Glance · 余光</h1>
<p align="center"><strong>Keep an eye on Codex while you work.</strong></p>
<p align="center"><a href="README.md">简体中文</a> · <a href="docs/Guide-en.md">User guide</a> · <a href="docs/Guide-ja.md">日本語</a> · <a href="docs/Guide-de.md">Deutsch</a></p>

Glance is a small Rust desktop overlay for macOS and Windows. It follows the Codex tasks running on your computer, shows a separate progress bar for each one and flags the tasks that need attention. Click a task to return to its conversation.

Open Glance while Codex is working. There's no setup for everyday use. Refreshes happen locally, require no API key and use no model tokens.

<p align="center"><img src="docs/media/demo-en.gif" width="700" alt="Three parallel tasks, one stalled at 42%, and a completion alert with two tasks still visible"></p>

This 12-second walkthrough uses the app's renderer, synthetic tasks and compressed timing. Percentages are estimates from local records. Only a successful end to the main turn produces **100%**.

## Get the 0.3.2 preview

| System | Download | Start |
| --- | --- | --- |
| macOS 12+, Apple silicon or Intel | [Universal ZIP](https://github.com/l13260775549-netizen/Glance/releases/download/v0.3.2/Glance-macOS-Universal.zip) | Unzip, move `Glance.app` to Applications and open it. |
| Windows 10 or 11, x64 | [Windows ZIP](https://github.com/l13260775549-netizen/Glance/releases/download/v0.3.2/Glance-Windows-x64.zip) | Extract the whole ZIP into a permanent folder and open `Glance.exe`. |

The Mac app is ad hoc signed and has no Apple notarization. The Windows build is unsigned. Your OS may warn or block launch. Check the [release and checksums](https://github.com/l13260775549-netizen/Glance/releases/tag/v0.3.2) or [build from source](docs/Development.md).

**Windows 11 corner fix.** If grey corners appear outside the capsule, [build from `main`](docs/Development.md#windows-x64). The fix was tested on Windows 11 and is pending inclusion in a release. The 0.3.2 ZIP above predates it.

## A day with Glance

1. **Start a refactor.** Glance finds tasks already running and follows new ones. A small capsule expands when you hover over it. Open the list to see what each estimate is based on.
2. **Run two more jobs.** Leave the login page refactor in the background, fix a payment API and export some icons. The three indicators keep their order. With more tasks, click **+N**, scroll and press Esc to collapse.
3. **Handle the one that needs you.** A red marker means slow progress, a stall or a failure. Yellow means Codex is waiting for input. Click a name, percentage or bar to open the matching conversation through the registered `codex://` handler. Glance never sends a message or approves an action.
4. **Finish one task.** The completion briefly expands while the other tasks remain visible. The overlay shrinks back without moving your working window.

<p align="center"><img src="docs/media/windows-en.png" width="390" alt="English task list with per-task estimates, the reason for a stall and a waiting item"></p>

### Try it without a real conversation

From Terminal on a Mac with Glance in Applications, run the following command.

```sh
/Applications/Glance.app/Contents/MacOS/Glance --demo 6 --lang en
```

From PowerShell in the extracted Windows folder, run the following command.

```powershell
.\Glance.exe --demo 6 --lang en
```

Click **+N** to see all six sample tasks. Demo mode uses a separate profile, skips real conversation links and leaves login items alone. Right-click to quit.

## Make it yours

- Drag it to the top or bottom for a horizontal layout, or to either side for a vertical one. Right-click to lock the position or keep the overlay on top.
- Hold Option on Mac or Alt on Windows and scroll to resize from 60% to 200%. Adjust the glass separately, or turn on reduced motion.
- Click the kitten to choose, paste or drop your own picture. Glance keeps a thumbnail on your computer. Switch between Simplified Chinese, English, Japanese and German without restarting.
- Start manually, launch at login or follow the Codex desktop app. Manual or login mode works best for terminal-only setups.

## Where the numbers come from

Glance watches local Codex file changes. It reads task indexes and relevant session events in read-only mode. Completing two steps in a four-step plan shows 50%. Completing all steps holds the display at 99% until the turn succeeds. Without a plan, Glance uses local activity and timings from prior turns in the same conversation. It cannot know how much future work is left. A missing record, format change or cloud-only task can leave gaps.

The overlay pauses on a confirmed input request and dims when sync is lost. Cancellation and failure have separate outcomes. Project names and titles can appear on screen, so check what is visible before screen sharing.

## Optional MCP

Regular updates work without MCP. To let a compatible local client request progress, select **Copy MCP config** from the menu bar or system tray. Glance exposes a single read-only stdio tool, `progress`. Request all tasks with `{}` or one with `{"id":"B"}`.

```json
[["A",76,"run"],["B",42,"stuck"]]
```

Each row contains a temporary label, percentage and state. Replies omit conversation IDs, paths, messages and titles. Tool registration and explicit calls may consume tokens. Glance opens no network port. A remote chat without a local bridge cannot call the stdio process. [Setup and status codes](docs/Guide-en.md)

## Build and contribute

Clone the project and use stable Rust 1.91 or later. For macOS, install Xcode Command Line Tools and Python 3, add the two targets, then run `bash scripts/build-mac.sh`. On Windows, use the MSVC C++ build tools, Windows SDK and `.\scripts\build-windows.ps1`. Keep `Cargo.lock` when testing with `cargo test --locked --release`.

[Build and test commands](docs/Development.md) · [Validation report](docs/TEST-REPORT.md) · [Report an issue](https://github.com/l13260775549-netizen/Glance/issues)

Please include the OS, Glance version, steps and expected behavior in a bug report. Redact names, paths and personal information. Never attach your Codex database or chat logs.

Glance is an independent community project licensed under [MIT](LICENSE). Bundled fonts and dependencies retain their [own licenses](assets/THIRD-PARTY-NOTICES.txt), including the [OFL](assets/OFL.txt).
