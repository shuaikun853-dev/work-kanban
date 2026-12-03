# M1-03 轻量子任务 开发自测报告

**任务：** M1-03 轻量子任务（V1 开发计划 M1）
**更新日期** 2026-12-03（独立复核与用户验收）
**分支：** `task/M1-03-subtasks`
**开工基线：** `4f5aa8aaad291edb1d49483b2c206ad885a4c9f4`（PR #19 当时的已复核提交）
**独立审计补正基线：** `39ad5291b8b19e94d880e5d6ffa1e562c927dc40`（远端 HEAD 与本地一致，工作区干净）
**实现与实测提交：** `37f7538`；独立审计补正代码与证据提交：`23077d8d5e873e1e753b2df3401d1298c0a9ac37`；代码复核补强提交：`be78ac0e71c78827474e4b0b10abaa0d0464f854`
**本报告提交：** 本文件所在 docs 提交
**状态** 独立复核、用户验收与合并已完成。验收基线 `ff8ad383cfa32bee503fe41159bb3dd033905181`。[PR #20](https://github.com/shuaikun853-dev/work-kanban/pull/20) 合入 `c6ff0d8e378b9b69389276c16dac8fe9c90fac11`。

---

## 1. 结论

在现有工作事项详情中增加了一份简单子任务清单：可新增、勾选/取消勾选、删除并查看完成情况。复用现有 Core、typed IPC、Bridge 和详情对话框结构，新增 migration `0008_subtasks` 做最小持久化。子任务全部勾选不会改变父工作事项状态，也不会追加状态历史；多项目独立副本各自保存子任务。

A1～A4 全部通过；Rust 全量测试 211 passed / 0 failed / 2 ignored；`npm run check`、`npm run build`、Debug 构建、格式与 diff 检查退出码均为 0。Debug 真实界面首轮 52/52、重启轮 23/23 PASS。

以上为首次开发自测记录，后续的独立复核和用户验收见第 11 节。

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

### 3.1 独立审计补正轮（2026-12-03）

| Skill | 级别/文件 | 上游 commit | 读取日期 |
|---|---|---|---|
| Ponytail | `skills/ponytail/SKILL.md`，full | `ebd8654c2c627f721eb8f9c0d1bd4090a29f9e10`（2026-12-03 读取） | 2026-12-03 |
| Matt Pocock Implement | `skills/engineering/implement/SKILL.md` | `793bb190af8077b579b3d0e1b6dcfc5f41c21f6f`（2026-12-03 读取） | 2026-12-03 |
| Matt Pocock TDD | `skills/engineering/tdd/SKILL.md` | `793bb190af8077b579b3d0e1b6dcfc5f41c21f6f`（2026-12-03 读取） | 2026-12-03 |
| Matt Pocock Code Review | `skills/engineering/code-review/SKILL.md` | `793bb190af8077b579b3d0e1b6dcfc5f41c21f6f`（2026-12-03 读取） | 2026-12-03 |

- 实现遵循最小完整改动：A1 复用现有 Core 写事务、错误码、IPC DTO 和 Bridge 返回校验；A3 只增加 `isComposing` 分支；A2 只调整验收脚本的写入前路径校验顺序，不新增路径安全实现。
- TDD：先扩展 `subtasks.rs` 的归属拒绝场景并确认测试需要新的双 ID 签名，再修改 Repository/Service 使测试转绿；IPC DTO 测试同步覆盖新增必填字段。
- Code Review：按 Standards / Spec 两轴由独立子代理复核，结论见本节补正记录；开发自审不等于独立审计。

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

1. 开发交接时本分支从 `4f5aa8a` 创建。[PR #19](https://github.com/shuaikun853-dev/work-kanban/pull/19) 后续先合入主线，[PR #20](https://github.com/shuaikun853-dev/work-kanban/pull/20) 随后独立合入 M1-03。整合结果见第 12 节。
2. **未重跑 Release 端到端。** 本轮只构建并执行 Debug 实例；没有重新构建 Release 便携包，没有重跑 `verify-release-portable.ps1`、`verify-release-faults.ps1`、T1-02/T1-04 Release UI 端到端。不能把 Debug 结果写成 Release 已通过。
3. **子任务读取失败的 UI 路径未做故障注入 E2E。** 代码已改为读取失败时禁止新增并提供「重读子任务」，但本轮没有像 M1-02 那样在 CDP 层注入 `list_subtasks` 失败。该路径目前只有代码审查和类型检查，独立审计可要求补做。
4. **migration 0008 尚未发布。** 不在本轮修改已发布的旧 migration；如果开发库已执行过本轮之前的 0008 草案（不存在公开草案），需按本文件表结构重建；正式用户从 schema 7 升级不受影响。
5. **2 个 ignored 测试不是 PASS。** 它们属于既有符号链接/环境限制测试，与本任务无关。
6. **子任务只实现简单清单。** 没有排序、拖拽、截止日期、负责人、嵌套子任务或完成率统计；这些不在 M1-03 范围。
7. **普通 SQLite 未加密。** 子任务标题与其他工作数据一样明文保存在本地数据库；拥有文件访问权限的人可以读取。

---

## 9. 下一步

1. M1-03 的三项补正已通过独立复核，验收版本见第 11 节。
2. 用户已确认 M1-03 验收通过。合并授权仍单独记录。
3. [PR #19](https://github.com/shuaikun853-dev/work-kanban/pull/19) 合入后同步 M1-03 至最新 main。受影响路径复测及 [PR #20](https://github.com/shuaikun853-dev/work-kanban/pull/20) 合并记录见第 12 节。
4. M1 已收口，M2 等后续授权。

---

## 10. 独立审计 A1～A3 三项补正（2026-12-03）

独立审计指出三项问题。本节记录本轮实际修改、实测命令、退出码和证据；第 1～9 节保留 2026-12-03 早先开发自测的历史记录。

### 10.1 补正范围

- **A1 子任务归属在写入前核对：** 子任务勾选、取消勾选和删除的请求从界面经 Bridge、IPC 同时携带父事项 ID 和子任务 ID；Rust Repository 在同一 `UPDATE` / `DELETE` 中按 `work_item_id` 与 `id` 同时匹配，Service 在同一写事务内读回。Bridge 继续用 `parseSubtask(raw, workItemId)` 校验返回归属。沿用现有 `subtask-not-found` 错误码，不新增错误码。
- **A2 验收脚本先校验路径：** `inspect-m1-03-ui.mjs` 不再创建输出目录；缺少输出目录参数直接退出 2，输出目录必须先由 `guard-t1-04-path.ps1` 的 `test-root` / `uat-root` 原生守卫确认存在、位于测试根内且身份可核验，之后才进入 CDP、IPC、证据目录和截图步骤。
- **A3 中文输入法组字期间回车：** `SubtaskList.svelte` 的 `handleDraftKeydown` 在 `event.key === 'Enter'` 时先检查 `event.isComposing`；组字期间直接返回，不调用 `preventDefault`、不触发 `submitAdd`。选词结束后的普通回车才添加。
- 不改 migration、schema、Release 打包、状态历史或其他无关模块。

### 10.2 A1 验收

**通过。**

- Core 新增测试 `rejects_mutations_when_parent_id_does_not_match_and_keeps_both_copies`：同批次两份虚构副本，**乙副本**有一条子任务；用**甲父事项 ID + 乙子任务 ID** 调用勾选和删除，均返回 `subtask-not-found`；甲副本（空清单）与乙副本（1 条未勾选）与操作前逐项相等；用乙父事项 ID 勾选、取消勾选、删除均成功，甲副本不受影响。
- IPC 测试 `subtask_requests_require_camel_case_and_reject_unknown_fields` 覆盖：勾选/删除请求缺少 `workItemId`、使用 snake_case 或未知字段均被 serde 拒绝；合法请求解析出父事项 ID。
- Debug 真实界面 + 真实 IPC 定向检查（`m1-03-ui.json`）。错父 ID 场景只能直接调用 IPC，因为界面正常路径不会发送错误父 ID；正确 ID 的成功路径全部通过真实界面按钮操作：
  - `a1.wrongParentToggleRejected` PASS，错误码 `subtask-not-found`；
  - `a1.wrongParentDeleteRejected` PASS，错误码 `subtask-not-found`；
  - `a1.wrongParentReadbackUnchanged` PASS，甲副本仍为空、乙副本仍为 1 条未勾选；
  - `a1.correctParentCheck` / `a1.correctParentCheckBackend` PASS，界面勾选后后端读回 `isCompleted=true`；
  - `a1.correctParentUncheck` / `a1.correctParentUncheckBackend` PASS，界面取消勾选后后端读回 `isCompleted=false`；
  - `a1.correctParentDelete` / `a1.correctParentDeleteBackend` PASS，界面删除后乙副本后端清单为空、甲副本仍为空；
  - 正常新增、勾选、取消、删除由 `a1.*` 和 `a2.*` 既有检查继续覆盖。

### 10.3 A2 验收

**通过。**

修改后脚本先执行 `guard('test-root')` 和 `guard('uat-root')`，`uat-root` 本身要求目标目录已存在且位于测试根内；脚本中已删除 `fs.mkdirSync(outputDir)`。用无应用监听端口运行，确认路径校验发生在连接 CDP 之前：

| 命令（虚构路径） | 退出码 | 观察 |
|---|---|---|
| `node scripts\verify\inspect-m1-03-ui.mjs 1` | 2 | 缺少输出目录参数，直接拒绝，未进入 CDP |
| `node scripts\verify\inspect-m1-03-ui.mjs 1 D:\WorkManager-test-data\m1-03-a2-missing-1796307023629` | 2 | 原生守卫拒绝“UAT 目录不存在”；运行后目标仍不存在 |
| `node scripts\verify\inspect-m1-03-ui.mjs 1 D:\m1-03-a2-outside-1796307023629` | 2 | 测试根外目标在写入前 fail-closed；运行后目标仍不存在 |
| `node scripts\verify\inspect-m1-03-ui.mjs 1 D:\工作事项看板` | 2 | 已存在的仓库目录被原生守卫以“实际最终路径不在专用测试根目录内”拒绝；未写入任何测试文件 |

上表四项由脚本化验收复核，机器可读结果见 [A2 路径预检证据 JSON](M1-03-assets/correction-20261203/evidence/m1-03-a2-preflight.json)：`pass=true`、4 个用例全部退出码 2、两个虚构目标运行后仍不存在、`git status` 前后一致。

合规的已准备隔离库使用 `D:\WorkManager-test-data\m1-03-correction-20261203-2238`（先由 `seed-m1-03-schema7.py` 创建 schema 7 数据库）继续运行，首轮和重启轮均通过。

### 10.4 A3 验收

**通过。**

- `SubtaskList.svelte` 只在 `Enter` 且 `!event.isComposing` 时 `preventDefault()` 并调用 `submitAdd()`；组字期间直接返回，不拦截回车、不触发添加。
- CDP 真实 WebView2 定向检查用 `CompositionEvent` + `KeyboardEvent { key: 'Enter', isComposing: true }` 模拟组字回车：`a3.composingDefaultNotPrevented` PASS（`defaultPrevented=false`）；`a3.composingNoBackendWrite` PASS（后端清单仍只有 1 条既有子任务，未出现输入标题）；`a3.composingRowsUnchanged` PASS。
- 随后派发普通回车：`a3.normalDefaultPrevented` PASS（`defaultPrevented=true`）；`a3.normalSingleBackendWrite` PASS（后端清单恰好新增 1 条）；`a3.normalChineseTitle` PASS（新标题为 `确认后的中文子任务`）；`a3.cleanupDelete` PASS。
- 请求计数限制：Tauri 的 `window.__TAURI_INTERNALS__.invoke` 在 WebView2 中是 non-writable / non-configurable，无法在不改产品代码的前提下安全包裹计数。因此“添加请求为 0”以后端可观察结果为证据：组字回车后清单没有新增行，且 handler 在调用 `submitAdd` 前返回；没有把零持久化行写成“IPC 请求数直接计数”。
- 局限：本机自动化用合成 `KeyboardEvent.isComposing` 事件验证处理分支，合成事件没有真实输入法候选词默认动作，也没有真实物理中文输入法端到端操作；`defaultPrevented=false` 只证明 handler 未调用 `preventDefault`。真实输入法人工验收仍属于用户验收范围。

### 10.5 本轮实际命令与退出码

验证代码为补正提交 `23077d8` 加代码复核补强提交 `be78ac0`；以下命令在最终工作区内容上执行。

环境：Windows 10，Debug EXE `target\debug\workmanager.exe`，大小 16,062,464 字节，SHA-256 `6915347BFF69A47C7ABB87FFB3128BCE0C671EB2D653CA917DE24B75B87F5F9C`；隔离根目录 `D:\WorkManager-test-data\m1-03-correction-20261203-2238`；CDP 端口 9362（首轮）/9363（重启轮）；业务时区 Asia/Shanghai。

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo test -p workmanager-core --test subtasks --test subtasks_migration` | 0 | `subtasks` 5 passed；`subtasks_migration` 2 passed |
| `cargo test -p workmanager --lib` | 0 | 20 passed / 0 failed |
| `cargo test --workspace` | 0 | **212 passed / 0 failed / 2 ignored**；ignored 不是 PASS |
| `npm run check` | 0 | svelte-check 0 errors / 0 warnings；Bridge 55 passed；标题交叉契约 1 passed；Design Token 检查 0 violations、正反向测试 49 passed |
| `npm run build` | 0 | Vite 构建成功 |
| `npm run tauri -- build --debug --no-bundle` | 0 | 生成 Debug EXE；`WORKMANAGER_TEST_PORTABLE_ROOT` + CDP 启动 |
| `node scripts\verify\inspect-m1-03-ui.mjs 9362 D:\WorkManager-test-data\m1-03-correction-20261203-2238` | 0 | **72/72 PASS**；应用 `CloseMainWindow` 真实退出，退出码 0 |
| `node scripts\verify\inspect-m1-03-ui.mjs 9363 D:\WorkManager-test-data\m1-03-correction-20261203-2238 --restart` | 0 | **23/23 PASS**；应用真实退出，退出码 0 |
| A2 路径预检四用例（缺失参数 / 缺失目录 / 测试根外缺失 / 测试根外既有目录） | 2 / 2 / 2 / 2 | 均在连接 CDP 和写入前拒绝；虚构目标仍不存在；`git status` 前后一致 |
| `cargo fmt --all -- --check` | 0 | 无格式差异 |
| `node --check scripts\verify\inspect-m1-03-ui.mjs` | 0 | 脚本语法有效 |
| `git diff --check` | 0 | 无空白错误 |

Debug 首轮和重启轮都由真实应用窗口关闭退出（`CLOSE_MAIN_WINDOW=True`、`APP_EXIT=0`），没有强制结束进程制造“重启”。证据 JSON 的 `pass` 均为 `true`，失败项为 0。

### 10.6 迁移与重启证据引用

- `migration 0008_subtasks` 和 schema 8 本轮未改；原开发自测提交 `37f7538` 的 schema 7 → 8 迁移、旧事项/历史保留和重启读回证据继续适用。
- 本轮另重跑 `subtasks_migration` 2 passed；真实应用从 `seed-m1-03-schema7.py` 的 schema 7 数据库启动后升级到 schema 8，旧事项字段与 `abandoned,restored` 历史可读，重启轮 23/23 PASS。
- 本轮新证据（非旧证据覆盖）：
  - [首轮检查 JSON](M1-03-assets/correction-20261203/evidence/m1-03-ui.json)：72 项全 PASS；
  - [重启轮检查 JSON](M1-03-assets/correction-20261203/evidence/m1-03-ui-restart.json)：23 项全 PASS；
  - [A2 路径预检 JSON](M1-03-assets/correction-20261203/evidence/m1-03-a2-preflight.json)：`pass=true`；
  - [期望值 JSON](M1-03-assets/correction-20261203/evidence/expected.json)；
  - [组字后中文子任务截图](M1-03-assets/correction-20261203/screenshots/a3-ime-subtask.png)；
  - 其余首轮截图位于 `M1-03-assets/correction-20261203/screenshots/`。

### 10.7 未做与风险

1. 仅 Debug 构建；未重跑 Release 便携验证、Release 故障路径或 T1-02/T1-04 Release UI 端到端，不能写成 Release 已通过。
2. A3 使用合成 `isComposing` 事件，未使用真实物理中文输入法端到端操作；合成事件没有候选词默认动作，`defaultPrevented=false` 只证明 handler 未拦截，请求计数也无法通过 non-writable 的 Tauri internals 直接测量。真实输入法人工验收仍属于用户验收范围。
3. A2 只验证脚本写入前路径守卫，不消除 DEC-029 的“校验与后续写入之间”TOCTOU 残余风险。
4. 父事项 ID 不匹配与子任务不存在都返回既有 `subtask-not-found`，未新增可区分错误码。
5. 补正开发交接时 PR #19 仍开放，后续整合和合并见第 12 节。
6. 补正开发交接时等待独立复核、用户验收和合并授权。后续复核及验收结果见第 11 节。

### 10.8 两轴 Code Review 记录

- **Standards：** 未发现硬性规范违反。判断项修复：Rust 查询/更新/删除改为 `work_item_id` 在前、`id` 在后，并让 SQL 占位参数顺序与函数参数顺序一致；Bridge 的 `setSubtaskCompleted` / `deleteSubtask` 统一改为父事项 ID 在前；修正验收辅助函数的组字事件说明。检查名位置（A1 检查在副本段落内）保留，因不影响行为或可读性。
- **Spec：** 未发现功能缺陷。证据补强：A1 错父 ID 场景改为规格要求的“甲父事项 ID + 乙子任务 ID”，并增加正确 ID 勾选/取消勾选/删除后的后端读回；A2 增加提交内的机器可读路径预检 JSON；A3 不再把“零持久化行”写成已直接计数 IPC 请求，并明确合成事件不能替代真实物理输入法验收。以上补强见复核提交 `be78ac0`。
- 结论：两轴复核均无阻塞问题；Code Review 是开发自审，不是独立审计。

## 11. 独立复核与用户验收（2026-12-03）

- 独立复核通过。代码与补强测试提交为 `be78ac0e71c78827474e4b0b10abaa0d0464f854`，复核分支基线为 `ff8ad383cfa32bee503fe41159bb3dd033905181`。定向验证覆盖父子 ID 错配时零行写入、输出根目录校验前零写入、组字期间回车不提交。开发提供的 Debug 证据为首轮 72 项及重启轮 23 项。
- 用户验收通过。2026-12-03 用户在项目会话中确认「同意验收 M1-03」，适用提交为 `ff8ad383cfa32bee503fe41159bb3dd033905181`。真实输入法人工操作与 Release 的测试覆盖见第 10.7 节。
- 主线整合、复测及合并记录见第 12 节。

## 12. 主线整合验证与合并（2026-12-03）

- [PR #19](https://github.com/shuaikun853-dev/work-kanban/pull/19) 合入后，以 `9d4835cb9bfba584fc99e7b0a019b33f86ee3eaa` 为主线基线。M1-03 整合提交 `dfd406f12f3f813f2fa1646f5cf792ab2598d43f` 的代码树与已验收版本一致。
- 整合复测 `node --test scripts/quality/work-item-bridge.test.mjs` 退出码 0，共 55 项通过。内存 SQLite 应用实际迁移 SQL，核对旧事项、状态历史、批量副本和子任务归属，退出码 0，完整性检查通过。`git diff --check` 退出码 0。
- 开发提供的 Debug 首轮 72 项、重启轮 23 项对应相同产品代码树。证据见第 10 节。
- 用户授权 M1 合并收口。[PR #20](https://github.com/shuaikun853-dev/work-kanban/pull/20) 以 `c6ff0d8e378b9b69389276c16dac8fe9c90fac11` 合入 main。
