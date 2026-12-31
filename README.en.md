<p align="center">
  <img src="assets/glance-badge.png" width="88" height="88" alt="A tiny pixel kitten looking up at a star">
</p>
<h1 align="center">Glance · 余光</h1>
<p align="center"><strong>Keep an eye on your coding agents while you work.</strong></p>
<p align="center"><a href="README.md">简体中文</a> · <a href="docs/Guide-en.md">User guide</a> · <a href="docs/Guide-ja.md">日本語</a> · <a href="docs/Guide-de.md">Deutsch</a></p>

Glance is a small Rust desktop overlay for macOS and Windows. It brings Codex, Google Antigravity, Grok Build, Qwen Code and Kimi Code CLI tasks together in one capsule. See which tasks are running, waiting for you or finished.

Glance refreshes locally without calling a model, using an API key or spending extra model tokens. Your coding clients' own subscriptions and usage charges still apply.

## Download v0.4.3

| System | Download | Install |
| --- | --- | --- |
| Windows 10 or 11, x64 | [Portable ZIP](https://github.com/l13260775549-netizen/Glance/releases/download/v0.4.3/Glance-Windows-x64.zip) | Extract the entire archive to a permanent folder and open `Glance.exe`. |
| macOS 12 or later, Apple silicon and Intel | [Universal DMG](https://github.com/l13260775549-netizen/Glance/releases/download/v0.4.3/Glance-macOS-Universal.dmg) · [ZIP](https://github.com/l13260775549-netizen/Glance/releases/download/v0.4.3/Glance-macOS-Universal.zip) | Drag `Glance.app` to Applications and launch it there. |

[SHA-256 checksums](https://github.com/l13260775549-netizen/Glance/releases/download/v0.4.3/SHA256SUMS.txt) · [Release notes](https://github.com/l13260775549-netizen/Glance/releases/tag/v0.4.3) · [Changelog](CHANGELOG.md) · [Build from source](docs/Development.md)

**First launch** · See `START-HERE.html` in the Windows ZIP or Mac disk image for an illustrated guide in four languages. All three packages and their executables have GitHub build provenance. Windows has no publisher signature and the Mac app is ad hoc signed without Apple notarization. System warnings may still appear. [Verify your download](docs/Guide-en.md#install-or-update).

**Upgrading** · Quit Glance and replace it in the same location. If you move it, remove project hooks first and reinstall them from the new location. Update Kimi and MCP paths manually. [Upgrade steps](docs/Guide-en.md#install-or-update).

[Code signing policy](CODE_SIGNING.md) · [Privacy](PRIVACY.md) · [Report a security issue](SECURITY.md)

## Game mode

Enabled by default. When a foreground app fills a display, Glance hides the overlay and keeps tracking tasks. Progress, requests for input and stalled tasks stay silent. The overlay returns when you leave full screen.

When a tracked task finishes, fails or stops, a silent notice shows the outcome and count for about 2.4 seconds. It leaves out titles, project names and avatars. Clicks pass through and keyboard focus stays in the foreground app. Nearby results share one notice. Earlier results do not replay.

<p align="center"><img src="docs/media/game-mode-en.png" width="333" alt="Example of three completions, one stop and two failures in a single result notice"></p>

Toggle **Game mode · Hide in full screen** from the system tray, Mac menu bar or the overlay’s context menu. A normal maximized window usually leaves the overlay visible. Exclusive full-screen apps and protected video may cover the notice. Check the results after leaving full screen.

## Try sample tasks

<p align="center"><img src="docs/media/demo-en.gif" width="700" alt="Three parallel tasks, one stalled at 42%, and a completion alert with two tasks still visible"></p>

This 12-second walkthrough uses the app's renderer, simulated Codex tasks and compressed timing. Only confirmed success of the main turn produces **100%**.

See sample tasks from all five platforms without accounts or subscriptions. Run `.\Glance.exe --demo-platforms --lang en` from the app folder on Windows or `/Applications/Glance.app/Contents/MacOS/Glance --demo-platforms --lang en` in Terminal on macOS.

<p align="center">
  <img src="docs/media/platforms-en.png" width="630" alt="Sample tasks with Codex at 76%, Antigravity running and Grok waiting for input">
</p>

## Connect clients

| Client | Setup | Clicking a task |
| --- | --- | --- |
| Codex | Start Glance for automatic read-only discovery of local records | Opens the conversation through the registered `codex://` handler |
| Google Antigravity | Install the `antigravity` project hooks | Opens the local task list |
| Grok Build terminal | Install the `grok` project hooks | Opens the local task list |
| Grok Build Agents Window | Install the `grok-desktop` project hooks | Opens the local task list |
| Qwen Code | Install the `qwen` project hooks | Opens the local task list |
| Kimi Code CLI | Preview with `--hooks-config kimi` and append the reviewed rules to your personal TOML file | Opens the local task list |

Hook support is **experimental**. Independent simulated clients launch the real hooks and we check the overlay. Live accounts have yet to be tested. The overlay shows the current state and, when available, a count of completed actions in the list. It omits percentages when the client supplies no reliable measure of progress.

### Enable hooks for a project

Preview the configuration before installing it. Replace the example workspace with your project folder. For Grok Build or Qwen Code, replace `antigravity` with the matching identifier from the table.

**Upgrading Grok hooks on Windows** — If Glance is still at the same path, run `--install-hooks` again for each enabled project with the same `grok` or `grok-desktop` identifier. Review and reload the commands. Starting with v0.4.3, PowerShell waits for the hook to finish so a slow launch cannot break the parent-process check.

On Windows, open PowerShell in the folder containing `Glance.exe`.

```powershell
.\Glance.exe --hooks-config antigravity | Out-Host
.\Glance.exe --install-hooks antigravity 'D:\Projects\MyApp' | Out-Host
```

On macOS, run this in Terminal after moving Glance to Applications.

```sh
/Applications/Glance.app/Contents/MacOS/Glance --hooks-config antigravity
/Applications/Glance.app/Contents/MacOS/Glance --install-hooks antigravity "$HOME/Projects/MyApp"
```

Hooks run local commands. Enable them only in trusted projects and review the executable path in any client trust prompt. The configuration includes a local path, so check changes before committing your project. Open Glance, reload hooks as required by your client and start a new task. To uninstall, substitute `--remove-hooks` for `--install-hooks` with the same client and folder. [Detailed instructions](docs/Guide-en.md)

## A day with Codex

1. **Start a refactor.** Glance finds tasks already running and follows new ones. A small capsule expands when you hover over it. Open the list to see what each estimate is based on.
2. **Run two more jobs.** Leave the login page refactor in the background, fix a payment API and export some icons. The three indicators keep their order. With more tasks, click **+N**, scroll and press Esc to collapse.
3. **Handle the one that needs you.** A red marker means slow progress, a stall or a failure. Yellow means Codex is waiting for input. Click a name, percentage or bar to open the matching conversation through the registered `codex://` handler. Glance never sends a message or approves an action.
4. **Finish one task.** The completion briefly expands while the other tasks remain visible. The overlay shrinks back without moving your working window.

<p align="center"><img src="docs/media/windows-en.png" width="390" alt="English task list with per-task estimates, the reason for a stall and a waiting item"></p>

Run `Glance --demo 6 --lang en` and click **+N** to see six sample tasks. Demo mode uses a separate profile, skips real conversation links and leaves login items alone. Right-click to quit.

## Make it yours

- Drag it to the top or bottom for a horizontal layout, or to either side for a vertical one. Right-click to lock the position or keep the overlay on top.
- Hold Option on Mac or Alt on Windows and scroll to resize from 60% to 200%. Adjust the glass separately, or turn on reduced motion.
- Click the kitten to choose, paste or drop your own picture. Glance keeps a thumbnail on your computer. Switch between Simplified Chinese, English, Japanese and German without restarting.
- Start manually, launch at login or follow the Codex desktop app. Manual or login mode works best for terminal-only setups.

## Where Codex percentages come from

Glance watches local Codex file changes. It reads task indexes and relevant session events in read-only mode. Completing two steps in a four-step plan shows 50%. Completing all steps holds the display at 99% until the turn succeeds. Without a plan, Glance uses local activity and timings from prior turns in the same conversation. It cannot know how much future work is left. A missing record, format change or cloud-only task can leave gaps.

The overlay pauses on a confirmed input request and dims when sync is lost. Cancellation and failure have separate outcomes. Project names and titles can appear on screen, so check what is visible before screen sharing.

## Privacy and optional MCP

Regular updates do not require MCP. Glance opens no network port and uploads no records. Run `Glance --mcp-config` to generate configuration for Codex. Only Codex may launch `Glance --mcp` directly. The generic menu and tray command for copying configuration has been removed. The read-only stdio tool `progress` returns only Codex tasks. Request all of them with `{}` or one with `{"id":"B"}`.

```json
[["A",76,"run"],["B",42,"stuck"]]
```

Each row contains a temporary label, percentage and state. Replies omit conversation IDs, paths, messages and titles. Tool registration and explicit calls may consume tokens. [Setup and status codes](docs/Guide-en.md)

Official builds reject Claude Code as a client, regardless of which model it uses. Qwen Code and Kimi Code CLI are the first Chinese clients supported. Web chats, model APIs and cloud tasks without local events are outside the scope of Glance.

## Older downloads · 0.3.2

These Codex-only preview builds predate the new client integrations, access restrictions and Windows corner fix.

| System | 0.3.2 download | Start |
| --- | --- | --- |
| macOS 12+, Apple silicon or Intel | [Universal ZIP](https://github.com/l13260775549-netizen/Glance/releases/download/v0.3.2/Glance-macOS-Universal.zip) | Unzip, move `Glance.app` to Applications and open it. |
| Windows 10 or 11, x64 | [Windows ZIP](https://github.com/l13260775549-netizen/Glance/releases/download/v0.3.2/Glance-Windows-x64.zip) | Extract the whole ZIP into a permanent folder and open `Glance.exe`. |

The Mac app is ad hoc signed and has no Apple notarization. The Windows build is unsigned. Check the [release and checksums](https://github.com/l13260775549-netizen/Glance/releases/tag/v0.3.2).

## Build and contribute

Clone the project and use stable Rust 1.91 or later. For macOS, install Xcode Command Line Tools and Python 3, add the two targets, then run `bash scripts/build-mac.sh`. On Windows, use the MSVC C++ build tools, Windows SDK and `.\scripts\build-windows.ps1`. Keep `Cargo.lock` when testing with `cargo test --locked --release`.

[Build and test commands](docs/Development.md) · [Validation report](docs/TEST-REPORT.md) · [Report an issue](https://github.com/l13260775549-netizen/Glance/issues)

Please include the OS, Glance version, steps and expected behavior in a bug report. Redact names, paths and personal information. Never attach your Codex database or chat logs.

Glance is an independent community project licensed under [MIT](LICENSE). Bundled fonts and dependencies retain their [own licenses](assets/THIRD-PARTY-NOTICES.txt), including the [OFL](assets/OFL.txt).
