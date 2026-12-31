# 隐私说明 · Privacy

余光的桌面程序和随附的本机钩子不会自动上传任务、聊天或使用统计。无需注册余光账号。浮窗刷新不调用模型，不监听网络端口。你使用的 AI 客户端、操作系统和下载平台各自有独立的数据处理规则。

## 本机使用的数据

| 入口 | 读取及用途 | 保留位置 |
| --- | --- | --- |
| Codex | 从 `CODEX_HOME` 或默认的 `.codex` 目录只读查询 SQLite 和本机会话文件。使用标题、项目、会话与轮次标识、步骤、时间、工具活动及结果标记来展示和估算进度 | 源记录由 Codex 管理，余光不修改它们。任务标题可能显示在屏幕上 |
| 项目钩子 | 本机子进程从标准输入接收客户端事件，可能含有敏感字段。检查调用来源、环境标记和事件类型，提取任务生命周期及标识 | `glance-events-v1` 临时信箱写入客户端类型、散列后的标识、阶段和时间。信箱不保存提示词、工具参数、原始路径或聊天记录。散列标识仍可关联事件 |
| 可选 MCP | 仅通过本机标准输入输出向允许的 Codex 调用方返回临时编号、百分比及状态。调用方如何继续使用这些结果取决于客户端配置 | `progress.json` 保存精简快照。正常退出会清理快照和信箱，异常退出可能留下文件 |
| 游戏模式 | 启用后，通过系统的前台窗口、显示器边界和全屏状态判断是否隐藏浮窗。仅使用本机窗口元数据，不读取窗口标题或截取屏幕 | 只保存功能开关，不记录前台应用、窗口标识或使用历史。提示只显示任务状态和数量 |
| 设置、启动与头像 | 保存语言、大小、透明度、位置、启动偏好等。仅在选择头像或粘贴图片时处理相应图像。启用开机启动时会设置本机登录项 | `settings.json`、`avatar.png`、`instance.lock` 及系统登录设置 |

点击任务会把经过格式检查的会话链接交给关联程序。使用复制功能会把所选内容写入系统剪贴板。系统剪贴板同步、屏幕共享以及客户端的网络行为由各自的设置控制。项目配置和可选 MCP 配置可能含有程序绝对路径，提交或分享前请检查。

## 查看与清理

Windows 默认目录为 `%LOCALAPPDATA%\CodexIsland`，macOS 为 `$HOME/Library/Application Support/CodexIsland`。环境变量 `ISLAND_CONFIG_DIR` 可覆盖该位置。为保留升级兼容性，目录名称沿用旧版。

1. 按[使用说明](docs/使用说明.md)关闭登录启动、移除各项目中由余光安装的钩子。按需移除手动添加的 Kimi 和 MCP 条目。
2. 退出余光。如要清除本机偏好与头像，核实实际配置位置，仅删除上表所列的余光文件。自定义目录可能包含其他文件。保留 Codex 的数据库与会话。
3. 删除程序。仅卸载应用不会自动移除外部客户端中手动配置的规则。

## English summary

Glance processes task data locally. The overlay and its hooks have no automatic uploads, telemetry, model calls or network listener. Codex databases and session files are read-only. Titles can be visible on screen. Hooks receive client payloads on standard input and retain only the client, hashed identifiers, phase and time in a temporary mailbox. These identifiers can link events. Optional MCP replies contain local labels, percentages and states. Clients may handle those replies under their own policies.

Game mode checks foreground window metadata, display bounds and system full-screen state locally. It does not read window titles or capture the screen. The preference is saved, but foreground identities and usage history are discarded. Result notices show only status and counts.

Preferences and avatars live in `%LOCALAPPDATA%\CodexIsland` or `$HOME/Library/Application Support/CodexIsland`, unless overridden by `ISLAND_CONFIG_DIR`. A crash can leave temporary files. Before removing the app, disable login startup, remove project hooks and manual Kimi or MCP entries, then quit Glance. Only remove Glance's own files. Keep the original client records. Clipboard sync, screen sharing and opening a conversation link are controlled by the OS or associated app.

GitHub handles release downloads, CI and public build attestations. These involve project files and build metadata. User profiles are excluded from release packages. Running verification commands that query GitHub can disclose the requested artifact digest and network metadata to GitHub.
