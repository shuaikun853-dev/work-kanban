# M0-04 整合验证报告

**日期：** 2026-12-01\
**分支：** `task/M0-04-t104-integration`\
**整合提交：** `df7e8a4`（`git merge --no-ff`：已包含 `origin/main` `ab57bcf7d619e14f6404aeb6a27815335a85fee0` 的 T1-03 `dde939e86c4139e159f447f7b64407e48ea0602e` ← T1-04 `ed414cbdc8623a0b74f0eb32b018757708fe0f63`）\
**Release EXE：** `target\release\workmanager.exe`，10,464,768 字节，SHA-256 `DAABCEDC312935E5BCB7D2257C7CB9973EEB539965EBFC9898D7B4C3B5DB55D5`，文件时间 2026-12-01 15:33:09\
**环境：** Windows 10.0.19045，Windows PowerShell 5.1.19041.6456，Python 3.14.5，Node v22.20.0\
**范围：** 记录本集成分支的验证。不创建 PR，不合并 PR #8，不启动 M1。

本报告是开发自测证据。它不是独立审计，也不是用户验收。T1-03 的独立审计豁免仍然不是审计通过。T1-04 已披露的归档冲突复选框视觉观察项不因本次自动化通过而关闭。

## 1. 清理断言

`scripts/verify/test-t1-04-path.py` 与 `scripts/verify/test-t1-04-migration-path.py` 的 `cleanup.failClosedMechanismUsed` 同时要求这四项，不再接受旧 marker 的 OR：

- `sandbox.identityVerified`
- `tree.scannedBeforeLinkDelete`
- `tree.noResidualReparsePoint`
- `sandbox.identityReVerified`

`test-t1-04-path.py` 的文件时间是 2026-12-01 15:39:29.123。本次重跑从 15:51:25.442 开始，日志 `docs/testing/reports/M0-04-assets/logs/test-t1-04-path.log.txt` 的写入时间是 15:55:24.266，晚于脚本修改时间。15:37:28 的 `t1-04-path-evidence-42832` 证据不作为本次结果。

日志有 58 行 `PASS`、0 行 `FAIL`、1 行 `SKIP`。汇总为 `{"checks": 58, "failed": 0, "skips": 1, "cleanupCases": 25, "evidenceWritten": true}`。`cleanup.failClosedMechanismUsed` 为 PASS（`stepsObserved=195`）。SKIP 是 `symlink.databaseFileRejected`（`mklink` 退出码 1，缺少符号链接权限）。

## 2. 结果

| 检查 | 本次 | 结果 |
|---|---|---|
| `cargo fmt --check`、`cargo check`、`cargo test --workspace` | 沿用本轮已确认结果，本次未重跑 | 183 passed / 0 failed / 2 ignored。ignored 不是 PASS |
| `npm run check`、`npm run build` | 沿用本轮已确认结果，本次未重跑 | 通过 |
| `test-t1-03-uat-path.ps1` | 15:38 运行的日志已收入 `M0-04-assets/logs/t1-03-uat-path.log.txt` | `UAT_PATH_CHECK_TOTAL=128`，`FAILED=0`，`SKIPPED=1` |
| `test-t1-04-migration-path.py` | 四项断言写入后（脚本 15:42:04）于 15:44 运行 | 控制台 `{"checks": 31, "failed": 0, "skips": 0}`。`cleanup.failClosedMechanismUsed` PASS（`stepsObserved=104`）。证据 JSON 是写入前的 29 项快照 |
| `test-t1-04-migration-cleanup.ps1` | 本次未重跑，未另存日志 | 本轮已确认 8 PASS / 0 FAIL / 1 SKIP |
| `verify-t1-04-migration-failure.ps1` | 本次未重跑。`t1-04-migration-failure-20261201-154330\evidence` 为空 | 本轮已确认 PASS |
| `verify-release-portable.ps1` | 核对 `release-verify-20261201-154348\summary.json`，未重跑 | TOTAL=106 PASS=90 FAIL=0 WARN=1 INFO=15。WARN 是 `c_drive.LOCALAPPDATA_EBWebView`：运行前已存在且未变化的用户本地 EBWebView |
| `test-t1-04-path.py` | 重跑 | 58 checks / 0 FAIL / 1 SKIP。日志时间晚于 15:39:29 |
| `verify-t1-04-ui.ps1` | 重跑，输出 `<test-root>\t1-04-ui-m004-20261201-1556` | 主 UI 107/0，最小窗口 11/0，原子回滚 13/0，重启持久化 15/0，数据库探针 62/0。三次关闭退出码 0。`T1_04_RELEASE_UI_E2E=PASS`。EXE SHA-256 与上面的 Release 一致 |
| `verify-release-faults.ps1` | 重跑 | TOTAL=73 PASS=64 FAIL=0 WARN=0 INFO=9，退出码 0。同一 Release SHA-256 |
| `verify-t1-02-ui.ps1` | 重跑 | 主 UI 73/0，最小窗口 12/0，关闭退出码 0。`T1_02_RELEASE_UI_E2E=PASS`。同一 Release SHA-256 |
| `git diff --check` | 提交前 | 未暂存改动退出码 0。故障日志汇总表的行尾空格已去掉后再做暂存检查。Git 提示 `docs/STATUS.md` 的 LF 将在下次写入时转为 CRLF，这不是空白错误 |

本次重跑日志在 `docs/testing/reports/M0-04-assets/logs/`。故障日志里两条 stderr INFO 摘录不是可读中文；对应 PASS 行单独记录了对话框标题和关键字。

## 3. 未做的事

- 未创建 Pull Request。
- 未合并 PR #8，也未合并其他 PR。
- 未把 2 个 ignored 测试写成 PASS。
- 未把本次自动化 UI 通过写成复选框视觉观察项已复测通过。
- 未声称消除 DEC-029 / Issue #2 的 TOCTOU 窗口。
- 未把 P2-01 写成服务端历史已经清理。
