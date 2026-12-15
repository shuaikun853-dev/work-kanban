# M6 最终复核证据（2026-12-15）

本目录只放经过筛选和脱敏的证据；原始日志、数据库、二进制和未裁剪截图保留在
`D:\WorkManager-test-data\M6-audit-20261215-01\`，不提交到仓库。

- `evidence.json`：最终候选版本、测试命令、退出码、统计、观察项、未验证项和图片哈希。
- `toast-reminder.png`：Release 真实 Windows 定时提醒 Toast 裁剪图（固定通用文案）。
- `tray-menu.png`：从真实托盘菜单截图中裁剪出的 WorkManager 菜单项。
- `offline-reminder.png`：真实断网后隐藏窗口被定时提醒重新显示，页面出现内嵌提醒横幅。
- `offline-restart.png`：断网状态下退出并重启后，虚构数据仍可读取。
- `native-attachment-relinked.png`：通过原生 Windows 文件选择器选择/取消/重新选择后的附件记录。
- `notepad-opened.png`：Release 通过系统默认程序（记事本）打开重新选择后的虚构测试文件。
- `dpi-100-overview.png`、`dpi-125-overview.png`、`dpi-150-overview.png`：三个系统缩放下的工作总览页面。

说明：

1. `tray-menu.png` 和 `notepad-opened.png` 为裁剪图，只保留 WorkManager 托盘菜单/测试文件窗口，
   以排除无关桌面内容；`evidence.json` 记录了它们的 SHA-256。
2. `offline-reminder.png` 中业务数据由断网 IPC 流程写入，但截图前未强制刷新页面，因此主页面仍显示
   旧视图；该图用于证明隐藏窗口被提醒重新显示和内嵌横幅。离线数据持久化以 `offline-restart.png`
   及 `offline-test-summary.json` 为准。
3. 2026-12-14 的 `M6-assets/m6-01`～`m6-04/evidence.json` 是上一轮初始自测快照，保留作历史记录；
   本目录的 2026-12-15 复核结果和 `M6-REPORT.md` 是最终状态依据。
4. 本轮没有修改产品 Rust/Svelte/Core 代码；产品代码与 main `6d67d56d598475885770947be7715a92568cfdeb`
   一致。PR #28 仍为 OPEN，未合并；未创建正式 GitHub Release。
5. 本轮一次性审计辅助脚本（A35 注入、真实断网、原生对话框、DPI 等）位于
   `D:\WorkManager-test-data\M6-audit-20261215-01\scripts\`。它们包含本机隔离路径和过程性诊断代码，
   未提交仓库；仓库内提交的是既有验证入口的 schema 15 适配、文档和本目录的脱敏证据。
