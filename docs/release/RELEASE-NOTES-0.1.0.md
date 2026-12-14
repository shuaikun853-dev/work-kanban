# WorkManager 0.1.0 发布说明（M6）

**版本：** 0.1.0（来自 `src-tauri/tauri.conf.json`，未修改）
**发布阶段：** M6-06
**发布类型：** Windows 10 绿色便携版（解压即用，无安装器、无自动更新）
**产品代码 commit：** `e178943c8b429b81e1c226838e220a0bc0126796`（M6 未修改产品 Rust/Svelte 源码，改动为验证脚本与发布文档）
**固定基线：** main `6d67d56d598475885770947be7715a92568cfdeb`
**PR：** [#28](https://github.com/shuaikun853-dev/work-kanban/pull/28)

## 产物

| 项目 | 值 |
|---|---|
| 构建命令 | `npm run tauri -- build --no-bundle` |
| 目标平台 | Windows 10 x86_64 |
| EXE | `WorkManager.exe`，13,912,576 字节 |
| EXE SHA-256 | `14ACDFE3DD6A755C3D915AFA38563FFE0A812A1AA3D9BA75C1A9E654B02DF291` |
| 便携目录 | `WorkManager-portable-0.1.0/`（EXE、使用说明、第三方许可证说明） |
| ZIP | `WorkManager-portable-0.1.0.zip`，4,928,196 字节 |
| ZIP SHA-256 | `F2FFB54CB35F0AB7FE3A5E264FA1DC24DB6DA8DB08B03CC9FF87204FBFC44E44` |
| 交付位置 | `E:\CodexDownloads\WorkManager-portable-0.1.0\` |

构建产物保留在 gitignored 的 `target/`，不提交到仓库。

## 数据与运行前提

- 数据根目录为 EXE 同级 `data/`；数据库 `data/database/work.db`，备份 `data/backups`。
- 只允许 D 盘本地目录；路径异常或不可写时显示「WorkManager 启动失败」并退出，不回退 C 盘。
- 需要 Microsoft Edge WebView2 Runtime（常青版）；本包不联网下载、不捆绑。
- 数据库为普通 SQLite，**未加密**。

## 本轮验证（摘要）

- Release 便携验证 107 项：91 PASS / 0 FAIL / 1 WARN（C 盘既有 `EBWebView` 目录来源未确认）。
- 目录 A→B 移动后数据完整，数据库 SHA-256 不变，WebView2 profile 跟随。
- schema 13→15 升级数据保留；迁移失败回滚；损坏库不被覆盖；强制结束后 WAL 恢复。
- M5 套件 142/142、M2 套件 338 PASS / 1 SKIP、M4 套件 83/83、M3 套件 82/82。
- `cargo test --workspace` 362 passed / 0 failed / 2 ignored。

## 已知限制与未验证项

见 `docs/testing/reports/M6-REPORT.md` 第 11 节。未验证项包括：真实断网、托盘菜单真实点击、Toast 桌面视觉、整机睡眠、原生文件对话框、DPI 100/125/150%、860×640 最小窗口本轮重跑、A35 启动进程内故障注入。

**发布状态：待测试。** 未获用户授权前不合并、不创建正式 GitHub Release。
