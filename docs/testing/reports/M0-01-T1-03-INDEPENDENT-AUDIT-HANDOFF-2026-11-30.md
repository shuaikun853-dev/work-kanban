# M0-01：T1-03 当前 HEAD 独立审计交接包

**日期：** 2026-11-30  
**状态：** 协调对话已完成源码/证据预审；正式独立审计仍待专门独立审计对话出具结论。  
**本文件不是独立审计通过报告。**

## 1. 审计对象

- Repository：shuaikun853-dev/work-kanban
- PR：[ #8 ](https://github.com/shuaikun853-dev/work-kanban/pull/8)
- Branch：task/T1-03-quick-create-pending
- 当前审计目标 HEAD：7e317585ec273898907f31a158561bc8358f8500
- 第六轮实际修复提交：e3bb86b30772159219a8eb16b90e55f3c69f4d59
- 第六轮修复前分支 HEAD：6ddae47dd0721d58d5cb11f55e527fc162cedbe9
- Red 探针使用的历史基线：e8205cae22e98afce6480f5a5a0695543a61dee3

M0-01 原任务名称“第四轮独立审计”已经落后于实际开发轮次。正式审计必须以当前 HEAD 7e317585 为对象，覆盖第四轮 F1/F2 修复及后续第五、第六轮补正，不能只审计旧的 e8205ca。

## 2. 历史状态与用户决定

- 第四轮审计发现的 F1/F2 问题经过后续定向修复。
- 第五轮审计基线为 6ddae47，仍发现清理顺序、证据写入身份约束、摘要写入及部分删除状态方面的问题。
- 第六轮修复提交 e3bb86b 只修改验证/路径安全脚本，没有修改产品 Rust、TypeScript、Svelte 或 SQL 代码。
- 最终 HEAD 7e317585 包含第六轮代码修复及证据/文档同步。
- 用户于 2026-11-27 明确豁免“独立审计必须通过才能进入用户验收”的前置要求，并确认 T1-03 用户验收通过。
- 该豁免不等于独立审计通过，也不取消本次 M0-01 的正式独立审计要求。

## 3. 协调对话已完成的源码预审

### F2：清理路径与重解析点

当前实现的主要顺序为：

1. 核验沙箱身份及父目录链。
2. 要求跟踪链接是沙箱直接子项。
3. 删除前扫描整个沙箱中的重解析点。
4. 核验跟踪链接的卷序列号、File ID 和 Reparse Tag。
5. 删除跟踪链接后再次扫描。
6. 重新核验沙箱身份。
7. 最后才递归删除普通目录树。

重点源码：scripts/verify/T1-03UatPath.ps1 中的 Get-T103ValidatedTrackedLinkRecords、Find-T103ReparsePointsInTree、Remove-T103VerifiedDirectoryTree、Invoke-T103FailClosedSandboxCleanup。

### F1：证据写入根目录身份

Write-T103EvidenceFile 现在要求提供启动时记录的 EvidenceRoot 身份，并通过 Assert-T103EvidenceWritePath 检查路径边界。缺少根目录身份时应拒绝写入。

### P3：UI 最终摘要写入

verify-t1-03-ui.ps1 使用受保护的 Write-T103VerifiedOutputFile 写入最终摘要，并核验输出目录身份。

### P4：递归删除部分失败

当前结果区分递归删除是否开始、是否完成及是否发生部分删除，避免把部分删除误报为“未执行删除”或“完整成功”。

## 4. 已提交测试证据（本预审只读取证，不重新运行 Windows 测试）

- 路径安全专项：128 项，0 失败，1 项 Symbolic Link SKIP。
- Rust Workspace：124/124。
- Svelte 检查：0 错误、0 警告。
- Bridge 测试：17/17。
- Design Token：49/49。
- Release UI/IPC：84 项；最小窗口：12 项；持久化：17 项；数据库探针：25 项。
- 最终 Release E2E 连续两次通过。
- Red 证据记录的运行时当前 HEAD 为 6ddae47，使用 e8205ca 的历史代码重现旧 F1/F2/P4 行为；Green 证据记录当前修复后的 128 项路径检查。
- cargo fmt、cargo check、cargo test、npm 检查/构建、Bridge、Design Token 和 diff 检查均有退出码为 0 的历史日志。

证据文件位于 T1-03 分支：

- docs/testing/reports/T1-03-assets/evidence/round6-remediation/round6-verification-summary.json
- docs/testing/reports/T1-03-assets/evidence/round6-remediation/red/round6-red-evidence.json
- docs/testing/reports/T1-03-assets/evidence/round6-remediation/green/
- scripts/verify/test-t1-03-uat-path.ps1
- scripts/verify/probe-round6-red.ps1

## 5. 必须保留的审计限制

- Symbolic Link 场景因当前 Windows 权限不足 SKIP，不能记为通过。
- 没有实际 Windows ACL Access Denied 测试；现有删除失败测试是受控 FaultHook 注入。
- DEC-029 / Issue #2 的 TOCTOU 并发替换风险仍然保留，不能声称已经解决。
- P2-01：旧 SHA 和 9 个原始日志在本交接编写时仍可访问，服务端历史没有清理。2026-11-30 用户接受残留风险后，服务端清理不再是合并门禁（DEC-035）。不得与代码审计结论混为一谈，也不得写成已经清理。
- PR #8 当前仍 OPEN，未授权任何合并、Cherry-pick、替代 PR 或绕过操作。

## 6. 独立审计对话必须完成的工作

1. 从 GitHub 重新读取当前 PR #8、当前分支 HEAD、第四/第五/第六轮报告、AGENTS.md、PRD、技术设计、DECISIONS、开发计划和状态文档。
2. 独立检查当前 HEAD 的真实源码及第六轮 diff，不以开发代理报告或本交接包代替审计。
3. 核对 F1、F2、P3、P4 修复是否真实成立，测试是否覆盖相应失败场景。
4. 核对 Red/Green 证据的基线、时间、当前 HEAD、日志与摘要是否一致。
5. 对 Symbolic Link、ACL、TOCTOU、P2-01 分别给出准确状态，不得扩大“通过”范围。
6. 输出明确的 PASS / PARTIAL PASS / FAIL 结论；每项发现给出严重级别、文件路径、行号、复现条件和证据。
7. 不修改代码、不合并 PR。P2-01 服务端清理不再是合并条件（DEC-035）；不得把该豁免写成清理完成，也不得跳过本交接要求的独立审计。

**M0-01 只有在专门独立审计对话出具正式报告后才能标记完成。**
