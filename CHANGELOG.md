# 余光 Glance 更新日志 · Changelog

[中文说明](README.md) · [English](README.en.md) · [所有版本](https://github.com/l13260775549-netizen/Glance/releases)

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
