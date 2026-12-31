# Glance 0.4.3

[简体中文](使用说明.md) · [English](Guide-en.md) · [日本語](Guide-ja.md) · [Deutsch](Guide-de.md)

Open Glance and use Codex as usual. Glance reads local Codex records in read-only mode. The floating window and its hooks require no API key and make no extra AI calls. Your client's normal usage limits and charges still apply. Claude Code is excluded.

## Connect Antigravity, Grok Build or Qwen Code to one project

Choose the client you use. Set `client` and the project root in the example for your system. The preview prints the proposed configuration. The install command adds Glance hooks to that project only. Keep Glance running, then reopen the project and start a new task.

| Client | Value | Project file |
| --- | --- | --- |
| Antigravity App, IDE or CLI | `antigravity` | `.agents/hooks.json` |
| Grok Build Terminal UI | `grok` | `.grok/hooks/glance.json` |
| Grok Build Agents Window | `grok-desktop` | `.cursor/hooks.json` |
| Qwen Code | `qwen` | `.qwen/settings.json` |

**Windows · PowerShell** — Run from the folder containing `Glance.exe`.

```powershell
$client = 'antigravity'
$project = 'C:\Work\My Project'
.\Glance.exe --hooks-config $client | Out-String
.\Glance.exe --install-hooks $client $project | Out-String
```

To disconnect that client later, run `.\Glance.exe --remove-hooks $client $project | Out-String` with the same values.

**macOS · Terminal**

```sh
glance=/Applications/Glance.app/Contents/MacOS/Glance
client=antigravity
project="$HOME/Work/My Project"
"$glance" --hooks-config "$client"
"$glance" --install-hooks "$client" "$project"
```

To disconnect later, run `"$glance" --remove-hooks "$client" "$project"` with the same values.

**Upgrading Grok hooks on Windows** — If Glance is still at the same path, run `--install-hooks` again for each enabled project with the same `grok` or `grok-desktop` identifier. Review and reload the commands. Starting with v0.4.3, PowerShell waits for the hook to finish so a slow launch cannot break the parent-process check.

- Only enable hooks in projects you trust. Review existing hook commands first. Antigravity may require workspace trust. Grok Terminal UI requires project trust via `/hooks-trust`. The generated Grok commands use the default PowerShell on Windows and `sh` on macOS. A custom `GROK_SHELL` may require different quoting.
- Keep the generated entries local. They contain the absolute path to Glance, and sharing them could cause commands to run on other machines. Remove hooks before moving Glance, then reinstall them from the new location.
- Glance uses event metadata to track new activity. It does not retain prompt text or tool output, approve tool calls or submit messages. Hooks are experimental. Task details depend on the events the client supplies.

Review Qwen Code's project hooks before approving them. A Qwen Stop can be followed by more work. Glance shows a stop without assuming success. Use the `grok` command for Grok Build terminal. The desktop client may use the Cursor process name and environment.

### Kimi Code CLI

Run `.\Glance.exe --hooks-config kimi | Out-Host` on Windows or `"$glance" --hooks-config kimi` on macOS. Inspect the paths and append the printed `[[hooks]]` entries once to `~/.kimi-code/config.toml`. Restart Kimi Code CLI. Windows requires Git Bash. These rules apply across projects. Glance never edits that file. To disconnect, remove only the rules referencing `--hook kimi`. All hook tests use simulated clients.

## Change the language

**Right-click the window → Language → English**. The second row from the bottom always lists **简体中文 · English · 日本語 · Deutsch** in that order. The interface and menus change immediately. The app remembers your choice when you reopen it. **Reset look** keeps your language.

**System** is the default. It selects the first supported language in your system preferences, uses Simplified Chinese for Chinese, and falls back to English. System file picker buttons may follow the operating system. Project names and chat titles stay in their original language. All translations are included in the app.

## Install or update

- **macOS 12+ · Apple silicon / Intel**　Open the DMG and drag **Glance.app** to Applications. Eject the image and open Glance from Applications. For the Mac ZIP, extract it before moving the app.
- **Windows** — Extract the entire ZIP to a permanent folder and open `Glance.exe`. The x64 build targets Windows 10 or later.
- **Update** — Quit Glance, replace it in the same location and reopen it. Codex can keep running. If you're moving from Codex Island, place the app beside the old app on Mac or the extracted `Glance` folder beside the old `Codex Island` folder on Windows. Open Glance once to reuse your settings and picture and update any matching login entry.
- Before moving Glance to a new location, run `--remove-hooks` for each connected project. Run `--install-hooks` again from the new location. For Kimi, run `--hooks-config kimi` again and replace only the existing Glance rules in your personal configuration.
- If you moved the app elsewhere, select your launch option again. If you use MCP, update `command` in your existing entry. Keep the server name to avoid registering it twice.

### Verify before opening

[SHA256SUMS.txt](https://github.com/l13260775549-netizen/Glance/releases/download/v0.4.3/SHA256SUMS.txt) · [GitHub Attestations](https://github.com/l13260775549-netizen/Glance/blob/v0.4.3/CODE_SIGNING.md) · [Apple](https://support.apple.com/en-us/102445)

Match the entire digest against the entry for the exact filename in this release. Run the relevant command in the downloads folder. For the Mac ZIP replace .dmg with .zip.

**Windows · PowerShell**

```powershell
Get-FileHash .\Glance-Windows-x64.zip -Algorithm SHA256
```

**macOS · Terminal**

```sh
shasum -a 256 Glance-macOS-Universal.dmg
```

- Windows has no publisher signature. If SmartScreen flags an unknown source, verify the download and its build provenance first. If a policy or system protection blocks execution, leave protection enabled and ask your administrator.
- The Mac app is ad hoc signed and has no Apple notarization. Only for a developer verification alert, if you have checked the source and integrity and trust the copy, try opening it once, then choose Open Anyway for Glance in System Settings → Privacy & Security.

**Stop if a digest differs, the file is damaged or the OS detects malware.**

## Read progress

Hover over the window or click the arrow to see individual tasks. For Codex tasks, click the name, bar or percentage to open the chat. Glance passes a validated chat ID without sending a message. If the link cannot open, choose **Copy link**. Return to Antigravity and Grok tasks in their own clients. Press Esc or click outside to collapse the list.

| Display | Meaning |
| --- | --- |
| Small capsule | Idle. Hover to expand. |
| Teal bar | A Codex task is running. It starts at 1%. |
| 50% and “2/4 steps done” | Two of four planned steps have finished. |
| “6 actions completed” | The app estimates progress from recorded activity and past durations. |
| 99% | The plan can be complete while the main task is still running. |
| Red exclamation mark | Slow progress, no progress or a failure. Check the reason in the list. |
| Amber pause | Waiting for approval or input. |
| Gray | Sync is pending, or the task stopped. The last known value is kept. |
| Green check and 100% | The main task completed successfully. The banner closes after about three seconds. |

Antigravity and Grok show status and available action counts during a task. Glance shows 100% only after a confirmed success. Click their compact tiles to see local details. **+N** expands the remaining tasks. The red and amber counts flag hidden alerts and requests for input. Scroll for more rows. A completed task moves to the top briefly while other tasks keep updating.

When a plan grows, the remaining percentage is shared among the remaining steps. Without a plan, bursts of activity count as a group. Time alone never increases the percentage. Short tasks may jump to the final animation. A finished tool or subtask alone cannot trigger 100%. The percentage cannot tell you how much time is left.

An ordinary task with no progress for three minutes turns red. After five timing samples, a pause longer than twice the typical interval can trigger a warning after at least 90 seconds. An active tool gets at least five minutes. An alert never interrupts the task.

## Game mode

Enabled by default. When a foreground app fills a display, Glance hides the overlay and keeps tracking tasks. Progress, requests for input and stalled tasks stay silent. The overlay returns when you leave full screen.

When a tracked task finishes, fails or stops, a silent notice shows the outcome and count for about 2.4 seconds. It leaves out titles, project names and avatars. Clicks pass through and keyboard focus stays in the foreground app. Nearby results share one notice. Earlier results do not replay.

Toggle **Game mode · Hide in full screen** from the system tray, Mac menu bar or the overlay’s context menu. A normal maximized window usually leaves the overlay visible. Exclusive full-screen apps and protected video may cover the notice. Check the results after leaving full screen.

## Position and appearance

Drag the window. It turns horizontal at the top and bottom, vertical at the sides, and follows the display orientation in the middle. Right-click it for **Always on top**, **Lock position**, **Reduce motion** and **Move to top**. You can also open settings from the menu bar or tray.

- Adjust size from 60% to 200%, or hold Option on Mac or Alt on Windows while scrolling over the window.
- **Glass transparency** changes the background only. At 0% the background is opaque. Light and dark modes follow the system. Available blur depends on system support and accessibility settings.
- Click the picture to select, paste or drop a JPG, PNG or WebP. Choose **Use picture** to save a centered 256 × 256 thumbnail locally. The source must be at most 16 MB, 32 megapixels and 10,000 pixels per side.

## Launch options

**Manually** removes the login entry. **At login** starts Glance at your next sign-in. **With Codex** starts a background instance at sign-in and shows the window while the supported Codex or ChatGPT desktop app is running or a task from a hook is visible. If you quit that instance, reopen it to resume detection. For terminal-only use, choose **Manually** or **At login**. After moving the app, set the launch option again. Before uninstalling, remove project hooks, select **Manually** and quit.

## Optional MCP access

MCP is optional and restricted to Codex. Run Glance with `--mcp-config` to print the configuration. Version 0.4.1 removed the tray and menu bar copy command. Add or update the section in `~/.codex/config.toml` or `%USERPROFILE%\.codex\config.toml`. If you set `CODEX_HOME`, use that folder. Only Codex can launch Glance directly with `--mcp`. Antigravity and Grok tasks stay out of MCP results.

The only tool, `progress`, accepts `{}` for all Codex tasks or `{"id":"B"}` for one. A typical result is `[["A",76,"run"],["B",42,"stuck"]]`. It contains only temporary labels, percentages and status codes. The codes stay the same across languages. No title, path, chat ID or message is included. Tool registration and explicit calls can cost tokens. The floating window makes no such calls. There is no network listener.

## Missing tasks and local data

Check that Codex and Glance use the same local account and data directory. Cloud-only tasks or unrecognized local formats may not appear. A long silent build can trigger a warning. Settings and your thumbnail live in `~/Library/Application Support/CodexIsland` on Mac or `%LOCALAPPDATA%\CodexIsland` on Windows. A temporary progress snapshot is removed on normal exit. Quitting Glance leaves Codex running.

## Try six sample tasks

These commands launch a separate demo. Click **+N** and scroll, press Esc to collapse, then drag the window to the side of the screen. Demo tasks cannot open real chats or change login items. Right-click to quit the demo.

**macOS · Terminal**

```sh
/Applications/Glance.app/Contents/MacOS/Glance --demo 6 --lang en
```

**Windows · PowerShell** (Glance.exe)

```powershell
.\Glance.exe --demo 6 --lang en
```
