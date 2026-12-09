# M3 R8 独立复核问题定向补正报告

**任务：** R8 定向补正（不新开发、不启动 M4）\
**分支：** `task/M3-daily-review-reminders`\
**修复前基线：** `e11107dfad55b6043878308d610154ab0e36674f`（R7 文档提交；本地与远端一致，工作区 clean）\
**R8 代码/测试提交：** `75dd9e37f1057074d8b0ead6e222316ed7ac5110`；复核自检修正 `993c68f09a4673cc54a42918b20c73dfac97ce7b`\
**PR：** [#24](https://github.com/shuaikun853-dev/work-kanban/pull/24)，保持 OPEN，未合并\
**状态：** R8 已完成，待独立复核。本报告只记录开发自测，不代表独立审计或用户验收通过。

---

## 1. 结论

R8 三项问题均已复现、修复并完成回归：

| 编号 | 问题 | 修复前实际证据 | 修复后实际结果 |
|---|---|---|---|
| R8-01 | 跨进程中文输出断言受编码影响 | GBK 捕获环境下完整隔离 **93/97**，4 项中文断言失败 | 同一环境 **97/97**；3 个 fail-closed 场景均输出稳定 ASCII 标记 |
| R8-02 | `settings-cleanup` 在异步设置加载完成前读取默认值 | 20× CPU 节流下首个 DOM 状态为 `value=""`、`checked=false`、Toast 默认关闭；随后才变为 09:00 / 已开启 | 真实 `settings-cleanup` 在 10× 节流下 **4/4**；完整 E2E 设置清理 **4/4**，检查项带 `settings-loaded=true` |
| R8-03 | 缺少后续更新 `fstatSync` EIO 回归 | 原 15 项测试无此用例 | 新增 1 项，**16/16 PASS**；临时移除统一拒绝后该用例变红 |

完整回归：时钟 **16/16**、隔离专项 **97/97**（含内嵌 Debug E2E **82/82**）、UI 设置清理 **4/4**、Toast **32/32**、PowerShell Parser **0** 错误、Node 语法检查 **0** 失败、`git diff --check` **0**。

---

## 2. R8-01 跨进程中文输出断言

### 2.1 实际失败证据

在父进程设置 `[Console]::OutputEncoding = GBK(936)` 后运行完整隔离专项，结果为 **93/97**（exit 1）。失败项：

1. `无已有配置时隔离测试配置模式 fail-closed`
2. `已有自启：编排拒绝且 fail-closed`
3. `已有 Toast：编排拒绝且 fail-closed`
4. `Toast 拒绝发生在安装 A 完成后且未执行安装 B/C 阶段`

原始日志：[r8-01-before-936.txt](r8-01-before-936.txt)。

实测失败原因不是拒绝行为失效：三个配置场景均以 exit 1 拒绝、未创建本轮目录、原值保留；Toast 场景 A 的快捷方式与归属检查实际已通过。失败原因是子进程中文输出被错误解码，外层 `-match '未检测到…'`、`-match 'Debug 开机启动值前置隔离'` 等无法命中。日志中子进程 `PASS` 行出现 `鏅€?` 等乱码，而外层自己写出的 `FAIL` 行中文正常。

独立审计报告的 92/97 还包含 R8-02 的设置清理失败；本轮单独复现 R8-02 后，两项问题合计为 5 项失败。

### 2.2 根因

- 跨进程断言直接匹配中文文本：`test-m3-isolation.ps1` 对 `verify-m3-ui.ps1`、`verify-m3-toast.ps1` 的输出使用 `-match`/`-notmatch` 匹配中文检查名。
- 原有的“已有自启/Toast 拒绝”断言匹配的是子进程输出的检查名，而该检查在有夹具时本来就是 `FAIL`；匹配成功只证明“文本出现”，没有直接证明“按预期原因拒绝”。
- 子进程编码取决于父进程控制台代码页与 PowerShell 版本；中文文本不能作为跨进程机器协议。

### 2.3 修复

- `verify-m3-ui.ps1` 的隔离测试配置预检改为显式原因码，同时保留原有 `Assert-DebugChannelClean` 检查项与拒绝时机：
  - `no-existing-config`
  - `existing-autostart`
  - `existing-toast`
- 预检拒绝时输出：
  - `M3_E2E_FAIL_CLOSED_CODE=<code>`
  - `M3_TEST_FAIL_CLOSED=PASS reason=<code>`
  - `M3_TEST_CONFIG_ISOLATION=PASS reason=<code>`（仅隔离测试配置模式）
- 只有明确原因码存在时才输出上述 PASS 标记；未知预检异常只保留 `M3_E2E_FAIL_CLOSED` 中文原因和 exit 1，避免输出没有对应检查的 PASS。
- 阶段成功输出：
  - `M3_TEST_STAGE=PASS stage=first`
  - `M3_TEST_STAGE=PASS stage=short-resume`
  - `M3_TEST_STAGE=PASS stage=restart`
- 时钟拒绝编排输出：
  - `M3_TEST_CLOCK_HALTED=PASS`（UI 与 Toast 编排都输出）
- Toast A/B/C 阶段输出：
  - `TOAST_STAGE=PASS stage=install-a|install-b|install-c`
- `test-m3-isolation.ps1` 全部跨进程断言改为只匹配上述 ASCII 标记或既有 ASCII 错误码：
  - Junction 拒绝匹配 `t1-04-path-rejected`
  - 探针/种子拒绝匹配 `PROBE_M3_ERROR=native-path-guard` / `SEED_M3_ERROR=native-path-guard`
  - 时钟/Toast 中止的“后续阶段未执行”改为匹配阶段标记缺失
  - 正常联测检查同时要求 `first`/`short-resume`/`restart` 三个阶段标记存在，避免只做 absence-only 断言
- `M3VerifyCommon.ps1` 的实例身份不匹配改用异常 `Data['M3IdentityMismatch']`，不再匹配中文异常文本。
- 中文 `Add-Check` 文本和拒绝原因继续保留，供人类阅读；标记只在真实执行对应检查后输出。

### 2.4 修复后证据

- 同一 GBK 捕获环境完整隔离：**97/97**，exit 0。日志：[r8-01-after-936.txt](r8-01-after-936.txt)。
- 独立标记夹具（GBK 捕获、隔离注册表键、不启动产品）输出：
  - `M3_TEST_CONFIG_ISOLATION=PASS reason=no-existing-config`
  - `M3_TEST_CONFIG_ISOLATION=PASS reason=existing-autostart`
  - `M3_TEST_CONFIG_ISOLATION=PASS reason=existing-toast`
  - 三个场景 exit 均为 1。日志：[r8-01-markers.json](r8-01-markers.json)。
- 正常环境完整隔离：**97/97**。日志：[r8-isolation-normal.txt](r8-isolation-normal.txt)。
- 未知预检异常（复用非空用例根）exit 1，只输出 `M3_E2E_FAIL_CLOSED=` 中文原因，不输出 `M3_TEST_FAIL_CLOSED=PASS`；证据：[r8-unknown-preflight.json](r8-unknown-preflight.json)。

---

## 3. R8-02 设置页异步加载等待

### 3.1 实际复现

正常竞态下设置清理为 4/4，说明问题是时序性的。使用 20× CPU 节流扩大加载窗口后，检查器在设置页 DOM 已出现、但 `get_app_settings` 尚未落地时读到：

```json
{"ms":6278,"value":"","checked":false,"disabled":true,"toastText":"disabled"}
{"ms":6390,"value":"","checked":false,"disabled":true,"toastText":"disabled"}
{"ms":8001,"value":"09:00","checked":true,"disabled":false,"toastText":"enabled"}
```

即 `autostart.disabled === true`、上班时间空、Toast 文案为默认“关闭”。随后同一 DOM 才变为 09:00、开机启动已开启、Toast 已开启。证据：[r8-02-before-race.json](r8-02-before-race.json)。

### 3.2 根因

`stageSettingsCleanup()` 只等待 `[data-field="work-start-time"]` 元素存在。`SettingsPage.svelte` 首次渲染时 `settings === null`：

- `autostart` 复选框为默认 `false` 且 `disabled`；
- Toast 分支落入默认“关闭（未创建任何快捷方式）”；
- 异步 `getAppSettings()` 完成后才填充真实值。

因此检查器读取的是初始化默认值，不是 UI 实际加载完成后的状态。数据库里 `windows_toast_enabled=true` 与 UI 默认值并不矛盾。

### 3.3 修复

在读取清理前状态之前等待真实加载完成条件，超时 10s，超时由 `waitFor` 记录 FAIL 并以非零退出，不默认成功：

```js
autostart !== null &&
autostart.disabled === false &&
!(groups?.textContent ?? '').includes('读取中…')
```

`autostart` 只在 `settings !== null` 且 `loading === false` 时启用；Toast 区域不再显示“读取中…”表示 `toastShortcutPath` 已来自加载后的设置。没有增加固定 `sleep`。

清理前 Toast 和开机启动检查均保留，并在证据中记录 `settings-loaded=true` 与 `checked=...`。

### 3.4 修复后证据

- 真实 `settings-cleanup` 阶段在 10× CPU 节流下：**4/4**，exit 0，检查项：
  - `清理前 Toast 为已开启 - settings-loaded=true`
  - `清理前开机启动为开启 - checked=true; settings-loaded=true`
  - `清理前手动覆盖存在 - manual`
  日志：[r8-02-after-focus.txt](r8-02-after-focus.txt)。
- 完整 E2E 的设置清理：**4/4**。证据：[m3-ui-settings-cleanup.json](m3-ui-settings-cleanup.json)。

---

## 4. R8-03 后续更新 fstatSync EIO 回归

新增 `R7-T04 后续更新 fstatSync EIO 拒绝且不截断不写入`，验证：

1. 后续更新流程注入 `fstatSync` EIO；
2. 抛出 `ClockRejectedError`；
3. 错误包含 `fstatSync` 与 `EIO`；
4. 未执行 `ftruncateSync`、`writeSync`；
5. 原时钟内容不变、链接数仍为 1；
6. 已打开的文件描述符真实关闭（对原 `fstatSync` 断言 `EBADF`）；
7. 测试结束恢复 `openSync`/`fstatSync`/`ftruncateSync`/`writeSync` 替身，并逐一断言恢复为原函数。

实际结果：`node --test scripts\verify\m3-clock.test.mjs` **16/16 PASS**，exit 0。日志：[r8-03-clock-tests-after.txt](r8-03-clock-tests-after.txt)。

为证明测试能捕获回归，临时把 `m3-clock.mjs` 的 `fstatSync` 从统一 `runClockIo` 改为直接调用（不提交），该用例失败：

```text
应抛出 ClockRejectedError，实际为 Error: simulated EIO
```

随后按备份恢复，模块 SHA-256 恢复为 `EECAB2453D68304792DBACB7B9B735DA40256C766CDF1B5BEF4872A822FE231F`。红色证据：[r8-03-mutation-red.txt](r8-03-mutation-red.txt)。

---

## 5. 完整回归命令与结果

| 命令 | 结果 | 退出码 | 证据 |
|---|---|---:|---|
| `node --test scripts\verify\m3-clock.test.mjs` | 16/16 PASS | 0 | [r8-03-clock-tests-after.txt](r8-03-clock-tests-after.txt) |
| 临时移除 fstat 统一拒绝后运行同测试的 fstat 用例 | 1 FAIL（预期红） | 1 | [r8-03-mutation-red.txt](r8-03-mutation-red.txt) |
| `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\verify\test-m3-isolation.ps1`（正常环境，最终重跑） | 97/97 PASS；内嵌 E2E 82/82；设置清理 4/4 | 0 | [r8-isolation-normal.txt](r8-isolation-normal.txt)、[m3-isolation-summary.json](m3-isolation-summary.json)、[m3-e2e-summary.json](m3-e2e-summary.json) |
| 同一隔离专项，父进程 GBK 捕获（修复前） | 93/97 PASS | 1 | [r8-01-before-936.txt](r8-01-before-936.txt) |
| 同一隔离专项，父进程 GBK 捕获（修复后） | 97/97 PASS | 0 | [r8-01-after-936.txt](r8-01-after-936.txt) |
| `verify-m3-ui.ps1` 未知预检异常（复用非空用例根） | exit 1，无 PASS 标记 | 1 | [r8-unknown-preflight.json](r8-unknown-preflight.json) |
| `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-m3-toast.ps1` | 32/32 PASS | 0 | [m3-toast-summary.json](m3-toast-summary.json)、[r8-toast-raw.txt](r8-toast-raw.txt) |
| PowerShell Parser（4 个 M3 脚本） | 0 错误；UTF-8 BOM 均为 True | 0 | [powershell-parser.txt](powershell-parser.txt) |
| `node --check`（3 个 M3 Node 脚本） | 0 失败 | 0 | [node-check.txt](node-check.txt) |
| `git diff --check` | 0 空白错误 | 0 | [git-diff-check.txt](git-diff-check.txt) |

补充说明：正常环境第一次重跑曾在既有 `short-resume` 阶段出现一次 15s 超时，导致隔离 96/97（仅级联 1 项失败）；环境清理后立即重跑得到 97/97。该次失败属于既有提醒时序波动，不是 R8 修改引入；仍作为残余风险记录。

---

## 6. 安全与隔离检查

- **产品代码未改：** 本轮 diff 只涉及 `scripts/verify/`、`scripts/verify/README.md`、报告与证据；未修改 Rust、Svelte、数据库 Schema 或 M3 业务逻辑。
- **R7 安全行为未削弱：** 时钟拒绝、退出码 2/1、硬链接/重解析点拒绝、只读 `EPERM` 拒绝、UI/Toast 编排立即终止均保留；新增标记不替代原有拒绝和退出码。
- **真实配置未污染：** 隔离专项和 Toast 专项结束时真实 Debug/正式版 Run、安装归属、Toast 快捷方式与运行前一致；最终检查 `WorkManager` Run 值不存在、`WorkManager.Debug.lnk` 不存在、`DebugInstallId` 为空。
- **无残留进程：** 测试结束无 `workmanager.exe` 后台实例。
- **无新依赖：** 继续使用 Node 内置 `node:test`、PowerShell 与现有脚本，无测试框架依赖。
- **无固定 sleep 掩盖 R8-02：** 新增的是 DOM 状态等待；既有测试中的固定等待未因本轮问题增加。
- **证据脱敏：** 仓库路径、测试根、用户目录、正式配置哨兵路径已替换为 `<repo>`、`<test-root>`、`%USERPROFILE%`、`<formal-sentinel>`；未提交数据库、EXE、截图或真实用户数据。

---

## 7. 尚未验证与残余风险

1. **R8-01 的失败环境是代码页/捕获编码模拟**，不是在所有 Windows 语言与终端组合上的穷举验证；修复采用 ASCII 标记，理论上不再依赖中文编码，但仍需独立复核。
2. **R8-02 的竞态用 20× CPU 节流稳定复现**，10× 节流下验证修复；这不是真实硬件慢盘或极端系统负载测试。10s 超时是脚本上限，未证明所有真实慢机都在 10s 内加载。
3. **一次既有 `short-resume` 超时**：正常环境第一次重跑 96/97，重跑 97/97。该路径本轮未修改，但说明既有时序测试仍有波动风险。
4. **E2E 使用既有 R5 Debug EXE**（SHA-256 `9B7CB7DA303B2FC3CAEB849845F8F75BC5E0D4435CA9842FE9B93C2EFCDCFADF`）；本轮未改产品代码，未重建 Release，未重跑 Release 的 M3 提醒/托盘/Toast。
5. **故障注入仍为软件级**：`fstatSync` EIO 由测试替身注入；未制造真实磁盘 EIO、掉电或硬件故障。
6. **未做独立审计、用户验收和合并**；PR #24 保持 OPEN，等待 ChatGPT 新一轮独立复核。

---

## 8. 本轮实际加载的 Skill

宿主 Skill 目录未提供 Ponytail 与 Matt Pocock Skills，按 `AGENTS.md` 读取上游 GitHub 原文并遵循（读取日期 2026-12-09）。

| Skill | 上游文件 | 上游 commit | 文件 blob |
|---|---|---|---|
| Ponytail（full） | `https://raw.githubusercontent.com/DietrichGebert/ponytail/main/skills/ponytail/SKILL.md` | `df9e89941d50419fd5bcf1de41e28097f1db49b2`（2026-10-16） | `d64edd32265ba21cbf5270158f04e97d96925f27` |
| Matt Pocock Implement | `https://raw.githubusercontent.com/mattpocock/skills/main/skills/engineering/implement/SKILL.md` | `f56ededbf47d58775d2f18985744a6b0b7b06cb9`（2026-12-04） | `0bdad7612a70fdf6f6dbd7be50eac9f6969a2318` |
| Matt Pocock Diagnosing Bugs | `https://raw.githubusercontent.com/mattpocock/skills/main/skills/engineering/diagnosing-bugs/SKILL.md` | `f3fc5632f401156837ee3872f14fe33ccf1024ea`（2026-10-07） | `d039541ddd1c46e6ddbd662fe99d49b686fc5e12` |
| Matt Pocock TDD | `https://raw.githubusercontent.com/mattpocock/skills/main/skills/engineering/tdd/SKILL.md` | `3f599139104dfceabc7754eeb91319802f85e042`（2026-10-07） | `01eadaa34e7c9a63a67d6dc3cce1cc81b0e49985` |
| Matt Pocock Code Review | `https://raw.githubusercontent.com/mattpocock/skills/main/skills/engineering/code-review/SKILL.md` | `793bb190af8077b579b3d0e1b6dcfc5f41c21f6f`（2026-12-03） | `6a5906e2d1592602aee7f72e4d36f9f52e5ad6d0` |

读取内容 SHA-256（用于确认本轮实际加载的文本）：

- Ponytail：`9BADD22A32E19CB884E46DFA8D3AAE82BB81DFA5484105B8B4F0262DF823A509`
- Implement：`2012221C05EAB3E98073EF075D67E1E9B34C2319082C79F9048FAC519925727C`
- Diagnosing Bugs：`849198DF88CDB65FD0D97236604C1FCA7FF2F22D2F705F9724A800D0266B118D`
- TDD：`5505D25BBAA8FC14A79E4D20163936958992A2995B7F1DD1D6197EDC9ED722E0`
- Code Review：`034F9AD06A221478F76139F907727782A4F30514142838136761C7B5446BB06D`

上游 commit URL：

- <https://github.com/DietrichGebert/ponytail/commit/df9e89941d50419fd5bcf1de41e28097f1db49b2>
- <https://github.com/mattpocock/skills/commit/f56ededbf47d58775d2f18985744a6b0b7b06cb9>
- <https://github.com/mattpocock/skills/commit/f3fc5632f401156837ee3872f14fe33ccf1024ea>
- <https://github.com/mattpocock/skills/commit/3f599139104dfceabc7754eeb91319802f85e042>
- <https://github.com/mattpocock/skills/commit/793bb190af8077b579b3d0e1b6dcfc5f41c21f6f>

以上 Skill 只作为开发指导，未安装为运行时依赖，未新增产品依赖。
