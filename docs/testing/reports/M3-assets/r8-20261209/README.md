# R8 证据目录（2026-12-09）

对应报告：[R8-REPORT.md](R8-REPORT.md)；主报告：[M3-REPORT.md 第 16 节](../../M3-REPORT.md#16-r8-独立复核问题定向补正2026-12-09)。

**修复前基线：** `e11107dfad55b6043878308d610154ab0e36674f`\
**R8 代码/测试提交：** `75dd9e37f1057074d8b0ead6e222316ed7ac5110`

## 文件

| 文件 | 内容 |
|---|---|
| `R8-REPORT.md` | R8 完整报告：三项问题、根因、修复、命令、风险与 Skill 记录 |
| `r8-01-before-936.txt` | 修复前 GBK 捕获完整隔离，93/97，4 项中文断言失败 |
| `r8-01-after-936.txt` | 修复后同一 GBK 捕获完整隔离，97/97 |
| `r8-01-markers.json` | 三个 fail-closed 场景的 ASCII 标记实捕 |
| `r8-unknown-preflight.json` | 未知预检异常只输出中文 fail-closed 原因，不误发 PASS 标记 |
| `r8-isolation-normal.txt` | 正常环境最终完整隔离日志，97/97 |
| `m3-isolation-summary.json` | 正常环境隔离汇总，97/97 |
| `m3-e2e-summary.json` | 内嵌 Debug E2E 汇总，82/82 |
| `m3-ui-settings-cleanup.json` | UI 设置清理阶段，4/4，含 `settings-loaded=true` |
| `r8-02-before-race.json` | 20× CPU 节流下复现“先默认值、后加载”的 DOM 状态 |
| `r8-02-after-focus.txt` | 修复后真实 settings-cleanup 在 10× 节流下 4/4 |
| `r8-03-clock-tests-after.txt` | 时钟测试 16/16 |
| `r8-03-mutation-red.txt` | 临时移除 fstat 统一拒绝后新用例变红 |
| `m3-toast-summary.json` | Toast 专项 32/32 |
| `r8-toast-raw.txt` | Toast 原始输出（含 ASCII 阶段标记；中文可能受捕获编码影响） |
| `powershell-parser.txt` | 4 个 M3 PowerShell 脚本 Parser 0 错误、UTF-8 BOM True |
| `node-check.txt` | 3 个 M3 Node 脚本语法检查 0 失败 |
| `git-diff-check.txt` | `git diff --check` 退出码 0 |

## 脱敏

仓库、测试根、用户目录和正式配置哨兵路径分别替换为 `<repo>`、`<test-root>`、`%USERPROFILE%`、`<formal-sentinel>`。未包含真实数据库、EXE、截图或用户工作数据。

## 边界

- 故障注入为软件级（测试替身/CPU 节流/代码页捕获），不是真实硬件 EIO 或真实慢机测试。
- E2E 使用既有 R5 Debug EXE，未重建 Release。
- 本目录是开发自测证据，不是独立审计或用户验收结论。
