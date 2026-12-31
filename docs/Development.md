# 余光开发说明

[首页](../README.md) · [使用说明](使用说明.md) · [测试记录](TEST-REPORT.md) · [重构目录与验证](REFACTOR.md)

## 进度计算

- 优先读取已完成步骤，支持索引中的结构化计划和当前会话中内置的 `update_plan`。更新计划时不读取步骤文案来猜测任务量。完成全部步骤后最高显示 99%，仅主任务成功结束才显示 100%。
- 没有计划时，把同一 2.5 秒内的操作合并估算，起步时限制重复调用带来的涨幅。计算时按实际发生时间合并父子任务，重叠时段只计一次。优先采用确认的操作耗时、文件变更、生成结果和阶段变化。参考同会话中至多 15 次已完成任务的时长，历史样本不足时采用默认值。
- 收到完成状态时，进度条和数字从上一帧同步过渡到 100%。同屏的其他任务刷新不会打断它。短暂卡顿后分帧补齐，长时间挂起后直接跟上最新状态。MCP 始终使用已确认的目标值。
- 记录格式会随版本变化。任务有时只提供开始和结束标记，缺少中间信息时百分比会有明显误差。[Codex App Server 的事件说明](https://learn.chatgpt.com/docs/app-server)介绍了计划、消息阶段和轮次状态。本程序不启动新的服务或恢复现有对话。

## 数据如何流动

1. `src/features/observer/` 监听本地文件变化，合并短时间内的重复通知。Mac 使用 `kqueue` 补充监听 SQLite 的写入。应用在静止时停止动画绘制。
2. `src/features/codex/` 用只读 SQLite 连接查询 `CODEX_HOME` 下的 `state_*.sqlite` 和 `thread_history_*.sqlite`。只投影任务展示和估算需要的字段。`src/features/codex/rollout/` 在对应的本机会话文件中增量补查步骤更新，没有历史索引时读取事件类型、时间和状态。不会写入聊天、恢复会话、发送按键或让模型定时汇报。
3. `src/features/progress/` 用会话和轮次共同标识每项任务。计划优先，缺少步骤时交给 `src/features/progress/estimate.rs` 用分组后的本地活动与过去的时长估算。只随新证据推进。数字代表估算，不能证明某个工作量已经交付。等待确认时冻结，断开时灰显，完成、取消和失败各自处理。
4. `src/presentation/layout/`、`src/presentation/paint/`、`src/app/desktop/` 处理布局、玻璃材质上的文字和进度条、点击、动画与多屏停靠。`src/infrastructure/platform/` 封装各系统窗口、托盘、剪贴板、文件选择器与登录启动。
5. `src/features/mcp/` 提供可选的本机 stdio 服务。浮窗自动刷新不走模型、MCP 或网络。运行时仅把编号、百分比和状态写入本机临时快照。正常退出移除快照，异常退出也不会把旧文件当成在线进度。

本地索引属于版本相关的实现细节。未写入本机的云任务、超出兼容范围的旧日志、未识别的数据格式都可能漏报。冷启动只接入有近期活动的任务，避免把陈旧记录误判成正在执行。没有动静的长编译也可能标红。详情见[使用说明](使用说明.md)。

## 游戏模式

运行时通过 `src/infrastructure/platform/{win,mac}/fullscreen.rs` 查询前台窗口和实际显示器范围。`src/features/game_mode/` 负责检测间隔、退出防抖和终态合并。每 350 毫秒最多检测一次，首次命中立即隐藏，连续两次离开才恢复。关闭开关时跳过检测。

`src/app/desktop/runtime.rs` 在切换鼠标穿透前隐藏窗口。全屏时继续接收任务，在确认原生窗口支持穿透后才短暂显示结果。`src/presentation/draw/notice.rs` 只接收三种状态的计数，提示从首个事件起最多保留约 2.4 秒。进入全屏前已有的历史结果不会重放。

## 扩展本地客户端

0.4.3 支持五个钩子入口，包括 [Antigravity](https://antigravity.google/docs/hooks/)、[Grok Build 终端](https://docs.grok.com/build/features/hooks)、[Grok Build Agents Window](https://docs.grok.com/build/agents-window/hooks)、[Qwen Code](https://qwenlm.github.io/qwen-code-docs/en/users/features/hooks/) 和 [Kimi Code CLI](https://www.kimi.com/code/docs/en/kimi-code-cli/customization/hooks.html)。项目配置、启用和卸载见[使用说明](使用说明.md)。在临时项目中测试时，先用 `--hooks-config` 检查命令，再调用 `--install-hooks` 和 `--remove-hooks`。Kimi 只预览用户级 TOML。Grok 桌面版兼容 [Cursor 宿主进程](https://docs.grok.com/build/agents-window/enterprise/endpoint-security)，同时要求对应的环境变量。

新客户端共用的接口在 [src/features/hooks/mod.rs](../src/features/hooks/mod.rs)。继续接入其他客户端前，先确认它提供本地任务事件。只有模型 API 或聊天网页时，不能据此推断项目任务进度。新客户端需要完成以下步骤。

1. 在 `src/shared/client.rs` 的 `Client` 和 `Client::ALL` 中注册标识、显示名，并在 `origin.rs` 限定允许的原生宿主。未知来源和 Claude Code 不得写入事件。当前按调用进程、环境及事件格式检查，无法防御有权限改动本机程序的用户。
2. 按 `Adapter` 的 `decode` 和 `reply` 在 `native/decoders.rs` 解码并通过 `native/mod.rs` 校验，返回客户端协议所需的最小响应。只提取会话、轮次、操作标识及 `Phase`。回复不能审批工具、追加提示词或发起模型调用。没有确切成功信号时不可填报 100%。
3. 在 `setup.rs` 加入可预览、可重复安装和卸载的项目配置。不要改动全局设置。遇到同名但内容不同的配置时保留用户文件并报错。
4. 复用 `stream.rs` 的本地事件队列、标识转换、去重和超时机制。界面只消费归一化任务。增加脱敏事件测试，覆盖取消、失败、乱序、重复、子任务和拒绝来源，再扩充 `scripts/check-hooks.py`。开发验证不需要真实提示词或供应商 API 密钥。

## 可选 MCP

运行 `Glance --mcp-config` 输出配置，按需加到本机 Codex。只接受受支持的 Codex 父进程直接启动的 stdio 连接，其他来源会被拒绝。不会自动修改用户配置。MCP 只返回 Codex 任务，不暴露其他客户端的活动。

唯一工具为 `progress`。传入 `{}` 返回所有进度，传入 `{"id":"B"}` 只返回 B。示例结果为 `[["A",76,"run"],["B",42,"stuck"]]`。编号不包含标题、路径和会话 ID。未打开浮窗时，显式查询可直接读取一次本机状态。初始化、工具发现和心跳不读取任务。没有监听网络端口，远程网页端不能直接连接本机 stdio。

接口参考 [Codex 的 MCP 设置](https://developers.openai.com/codex/mcp/)、[本地会话命令与链接](https://learn.chatgpt.com/docs/reference/commands#chats) 和 [MCP stdio 传输约定](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports)。跳转只使用经过格式检查的 `codex://threads/<thread-id>` 链接。需要系统已注册可用的处理程序。

## 从源码构建

需要稳定版 Rust 1.91 或以上，推荐使用当前稳定版，保留 `Cargo.lock`。Mac 打包需要 Xcode Command Line Tools 和 Python 3，Windows 原生编译使用 MSVC 的 C++ 构建工具和 Windows SDK。SQLite 随程序静态编译。

### Mac 通用版

```sh
source scripts/env.sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
bash scripts/build-mac.sh
python3 scripts/check-release.py --macos-only outputs
```

脚本构建两个架构，合并为通用程序，打包现有图标、执行本地临时签名并打包。二进制放在应用的 `Contents/MacOS/Glance`。本地临时签名没有经过 Apple 公证。

### 发布与来源证明

先为当前 main 提交创建草稿，目标填写完整的提交 SHA，标签用 Cargo 版本号加 `v` 前缀。手动运行 [Stage release packages](../.github/workflows/stage-release.yml)，输入草稿数字 ID。工作流只允许在公开仓库的 main 上执行。Windows 构建便携 ZIP，macOS 构建通用 ZIP 和 DMG。挂载 DMG 时会检查应用、临时签名、安装指引和「应用程序」快捷方式，再卸载映像。

两端在上传前运行解压后的应用，生成并核验 GitHub 来源证明。任务只附加文件到版本号和提交均匹配的草稿，不覆盖同名附件。正式发布前下载三个附件，按[签名政策](../CODE_SIGNING.md)逐个验证，通过后生成 `SHA256SUMS.txt`，再核对发布页。测试或生成证明失败时保持草稿状态。

### Windows x64

在 PowerShell 开发环境运行以下命令。

```powershell
rustup target add x86_64-pc-windows-msvc
.\scripts\build-windows.ps1
```

默认的 Windows 构建脚本静态链接 MSVC 运行库。也可以在 Mac 上交叉构建，需要 Python 3 与 Zig 0.14.1，可用 `ZIG_BINARY` 指定绝对路径。

```sh
source scripts/env.sh
rustup target add x86_64-pc-windows-gnu
bash scripts/cross-windows.sh
```

脚本会构建测试程序。交叉编译本身不会运行 Windows 测试。发行包无 Windows 发行商签名。

## 开发验证

保留 `scripts/*.py` 命令行入口。工具代码按用途放在 `scripts/glance_tools/` 下，各脚本通过 `runtime.py` 解析可执行文件路径和测试环境，通过 `transport.py` 生成 MCP 测试报文。模拟宿主和原生 Hook 报文见 `hooks/`，SQLite 回放和负载检查见 `progress/`，发布包与资源检查见 `release/`。Python 仅用于开发验证和打包，桌面程序运行时不需要 Python。

```sh
source scripts/env.sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked --release
cargo build --locked --release
app="$CARGO_TARGET_DIR/release/glance"
"$app" --render work/screens --lang de
"$app" --smoke --lang en
"$app" --native-bench 45
python3 scripts/check-languages.py "$app"
python3 scripts/check-hooks.py "$app"
python3 scripts/check-integration.py "$app"
python3 scripts/check-live.py "$app"
python3 scripts/check-load.py "$app"
python3 scripts/check-stdio.py "$app"
python3 scripts/check-pacing.py "$app"
```

- `--render work/screens` 使用模拟任务导出两组界面。目录中是浅色，`dark/` 中是深色，每组 20 种状态。可用 `--demo-platforms --lang zh` 查看五平台同屏演示。
- `--render`、`--demo` 和 `--smoke` 可附加 `--lang zh`、`--lang en`、`--lang ja` 或 `--lang de`。例如 `--demo 3 --lang ja` 打开日文三任务示例。测试与日常偏好分开保存。
- `python scripts/check-game-mode.py <程序路径>` 通过隔离的模拟客户端验证 12 个状态，包括全屏切换、焦点、鼠标穿透、静默、自动消失与历史结果。Windows 本地使用不激活的透明窗口。GitHub 托管的 Windows 和 macOS 测试机使用真实前台窗口，Mac 测试需要 Swift 和可用的桌面。开关只在隔离的测量模式下允许指定测试窗口。
- `scripts/check-languages.py` 在临时目录检查四种语言和两套配色的 160 个界面。Mac 还会核对 6 种进程内语言偏好，不修改系统设置。添加 `--native` 会依次打开四个模拟浮窗，检查菜单或窗口标题、焦点和界面。测试 EXE 时可用 `ISLAND_WINE` 指定 Wine。
- `--demo 6` 打开独立的模拟窗口，不跳转真实会话、不更改登录项。右键选退出。`--smoke` 循环验证 12 个界面状态后自动退出。`--native-bench` 只写临时模拟库，测量数据库提交到原生窗口首次提交含变化数字的画面的耗时。
- `--probe` 对本机做一次只读检查，仅输出编号、估算值、状态、操作数和计时。`--measure 12` 用临时设置运行 12 秒。Mac 可用 `python3 scripts/profile-mac.py "$app" 18` 采样资源。
- `check-hooks.py` 在临时项目中检查配置、命令行、重复安装与移除，以及未授权来源的拒绝行为。Rust 测试覆盖原生事件转换、任务合并和 MCP 协议。
- `check-live.py` 使用临时数据库、真实浮窗验证 6 项并行和 MCP 访问限制。`check-load.py` 在临时的 48 项任务和 12,000 条记录上检查读取、预警及文件是否保持不变。两个脚本均可用 `ISLAND_WINE` 指定 Wine 加载程序以检查 Windows EXE，建议使用隔离的 `WINEPREFIX`。
- 在 Windows 上运行 `python -X utf8 scripts/check-release.py --windows-only outputs`，检查 EXE 依赖、图标、版本、清单及 ZIP 文件内容。输出目录可以换成带版本号的路径。
- 两个平台都打包后，在 Mac 上运行 `python3 scripts/check-release.py` 检查安装包、可执行文件、依赖、签名和压缩包内容。运行 `python3 scripts/bundle-source.py` 生成仅含项目输入和文档的源码压缩包。
- `check-pacing.py` 在模拟数据库复现第一秒完成 300 个操作、后续持续工作、运行中加入子任务三种情况。可加 `--previous 旧程序路径`，无需打开真实会话。
- `python3 scripts/check-estimates.py --home "$HOME/.codex" --binary "$app"` 为手动选择的本机回放检查。可选参数 `--previous 旧程序路径` 在同一批临时数据库上运行两个版本。需支持 `octet_length()` 的 Python SQLite 库，脚本只输出汇总。它用已耗时间占比做参照，不能测出真实工作量。
- 额外的本地诊断和 MCP 拒绝测试只使用 Node 内置模块。可选的离线 token 计数脚本只读取合成样例，需要 `js-tiktoken`。应用运行不需要 Node。

```sh
node scripts/check-mcp.cjs "$app"
npm install --prefix work/test-tools js-tiktoken@1.0.21
NODE_PATH="$PWD/work/test-tools/node_modules" node scripts/token-check.cjs
```

## 多客户端联测

需要 Python 3.11 或以上版本、Rust 编译器及图形桌面。Windows 还需 Git for Windows 的 Bash 或 sh。所有任务都是合成数据，无需模型账号或 API 密钥。

1. 在临时项目中安装四种项目钩子，并把 Kimi 的预览保存到临时配置。测试按项目配置编译隔离的模拟宿主，调用与实际使用相同的命令。
2. `--measure` 仅在显式设置 `GLANCE_TEST_PROFILE` 时共享测试目录。该目录必须为空，与 `ISLAND_CONFIG_DIR` 一致，且另行指定 `CODEX_HOME`。测试不修改父进程或事件鉴别规则。每次更新后，在浮窗提交画面时写入不含原始标识或文本的 `hook-state.json`。测试通过该文件核对平台、编号、状态、操作数和可显示的百分比。
3. 对比拒绝来源、同会话跨平台并发、迟到的开始和停止事件、重复操作、等待及恢复、取消和完成。检查任务消失后再关闭测试浮窗，卸载临时配置。另有 Rust 断开和恢复测试、SQLite 联测和负载测试。

[GitHub Actions](../.github/workflows/verify.yml) 在推送 main、针对 main 的拉取请求或手动触发时并行运行 Windows 和 macOS 验证。仅在公开仓库使用标准运行器，不上传构建缓存或测试文件。测试结果可在 [运行记录](https://github.com/l13260775549-netizen/Glance/actions/workflows/verify.yml) 查看。云端作业使用模拟进程，未向任何模型供应商提交任务。

## 第三方资源

[依赖说明](../assets/THIRD-PARTY-NOTICES.txt) 由 `scripts/notices.py` 根据 Cargo 锁定版本生成。日文优先使用系统日文字体。当系统缺字时使用随包附带的 Noto Sans SC 子集，已重命名为 Glance UI Fallback，见 [OFL](../assets/OFL.txt)。字体已随源码提供。重建时将 `@fontsource-variable/noto-sans-sc@6.0.1` 解压到 `work/tools/fonts/package`，安装 Python 的 `fonttools[woff]`，分别运行 `scripts/subset_font.py` 的默认模式及 `--windows` 模式。


## 重建像素图标

原创母图在 `assets/glance.png`。应用构建时直接使用已提交的图标，日常编译无需图像生成工具。维护者更换母图时，可在 macOS 仓库根目录运行以下命令。

```sh
source scripts/env.sh
cargo run --locked --release --example app_icons
iconutil -c icns -o assets/Glance.icns work/Glance.iconset
cargo test --locked --release tests::brand
```

`examples/app_icons.rs` 将图标分别输出为 10 个 Mac 表示、12 个 Windows 尺寸和浮窗用的 192 像素 PNG。大尺寸保留像素台阶，小尺寸单独缩放。测试检查星星、蓝底、脸部、两只眼睛的对比度，以及自定义头像的优先级。Windows 文件图标由 `build.rs` 写入 EXE，菜单栏和浮窗复用小图。

## 重建使用演示

```sh
source scripts/env.sh
GLANCE_CAPTURE=1 cargo test --locked --release walkthrough_renders
swift scripts/encode-demo.swift
```

在 Mac 上，第一条测试将模拟事件交给余光的布局、动画和绘制代码，输出带时间戳的两组画面到 `work/walkthrough/`。第二条命令用 ImageIO 将每组画面写成 GIF。脚本会核对帧数和时长。没有读取用户的任务标题或录制桌面。

首页使用的静态画面可由 `--render` 导出。演示素材只用于仓库文档，无需安装到浮窗内。
