# 余光开发说明

[首页](../README.md) · [使用说明](使用说明.md) · [测试记录](TEST-REPORT.md)

## 进度计算

- 优先读取已完成步骤，支持索引中的结构化计划和当前会话中内置的 `update_plan`。更新计划时不读取步骤文案来猜测任务量。完成全部步骤后最高显示 99%，仅主任务成功结束才显示 100%。
- 没有计划时，把同一 2.5 秒内的操作合并估算，起步时限制重复调用带来的涨幅。计算时按实际发生时间合并父子任务，重叠时段只计一次。优先采用确认的操作耗时、文件变更、生成结果和阶段变化。参考同会话中至多 15 次已完成任务的时长，历史样本不足时采用默认值。
- 收到完成状态时，进度条和数字从上一帧同步过渡到 100%。同屏的其他任务刷新不会打断它。短暂卡顿后分帧补齐，长时间挂起后直接跟上最新状态。MCP 始终使用已确认的目标值。
- 记录格式会随版本变化。任务有时只提供开始和结束标记，缺少中间信息时百分比会有明显误差。[Codex App Server 的事件说明](https://learn.chatgpt.com/docs/app-server)介绍了计划、消息阶段和轮次状态。本程序不启动新的服务或恢复现有对话。

## 数据如何流动

1. `src/watch.rs` 监听本地文件变化，合并短时间内的重复通知。Mac 使用 `kqueue` 补充监听 SQLite 的写入。应用在静止时停止动画绘制。
2. `src/source.rs` 用只读 SQLite 连接查询 `CODEX_HOME` 下的 `state_*.sqlite` 和 `thread_history_*.sqlite`。只投影任务展示和估算需要的字段。`src/tail.rs` 在对应的本机会话文件中增量补查步骤更新，没有历史索引时读取事件类型、时间和状态。不会写入聊天、恢复会话、发送按键或让模型定时汇报。
3. `src/model.rs` 用会话和轮次共同标识每项任务。计划优先，缺少步骤时交给 `src/estimate.rs` 用分组后的本地活动与过去的时长估算。只随新证据推进。数字代表估算，不能证明某个工作量已经交付。等待确认时冻结，断开时灰显，完成、取消和失败各自处理。
4. `src/layout.rs`、`src/paint.rs`、`src/desktop.rs` 处理布局、玻璃材质上的文字和进度条、点击、动画与多屏停靠。`src/platform/` 封装各系统窗口、托盘、剪贴板、文件选择器与登录启动。
5. `src/mcp.rs` 提供可选的本机 stdio 服务。浮窗自动刷新不走模型、MCP 或网络。运行时仅把编号、百分比和状态写入本机临时快照。正常退出移除快照，异常退出也不会把旧文件当成在线进度。

本地索引属于版本相关的实现细节。未写入本机的云任务、超出兼容范围的旧日志、未识别的数据格式都可能漏报。冷启动只接入有近期活动的任务，避免把陈旧记录误判成正在执行。没有动静的长编译也可能标红。详情见[使用说明](使用说明.md)。

## 可选 MCP

在菜单栏或托盘点「复制 MCP 配置」，也可以运行 `Glance --mcp-config` 输出当前可执行文件的配置。按需将配置加到支持本机 stdio 的客户端。不自动修改用户的 Codex 配置。

唯一工具为 `progress`。传入 `{}` 返回所有进度，传入 `{"id":"B"}` 只返回 B。示例结果为 `[["A",76,"run"],["B",42,"stuck"]]`。编号不包含标题、路径和会话 ID。未打开浮窗时，显式查询可直接读取一次本机状态。初始化、工具发现和心跳不读取任务。没有监听网络端口，远程网页端不能直接连接本机 stdio。

接口参考 [Codex 的 MCP 设置](https://developers.openai.com/codex/mcp/)、[本地会话命令与链接](https://learn.chatgpt.com/docs/reference/commands#chats) 和 [MCP stdio 传输约定](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports)。跳转只使用经过格式检查的 `codex://threads/<thread-id>` 链接。需要系统已注册可用的处理程序。

## 从源码构建

需要稳定版 Rust 1.91 或以上，推荐使用当前稳定版，保留 `Cargo.lock`。Mac 打包需要 Xcode Command Line Tools 和 Python 3，Windows 原生编译使用 MSVC 的 C++ 构建工具和 Windows SDK。SQLite 随程序静态编译。

### Mac 通用版

```sh
source scripts/env.sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
bash scripts/build-mac.sh
```

脚本构建两个架构，合并为通用程序，打包现有图标、执行本地临时签名并打包。二进制放在应用的 `Contents/MacOS/Glance`。本地临时签名没有经过 Apple 公证。

### Windows x64

在 PowerShell 开发环境运行以下命令。

```powershell
rustup target add x86_64-pc-windows-msvc
.\scripts\build-windows.ps1
```

也可以在 Mac 上交叉构建。当前 Windows 测试包使用以下方式生成。需要 Python 3 与 Zig 0.14.1，可用 `ZIG_BINARY` 指定绝对路径。

```sh
source scripts/env.sh
rustup target add x86_64-pc-windows-gnu
bash scripts/cross-windows.sh
```

脚本会构建测试程序。交叉编译本身不会运行 Windows 测试。发行包无 Windows 发行商签名。

## 开发验证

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
python3 scripts/check-live.py "$app"
python3 scripts/check-load.py "$app"
python3 scripts/check-stdio.py "$app"
python3 scripts/check-pacing.py "$app"
```

- `--render work/screens` 使用模拟任务导出两组界面。目录中是浅色，`dark/` 中是深色，每组 18 种状态。系统实时合成的背后模糊和阴影只在实际浮窗中可见。
- `--render`、`--demo` 和 `--smoke` 可附加 `--lang zh`、`--lang en`、`--lang ja` 或 `--lang de`。例如 `--demo 3 --lang ja` 打开日文三任务示例。测试与日常偏好分开保存。
- `scripts/check-languages.py` 在临时目录检查四种语言和两套配色的 144 个界面。Mac 还会核对 6 种进程内语言偏好，不修改系统设置。添加 `--native` 会依次打开四个模拟浮窗，检查菜单或窗口标题、焦点和界面。测试 EXE 时可用 `ISLAND_WINE` 指定 Wine。
- `--demo 6` 打开独立的模拟窗口，不跳转真实会话、不更改登录项。右键选退出。`--smoke` 循环验证 12 个界面状态后自动退出。`--native-bench` 只写临时模拟库，测量数据库提交到原生窗口首次提交含变化数字的画面的耗时。
- `--probe` 对本机做一次只读检查，仅输出编号、估算值、状态、操作数和计时。`--measure 12` 用临时设置运行 12 秒。Mac 可用 `python3 scripts/profile-mac.py "$app" 18` 采样资源。
- `check-live.py` 使用临时数据库、真实浮窗和独立的 MCP 客户端验证 6 项并行。`check-load.py` 在临时的 48 项任务和 12,000 条记录上检查读取、预警及文件是否保持不变。两个脚本均可用 `ISLAND_WINE` 指定 Wine 加载程序以检查 Windows EXE，建议使用隔离的 `WINEPREFIX`。
- 两个平台都打包后，在 Mac 上运行 `python3 scripts/check-release.py` 检查安装包、可执行文件、依赖、签名和压缩包内容。运行 `python3 scripts/bundle-source.py` 生成仅含项目输入和文档的源码压缩包。
- `check-pacing.py` 在模拟数据库复现第一秒完成 300 个操作、后续持续工作、运行中加入子任务三种情况。可加 `--previous 旧程序路径`，无需打开真实会话。
- `python3 scripts/check-estimates.py --home "$HOME/.codex" --binary "$app"` 为手动选择的本机回放检查。可选参数 `--previous 旧程序路径` 在同一批临时数据库上运行两个版本。需支持 `octet_length()` 的 Python SQLite 库，脚本只输出汇总。它用已耗时间占比做参照，不能测出真实工作量。
- 额外的协议验证使用 Node 与 `@modelcontextprotocol/sdk`，示例 token 计数使用 `js-tiktoken`。依赖安装到 `work/` 即可，运行应用不需要这两个包。

```sh
npm install --prefix work/test-tools @modelcontextprotocol/sdk@1.32.3 js-tiktoken@1.0.21
export NODE_PATH="$PWD/work/test-tools/node_modules"
node scripts/check-mcp.cjs "$app"
node scripts/token-check.cjs "$app"
```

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
