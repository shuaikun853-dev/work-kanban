# M0-03：P2-01 GitHub Support 服务端清理追踪

> **2026-11-30 后续决定（DEC-035）：** 用户明确接受残留风险，合并门禁已豁免。不再提交 GitHub Support 工单，不再追踪服务端清理。第 1～4 节是同日核验当时的记录，暴露事实保留，不改写成清理完成。服务端历史没有清理。第 4 节“下一步”中要求所有者提交工单的指令已被本节取代。

**核验日期：** 2026-11-30  
**当时状态：** 工单尚未提交，旧 SHA 与 9/9 日志仍可访问。
**当前状态：** 用户接受残留风险，合并门禁已豁免。该豁免不是清理完成。

## 1. 当前服务端可访问性

- 仓库：shuaikun853-dev/work-kanban
- 旧提交：2342828852abee43ab56610e7d1fa91a02310bfe
- 旧提交仍可通过 GitHub Commit API 读取。
- 原始命令日志逐一读取结果：9/9 仍可访问。
- PR #8：OPEN，未合并。
- 当前没有 GitHub Support 工单号或 Support 回复。
- 关联 Gmail 检索未发现 GitHub Support 工单往来。

本次没有下载或展示原始日志正文，只核验旧 SHA 和文件可访问性。

## 2. 工单提交状态

T1-03 分支 docs/testing/reports/T1-03-assets/SANITIZATION.md 记录了 Support 申请材料已整理，但明确记录工单尚未提交，需要仓库所有者提交。

因此，当前阻塞并不是“Support 已受理、等待处理”，而是“申请尚未提交”。

## 3. GitHub 官方要求

GitHub 官方文档：[Removing sensitive data from a repository](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/removing-sensitive-data-from-a-repository)。

官方文档要求提交给 Support 的信息至少包括：

1. 仓库 owner 和 repository name。
2. 受影响的 Pull Request 数量。
3. git-filter-repo 输出中的 First Changed Commit(s)。
4. 如果输出提示有 orphaned LFS objects，需说明并附上对应文件。

当前仓库的 SANITIZATION 记录没有提供可直接核验的 First Changed Commit(s) 原始输出，也没有记录 LFS orphan 检查结果。核验当时的记录是：若提交工单，应从原始 git-filter-repo 输出或对应本地清理记录中补齐，不能用旧 SHA 或重写后 HEAD 猜测替代。2026-11-30 决定不再提交工单，本句不再作为当前动作。

官方 Support 可能选择仅 dereference PR 内部引用，以尽量保留 PR 正文和评论；也可能删除受影响 PR。申请时应明确优先请求保留 PR 正文和评论，但接受由 GitHub Support 决定可行处理方式。

**政策限制：** GitHub 官方说明不会移除非敏感数据，且只会在其判断风险无法通过轮换受影响凭证缓解时协助移除敏感数据。机器标识、Windows 账户名和本地路径是否符合其处理标准不能预先保证。工单应如实解释个人信息/隐私风险及其无法通过凭证轮换解决的原因，不应夸大为密码或访问令牌泄露。

## 4. 下一步（2026-11-30 核验当时的记录，已被文首决定取代）

核验当时的下一步曾是：由仓库所有者登录 GitHub Support 提交申请，并在清理完成后复核旧 SHA 与 9 个日志不可访问。

该指令不再执行。用户已接受残留风险。旧提交 SHA `2342828852abee43ab56610e7d1fa91a02310bfe` 和 9 个原始命令日志的可访问性记录保留。PR #8 仍不得由 AI 合并，仍须本分支已记录的独立审计、用户验收和用户明确授权。不得通过 Cherry-pick、替代 PR、强制推送或堆叠分支绕过这些要求。不得重写 Git 历史、强制推送或删除本地备份。
