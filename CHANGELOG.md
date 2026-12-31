# 余光 Glance 更新日志 · Changelog

[中文说明](README.md) · [English](README.en.md) · [所有版本](https://github.com/l13260775549-netizen/Glance/releases)

## [v0.4.3](https://github.com/l13260775549-netizen/Glance/releases/tag/v0.4.3) · 2026-12-31 UTC

### 游戏模式

- 全屏播放、游戏或演示时，默认隐藏浮窗。退出全屏后自动恢复，可从托盘、菜单栏和右键菜单切换。
- 仅在跟踪中的任务完成、失败或停止时短暂显示结果。提示静音、可穿透、不抢焦点，合并连续结果，只显示状态和数量。
- 增加双平台全屏窗口测试和四语明暗主题提示检查。独占全屏或受保护画面可能覆盖提示。

### 安装与来源验证

- Mac 新增通用 DMG。打开后将 `Glance.app` 拖到「应用程序」即可安装。保留 Mac 通用 ZIP 和 Windows x64 便携 ZIP。
- 从本版开始，GitHub Actions 为三个安装包及两端可执行文件生成构建来源证明。发布者可按提交复核，用户可核对校验值和[证明](CODE_SIGNING.md)。新增[安全政策](SECURITY.md)和[隐私说明](PRIVACY.md)。
- Windows ZIP 和 Mac 磁盘映像随附四语离线图文说明 `START-HERE.html`。Mac ZIP 也在应用的 `Contents/Resources` 中提供此文件。
- 修复 Windows 集成测试中诊断文件被短暂占用时窗口提前退出的问题，补充真实文件占用回归测试。
- 修复 Windows 在 Grok 钩子启动较慢时可能漏报事件的问题。已启用的项目可在原路径用相同标识重新执行 `--install-hooks` 更新命令。
- Windows 上多个客户端同时写入时，为短暂的信箱锁冲突预留有限等待时间，减少工具完成事件丢失。保留 0.4.2 的进度算法和客户端协议，兼容旧设置。Windows 程序仍未获发行商签名，Mac 应用采用本地临时签名，未经 Apple 公证。系统可能在首次启动时提示。

### Game mode

- Glance now hides automatically in full screen and returns when you leave. Toggle it from the tray, menu bar or context menu.
- Only new completions, failures and stops appear in a silent, click-through notice. It keeps keyboard focus in the foreground app and groups recent results without exposing task names.
- Native full-screen tests cover both platforms. Rendering checks cover four languages and both themes. Exclusive full-screen and protected content can obscure the notice.

### Installation and provenance

- A universal Mac DMG adds drag-to-Applications installation. The Mac and Windows ZIP downloads remain available.
- Three downloadable packages and both executables have GitHub build attestations. See the [Code signing policy](CODE_SIGNING.md), [Privacy](PRIVACY.md) and [Security](SECURITY.md).
- The offline `START-HERE.html` guide covers installation and verification in four languages. The progress algorithm and client protocols are unchanged. Existing settings remain compatible.
- Grok on Windows now keeps the PowerShell launcher alive for origin checks. Run `--install-hooks` again with the original path and client identifier to upgrade existing project hooks.
- Windows hooks now wait briefly for a busy mailbox to reduce lost tool completions during concurrent activity.
- Windows integration diagnostics now tolerate brief file locks. A regression test holds a real file handle during replacement.
- The Windows app remains unsigned. The Mac app is ad hoc signed without Apple notarization. OS warnings may still appear.

## [v0.4.2](https://github.com/l13260775549-netizen/Glance/releases/tag/v0.4.2) · 2026-12-31

### 正式版

- Windows 10/11 x64 提供便携 ZIP，macOS 12 及以上提供同时支持 Apple 芯片与 Intel 的通用 ZIP。可使用同一发布页的 `SHA256SUMS.txt` 校验下载文件。
- 按功能拆分 Rust 的任务读取、进度估算、客户端钩子、窗口和渲染代码。Python 工具共用进程管理、路径解析与测试报文，保留原脚本入口。详见[重构记录](docs/REFACTOR.md)。
- 保留 0.4.1 的界面、进度规则、配置格式、命令行参数和 Hook/MCP 通信协议。Codex 仍使用只读本机记录，其他客户端沿用现有钩子配置。Claude Code 仍不允许接入。
- 升级时先退出旧版，再在原位置替换程序。若移动程序，按[迁移指南](docs/使用说明.md#升级与迁移)更新钩子、Kimi 和 MCP 路径。
- Windows 程序没有发行商签名。Mac 程序使用本地临时签名，未经 Apple 公证。第三方钩子仍为实验性功能，兼容性验证采用模拟客户端，不需要模型订阅。

### Stable release

- Download the Windows x64 portable ZIP or the universal macOS 12+ ZIP for Apple silicon and Intel. Check the archive against `SHA256SUMS.txt` on the release page.
- Rust code is organized by feature. The Python tools share process, path and protocol helpers. The desktop UI, progress rules, settings, CLI options, script entry points and wire protocols remain compatible with 0.4.1.
- Quit Glance before replacing it. If you change its location, [update the configured paths](docs/Guide-en.md). The Windows app is unsigned. The Mac app is ad hoc signed and has no Apple notarization.
- Hook integrations remain experimental. Validation uses simulated hosts without live model accounts. Claude Code remains excluded.

## [v0.4.1](https://github.com/l13260775549-netizen/Glance/releases/tag/v0.4.1) · 预览版

新增 Qwen Code 项目钩子和 Kimi Code CLI 配置预览，扩展了 Antigravity、Grok Build 与其他客户端的模拟接入测试。

## [v0.4.0](https://github.com/l13260775549-netizen/Glance/releases/tag/v0.4.0) · 预览版

加入 Antigravity 和 Grok Build 活动显示、客户端来源检查与 Windows 便携构建，修复 Windows 浮窗边角。

## [v0.3.2](https://github.com/l13260775549-netizen/Glance/releases/tag/v0.3.2) · 公开预览版

提供用于查看本机 Codex 任务进度的 Windows 与 macOS 桌面浮窗。
