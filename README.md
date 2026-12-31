<p align="center">
  <img src="assets/glance-badge.png" width="88" height="88" alt="瞄着星星的像素小橘猫">
</p>

<h1 align="center">余光 · Glance</h1>

<p align="center"><strong>让 AI 在后台忙，你用余光看进度。</strong></p>

<p align="center">
  <a href="README.en.md">English</a> ·
  <a href="docs/使用说明.md">使用说明</a> ·
  <a href="docs/Scenarios.md">场景演示</a> ·
  <a href="docs/Guide-ja.md">日本語</a> ·
  <a href="docs/Guide-de.md">Deutsch</a>
</p>

余光是用 Rust 写的 macOS 和 Windows 桌面浮窗。它可以在同一个胶囊里显示 Codex、Google Antigravity、Grok Build、Qwen Code 和 Kimi Code CLI 的任务，提醒你哪项需要确认、哪项已经结束。

浮窗在本机刷新，不调用模型，不需要 API Key，也不额外消耗模型 token。你在各客户端运行的任务仍按各自的订阅或用量计费。

## 下载 v0.4.3 正式版

| 系统 | 下载 | 安装 |
| --- | --- | --- |
| Windows 10 / 11 x64 | [便携版 ZIP](https://github.com/l13260775549-netizen/Glance/releases/download/v0.4.3/Glance-Windows-x64.zip) | 完整解压到固定目录，打开 `Glance.exe` |
| macOS 12 及以上，Apple 芯片或 Intel | [通用版 DMG](https://github.com/l13260775549-netizen/Glance/releases/download/v0.4.3/Glance-macOS-Universal.dmg) · [ZIP](https://github.com/l13260775549-netizen/Glance/releases/download/v0.4.3/Glance-macOS-Universal.zip) | 将 `Glance.app` 拖到「应用程序」，从那里启动 |

[SHA-256 校验值](https://github.com/l13260775549-netizen/Glance/releases/download/v0.4.3/SHA256SUMS.txt) · [发布说明](https://github.com/l13260775549-netizen/Glance/releases/tag/v0.4.3) · [更新日志](CHANGELOG.md) · [从源码构建](docs/Development.md)

**首次打开**　Windows ZIP 和 Mac 磁盘映像内有四语图文指南 `START-HERE.html`。三个安装包与程序均可核验 GitHub 构建来源。Windows 版没有发行商签名，Mac 版使用临时签名，未经 Apple 公证，首次打开仍可能收到提示。[查看安全提示与校验步骤](docs/使用说明.md#第一次打开)

**从旧版升级**　退出余光后在原位置替换即可。若更换安装位置，请先卸载项目钩子，再从新位置重新安装。Kimi 和 MCP 的路径需要手动更新。[查看升级步骤](docs/使用说明.md#升级与迁移)

[Code signing policy · 签名与来源](CODE_SIGNING.md) · [隐私说明](PRIVACY.md) · [报告安全问题](SECURITY.md)

## 游戏模式

默认开启。全屏看视频、玩游戏或演示时，余光会收起浮窗，继续在后台跟踪任务。进度变化、等待确认和暂时无响应都不会打断你。退出全屏后，浮窗自动恢复。

只有正在跟踪的任务完成、失败或停止时，才会出现约 2.4 秒的静默提示。提示只显示状态和数量，不显示对话标题、项目名或头像。鼠标可以直接穿透，键盘焦点留在原应用。短时间内连续结束的任务会合并显示，重新进入全屏不会重播旧消息。

<p align="center"><img src="docs/media/game-mode-zh.png" width="337" alt="示例：三项任务完成、一项停止、两项失败，画面只显示各自的数量"></p>

可在系统托盘、Mac 菜单栏或浮窗右键菜单切换 **游戏模式 · 全屏隐藏**。检测依据是前台应用是否覆盖整块屏幕，普通最大化窗口通常会保留浮窗。独占全屏或受保护的画面可能挡住提示，退出全屏后可查看结果。

## 预览任务

<p align="center">
  <img src="docs/media/demo-zh.gif" width="700" alt="从待机到三项并行，支付接口停在 42% 标红，登录页完成后另外两项继续显示">
</p>

上方是 12 秒的 Codex 模拟任务演示，时间经过压缩。只有确认主任务成功结束，余光才会显示 **100%**。

无需登录或开通订阅即可预览五个平台的模拟任务。Windows 在程序目录运行 `.\Glance.exe --demo-platforms --lang zh`，Mac 在终端运行 `/Applications/Glance.app/Contents/MacOS/Glance --demo-platforms --lang zh`。

<p align="center">
  <img src="docs/media/platforms-zh.png" width="630" alt="多平台模拟任务，Codex 已到 76%，Antigravity 进行中，Grok 等待确认">
</p>

## 连接客户端

| 客户端 | 接入方式 | 点任务时 |
| --- | --- | --- |
| Codex | 打开余光，自动只读识别本机记录 | 通过已注册的 `codex://` 链接回到会话 |
| Google Antigravity | 按项目安装 `antigravity` 钩子 | 展开本地任务列表 |
| Grok Build 终端 | 按项目安装 `grok` 钩子 | 展开本地任务列表 |
| Grok Build 桌面端（Agents Window） | 按项目安装 `grok-desktop` 钩子 | 展开本地任务列表 |
| 通义千问 Qwen Code | 按项目安装 `qwen` 钩子 | 展开本地任务列表 |
| Kimi Code CLI | 用 `--hooks-config kimi` 预览，手动追加到个人 TOML 配置 | 展开本地任务列表 |

所有新增钩子均为**实验性支持**。独立模拟客户端会启动实际钩子并检查浮窗显示，尚未使用真实账号联调。浮窗显示运行状态，展开后可查看已记录的操作次数。只有能确认进度时才显示百分比。

### 在项目中启用钩子

**Windows 旧版 Grok 用户**　若余光仍在原路径，请在已启用的项目中用原标识 `grok` 或 `grok-desktop` 再执行一次 `--install-hooks`，核对新命令并重新加载钩子。v0.4.3 让 PowerShell 等待钩子运行完毕，避免启动较慢时漏报事件。

在 Windows 上，进入 `Glance.exe` 所在文件夹并打开 PowerShell。先查看配置，再把示例路径换成你的项目目录执行安装。

```powershell
.\Glance.exe --hooks-config antigravity | Out-Host
.\Glance.exe --install-hooks antigravity 'D:\Projects\MyApp' | Out-Host
```

使用 Grok Build 或 Qwen Code 时，把 `antigravity` 换成表中的对应标识。卸载时把 `--install-hooks` 换成 `--remove-hooks`，保留客户端标识和项目路径。Mac 上可用 `/Applications/Glance.app/Contents/MacOS/Glance` 和本机项目路径。

钩子会在项目中执行本地命令。只在可信项目中启用，核对客户端提示中的命令和程序路径。配置包含本机路径，提交项目代码前请检查变更。启动余光，按客户端要求重新加载钩子，再开始新任务。[查看使用说明](docs/使用说明.md)

## 同时运行多个 Codex 任务

比如你同时让 Codex 重构登录页、修复支付接口、导出图标，自己正在写发布说明。

| 你看到了什么 | 你可以怎么做 |
| --- | --- |
| 三条独立进度，位置按启动顺序保持稳定 | 继续手头的工作，用余光扫一眼即可 |
| 只有支付接口那一项变红 | 悬停看原因，分清进度慢、长时间无进展或失败，再决定要不要点进去 |
| 出现黄色暂停标记 | 有明确记录表明任务在等你确认或输入，点对应行回到会话 |
| 登录页达到 100%，浮窗短暂放大 | 完成提醒下方仍能看到另外两项。几秒后浮窗自动收回 |
| 同时开了六个任务 | 点 **+N** 展开全部，滚轮查看，按 Esc 收起。收起时红、黄提示仍能看到 |

[看完整图解，在本机试六个模拟任务 →](docs/Scenarios.md)

## 按你的习惯摆放

- **靠边停放**　拖到屏幕上、下边自动横排，靠左、右边自动竖排。右键可以置顶、锁定位置或回到顶部。
- **调大小和透明度**　按住 Mac 的 Option 或 Windows 的 Alt 滚动，大小范围为 60%～200%。玻璃透明度可独立调节，文字和进度条保持清晰。可选减少动态效果。
- **换头像和语言**　点小猫选择、粘贴或拖入图片。余光仅在本机保存缩略图。右键可以切换简体中文、英语、日语和德语，项目名保留原文。
- **选择启动方式**　默认手动打开，也可选择登录自启或跟随 Codex 桌面端。只用终端时推荐手动或登录自启。

## Codex 的数字是怎么算的

- **读到明确的计划**　完成四步中的两步显示 50%。计划全部勾完会先停在 99%，等待本轮任务真正结束。
- **只有活动记录**　结合操作发生的时间和同一会话以往的耗时估算。短时间连续出现很多工具事件不会按条数等比例加速。代码改动量、未来步骤和剩余时间都可能未知。
- **暂时没有消息**　不会按秒自行涨到 100%。等待确认时暂停，同步中断时保留最后读数并灰显。失败和取消有各自的状态。

余光依赖本机可用的 Codex 记录。只有云端记录、记录格式变化或缺少中间事件时，可能看不到任务，或只能看到少量进度变化。[查看识别规则和常见问题](docs/使用说明.md)

## 隐私和可选 MCP

显示任务无需 MCP。余光不发送消息、不代你批准操作、不上传记录、不监听网络端口。浮窗会显示本机项目名和任务标题，分享屏幕前请留意。

如需让 Codex 查询进度，运行 `Glance --mcp-config` 生成配置。仅允许 Codex 直接启动 `Glance --mcp`，菜单栏和托盘已移除通用配置复制入口。`progress` 只返回 Codex 任务，可传入 `{"id":"B"}` 只看 B。

```json
[["A",76,"run"],["B",42,"stuck"]]
```

三列依次是临时编号、百分比和状态。返回值省去标题、路径和会话 ID。注册工具和显式查询可能计入 token，普通显示无需 AI 轮询。[配置与状态对照](docs/使用说明.md)

官方版本禁止 Claude Code 接入，按发起调用的客户端判断。Qwen Code 和 Kimi Code CLI 是首批国产客户端。网页聊天、模型 API 和没有本地事件的纯云端任务均不在接入范围内。

## 旧版下载 · 0.3.2

以下旧版仅支持 Codex，不含后续版本的多平台支持、接入限制和 Windows 圆角修复。

| 系统 | 0.3.2 预览版 | 打开方式 |
| --- | --- | --- |
| macOS 12 及以上，Apple 芯片和 Intel | [Mac 通用版 ZIP](https://github.com/l13260775549-netizen/Glance/releases/download/v0.3.2/Glance-macOS-Universal.zip) | 解压后将 `Glance.app` 放进「应用程序」，双击打开 |
| Windows 10 / 11 x64 | [Windows 版 ZIP](https://github.com/l13260775549-netizen/Glance/releases/download/v0.3.2/Glance-Windows-x64.zip) | 完整解压到固定文件夹，双击 `Glance.exe` |

Mac 版使用本地临时签名，未经过 Apple 公证。Windows 版没有发行商签名。请核对[发布说明与校验值](https://github.com/l13260775549-netizen/Glance/releases/tag/v0.3.2)。

## 开发与许可

[Windows 和 macOS 自动测试](https://github.com/l13260775549-netizen/Glance/actions/workflows/verify.yml) · [构建和测试](docs/Development.md) · [重构说明](docs/REFACTOR.md) · [测试记录](docs/TEST-REPORT.md) · [英文简介](README.en.md)

欢迎通过 [Issues](https://github.com/l13260775549-netizen/Glance/issues) 报告问题。请写明系统、余光版本、操作步骤与预期结果。请遮住任务名、路径和账号信息，无需提供聊天记录或本机数据库。

项目采用 [MIT 许可](LICENSE)。随附字体和第三方依赖保留各自的许可，详见 [OFL](assets/OFL.txt) 与 [第三方声明](assets/THIRD-PARTY-NOTICES.txt)。余光是独立的社区项目。
