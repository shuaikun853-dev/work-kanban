# M3 阶段联测证据

本目录保存 M3 开发自测的 Debug WebView2 阶段联测证据。所有业务数据均为虚构内容，
数据库文件、WebView2 用户数据和完整应用日志未入库。

## 目录

- `e2e-20261207-195519/`：最终一轮 46/46 通过的阶段联测。
  - `m3-e2e-summary.json`：编排脚本逐项检查（46 项）与时间。
  - `m3-ui-<stage>.json`：CDP 检查器的阶段结果（first / resume / tray-reminder / restart / settings-cleanup）。
  - `cutoff/`：18:29 提醒、18:31 截止与「昨天没有工作」用例。
  - `*.png`：真实 WebView2 截图。
- `toast-20261207-195625/`：Toast 授权专项 3/3 通过。

## 脱敏

- 隔离测试根目录替换为 `<test-root>`。
- 仓库 Debug EXE 路径替换为 `target/debug/workmanager.exe`。
- 用户 APPDATA 下的开始菜单快捷方式路径替换为
  `%APPDATA%/Microsoft/Windows/Start Menu/Programs/WorkManager.lnk`。
- 截图只包含虚构工作标题/项目名和本机窗口外观，不含真实工作数据。

原始证据位于 `D:\WorkManager-test-data\`，未提交到仓库。
