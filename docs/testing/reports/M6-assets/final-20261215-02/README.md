# M6 最终收尾轮证据（2026-12-15）

本目录保存 2026-12-15 最终收尾轮筛选后的 A10、A13/A42 能力证据；原始日志、数据库、
完整构建目录、一次性脚本和未裁剪文件保留在：

`D:\WorkManager-test-data\M6-final-20261215-02\`

## 文件

- `a10-offline-summary.json`：A10 最终通过轮的总编排汇总。真实 Wi-Fi 关闭、命令行退出码、
  网络恢复、离线/恢复后两轮流程和数据库只读探针均在其中。
- `a10-offline-main.json`：断网期间 53 项检查全部通过。
- `a10-after-restore.json`：恢复 Wi-Fi 后 23 项检查全部通过，包括重启、数据读回和真实 UI 新增。
- `a10-state.json`：最终通过轮使用的虚构数据 ID 与路径记录。
- `a10-*.png`：最终通过轮的真实 Release 截图，包括创建/编辑/批量创建、附件、当前工作切换、
  复盘、周报、月报、清理预览、待跟进和恢复网络后页面。
- `capability-observations.json`：A13 与 A42 的能力限制证据（脱敏）；原始文件在
  `D:\WorkManager-test-data\M6-final-20261215-02\evidence\capability-observations.json`。
- `final-collation-summary.json`：本轮每项验证的 PASS/NOT_VERIFIED 分类、未验证边界和待办。
- `SHA256SUMS`：本目录内证据文件的 SHA-256 清单。
- `RAW-EVIDENCE-SHA256SUMS.txt`：D 盘原始证据根中关键文件（A10 最终证据、前两次失败汇总、
  能力原始 JSON、数据库和一次性脚本）的 SHA-256 清单，路径相对于
  `D:\WorkManager-test-data\M6-final-20261215-02\`。

## A10 方法

- 使用最终便携 ZIP 解压副本的 `WorkManager.exe`，隔离数据目录位于 D 盘。
- 通过 Windows 设置 WLAN 的真实 UIA 开关关闭 Wi-Fi；关闭后 `ping 223.5.5.5` 失败。
  没有 Mock 网络、拦截 HTTP、修改 hosts/代理或使用测试接缝代替断网。
- 流程前用隔离 SQLite 夹具写入上个工作日的两条计划，以及一条四个月前已完成的虚构档案，
  用于触发真实复盘和清理预览；不读取或写入任何正式用户数据。
- 断网期间：创建后编辑、多项目批量创建、当前工作切换、暂时跳过、复盘开始/逐项确认/完成、
  周报生成、月报生成、附件关联和清理预览；清理只生成预览，未执行实际删除。
- 结束后恢复 Wi-Fi 并确认 ping 成功；再次启动 Release，读回数据、验证数据库并新增一条工作。
- 最终通过轮为 `a10-offline-03`。前两轮失败仅来自一次性测试脚本/汇总脚本：
  `a10-offline-01` 的 DOM 属性校验写错，`a10-offline-02` 断网流程实际 53/53 通过但
  PowerShell 5.1 以 ANSI 读取 UTF-8 汇总而误报。原始证据保留，未删除或改写。

## 边界

- A13 仍为 `NOT_VERIFIED`：非管理员，ProcMon 不在 PATH，内核 ETW 未采集；
  C 盘既有 `EBWebView` 目录创建于 2024-07-15（早于本轮测试），当前观察时运行中的
  WebView2 进程来自其他程序且未使用该目录，但这仍不是逐进程文件写入证据。
- A42 仍为 `NOT_VERIFIED`：没有用户现场监护，未执行整机睡眠；系统仅支持 S3，
  `powercfg /waketimers` 需要管理员权限。未设置系统唤醒策略。
- 本目录中的能力证据不代表 A13 或 A42 已通过。
