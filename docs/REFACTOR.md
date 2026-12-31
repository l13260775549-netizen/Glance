# Glance 0.4.1 重构与本地验证

[开发说明](Development.md) · [完整目录树](#完整目录树) · [本地验证](#本地验证)

本次以 `61c8fe1` 为基线，保持版本、原有 CLI、文件格式、Hook 和 MCP 协议。`src/main.rs` 从 177 行缩至 14 行。15 个 Python 脚本保留原路径，具体实现集中在 `scripts/glance_tools/`。桌面程序无需 Python。

## 依赖边界

- `app` 负责选择启动模式、持有实例锁、连接窗口与任务监听。`Desk` 把输入状态交给 `Interaction`，把渲染缓存交给 `Renderer`。桌面循环通过 `Native` 接口调用系统窗口。
- `observer` 组合 `codex` 和 `hooks` 的观测结果。`Feed` 处理数据库重连与轮询节奏，`Watch` 处理线程、通知合并与关闭。`progress` 保存任务生命周期和估算规则，不依赖窗口或具体客户端的报文。
- `presentation` 提供窗口接口、布局和绘图。`infrastructure/platform` 实现对应接口，`infrastructure/storage` 管理配置与本机文件。`shared` 存放无业务状态的基础类型。
- 功能之间通过各自的 `mod.rs` 使用公开类型，解码器、游标、索引和快照实现留在所属模块。Python 从测试进程调用 Rust 可执行文件，`runtime.py` 统一路径、进程与临时环境，`transport.py` 和 `hooks/protocol.py` 各自维护协议样本。

## 核心文件拆分对照

Rust 路径相对 `src/`，Python 路径相对 `scripts/`。行数取自重构前的版本。

| 原文件 | 原行数 | 现在从哪里查找 |
|---|---:|---|
| `main.rs` | 177 | `main.rs` 装配，`app/mod.rs` 分发参数与启动模式，`app/diagnostic.rs` 组织诊断 |
| `desktop.rs` | 1,033 | `app/desktop/` 下的 `mod.rs`、`input.rs`、`render.rs`、`runtime.rs`、`diagnostics.rs` |
| `source.rs` | 674 | `features/codex/` 下的读取器、`index.rs` 和 `activity.rs` |
| `tail.rs` | 575 | `features/codex/rollout/` 下的文件发现、`cursor.rs` 与 `events.rs` |
| `model.rs`、`estimate.rs` | 504、203 | `features/progress/` 下的类型、`ledger.rs`、`estimate.rs`、`samples.rs`，公共时间类型移至 `shared/` |
| `watch.rs`、`kqueue.rs` | 231、141 | `features/observer/` 下的线程与通知、`feed.rs`、`kqueue.rs` |
| `hooks/native.rs` | 588 | `features/hooks/native/` 分离公共校验与回复、`decoders.rs` 和 `tests.rs`。客户端标识在 `shared/client.rs` |
| `mcp.rs` | 285 | `features/mcp/mod.rs` 处理协议，`snapshot.rs` 管理快照 |
| `config.rs` | 216 | `shared/settings.rs` 定义配置，`infrastructure/storage/` 负责存取与头像 |
| `platform/win.rs`、`platform/mac.rs` | 1,025、985 | `infrastructure/platform/{win,mac}/` 按事件、登录、原生宿主与系统绘制拆分，公共窗口接口在 `presentation/native.rs` |
| `draw.rs`、`layout.rs`、`paint.rs` | 759、815、648 | `presentation/{draw,layout,paint}/` 分管图形与文字、布局、控件与任务绘制 |
| `tests.rs` | 2,292 | `tests/` 保留公共辅助函数，新增存储、历史、接入、进度、交互和渲染六组测试 |
| `check-integration.py` | 357 | `glance_tools/hooks/` 按配置、模拟宿主、报文和集成场景分开 |
| `check-estimates.py`、`check-live.py` | 183、150 | `glance_tools/progress/` 下的索引查询、数据库样本、回放与实时检查。保留原脚本的 `runpy` 调用方式 |
| `check-release.py` | 172 | `glance_tools/release/` 下的 `verify.py`、`windows.py`、`archives.py` 分别处理发行物、PE 与 ZIP |

## 本地验证

Windows x64，Rust 1.101.0，Python 3.12.10。先记录未修改的基线，再按下表顺序验证。每批分别运行 `cargo check --locked --offline`、`cargo test --locked --offline`、`cargo build --locked --offline`，递归编译 Python 源文件，再运行 `check-stdio.py`、`check-hooks.py`、`check-load.py`、`check-pacing.py`。每批通过后才合入下一批。

| 批次 | Rust 检查与构建 | Rust 测试 | Python 语法 | Python 运行 |
|---|---|---:|---:|---:|
| 基线 | 通过 | 112/112 | 15/15 | 4/4 |
| 1 入口、共享类型、进度、协议、存储 | 通过 | 112/112 | 15/15 | 4/4 |
| 2 Codex、监听、测试分组 | 通过 | 112/112 | 15/15 | 4/4 |
| 3 平台适配与窗口接口 | 通过 | 112/112 | 15/15 | 4/4 |
| 4 桌面循环与渲染 | 通过 | 112/112 | 15/15 | 4/4 |
| 5 Python 工具包与兼容入口 | 通过 | 112/112 | 38/38 | 4/4 |
| 6 轮询恢复、解码与脚本兼容复核 | 通过 | 112/112 | 38/38 | 4/4 |

- 基线与六批的测试函数名称和数量一致。42 个进度样本的每批输出与基线逐字节一致。`cargo fmt --all -- --check` 和 `cargo clippy --offline --locked --all-targets -- -D warnings` 通过。
- Windows Release 版另跑 112 项测试，全数通过。验证了 ZIP、解压后 EXE、版本、图标、清单和依赖。打包辅助脚本在关闭 ZIP 写入句柄后重新打开归档做完整性校验。
- 本机模拟 Antigravity、Grok CLI、Grok Desktop、Kimi 和 Qwen，覆盖 35 项注册、79 个 Hook 子进程及 5 种状态。重复事件、迟到事件、拒绝来源、Claude Code 限制、MCP 和配置卸载检查通过。未使用真实模型服务。
- 6 个合成任务在原生窗口运行，另有 48 项任务、12,000 个事件的压力检查。4 个合成历史轮次共 76 个采样点的汇总指标与原版一致。
- 中、英、日、德共 160 张界面与 4 张图标的 SHA-256 和原版逐个一致。另验证 48 个原生窗口状态。Windows 圆角复测覆盖 24 组配置，12,512 个像素采样中有 0 个异常，96 个点击穿透点通过。
- 此次在 Windows 执行。macOS 仅核对了源代码、条件编译边界和资源路径，未在 Mac 上编译、运行或签名。测试结果覆盖列出的场景。

## 完整目录树

共 168 个项目文件，目录旁标注职责。排除 Git 元数据、编译缓存、临时测试数据及本地输出目录 `.git/`、`target/`、`__pycache__/`、`work/` 和 `outputs/`。

```text
Glance/
├── .github/  # GitHub 仓库配置
│   └── workflows/  # Windows 与 macOS 验证流程
│       └── verify.yml
├── assets/  # 图标、字体、应用清单与授权
│   ├── de.lproj/  # macOS 应用名称本地化
│   │   └── InfoPlist.strings
│   ├── en.lproj/  # macOS 应用名称本地化
│   │   └── InfoPlist.strings
│   ├── ja.lproj/  # macOS 应用名称本地化
│   │   └── InfoPlist.strings
│   ├── licenses/  # 第三方许可
│   │   ├── LLVM-unwind.txt
│   │   ├── malloc_buf-MIT.txt
│   │   └── mingw-COPYING.txt
│   ├── zh-Hans.lproj/  # macOS 应用名称本地化
│   │   └── InfoPlist.strings
│   ├── glance-badge.png
│   ├── Glance.icns
│   ├── glance.ico
│   ├── glance.manifest
│   ├── glance.png
│   ├── GlanceUI.ttf
│   ├── GlanceWin.ttf
│   ├── Info.plist
│   ├── OFL.txt
│   └── THIRD-PARTY-NOTICES.txt
├── docs/  # 使用指南、开发说明和测试记录
│   ├── media/  # 界面示例与演示动画
│   │   ├── demo-en.gif
│   │   ├── demo-zh.gif
│   │   ├── finished-dark.png
│   │   ├── list.png
│   │   ├── one.png
│   │   ├── platforms-en.png
│   │   ├── platforms-zh.png
│   │   ├── settings.png
│   │   ├── three.png
│   │   ├── vertical.png
│   │   └── windows-en.png
│   ├── Development.md
│   ├── Guide-de.md
│   ├── Guide-en.md
│   ├── Guide-ja.md
│   ├── PLAN.md
│   ├── REFACTOR.md
│   ├── Scenarios.md
│   ├── TEST-REPORT.md
│   └── 使用说明.md
├── examples/  # 图标生成工具
│   └── app_icons.rs
├── scripts/  # 兼容原 CLI 的入口、构建脚本与辅助工具
│   ├── fixtures/  # 模拟客户端的原生进程
│   │   └── hook_host.rs
│   ├── glance_tools/  # 测试进程、路径、MCP 报文、界面检查与资源采样
│   │   ├── hooks/  # Hook 配置、客户端报文、模拟宿主与集成检查
│   │   │   ├── __init__.py
│   │   │   ├── configuration.py
│   │   │   ├── hosts.py
│   │   │   ├── integration.py
│   │   │   └── protocol.py
│   │   ├── progress/  # 合成数据库、负载、回放、进度估算与实时检查
│   │   │   ├── __init__.py
│   │   │   ├── estimates.py
│   │   │   ├── fixtures.py
│   │   │   ├── live.py
│   │   │   ├── load.py
│   │   │   ├── pacing.py
│   │   │   └── replay.py
│   │   ├── release/  # 打包、文件校验、字体与许可
│   │   │   ├── __init__.py
│   │   │   ├── archives.py
│   │   │   ├── fonts.py
│   │   │   ├── notices.py
│   │   │   ├── verify.py
│   │   │   └── windows.py
│   │   ├── __init__.py
│   │   ├── desktop.py
│   │   ├── profile.py
│   │   ├── runtime.py
│   │   └── transport.py
│   ├── zig/  # Windows 交叉编译工具入口
│   │   ├── x86_64-w64-mingw32-ar
│   │   ├── x86_64-w64-mingw32-dlltool
│   │   └── x86_64-w64-mingw32-gcc
│   ├── build-mac.sh
│   ├── build-windows.ps1
│   ├── bundle-mac.sh
│   ├── bundle-source.py
│   ├── bundle-windows.py
│   ├── check-estimates.py
│   ├── check-hooks.py
│   ├── check-integration.py
│   ├── check-languages.py
│   ├── check-live.py
│   ├── check-load.py
│   ├── check-mcp.cjs
│   ├── check-pacing.py
│   ├── check-release.py
│   ├── check-stdio.py
│   ├── cross-windows.sh
│   ├── encode-demo.swift
│   ├── env.sh
│   ├── notices.py
│   ├── profile-mac.py
│   ├── subset_font.py
│   ├── token-check.cjs
│   └── zip-utf8.py
├── src/  # Rust 应用，main.rs 只装配模块并调用 app::run
│   ├── app/  # CLI 分发、实例生命周期、诊断与合成数据
│   │   ├── desktop/  # 桌面状态、输入、渲染调度与事件循环
│   │   │   ├── diagnostics.rs
│   │   │   ├── input.rs
│   │   │   ├── mod.rs
│   │   │   ├── render.rs
│   │   │   └── runtime.rs
│   │   ├── diagnostic.rs
│   │   ├── fixture.rs
│   │   └── mod.rs
│   ├── features/  # 业务功能，每个 mod.rs 定义模块边界
│   │   ├── codex/  # 只读 SQLite 连接、索引、活动记录与增量查询
│   │   │   ├── rollout/  # 本地 JSONL 会话发现、游标和事件解析
│   │   │   │   ├── cursor.rs
│   │   │   │   ├── events.rs
│   │   │   │   └── mod.rs
│   │   │   ├── activity.rs
│   │   │   ├── index.rs
│   │   │   └── mod.rs
│   │   ├── hooks/  # 来源校验、项目配置、事件队列与状态聚合
│   │   │   ├── native/  # 原生请求校验、五种客户端解码、回复与协议测试
│   │   │   │   ├── decoders.rs
│   │   │   │   ├── mod.rs
│   │   │   │   └── tests.rs
│   │   │   ├── mod.rs
│   │   │   ├── origin.rs
│   │   │   ├── setup.rs
│   │   │   └── stream.rs
│   │   ├── mcp/  # stdio 服务、请求分发与临时快照
│   │   │   ├── mod.rs
│   │   │   └── snapshot.rs
│   │   ├── observer/  # 变更监听、轮询恢复、任务合并与通知
│   │   │   ├── feed.rs
│   │   │   ├── kqueue.rs
│   │   │   └── mod.rs
│   │   ├── progress/  # 业务类型、任务生命周期、进度估算与示例
│   │   │   ├── estimate.rs
│   │   │   ├── ledger.rs
│   │   │   ├── mod.rs
│   │   │   └── samples.rs
│   │   └── mod.rs
│   ├── infrastructure/  # 平台与持久化实现
│   │   ├── platform/  # 按编译平台选择系统实现
│   │   │   ├── mac/  # AppKit 窗口、回调、菜单与登录代理
│   │   │   │   ├── events.rs
│   │   │   │   ├── host.rs
│   │   │   │   ├── login.rs
│   │   │   │   └── mod.rs
│   │   │   ├── win/  # Win32 窗口、消息、托盘、透明表面与登录启动
│   │   │   │   ├── events.rs
│   │   │   │   ├── login.rs
│   │   │   │   ├── mod.rs
│   │   │   │   └── surface.rs
│   │   │   └── mod.rs
│   │   ├── storage/  # 配置、锁、原子写入和头像处理
│   │   │   ├── avatar.rs
│   │   │   └── mod.rs
│   │   ├── clipboard.rs
│   │   └── mod.rs
│   ├── presentation/  # 窗口接口与跨平台界面
│   │   ├── draw/  # 画布、图像、字体、文字与调色板
│   │   │   ├── canvas.rs
│   │   │   ├── mod.rs
│   │   │   └── text.rs
│   │   ├── layout/  # 胶囊、任务列表、设置面板与命中区域
│   │   │   ├── capsule.rs
│   │   │   ├── list.rs
│   │   │   ├── mod.rs
│   │   │   └── panels.rs
│   │   ├── paint/  # 控件及任务图层绘制
│   │   │   ├── elements.rs
│   │   │   ├── mod.rs
│   │   │   └── tasks.rs
│   │   ├── mod.rs
│   │   └── native.rs
│   ├── shared/  # 客户端标识、时间、几何、语言与配置类型
│   │   ├── client.rs
│   │   ├── geometry.rs
│   │   ├── i18n.rs
│   │   ├── mod.rs
│   │   └── settings.rs
│   ├── tests/  # 按主题拆分的跨模块回归测试
│   │   ├── brand.rs
│   │   ├── history.rs
│   │   ├── ingestion.rs
│   │   ├── interaction.rs
│   │   ├── languages.rs
│   │   ├── mod.rs
│   │   ├── progress.rs
│   │   ├── rendering.rs
│   │   ├── storage.rs
│   │   └── walkthrough.rs
│   └── main.rs
├── .gitignore
├── build.rs
├── Cargo.lock
├── Cargo.toml
├── LICENSE
├── README.en.md
└── README.md
```
