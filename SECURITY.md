# 安全政策 · Security policy

## 报告安全问题

请优先核对 [最新正式版](https://github.com/l13260775549-netizen/Glance/releases/latest)。维护者会针对当前版本评估安全问题，不承诺为每个历史版本单独提供补丁。

若 [GitHub 安全页面](https://github.com/l13260775549-netizen/Glance/security) 显示 **Report a vulnerability**，请使用该私密渠道。若没有此选项，请在 [Issues](https://github.com/l13260775549-netizen/Glance/issues/new) 仅留言「请求私密安全联系方式」，等待仓库所有者确认沟通渠道。不要在公开讨论中披露问题细节、账号、个人路径、数据库、聊天记录、令牌、Hook 原始报文或未遮挡的截图。

在私密渠道中，请说明受影响的版本、操作系统及架构、下载来源、文件 SHA-256、影响范围和使用虚构数据复现的最少步骤。若怀疑下载包被替换，请保留文件名与校验信息，停止运行该文件。

## 运行与发布边界

- 浮窗读取当前用户的本地记录，可能在屏幕上显示标题。共享屏幕前请检查可见内容。
- 启用项目钩子前，请检查生成的命令与可执行文件位置。来源判断依赖本机进程和环境信息，无法隔离同一账户下有权修改程序或配置的其他进程。
- 只从项目发布页下载。按[签名与来源政策](CODE_SIGNING.md)核对来源。若系统明确报告恶意软件或文件损坏，或校验不符，请停止安装。不要关闭系统保护。
- 如确认发布包受影响，维护者应暂停分发、在发布页标注受影响版本，修复后以新版本重新构建和验证，保留原有版本的变更记录。

## Reporting privately

Check the [latest release](https://github.com/l13260775549-netizen/Glance/releases/latest). Use **Report a vulnerability** on the [Security page](https://github.com/l13260775549-netizen/Glance/security) if offered. Otherwise open an [issue](https://github.com/l13260775549-netizen/Glance/issues/new) containing only “Request for a private security contact”. Wait for the repository owner to establish a private channel before sharing any details.

Privately include the version, OS, architecture, download source, checksum, impact and minimal steps using invented data. Omit credentials, raw hooks, chats, personal paths, database files and identifying screenshots. If the archive looks altered or fails verification, stop using it.

Glance operates under your local account. Client checks cannot isolate a process that can modify your files. Review hook commands before enabling them. See [Privacy](PRIVACY.md) and the [Code signing policy](CODE_SIGNING.md).
