# M5 定向修复红色阶段证据（2026-12-11）

本目录保存审计修复的自动化证据。原始命令日志文件与终端输出摘录区分如下：

| 缺陷 | 红阶段失败证据 | 类型 |
|---|---|---|
| M5-A01 | `red-a01.txt`：`latest_status_entry_is_chosen_by_write_order_not_occurred_at` 在修复前失败，事项未进入清理范围 | 原始 `cargo test` 日志 |
| M5-A02 | 修复前 `execution_events_survive_archive_cleanup_and_follow_their_own_one_year_rule` 失败：`assertion left == right failed: 一年前的执行事件仍按一年保留规则删除`，`left: 0`、`right: 1`（工作档案删除级联清除了全部执行事件） | 终端输出摘录 |
| M5-A03 | `red-a03.txt`：新回归测试先于实现编写，修复前编译失败：`no associated function ... restore_state_path / recover_interrupted_restore` | 原始 `cargo test` 日志 |
| M5-A04 | 修复前 `restoring_an_old_pre_restore_copy_is_not_deleted_by_rotation_mid_restore` 失败：`选择旧恢复前副本必须可以恢复: RestoreFailed`（候选文件被轮转删除后安装失败） | 终端输出摘录 |
| M5-A05 | 修复前 `one_year_boundary_is_the_next_business_midnight_and_preview_matches_deletion` 失败：`到期日次零点之前的执行事件全部到期`，`left: 1`、`right: 4` | 终端输出摘录 |
| M5-A06 | `red-a06.txt`：临时恢复旧确认文案后，`恢复确认必须披露数据覆盖、丢失风险与保留规则` 失败，`恢复确认缺少披露：所选备份替换当前数据库` | 原始 `node --test` 日志 |

> A02、A04、A05 的红阶段命令与完整终端输出未单独落盘，本文件记录当时实际断言原文；对应测试和修复已在
> 同一提交中，可用 `git show` 复核测试与实现。A01、A03、A06 保留原始日志文件。

绿色阶段：`workspace-tests-1.txt`（`cargo test --workspace --no-fail-fast`，360 passed / 0 failed / 2 ignored）、
`npm-check.txt`（svelte-check 0 错误 0 警告 + 163 项 Node 契约测试）、`npm-build.txt`（`npm run build` 成功）。
