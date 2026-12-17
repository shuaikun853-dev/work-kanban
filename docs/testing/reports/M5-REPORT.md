# M5 附件、数据清理与备份 — 开发自测报告

**任务：** M5-01 附件路径关联、M5-02 工作档案与历史数据清理、M5-03 SQLite 一致性备份与恢复\
**分支：** `task/M5-attachments-cleanup-backup`\
**开工基线：** main `48f39f7474684194e1b58df2863e1fe0b6d2f3f8`（schema 13）\
**当前状态：** 第三轮最终独立审计已通过；用户验收进行中；PR #27 保持 OPEN，未合并。\
**报告更新：** 2026-12-14（第 1～9 节为原始开发自测与联测基线；第 10～11 节记录独立审计缺陷修复；第 12 节记录第三轮最终独立审计结论与用户验收启动）

> 本报告只记录实际执行的命令、退出码和可复核证据。未执行或未验证的内容明确写为「未验证」，不写成通过。

---

## 1. 任务与范围

| 子项 | 交付 | 对应验收 |
|---|---|---|
| M5-01 | 工作事项详情附件区域；原生文件选择器；只保存原始绝对路径 + 展示名 + 关联信息；系统默认程序打开；路径失效提示与重新选择；解除关联 | PRD-AT-31、A1 |
| M5-02 | 已完成/已放弃档案按 3 个日历月到期清理；每日计划/复盘明细/执行日志/日报快照保留 1 年；清理预览 + 事务内复核 + 失败回滚；原始附件零改动 | DEC-020/021/039/040、PRD-AT-11/32、A2/A3 |
| M5-03 | 手动备份（SQLite 在线备份 API，含 WAL 已提交数据）+ 保留 5 份轮转；恢复前确认与当前库副本；恢复后立即执行保留规则；失败保留当前库 | DEC-041/042、PRD-AT-33、A4 |

不在本次范围：自动备份、备份加密、备份导出/导入到便携目录之外、附件内容读取/上传、档案恢复入口、Release 便携包与 DPI/最小窗口验证。

## 2. 用户确认的决策（2026-12-11）

| 原 OPEN | 决定 | 记录 |
|---|---|---|
| OPEN-007 | 三个月按**日历月**：进入状态的业务日期 + 3 个日历月，到期日当天即视为到期；无对应日取月末。每日数据的 1 年按 12 个日历月同样处理 | DEC-039 |
| OPEN-001 | 仅**手动备份**，保留最近 **5 份**；不启用自动备份 | DEC-041 |
| OPEN-002 / OPEN-003 | 恢复前**显式确认**并**自动保留当前库**（保留 1 份恢复前副本）；恢复成功后**立即按保留规则清理**；无效/迁移失败时当前库保持可用 | DEC-042 |
| 清理执行口径 | 预览 + 执行时事务内复核到期条件与当前状态 + 范围/日期变化拒绝执行 + 失败完整回滚 + 只删数据库记录 | DEC-040 |

决策已写入 `docs/decisions/DECISIONS.md`、`docs/requirements/PRD.md` 第 9/10/11/12 节、`docs/development/DEVELOPMENT_PLAN.md` 第 11/14/17 节和 `docs/architecture/TECHNICAL_DESIGN.md` 第 12～14 节。

## 3. 实现摘要

### 3.1 数据库

- migration `0014_attachments`（schema 13 → 14）：`attachments(id, work_item_id, original_path, display_name, added_at)`，`work_item_id` 外键 `ON DELETE CASCADE`，`(work_item_id, original_path)` 唯一。只保存路径与展示名；文件存在性在读取时实时检查，不落库。
- 未新增备份相关的表：备份是 `data/backups/` 下的普通 SQLite 文件，目录即事实来源。

### 3.2 Rust Core

- `attachments`：`list / add / relink / remove / path_for_open`。添加/重选只校验绝对路径、文件存在且为普通文件（只读元数据，不读正文），展示名由后端从路径推导；解除关联与档案清理只删除数据库记录。
- `maintenance::retention`：到期判定（历史中 `new_status == 当前状态` 的最新事件 → 业务日期 → +3 日历月）、清理预览（事项清单、按表计数、每日数据截止日、需要补齐的快照日期）、执行清理（事务前补齐/刷新保留期内日报快照；事务内复核到期集合、快照完整性、删除、空创建组、到期每日数据、外键检查、剩余到期检查）。
- `maintenance::backup`：在线备份到临时文件 → `integrity_check` + `user_version` 校验 → 原子重命名；轮转保留 5 份；恢复前生成 `workmanager-prerestore-*`（保留 1 份）；恢复流程关闭连接 → 清理 `-wal/-shm` → 临时文件 + 原子替换 → 重新打开并迁移 → 完整性/外键检查 → 立即执行保留清理；任一失败装回恢复前副本并重新打开。
- 跨阶段修正：`ReportsService` 现在对超过 12 个日历月的日期只读取已有快照、不再补齐或刷新（`daily` / `backfill` / 周报月报聚合共用同一规则）。这保证清理后的过期历史不会因“已恢复事项的完成历史”在重启或补齐日报时重新生成。
- 边界：不提供任意 SQL、任意文件读写或任意命令执行。

### 3.3 Tauri / IPC / 前端

- 11 个 typed IPC：`list_attachments`、`add_attachment`、`relink_attachment`、`remove_attachment`、`open_attachment`、`pick_attachment_file`、`preview_cleanup`、`execute_cleanup`、`list_backups`、`create_backup`、`restore_backup`；参数 `deny_unknown_fields` + camelCase。
- 原生文件选择器使用 Windows `IFileOpenDialog`（`FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_PATHMUSTEXIST`），在独立 STA 线程运行；打开附件使用 `ShellExecuteW("open")`。两者都只接收/返回路径，不读取文件内容。
- 前端：严格 Bridge + 纯 TS 校验（`attachmentsValidation.ts` / `maintenanceValidation.ts`）；工作详情新增附件区域（含失效提示、重新选择、解除关联）；设置页新增「数据清理」「数据备份与恢复」两个区域（含预览、确认、结果、错误码和备份/恢复列表）。
- Debug 测试接缝：`WORKMANAGER_TEST_ATTACHMENT_PATH`（`@<file>` 形式每次重读文件）只存在于 `debug_assertions` 构建，Release 不读取。

### 3.4 UI 结构与影响文件

组件树（只新增区域，不改变既有页面信息层级）：

```text
SettingsPage
└─ DataMaintenance                 （设置页新增两个设置分组：数据清理、数据备份与恢复）
EditWorkItemDialog                 （工作详情新增附件区域）
└─ AttachmentList                  （添加 / 打开 / 重新选择 / 解除关联 / 重读）
WorkItemDetailDialog               （附件状态与命令编排，注入 EditWorkItemDialog）
PendingWorkItemsView               （待安排列表进入同一详情的附件状态与命令编排）
```

影响文件：`src/lib/features/settings/SettingsPage.svelte`、`src/lib/features/maintenance/DataMaintenance.svelte`（新增）、`src/lib/features/work-items/{EditWorkItemDialog,WorkItemDetailDialog,PendingWorkItemsView,AttachmentList}.svelte`（后者新增）、`src/lib/bridge/{attachments,attachmentsValidation,maintenance,maintenanceValidation}.ts`（新增）、`src/lib/contracts/{attachments,maintenance}.ts`（新增）、`package.json`。

回归计划：`npm run check`（svelte-check + 全部 Bridge/Design Token 测试）、`npm run build`；工作总览/今日工作/未来 7 天/历史记录/报告页面未改动，新增设置分组不改变这些页面；附件区域只在工作详情对话框内出现。真实界面联测覆盖附件全流程、清理预览/执行/结果、备份/恢复/错误路径，并保存设置页与历史/报告页截图。

## 4. 强制 Skill 实际加载记录

| Skill | 读取来源 | 日期 | 说明 |
|---|---|---|---|
| Ponytail（full） | `https://raw.githubusercontent.com/DietrichGebert/ponytail/main/skills/ponytail/SKILL.md`（HTTP 200） | 2026-12-11 | 按 full 级别执行：先读现有调用链、复用现有分层/错误码/事务封装、不做未要求的抽象 |
| Matt Pocock Implement | `https://raw.githubusercontent.com/mattpocock/skills/main/skills/engineering/implement/SKILL.md`（HTTP 200） | 2026-12-11 | 以既有任务记录/PR 为跟踪依据；按仓库要求补充测试与自测证据 |
| TDD / 诊断 / Code Review Skill | 未单独加载 | — | 本次在实现后于公共接口补齐测试，未按严格 Red→Green 流程；不声明已加载 |

上游 commit SHA 无法由 `web_fetch` 提供，按开发理念记录实际 URL 与读取日期（2026-12-11）。

## 5. 自动化自测（审计修复前基线）

### 5.1 Rust

命令：`cargo test --workspace`\
结果：37 个测试套件全部通过，**352 passed / 0 failed / 2 ignored**（ignored 为既有本机环境跳过项，与 M5 无关）。

新增 M5 测试文件（全部通过）：

| 测试文件 | 覆盖 |
|---|---|
| `tests/attachments.rs`（5） | 只保存路径、打开路径、文件哈希在添加/打开/解除/级联删除后不变；相对/缺失/目录/未知事项/重复路径稳定错误码；失效提示与重新选择更新同一记录；级联删除只删数据库行；数据库不保存正文 |
| `tests/m5_migration.rs`（3） | schema 13 → 14 保留既有数据并记录 0014；0014 内失败整体回滚到 13 且既有数据不变；附件表 CHECK/UNIQUE/外键约束与级联 |
| `tests/retention.rs`（7） | 日历月边界（到期日当天、2 个月未到期、已放弃 4 个月、进行中永不清理）；执行删除档案/日志/附件/子任务并保留一年内快照、清理一年前计划与快照、附件文件哈希不变；过期预览与范围不一致拒绝且不删除；事务内注入删除失败完整回滚后可重试；恢复后按规则立即清理；过期历史在重启/补齐日报时不再生成；**已放弃事项进入日没有每日数据也能清理**（联测发现缺陷的回归） |
| `tests/backup.rs`（8） | 备份含 WAL 已提交数据且为普通 SQLite 文件；轮转保留 5 份；恢复替换数据库并保留恢复前副本；损坏备份/更高 schema 备份被拒绝且当前库可用；旧 schema 备份恢复后迁移；迁移失败保留当前库；恢复后立即清理到期档案；备份字节以 `SQLite format 3` 开头 |

### 5.2 前端

命令：`npm run check`（svelte-check + 7 组 Bridge/Design Token 测试）\
结果：svelte-check **0 errors / 0 warnings**；Node 契约测试 **162 passed / 0 failed**（work-item 57、title 1、daily-work 24、review 12、reports 7、attachments 6、maintenance 6、design-tokens 49）。

新增 Bridge 契约测试：`scripts/quality/attachments-bridge.test.mjs`（6）与 `scripts/quality/maintenance-bridge.test.mjs`（6），覆盖字段集合/类型、`total` 与各项之和一致、到期状态与日期、备份文件名拒绝路径分隔符、保留上限、恢复结果结构、请求参数校验。

命令：`npm run build`\
结果：`vite build` 成功（退出码 0），产物 `dist/index.html` 0.41 kB、`index-*.css` 109.39 kB、`index-*.js` 345.85 kB；Tauri CLI Debug 构建复用该前端产物。

### 5.3 Rust 静态检查

- `cargo fmt --all -- --check`：通过（退出码 0）
- `cargo check --workspace --all-targets`：通过（退出码 0）
- `git diff --check`：通过（退出码 0）

**Debug EXE 构建方式（自测流程注意）：** 真实界面联测必须使用 `npm run tauri -- build --debug --no-bundle` 生成的独立 Debug EXE；直接 `cargo build` 的 Debug 二进制使用 `devUrl`（`http://localhost:1420`），在没有常驻 Vite 时无法独立加载界面（本次自测第一次用了 `cargo build` 产物，启动后 WebView2 报 `ERR_CONNECTION_REFUSED`，已改用 Tauri CLI 产物重跑，证据见 E2E 证据目录）。该坑与 M4-REPORT 第 195 行记录一致。

## 6. 阶段联测 A1～A5（真实 Debug WebView2，审计修复前基线）

证据目录：[M5-assets/e2e-20261211-134917](M5-assets/e2e-20261211-134917/)（汇总、各阶段 JSON、截图、缺陷修复前后证据）\
编排脚本：`scripts/verify/verify-m5-ui.ps1`（`seed-m5.py` / `probe-m5-db.py` / `inspect-m5-ui.mjs`）\
实际命令：`powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts\verify\verify-m5-ui.ps1`（本机无 PowerShell 7，使用 5.1；脚本解析器校验 0 错误）→ **退出码 0**。\
被测 EXE：`target\debug\workmanager.exe`，20,475,904 字节，SHA-256 `E9B2DFA6F52372B88642F3F5D7A3B323D086F740295E37EA86286C895A1C4A35`，由 `npm run tauri -- build --debug --no-bundle` 于 2026-12-11T13:42:44+08:00 构建（必须用 Tauri CLI 产物；直接 `cargo build` 的 Debug 二进制使用 devUrl，无法独立加载界面）。\
汇总：[m5-e2e-summary.json](M5-assets/e2e-20261211-134917/m5-e2e-summary.json) → **142 / 142 PASS，0 failed**（first 77、restart 16、rollback 5、rollback-retry 3、编排 41）；schema 14；汇总 JSON 由真实检查数量重算并回读一致。

| 验收项 | 操作 | 预期 | 结果 | 证据 |
|---|---|---|---|---|
| A1 | 界面添加虚构附件、打开、测试删除原文件后失效提示、重新选择、解除关联 | 只保存路径；打开调用系统默认程序；失效明确提示；重选更新同一关联；原文件不被程序改动 | **通过**（first 阶段 a1.*：`a1.add.record`、`a1.open.original.noError`、`a1.original.deletedByTest`、`a1.open.missing.errorCode=attachment-file-missing`、`a1.reload.missingBadge`、`a1.relink.sameIdUpdated`、`a1.files.state`） | [m5-ui-first.json](M5-assets/e2e-20261211-134917/m5-ui-first.json)、[m5-first-attachment.png](M5-assets/e2e-20261211-134917/m5-first-attachment.png)；重选文件哈希 `9385701c…` 与种子一致，原始文件仅由测试自身删除 |
| A2 | 固定业务日期验证 3 个月/1 年边界；预览、实际删除数量、恢复后保留、清理途中失败回滚 | 到期日当天即到期；未到期/进行中保留；数量一致；失败完整回滚；附件文件仍在且哈希不变 | **通过**（a2.preview.scope 含 DUE+ABANDONED、a2.preview.dueOn=今天、a2.execute.result；rollback 阶段 `rb.cleanup.errorCode=database-sqlite-error`、`rb.cleanup.noResult`、probe 证明 5 个事项与日志仍在；移除触发器后 `rb-retry.cleanup.result` 删除 2 项档案） | [m5-first-cleanup-preview.png](M5-assets/e2e-20261211-134917/m5-first-cleanup-preview.png)、[m5-first-cleanup-result.png](M5-assets/e2e-20261211-134917/m5-first-cleanup-result.png)、[m5-ui-rollback.json](M5-assets/e2e-20261211-134917/m5-ui-rollback.json)、[m5-ui-rollback-retry.json](M5-assets/e2e-20261211-134917/m5-ui-rollback-retry.json)、[m5-rollback-error.png](M5-assets/e2e-20261211-134917/m5-rollback-error.png) |
| A3 | 用真实清理入口清除到期档案；保留期内历史/日报/周报/月报仍可查且统计一致；重启后过期快照不重建 | 统计不变；过期历史不重新生成 | **通过**（a3.before/after 的 daily/week/month 指纹一致、O 日期清理后为空、K 仍可读；restart 阶段 r1/r3/r4 与 probe 确认 O 无快照/计划、K 保留） | [m5-first-history-before.png](M5-assets/e2e-20261211-134917/m5-first-history-before.png)、[m5-first-report-after.png](M5-assets/e2e-20261211-134917/m5-first-report-after.png)、[m5-ui-restart.json](M5-assets/e2e-20261211-134917/m5-ui-restart.json)、[m5-restart-history.png](M5-assets/e2e-20261211-134917/m5-restart-history.png) |
| A4 | 隔离库备份并恢复；WAL 已提交数据；损坏备份/恢复失败保留原库；旧备份不绕过保留规则 | 备份可读回；恢复读回事项与日报；失败保留当前库；到期数据不回到正式库 | **通过**（a4.backup.created、a4.restore.newItemGone/openStillPresent/preRestoreEntry、a4.invalid.errorCode=backup-invalid 且 dbStillUsable、a4.oldSchema.migrated 后旧备份事项可见、最终恢复正常备份；备份含 WAL 已提交数据与普通 SQLite 格式由 `tests/backup.rs` 覆盖；恢复后立即清理由该测试与 `restore_enforces_retention…` 覆盖） | [m5-first-backup-list.png](M5-assets/e2e-20261211-134917/m5-first-backup-list.png)、[m5-first-restore-result.png](M5-assets/e2e-20261211-134917/m5-first-restore-result.png)、[m5-e2e-summary.json](M5-assets/e2e-20261211-134917/m5-e2e-summary.json) |
| A5 | 界面跑通「附件管理 → 清理预览和执行 → 查看历史报表 → 备份并恢复」；schema 13 旧库升级与失败回滚 | 全流程可用；schema 13 升级到 14；失败回滚 | **通过**（a5.flow.attachment/historyReports/backup、a5.noUnexpectedErrorBlocks、a5.restart；seed 真实 schema 13 库启动后升级到 14，probe 确认 migration 0014；migration 失败回滚由 `tests/m5_migration.rs` 覆盖） | [m5-ui-first.json](M5-assets/e2e-20261211-134917/m5-ui-first.json)、[m5-seed-facts.json](M5-assets/e2e-20261211-134917/m5-seed-facts.json) |

### 6.1 联测中发现并修复的缺陷

**M5-ABANDONED-ENTRY-SNAPSHOT（已修复并复验）：** 已放弃事项进入 abandoned 状态的业务日如果没有计划、复盘或日报快照，执行清理返回 `cleanup-snapshot-missing`。原因：`RetentionService::refresh_dates` 把“进入已放弃状态”的日期也加入必须存在快照的集合，而 `ReportsService::daily` 只为计划/复盘或 completed 生命周期事件生成快照。

- 修复：只对 `completed` 事项收集/要求 entered_on 快照日期（`crates/workmanager-core/src/maintenance/retention.rs`）。
- 回归测试：`tests/retention.rs::abandoned_item_without_a_daily_snapshot_can_still_be_cleaned`（retention 7/7 PASS）。
- E2E 复验：`seed-m5.py` 中 ABANDONED 进入日已无计划/无快照，probe first 断言该日无 plan/snapshot，清理预览与执行仍删除 ABANDONED。
- 修复前复现证据（保留原始）：[m5-defect-abandoned-snapshot.json](M5-assets/e2e-20261211-134917/m5-defect-abandoned-snapshot.json)、[m5-defect-abandoned-snapshot.png](M5-assets/e2e-20261211-134917/m5-defect-abandoned-snapshot.png)。

### 6.2 测试工具发现（非产品缺陷）

直接 `cargo build` 的 Debug EXE 使用 devUrl `http://localhost:1420`，没有常驻 Vite 时 WebView2 报 `ERR_CONNECTION_REFUSED`，不能用于独立联测；本轮改由 `npm run tauri -- build --debug --no-bundle` 构建。证据：[m5-debug-artifact-devurl-evidence.json](M5-assets/e2e-20261211-134917/m5-debug-artifact-devurl-evidence.json)、[m5-debug-artifact-devurl.png](M5-assets/e2e-20261211-134917/m5-debug-artifact-devurl.png)。该坑与 M4-REPORT 第 195 行记录一致。

## 7. 未验证 / 遗留事项（审计修复前基线）

> 以下为本轮定向修复前记录的边界。其中“恢复中断未做进程级注入”已在第 10 节修复并用真实子进程验证；
> 其余 Windows E2E、Release 和真实断电项在本轮修复后仍未重跑，仍按未验证披露。

1. **Release 便携包未验证：** 附件原生选择器、系统默认程序打开、清理、备份与恢复只在 Debug 构建和隔离数据库上验证；Release 构建的 `debug_assertions` 关闭，测试接缝不存在，需要单独验证原生选择器真实行为。最小窗口/DPI 也未验证（沿用 M4 遗留）。
2. **原生文件选择器真实对话框未自动化：** E2E 通过 Debug 接缝 `WORKMANAGER_TEST_ATTACHMENT_PATH=@<file>` 返回测试路径，覆盖“选择→关联→失效→重选”业务链路；`IFileOpenDialog` 的对话框本身（过滤器、取消、长路径）没有 UI Automation 实测。取消分支只有代码审查。
3. **系统默认程序打开：** E2E 断言 `open_attachment` 无错误返回；没有截图或进程证据确认外部程序窗口实际打开，也没有验证“文件类型无默认程序”时的系统行为。
4. **恢复中断未做进程级注入：** 恢复流程在替换正式库前保留当前库，任一步失败会装回；没有在“复制候选库/重命名”瞬间强制结束进程验证断电恢复能力。该情况下可能需要人工用 `data/backups/` 中的恢复前副本恢复。
5. **备份轮转删除失败为尽力而为：** 单个旧备份删除失败时保留文件、不使新备份失败；没有做删除失败的故障注入。
6. **清理执行与预览之间的并发外部写入只做了范围校验：** `cleanup-preview-stale/mismatch` 由 Rust 测试覆盖；UI 端“范围变化 → 自动刷新预览”的交互没有单独的注入场景。
7. **月末钳制边界未在真实日期上运行：** `entered + 3 个日历月` 在该月没有对应日时取月末由 chrono 语义和代码保证，但联测运行日不是月末，月末场景没有单独用可控时钟跑过。
8. **规模性能未测量：** 大量工作档案、多年快照、超大附件数量下的清理预览、备份和恢复耗时未测量；个人规模预期可接受，未做优化。
9. **M1～M4 既有验证脚本只做 schema 13 → 14 机械同步：** `seed-m3.py`、`seed-m4.py`、`probe-m2-db.py`、`probe-m3-db.py`、`probe-m4-db.py`、`seed-m1-02-in-progress.py`、`patch-m2-restore-time.py`、`cleanup-m4-archive.py` 的 schema 常量已改为 14，但这些入口没有在 schema 14 上重新执行，不能写成已通过。
10. **M5 未完成独立审计和用户验收，也未合并。**

## 8. 风险与回滚

- **普通 SQLite 不加密（DEC-028）：** 备份同样是普通 SQLite 文件；拥有文件访问权限的人可以读取数据库和备份内容。
- **路径边界：** 附件路径可以位于任意本地/网络位置；程序只保存和打开该路径，不复制也不写入。清理只删除数据库记录。
- **Debug 测试接缝：** `WORKMANAGER_TEST_ATTACHMENT_PATH` 仅存在于 Debug 构建；Release 构建必须重新验证原生选择器真实行为（未验证项）。
- **恢复的原子性：** 恢复先保留当前库，再替换正式库并重新打开；第 10 节已补充持久化恢复状态与启动自动装回，若进程在替换/迁移/清理途中被强制结束，下次启动会用恢复前副本回到操作前状态（真实断电仍属未验证项）。
- **回滚：** 本任务新增 migration 0014（附件）与审计修复 0015（执行事件独立保留）；回滚代码即回退分支。已升级到 schema 15 的数据库不能由旧版本打开（`schema-version-too-new` fail-closed），需要恢复备份。

## 9. 交付与下一步

- 分支：`task/M5-attachments-cleanup-backup`；开工基线 `48f39f7474684194e1b58df2863e1fe0b6d2f3f8`；实现提交 `bbcb7ed`；本报告与联测脚本、证据随后续提交进入同一分支。
- PR：[#27](https://github.com/shuaikun853-dev/work-kanban/pull/27)（OPEN，等待独立审计；不合并）
- 独立审计：未开始；用户验收：未开始；合并授权：未取得。
- 下一步：把本报告、`STATUS.md`、开发计划与决策记录同步到分支后交独立审计；审计通过后由用户安排验收与合并。

---

## 10. 最终独立审计六项缺陷定向修复（2026-12-11，定向修复完成，等待独立审计）

**审计基线 HEAD：** `caa3c960e4fe60017d0f4149e3b41dfb52e72680`（分支 `task/M5-attachments-cleanup-backup`，PR #27 保持 OPEN）\
**本轮性质：** 定向修复，不重新开发 M5；未合并 PR #27、未修改 main、未启动 M6。\
**强制 Skill：** Ponytail full（`https://raw.githubusercontent.com/DietrichGebert/ponytail/main/skills/ponytail/SKILL.md`，HTTP 200）、Matt Pocock Implement（`https://raw.githubusercontent.com/mattpocock/skills/main/skills/engineering/implement/SKILL.md`，HTTP 200）、TDD Skill（本会话加载）。\
**红色/绿色证据目录：** [M5-fix-assets](M5-fix-assets/)（红阶段说明、workspace/前端日志）。

### 10.1 逐项修复结果

| 缺陷 | 修复 | 回归测试（实际通过） | 红色证据 |
|---|---|---|---|
| M5-A01 状态历史用时间戳判断最新状态 | `maintenance/repository.rs` 改为按 `write_order DESC LIMIT 1` 取进入当前状态的最近事件；无历史时仍回退 `updated_at` | `tests/retention.rs::latest_status_entry_is_chosen_by_write_order_not_occurred_at` | `red-a01.txt`（修复前事项未进入清理范围） |
| M5-A02 执行事件随档案级联删除 | 新增 migration `0015_focus_events_independent_retention`：重建 `focus_switch_events`，去掉对 `work_items` 的两个级联外键、保留原事项 ID/`write_order`/全部字段；原 CHECK 与索引保留；移除已不再删除的 `workFocusEvents` 统计字段 | `tests/retention.rs::execution_events_survive_archive_cleanup_and_follow_their_own_one_year_rule`；`tests/m5_focus_events_migration.rs::schema_fourteen_upgrades_to_fifteen_and_preserves_every_event_row` | 修复前断言 `left: 0, right: 1`（级联清空事件） |
| M5-A03 恢复中途进程中断 | `maintenance/backup.rs` 在恢复前副本创建后原子持久化恢复状态（恢复前副本文件名，含 `rolledBack` 安全标记）；启动时 `BackupService::recover_interrupted_restore` 先于 `Database::initialize`/migration/日报补齐执行，装回恢复前副本并清理状态；失败保留状态与副本 | `tests/backup.rs::interrupted_restore_is_recovered_from_the_pre_restore_copy_on_restart`（pre-install / post-install / post-migration / post-cleanup 四阶段真实子进程强制结束）；`failed_automatic_recovery_keeps_state_and_database`；扩展 `failed_migration_during_restore_keeps_the_current_database_usable` | `red-a03.txt`（修复前 API 不存在，测试编译失败） |
| M5-A04 恢复前副本被轮转删除 | `rotate` 增加保护文件名列表；恢复中途保护候选文件与新建恢复前副本，恢复全部完成后才按既有“保留最新 1 份”规则轮转 | `tests/backup.rs::restoring_an_old_pre_restore_copy_is_not_deleted_by_rotation_mid_restore` | 修复前 `选择旧恢复前副本必须可以恢复: RestoreFailed` |
| M5-A05 一年保留边界差一天 | `maintenance/retention.rs` 用到期业务日期次日零点（业务时区转 UTC）作为排他上界，与 `work_date <= daily_cutoff` 一致；预览与实际删除共用同一 `cutoff_utc` | `tests/retention.rs::one_year_boundary_is_the_next_business_midnight_and_preview_matches_deletion` | 修复前断言 `left: 1, right: 4` |
| M5-A06 恢复确认缺少数据丢失提示 | `DataMaintenance.svelte` 现有恢复确认补充：替换当前数据库、备份后新增/修改数据可能丢失、恢复前副本、恢复后仍执行 3 个月/1 年保留规则 | `scripts/quality/maintenance-bridge.test.mjs::恢复确认必须披露数据覆盖、丢失风险与保留规则`（源级披露检查，不是组件渲染测试） | `red-a06.txt`（旧文案缺少披露，测试失败） |

**M5-A05 统一保留口径（DEC-039；2026-12-13 按用户确认口径更正）：** 一年保留期按 12 个日历月计算，与三个月档案保留期使用同一日历月规则。**到期日之前的业务日期属于过期数据；到期日当天也属于过期数据**；到期日次日零点（业务时区 Asia/Shanghai 换算为 UTC）作为排他上界，**次日零点之后的数据保留**。预览与实际删除使用同一个 `cutoff_utc`，因此预览展示的范围就是实际删除的范围。审计测试要点第 1 条“到期日前一天的事件：保留”的旧表述不再采用：到期日前一天仍早于次日零点排他上界，属于过期数据，必须删除；如需保留该天，必须先调整保留期定义，不能只改执行事件。

### 10.2 Migration 与旧数据保留

- 新增 `crates/workmanager-core/migrations/0015_focus_events_independent_retention.sql`；`LATEST_SCHEMA_VERSION` 14 → 15。
- 0015 在单个 migration 事务内：创建同构新表 → 全量复制 `write_order`、事件 ID、事项 ID、`occurred_at`、`pending_follow_up`、`resolved_at`、`resolved_by_work_log_id` → 删除旧表 → 重命名 → 重建两个原索引。
- 未修改任何已发布历史 migration；未清空、未伪造用户数据。
- 旧数据验证：`schema_fourteen_upgrades_to_fifteen_and_preserves_every_event_row` 逐字段比较升级前后事件行一致，并验证删除工作档案后事件与原始事项 ID 保留、`PRAGMA foreign_key_check` 无违规、`integrity_check=ok`、原 CHECK 仍拒绝非法 `started`/`ended`。
- 旧 schema 备份恢复后的 migration 链由 `tests/backup.rs::restore_migrates_an_older_schema_backup` 与 workspace 全量测试覆盖。

### 10.3 实际执行的命令与结果

| 命令 | 结果 |
|---|---|
| `cargo fmt --all -- --check` | 退出码 0 |
| `cargo test -p workmanager-core --no-fail-fast` | 301 passed / 0 failed / 2 ignored |
| `cargo test --workspace --no-fail-fast` | **360 passed / 0 failed / 2 ignored，38 个套件，退出码 0** |
| `npm run check` | svelte-check **0 errors / 0 warnings**；Node 契约测试 **163 passed / 0 failed**（新增恢复确认披露检查 1 项） |
| `npm run build` | 成功（`dist/index.html` 0.41 kB、CSS 109.39 kB、JS 345.94 kB） |
| `git diff --check` | 退出码 0 |

新增/更新的 Rust 测试：`tests/retention.rs`（+3）、`tests/backup.rs`（+3，含四阶段中断与恢复失败状态）、`tests/m5_focus_events_migration.rs`（+1）；其余 migration/项目测试仅机械更新 schema 15 期望。

### 10.4 已验证与未验证（不写成通过）

**已验证：**
- A01～A06 的自动化回归测试（真实 SQLite、真实文件系统；恢复中断使用真实独立子进程 `std::process::exit(70)` 模拟强制结束，非仅 Mock）。
- migration 14 → 15 旧数据逐字段保留、CHECK/索引/外键检查。
- 正常恢复、替换前/替换后/Migration 后/清理后四阶段中断、启动自动恢复、恢复失败保留状态、恢复后新增数据不被过期状态覆盖。
- 前端类型检查、Bridge/契约测试、构建。

**未验证：**
- 修复后未重跑 Windows Debug/Release E2E；`verify-m5-ui.ps1`、`inspect-m5-ui.mjs`、`probe-m5-db.py` 的 schema 期望已更新为 15，但脚本未执行。
- Release 便携包、DPI、最小窗口、原生文件选择器真实对话框、系统默认程序打开未重跑。
- 真实断电/任务管理器杀进程未做；本轮中断验证是在测试子进程内以 `std::process::exit` 跳过程序析构，不是操作系统级断电。
- 恢复状态在 lib.rs 的启动顺序只做了编译验证和 Core 层直接调用验证，没有 Tauri 真实启动进程的故障注入。
- M1～M4 既有验证脚本只做了 schema 常量机械同步，未在 schema 15 上重跑。
- 月末钳制边界、规模性能未重新验证。

### 10.5 文档与 PR

- 已同步：`docs/STATUS.md`、本报告、`docs/architecture/TECHNICAL_DESIGN.md`、`docs/development/DEVELOPMENT_PLAN.md` M5 记录；`docs/decisions/DECISIONS.md` 无需新增或调整（DEC-020 已规定执行日志独立保留 1 年，DEC-039～042 规则未变化）。
- PR [#27](https://github.com/shuaikun853-dev/work-kanban/pull/27) 保持 OPEN，描述已更新为本轮修复范围与验证结果。
- **最终状态：定向修复完成，等待独立审计。** 未合并、未修改 main、未启动 M6。

---

## 11. 第二轮独立审计遗留问题定向修复（2026-12-13，等待第三轮最终独立审计）

**修复前 HEAD：** `dfdc7abdbb98cc5a9a1fb480a3b1339aaa59ba44`（分支 `task/M5-attachments-cleanup-backup`，PR #27 保持 OPEN）\
**本轮代码/测试提交：** `489fcc356a200fe04d12298f3e91b66290b23766`（4 个文件：`maintenance/backup.rs`、`tests/backup.rs`、`verify-m5-ui.ps1`、`inspect-m5-ui.mjs`）\
**本轮性质：** 只修复已确认的 P1（A03 回滚状态持久化）与 P2（Windows E2E、权威文档状态与口径）；不重构备份恢复架构，不修改 A01/A02/A04/A05/A06 实现，未修改 main、未合并 PR #27、未启动 M6。\
**Skill：** Ponytail full（`skills/ponytail/SKILL.md`，raw 直连失败，经 GitHub Contents API 读取，blob `d64edd32265ba21cbf5270158f04e97d96925f27`）；Matt Pocock Implement（`skills/engineering/implement/SKILL.md`，HTTP 200）。本轮先复现红灯再修根因，收尾执行完整测试套件。\
**证据目录：** [M5-fix-assets/round3-20261213](M5-fix-assets/round3-20261213/)（脱敏后的命令日志与本轮 E2E JSON）。

### 11.1 P1：A03 回滚状态持久化失败（数据丢失风险）

**根因：** `record_rolled_back` 用 `let _ = BackupService::mark_restore_rolled_back(...)` 丢弃持久化错误。恢复失败并成功装回恢复前副本后，如果 `rolledBack=true` 状态写不进去，状态文件仍然指向“未回滚”的恢复前副本；应用继续持有可写连接，用户在该状态下新增的数据会在下一次启动时被自动恢复覆盖。

**修复（唯一根因点，最小改动）：** `record_rolled_back` 改为接收 `&mut Option<Database>`；`mark_restore_rolled_back` 失败时从连接槽 `take()` 并 drop 连接。恢复仍返回 `backup-restore-failed`。业务层（项目、工作事项、每日工作、复盘、报表、附件、维护）在连接槽为空时返回既有的“数据库连接已关闭”结构化错误，不再提供可写连接；重启后启动阶段按仍然有效的 `rolledBack=false` 状态用恢复前副本自动恢复。未改动恢复状态格式、自动恢复机制、失败状态保留与恢复前副本，未新增抽象层。

**新增真实故障注入测试：** `tests/backup.rs::restore_failure_that_cannot_persist_rolled_back_state_closes_the_database`（子进程 `child_restore_rollback_fault`）。Debug 接缝 `WORKMANAGER_TEST_RESTORE_ROLLBACK_STATE_FAULT` 把已写入的状态文件设为只读，`write_restore_state` 的原子替换按真实 `ERROR_ACCESS_DENIED` 失败。子进程断言恢复返回失败且连接槽为空；父进程断言状态文件保持 `rolledBack=false`、只读属性存在、解除注入后重启自动恢复成功、恢复前副本数据完整且状态被清除。Release 构建不读取该接缝，也不新增 IPC。

**红灯证据：** `red-a03-rollback-state.txt` —— 修复前子进程 panic“回滚状态无法持久化时必须关闭数据库连接，业务层不得继续写入”，父进程 `left: Some(101) right: Some(0)`（0 passed / 1 failed，退出码 101）。
**绿灯证据：** `green-a03-rollback-state.txt` —— 修复后 `backup` 套件 14 passed / 0 failed（含原有用例）。

### 11.2 P2：Windows E2E schema 与编码

- `verify-m5-ui.ps1` 共 4 处最终 schema 断言（after-restore / restart / rollback / rollback-retry）由 14 改为 15；seed 仍用 migration 0001～0013 创建 schema 13 库（历史夹具保持真实），应用启动后经真实 migration 升级到 15。
- `inspect-m5-ui.mjs` 旧 schema 备份迁移注释同步为 15（其断言此前已是 15）。
- 恢复 UTF-8 BOM：`scripts/verify/*.ps1` 中只有该文件丢失 BOM；恢复后字节数 35758 → 35761、内容不变；提交 blob 首字节为 `EF BB BF`。
- Windows PowerShell 5.1 实际执行：`powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/verify/verify-m5-ui.ps1`；脚本内解析器检查 `errors=0`，中文检查名与输出正常。

**执行结果：** 第一次执行在第二场景 `seed-m5.py` 处异常终止（exit=-1，无任何输出；原因未能确认；`e2e-powershell51.txt` 保留该次证据，同一命令手工执行成功）。随后三次完整执行全部 142/142：B、C（同一 Debug EXE）与最终源码重建 Debug EXE 后的 D。D 的 EXE SHA-256 `B3056E461C5F25342FC5636CDBA171C2533FEE05D897454BE523ABC832DC14CC`；41 项编排检查 + first 77 + restart 16 + rollback 5 + rollback-retry 3 = 142，0 FAIL。

### 11.3 权威文档口径

- `DEVELOPMENT_PLAN.md`：计划状态、最近修订、第 5 节 M5 行由“未启动/未开始”改为“主体开发完成、定向修复收尾、等待最终独立审计；PR #27 OPEN，未验收、未合并”。
- `TECHNICAL_DESIGN.md` 第 1701 行旧结论按 DEC-039、DEC-041、DEC-042 及实际实现更正（手动备份 5 份、恢复确认 + 恢复后立即清理、日历月保留期到期日当天即到期）；上班时间默认值与日历数据来源改引 DEC-038/DEC-037，不改已确认决策正文。
- `M5-REPORT.md` 第 10.1 节 A05 口径统一为：到期日前的业务日期与到期日当天均属过期数据，到期日次日零点（业务时区转 UTC）为排他上界，次日零点之后保留，预览与实际删除共用同一 `cutoff_utc`；不再保留“前一天保留”的冲突表述。
- `docs/STATUS.md` 同步本轮实际状态与证据。

### 11.4 实际执行的命令与结果

| 命令 | 结果 |
|---|---|
| `cargo fmt --all -- --check` | 退出码 0 |
| `cargo test -p workmanager-core --no-fail-fast` | **303 passed / 0 failed / 2 ignored**（35 个套件），退出码 0 |
| `cargo test --workspace --no-fail-fast` | **362 passed / 0 failed / 2 ignored**（38 个套件），退出码 0 |
| `cargo check -p workmanager-core --release` | 退出码 0 |
| `npm run check` | svelte-check **0 errors / 0 warnings**；Node 契约测试 **163 passed / 0 failed** |
| `npm run build` | 成功（`dist/index.html` 0.41 kB、CSS 109.39 kB、JS 345.94 kB） |
| `npm run tauri -- build --debug --no-bundle` | 退出码 0，内嵌资源 Debug EXE |
| Windows PowerShell 5.1 完整 M5 E2E | **142/142 PASS**（连续三次，最终 EXE SHA-256 `B3056E46…`） |
| migration 14 → 15 | `tests/m5_focus_events_migration.rs::schema_fourteen_upgrades_to_fifteen_and_preserves_every_event_row ... ok`（真实 SQLite 逐字段比对） |
| 恢复中断与启动自动恢复 | `tests/backup.rs::interrupted_restore_is_recovered_from_the_pre_restore_copy_on_restart ... ok`（四阶段真实子进程） |
| 正常/失败恢复与数据完整性 | `restore_replaces_the_database_and_keeps_a_pre_restore_copy`、`failed_migration_during_restore_keeps_the_current_database_usable`、`restore_failure_that_cannot_persist_rolled_back_state_closes_the_database` 全部 ok |
| `git diff --check` | 退出码 0 |

### 11.5 已验证与未验证（不写成通过）

**已验证：** A03 根因修复的红灯/绿灯；真实文件系统写入失败下的 fail-closed；重启自动恢复与数据完整性；完整 Rust 与前端门禁；Windows PowerShell 5.1 下 Debug 真实 WebView2 E2E 142/142；schema 14 → 15 migration。

**未验证：** Release 便携包的备份/恢复/清理/附件；真实断电或任务管理器杀进程（A03 注入是真实子进程 + 真实文件系统，不是操作系统级断电）；Tauri 真实启动进程内的 A03 故障注入（本轮在 Core 层子进程验证）；原生文件选择器真实对话框；DPI 与最小窗口；M1～M4 既有验证脚本在 schema 15 上重跑。

**观察项（未修改）：** fail-closed 之后业务层错误文案仍是“数据库连接已关闭（应用正在退出）”，不区分本次故障原因；为避免扩大改动未调整文案，数据安全行为不受影响。

**最终状态（2026-12-14 更新）：第三轮最终独立审计通过；用户明确豁免 M5 单独手工验收；PR #27 已合并至 main，Merge Commit `6d67d56d598475885770947be7715a92568cfdeb`；未验证的发布边界转入 M6。**

## 12. 第三轮最终独立审计与用户验收启动（2026-12-14）

**独立审计代码/测试基线：** `506bcac4de93230aef84dc87afc2202f7b076eb1`。本轮只核验该固定基线，没有修改产品代码、没有合并 PR、没有修改 `main`。

**独立审计结论：通过。** 重新检查 A03 恢复状态持久化失败时的连接关闭与共享连接槽调用链、真实文件系统故障注入测试、恢复状态与启动恢复行为、Schema 14 → 15 Migration、PowerShell E2E schema 断言及编码。未发现需要阻断 M5 用户验收的 P1/P2 缺陷。

**独立实测（2026-12-14，Windows 开发机）：**

| 验证 | 实际结果 |
|---|---|
| `cargo fmt --all -- --check` | 退出码 0 |
| `cargo test --workspace --no-fail-fast` | **362 passed / 0 failed / 2 ignored**，38 个测试套件 |
| `cargo check -p workmanager-core --release` | 退出码 0 |
| `npm run check` | Svelte Check 0 errors / 0 warnings；Node 测试 **163 passed / 0 failed** |
| `npm run build` | 退出码 0 |
| Windows PowerShell 5.1 M5 WebView2 E2E | **142/142 PASS，0 FAIL，退出码 0** |
| E2E 证据汇总 | `D:\\WorkManager-test-data\\m5-e2e-20261214-073158\\evidence\\m5-e2e-summary.json`，142 passed / 0 failed |
| `verify-m5-ui.ps1` 编码/解析 | UTF-8 BOM `EF-BB-BF`；PowerShell 5.1 parser errors=0；旧 schema 14 断言 0 处 |
| Debug EXE | SHA-256 `B3056E461C5F25342FC5636CDBA171C2533FEE05D897454BE523ABC832DC14CC` |
| Git 基线 | 本地 HEAD 与远端分支一致；工作区 clean |

**仍未验证（不纳入本轮 PASS）：** Release 便携包的附件/清理/备份恢复；真实断电或任务管理器强制结束；Tauri 真实启动进程内的 A03 故障注入；原生文件选择器真实对话框；DPI 与最小窗口；M1～M4 验证脚本在 schema 15 上重跑。这些边界保留给后续发布验收或专项验证，不掩盖为已通过。

**用户验收状态：单独手工验收已由用户明确豁免（不是验收通过）。** 用户于 2026-12-14 明确决定不再单独执行 A1～A5 手工验收，并授权合并 PR #27。PR #27 已于 2026-12-14 合并至 main，Merge Commit `6d67d56d598475885770947be7715a92568cfdeb`。M5 第三轮最终独立审计结论仍为通过；已完成的自动化测试与独立审计证据保持有效。Release/Windows 实机等未验证边界转入 M6，不能追溯记为 M5 PASS。

## 13. 用户验收豁免、合并授权与 M6 移交（2026-12-14）

**用户决定：** 用户明确按收口方案豁免 M5 单独手工验收，并授权合并 PR [#27](https://github.com/shuaikun853-dev/work-kanban/pull/27)。本决定是用户对独立手工验收门槛的明确豁免，不代表 A1～A5 已由用户逐项实机确认，也不改变第三轮独立审计通过的结论。

**M5 收口口径：** 独立审计通过；开发自测与 Debug 自动化证据按第 11、12 节记录；单独手工验收由用户明确豁免；合并授权已取得。M5 不记录为“用户验收通过”，不把任何未验证项记为 PASS。

**转入 M6 的未验证边界：**
- Release 便携包中的附件管理、数据清理、备份与恢复：M6-01 / M6-03。
- 真实断电或任务管理器强制结束，以及 Tauri 真实启动进程内 A03 恢复故障注入：M6-03。
- 原生文件选择器真实对话框、DPI、最小窗口：M6-04 / M6-05。
- M1～M4 既有验证脚本在 schema 15 上完整重跑：M6-03 / M6-05；仅机械同步 schema 常量不算通过。
- M5 fail-closed 后沿用“数据库连接已关闭（应用正在退出）”的错误文案作为已知观察项，先保留，不为发布前的假设性美化扩大代码范围；若实机使用造成误解，再按真实问题处理。

**M6 启动约束：** PR #27 已合并；M6-01 固定基线为 main `6d67d56d598475885770947be7715a92568cfdeb`。任务说明 `docs/development/tasks/M6-01-portable-release.md` 已建立，实施分支 `task/M6-01-portable-release` 已从该 SHA 创建；当前代码实施尚未开始。M6 只做绿色便携发布、真实环境验证和必要的最小缺陷修复，不新增业务功能。

**实际合并结果：** PR #27 于 2026-12-14 成功合并至 main，Merge Commit `6d67d56d598475885770947be7715a92568cfdeb`。用户手工验收豁免与合并授权均按原意记录；M5 不标记为用户验收通过。
