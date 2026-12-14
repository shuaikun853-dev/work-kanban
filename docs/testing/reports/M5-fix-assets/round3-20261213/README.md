# M5 第三轮定向修复证据（2026-12-13）

对应报告：[M5-REPORT.md](../../M5-REPORT.md) 第 11 节。

所有日志在提交前已脱敏：本机仓库路径替换为 `<repo>`、测试根替换为 `<test-root>`、用户目录替换为 `<user-home>`；E2E 汇总 JSON 由脚本自身脱敏。

| 文件 | 内容 |
|---|---|
| `red-a03-rollback-state.txt` | 修复前红灯：子进程断言“回滚状态无法持久化时必须关闭数据库连接”失败，父进程 0 passed / 1 failed，退出码 101 |
| `green-a03-rollback-state.txt` | 修复后 `backup` 套件 14 passed / 0 failed |
| `cargo-test-core.txt` | `cargo test -p workmanager-core --no-fail-fast`：303 passed / 0 failed / 2 ignored（35 套件） |
| `cargo-test-workspace.txt` | `cargo test --workspace --no-fail-fast`：362 passed / 0 failed / 2 ignored（38 套件） |
| `cargo-check-release.txt` | `cargo check -p workmanager-core --release` 输出 |
| `fmt-check.txt` / `rust-gates-summary.txt` | `cargo fmt --all -- --check`（无输出）与各 Rust 门禁退出码 |
| `npm-check.txt` / `npm-build.txt` | svelte-check 0 errors / 0 warnings + 163 Node 测试；构建成功 |
| `tauri-build-debug.txt` | `npm run tauri -- build --debug --no-bundle` 内嵌资源 Debug EXE 构建 |
| `e2e-powershell51.txt` | 首次执行异常（第二场景 seed 处 exit=-1、无输出），保留为失败证据 |
| `e2e-powershell51-b.txt` / `-c.txt` / `-d.txt` | Windows PowerShell 5.1 完整 E2E，各 142/142 PASS；D 为最终源码重建 EXE |
| `m5-e2e-summary.json` | D 次执行汇总：41 项编排检查 + 77 + 16 + 5 + 3 = 142 |
| `m5-ui-first.json` / `m5-ui-restart.json` / `m5-seed-facts.json` | 对应阶段证据（脚本脱敏） |
