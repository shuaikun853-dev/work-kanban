# M1-03 轻量子任务 开发自测报告

**任务：** M1-03 轻量子任务（V1 开发计划 M1）
**更新日期：** 2026-12-03
**分支：** `task/M1-03-subtasks`
**开工基线：** `4f5aa8aaad291edb1d49483b2c206ad885a4c9f4`（PR #19 当时的已复核提交）
**实现与实测提交：** `37f7538`（`feat(M1-03): add lightweight work item subtasks`）
**本报告提交：** 本文件所在 docs 提交
**状态：** **开发自测通过，待独立审计。** 用户验收未做；PR #19 未合并，本任务尚未提交指向 main 的独立 PR；合并未授权。

---

## 1. 结论

在现有工作事项详情中增加了一份简单子任务清单：可新增、勾选/取消勾选、删除并查看完成情况。复用现有 Core、typed IPC、Bridge 和详情对话框结构，新增 migration `0008_subtasks` 做最小持久化。子任务全部勾选不会改变父工作事项状态，也不会追加状态历史；多项目独立副本各自保存子任务。

A1～A4 全部通过；Rust 全量测试 211 passed / 0 failed / 2 ignored；`npm run check`、`npm run build`、Debug 构建、格式与 diff 检查退出码均为 0。Debug 真实界面首轮 52/52、重启轮 23/23 PASS。

**这不是独立审计，也不是用户验收。** 合并 PR 仍须用户明确授权。

---

## 2. 实现范围

### 2.1 数据库

- `crates/workmanager-core/migrations/0008_subtasks.sql`：新增 `subtasks` 表。
  - `id TEXT PRIMARY KEY`；
  - `work_item_id TEXT NOT NULL REFERENCES work_items(id) ON DELETE CASCADE`；
  - `title TEXT NOT NULL CHECK (length(trim(title)) > 0)`；
  - `is_completed INTEGER NOT NULL DEFAULT 0 CHECK (is_completed IN (0, 1))`；
  - `sort_order INTEGER NOT NULL CHECK (sort_order >= 1)`；
  - `STRICT` 表 + `(work_item_id, sort_order, id)` 索引。
- `LATEST_SCHEMA_VERSION` 7 → 8，migration 列表追加 `0008_subtasks`。
- 不修改 `work_items` 现有行；不为旧事项补写子任务；不改变状态历史表。

### 2.2 Rust Core

- `Subtask` 模型：`id`、`work_item_id`、`title`、`is_completed`；serde camelCase 输出 4 字段，`sort_order` 只在数据库内部使用。
- `WorkItemService::{list_subtasks, create_subtask, set_subtask_completed, delete_subtask}`：
  - 新增标题沿用工作标题的首尾空白规则，空白返回 `subtask-title-empty`；
  - 父事项不存在返回 `work-item-not-found`，不写孤儿子任务；
  - 新增在 `IMMEDIATE` 写事务内取 `MAX(sort_order) + 1` 并事务内读回验证；
  - 勾选/取消只更新 `is_completed`；父事项状态、`updated_at` 和状态历史不变；
  - 删除只删除目标行；不存在返回 `subtask-not-found`，不静默成功。
- 错误码：`subtask-title-empty`、`subtask-not-found`。

### 2.3 IPC / Bridge / DTO

- Tauri 命令：`list_subtasks`、`create_subtask`、`set_subtask_completed`、`delete_subtask`；请求 DTO 使用 `deny_unknown_fields`。
- TypeScript 契约：`SubtaskDto` 严格 4 字段、`CreateSubtaskInput`、`SetSubtaskCompletedInput`。
- Bridge 运行时校验：字段缺失/多余、类型错误、`workItemId` 与所操作事项不一致、清单重复 ID 一律以 `ipc-contract-violation` 拒绝。
- Node 契约测试新增 6 项，Bridge 测试 49 → 55 项。

### 2.4 界面

- 详情对话框新增 `SubtaskList.svelte`：清单、复选框、删除、完成情况 `已完成 X / Y`、新增输入。
- 新增/勾选/删除进行中时锁住保存、状态动作和关闭，避免交叉提交；勾选采用乐观更新，失败回退并单独提示。
- 子任务读取失败时禁止新增，显示「重读子任务」，不把空数组当成“没有子任务”。
- 全部勾选提示“全部勾选不会自动完成主工作”，与 PRD/技术设计一致。
- 保持详情对话框现有信息层级；不改工作总览、今日工作两个核心页面。

---

## 3. Skill 加载记录

按 `AGENTS.md` 第 0 节，实际读取并遵循以下上游 Skill 原文（本宿主未提供同名可调用 Skill 条目）：

| Skill | 级别/文件 | 上游提交 | 读取日期 |
|---|---|---|---|
| Ponytail | `skills/ponytail/SKILL.md`，full | `df9e89941d50419fd5bcf1de41e28097f1db49b2`（2026-10-16） | 2026-12-03 |
| Matt Pocock Implement | `skills/engineering/implement/SKILL.md` | `fe3b143d813e0d9f0b22531e4e4c5f239745d643`（2026-11-30） | 2026-12-03 |
| Matt Pocock TDD | `skills/engineering/tdd/SKILL.md` | `3f599139104dfceabc7754eeb91319802f85e042`（2026-10-07） | 2026-12-03 |
| Matt Pocock Code Review | `skills/engineering/code-review/SKILL.md` | `7739eaed7f8f3915437a8def198a6d0d7206dbc7`（2026-10-29） | 2026-12-03 |

- 来源：<https://github.com/DietrichGebert/ponytail>、<https://github.com/mattpocock/skills>。
- 实现遵循最小完整改动：复用现有 `work_items` 模块、命令和 Bridge，不引入新依赖、不新增抽象层、不加排序/拖拽/统计等未要求能力。
- TDD：先写 `subtasks.rs` 集成测试并确认编译/行为红，再补 Core 实现转绿；随后补勾选/副本隔离/删除/重开持久化和 schema 7→8 迁移测试。
- Code Review：按两轴（Standards / Spec）做开发自审。发现并修复：子任务忙时保存/状态/关闭语义不一致、子任务读取失败仍可新增导致错误完成情况、migration 夹具只有一条副本却声称验证“批量副本”、两处 PowerShell BOM 被编辑器去掉、过时注释和检查名。**开发自审不是独立审计。**

---

## 4. 逐项验收

环境：Windows 10，Debug 构建 `target\debug\workmanager.exe`，SHA-256 `6B9F8D9B59AD6FBA2B1DA80FA957032D866A21BC61E71A0443520521A24C65CE`；隔离目录 `D:\WorkManager-test-data\m1-03-ui-20261203-184016`；CDP 端口 9352（首轮）/9353（重启轮）；业务时区 Asia/Shanghai。

### A1 新增两条子任务、勾选、取消勾选、删除

**通过。**

1. 打开虚构事项「M1-03 虚构子任务验收事项」，子任务区显示「已完成 0 / 0」和空状态。
2. 新增「核对虚构子任务甲」「核对虚构子任务乙」，顺序与新增顺序一致，完成情况「已完成 0 / 2」。
3. 勾选甲 → 「已完成 1 / 2」；勾选乙 → 「已完成 2 / 2」。
4. 取消勾选甲 → 「已完成 1 / 2」；删除甲 → 只剩「核对虚构子任务乙」，勾选状态为 true，完成情况「已完成 1 / 1」。

证据：`subtasks-added.png`、`subtasks-all-complete.png`、`subtasks-after-delete.png`；`m1-03-ui.json` 中 `a1.*`。

### A2 全部勾选不改父事项；多项目副本独立

**通过。**

- 两条子任务全部勾选后，详情仍显示当前状态「待安排」；状态历史为空（`a2.parentStatus`、`a2.noHistory`）。
- 多项目批量副本甲新增并勾选「只属于甲副本的虚构子任务」，完成情况 1/1，父事项仍待安排；打开副本乙，子任务为空（0/0），父事项仍待安排（`a2.copyA.*`、`a2.copyB.independent`、`a2.copyB.parentStatus`）。
- 重启后副本甲仍有该已勾选子任务，副本乙仍为空（`restart.copyA`、`restart.copyB.stillIndependent`）。

证据：`copies-independent.png`、`m1-03-ui.json`、`m1-03-ui-restart.json`。

### A3 退出重启读回；旧事项升级可打开、历史可读

**通过。**

- 首次启动前用 `seed-m1-03-schema7.py` 在隔离目录创建真实 schema 7 数据库，包含旧事项「旧版虚构工作（升级前）」、项目、两条状态历史（放弃→恢复）和两条多项目批量副本。
- 应用启动执行 0008 migration 后，`get_database_health` 报告 schema 8；旧事项可打开，标题、所属项目、重要程度 3、紧急程度 2、截止日期、描述、工作链接全部保留；状态历史按 `abandoned,restored` 顺序显示；子任务为空（`a3.old.*`）。
- 关闭窗口后进程真实退出（`CloseMainWindow` + 等待退出成功），同一目录重启；读回事项字段、状态「待安排」、剩余子任务「核对虚构子任务乙」且勾选为 true、完成情况「已完成 1 / 1」、两条历史顺序不变（`restart.*`）。
- 重启后旧事项仍可打开且历史仍可读（`restart.old.*`）。
- Rust 定向测试另验证 schema 7 → 8 保留两条批量副本、两条成员关系、状态历史顺序，旧事项新增子任务不改状态/更新时间/历史，外键、STRICT 与级联删除生效。

证据：`old-item-upgraded.png`、`after-restart.png`；`subtasks_migration.rs` 2 passed。

### A4 同一条事项跑通 M1 阶段路径

**通过。**

1. 同一事项中查看并编辑字段：重要程度 4、紧急程度 2、截止日期 `2026-12-31`、描述、工作链接；保存后重新打开，字段均为已保存值（`a4.importance`～`a4.workLink`）。
2. 子任务仍保持「核对虚构子任务乙」已勾选。
3. 点击「放弃这项工作」→ 状态「已放弃」，历史新增 1 条；点击「恢复为待安排」→ 状态「待安排」，历史 2 条，顺序为 `abandoned,restored`（`a4.historyOrder`）。
4. 状态变化期间子任务清单和完成情况未被改写（`a4.subtasksKept`）。

证据：`stage-path-history.png`；`m1-03-ui.json`。

---

## 5. 命令与退出码

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo test --workspace` | 0 | 25 个测试二进制，**211 passed / 0 failed / 2 ignored**。ignored 不是 PASS |
| `cargo test --package workmanager-core --test subtasks` | 0 | 4 passed |
| `cargo test --package workmanager-core --test subtasks_migration` | 0 | 2 passed |
| `cargo fmt --all -- --check` | 0 | 无格式差异 |
| `npm run check` | 0 | svelte-check 0 errors / 0 warnings；Bridge 55 passed；标题交叉契约 1 passed；Design Token 49 passed |
| `npm run build` | 0 | Vite 构建成功 |
| `npm run tauri -- build --debug --no-bundle` | 0 | 生成 `target\debug\workmanager.exe` |
| `node scripts\verify\inspect-m1-03-ui.mjs 9352 <root>` | 0 | 首轮 **52/52 PASS** |
| `node scripts\verify\inspect-m1-03-ui.mjs 9353 <root> --restart` | 0 | 重启轮 **23/23 PASS** |
| `git diff --check` | 0 | 无空白错误 |

说明：

- Debug EXE：10MB 级，SHA-256 `6B9F8D9B59AD6FBA2B1DA80FA957032D866A21BC61E71A0443520521A24C65CE`。
- 首轮与重启轮之间用窗口关闭真实退出进程，再在同一隔离目录重启；未使用强制结束进程制造“重启”。
- 两份 UI 证据 JSON 分开保存：`m1-03-ui.json`（首轮）与 `m1-03-ui-restart.json`（重启轮）。

---

## 6. 升级与持久化验证

### 6.1 Rust schema 7 → 8

`crates/workmanager-core/tests/subtasks_migration.rs`：

- 先应用 0001～0007 构造真实 schema 7 数据库，写入 2 个项目、2 条多项目批量副本、创建组、2 条成员关系、旧事项的放弃+恢复两条历史；
- `Database::initialize` 升级到 8 后：`user_version=8`、`schema_migrations` 追加 `0008_subtasks`、`subtasks` 表存在且为空；
- 旧事项全部字段、2 条历史顺序、2 条副本与成员关系的 `source_project_id` 均保留；
- 旧事项新增子任务成功，父事项状态/更新时间/历史不变；
- `subtasks` 对外键、STRICT、`is_completed` CHECK 生效；删除工作事项级联删除子任务。

### 6.2 真实应用升级

`seed-m1-03-schema7.py` 在应用启动前创建 schema 7 数据库。应用首次启动完成 0008 migration，`inspect-m1-03-ui.mjs` 首先打开旧事项并验证字段与历史，再执行 A1～A4。关闭重开后，所有子任务、勾选状态、完成情况和历史仍可读。

---

## 7. 证据与截图

目录：`docs/testing/reports/M1-03-assets/`

| 文件 | 内容 |
|---|---|
| `evidence/m1-03-ui.json` | 首轮 52 项检查（A1/A2/A3 升级/A4） |
| `evidence/m1-03-ui-restart.json` | 重启轮 23 项检查 |
| `evidence/expected.json` | 首轮写入、重启轮读取的期望值 |
| `screenshots/old-item-upgraded.png` | schema 7 旧事项升级后打开，历史可读 |
| `screenshots/subtasks-added.png` | 新增两条子任务，完成情况 0/2 |
| `screenshots/subtasks-all-complete.png` | 两条全部勾选，完成情况 2/2，父事项仍待安排 |
| `screenshots/subtasks-after-delete.png` | 取消并删除后剩一条已勾选，完成情况 1/1 |
| `screenshots/stage-path-history.png` | 编辑字段、放弃、恢复后历史按顺序显示 |
| `screenshots/copies-independent.png` | 副本乙无子任务，与副本甲独立 |
| `screenshots/after-restart.png` | 重启后读回子任务与勾选状态 |

验证脚本：

- `scripts/verify/inspect-m1-03-ui.mjs`：Debug 真实界面 + IPC + SQLite，首轮/重启轮。
- `scripts/verify/seed-m1-03-schema7.py`：schema 7 升级夹具，写入前经现有原生路径守卫，目标已存在时拒绝覆盖。
- 所有截图写入前经 `guard-t1-04-path.ps1` 的 `uat-root` 与 `screenshot-file` 守卫，PNG 独占创建。

---

## 8. 未做与风险

1. **PR #19 未合并。** 本分支从 `4f5aa8a` 创建，历史中包含 M1-02 提交；当前没有指向 main 的 PR。PR #19 合并后，必须把 M1-03 同步到最新 main、复测受影响路径，再提交只包含 M1-03 改动的独立 PR。不得用本分支绕过 PR #19 合入 main。
2. **未重跑 Release 端到端。** 本轮只构建并执行 Debug 实例；没有重新构建 Release 便携包，没有重跑 `verify-release-portable.ps1`、`verify-release-faults.ps1`、T1-02/T1-04 Release UI 端到端。不能把 Debug 结果写成 Release 已通过。
3. **子任务读取失败的 UI 路径未做故障注入 E2E。** 代码已改为读取失败时禁止新增并提供「重读子任务」，但本轮没有像 M1-02 那样在 CDP 层注入 `list_subtasks` 失败。该路径目前只有代码审查和类型检查，独立审计可要求补做。
4. **migration 0008 尚未发布。** 不在本轮修改已发布的旧 migration；如果开发库已执行过本轮之前的 0008 草案（不存在公开草案），需按本文件表结构重建；正式用户从 schema 7 升级不受影响。
5. **2 个 ignored 测试不是 PASS。** 它们属于既有符号链接/环境限制测试，与本任务无关。
6. **子任务只实现简单清单。** 没有排序、拖拽、截止日期、负责人、嵌套子任务或完成率统计；这些不在 M1-03 范围。
7. **普通 SQLite 未加密。** 子任务标题与其他工作数据一样明文保存在本地数据库；拥有文件访问权限的人可以读取。

---

## 9. 下一步

1. 交独立审计：按当前准确 HEAD 复核 Core 事务与错误路径、Bridge/DTO 严格契约、migration 7→8、UI 忙碌/失败状态和逐项证据。
2. 独立审计通过后交用户验收；用户验收和合并授权分别记录。
3. PR #19 合并后同步 M1-03 到最新 main，复测受影响路径，创建只含 M1-03 改动的独立 PR。
4. 合并、用户验收和审计状态全部核实后，再登记 M1 完成。M2 不在本轮范围。
