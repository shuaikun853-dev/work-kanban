# WorkManager

**把每天的计划、推进和复盘，清清楚楚地留在自己的 Windows 电脑里。**

WorkManager 是一款面向个人使用的 Windows 本地工作管理软件。它不只是一个待办清单：从收集待安排的工作，到安排今天、选择当前工作、记录进展，再到复盘、日报和月报，它帮你如实记录「今天做了什么、推进到哪里、下一步做什么」。

软件为 **Windows 10 绿色便携版**，不需要安装、没有账号、不依赖网络。所有工作数据都保存在程序旁的 `data` 目录中，整目录复制或移动即可带走。

**当前正式版本：`0.1.0`**

[下载绿色便携包](https://github.com/shuaikun853-dev/work-kanban/releases/download/v0.1.0/WorkManager-portable-0.1.0.zip) · [单独下载 WorkManager.exe](https://github.com/shuaikun853-dev/work-kanban/releases/download/v0.1.0/WorkManager.exe) · [GitHub Releases](https://github.com/shuaikun853-dev/work-kanban/releases/tag/v0.1.0)

## 核心特点

- **真实记录，不美化完成率。** 只有你明确确认，工作事项才会被标为已完成；系统不会根据子任务、复盘结果或时间推移擅自替你完成或放弃工作。
- **工作和每日执行分开。** 工作事项的长期状态（待安排、未开始、进行中、已完成、已放弃）与某天是否执行、复盘时填写的「已完成 / 有推进未完成 / 没做」是两套事实，分别保存。
- **专注当天的重要工作。** 工作总览把「当前工作、今天要做、今天已完成」放在最前面，历史进度只追加、不覆盖。
- **本地优先，绿色便携。** 普通 SQLite 数据库、WebView2 数据、缓存、日志、备份和临时文件全部位于便携目录，不上传云端。
- **围绕真实工作流设计。** 不造完成率仪表盘，不做聊天、团队协作和复杂的项目管理套件。

## 主要功能

### 项目与工作事项

- 创建项目和工作事项，记录重要程度、紧急程度、截止日期、描述和工作链接。
- 一个事项可以同时安排到多个日期；同日计划和全局排序互不影响。
- 多项目批量创建时为每个项目生成一份独立副本，修改一份不会影响其他副本。
- 支持轻量子任务、按状态筛选和查看完整状态变化历史；已完成或已放弃的事项可恢复为待安排。

### 每日计划、优先级和当前工作

- 在工作总览中查看今日计划、当前工作、已完成和待跟进。
- 支持重要度 + 紧急度评分、手动置顶多个工作、拖动调整置顶顺序。
- 同一时刻只有一项当前工作；可以在不同工作之间切换、暂时跳过并进入待跟进，跳过后原事项状态和进度仍保留。
- 工作进度按「做了什么、当前进度、问题、解决方案、下一步」追加记录。

### 每日复盘与提醒

- 内置中国大陆法定节假日、调休工作日和手动工作日覆盖，按上一个工作日复盘（周一复盘周五）。
- 设置计划上班时间后，从该时间起每 5 分钟提醒一次，18:30 停止；未完成复盘在下一个工作日继续，并优先恢复最早的未完成复盘。
- 可随时点击「我已到工位」，计划时间与实际到岗时间分别保存。
- 关闭窗口时隐藏到系统托盘，后台继续运行和提醒；只有主动选择退出才会完全停止。
- 可选开机启动；Windows Toast 默认关闭，仅在主动开启后使用。

### 历史、报表与数据安全

- 历史记录可按工作事项、项目、日期、状态查询。
- 自动生成日报、自然周周报和自然月月报，分别统计唯一工作事项数、计划次数、实际执行次数和最终完成数量。
- 附件只关联原始文件路径，不复制、不修改、不自动删除原文件；清理只移除数据库记录。
- 手动备份（保留最近 5 份）；恢复前展示影响并保留当前数据库的恢复前副本，恢复成功后立即执行过期数据清理。
- 升级时使用版本化数据库迁移；数据库损坏、迁移失败或目录不可写时停止启动，不会用空库覆盖原数据。

## 下载与使用

### 推荐：绿色便携包

下载 [WorkManager-portable-0.1.0.zip](https://github.com/shuaikun853-dev/work-kanban/releases/download/v0.1.0/WorkManager-portable-0.1.0.zip)，完整解压到 D 盘独立目录，例如 `D:\WorkManager`，然后双击 `WorkManager.exe`。

压缩包只包含三个文件：

```text
WorkManager-portable-0.1.0/
├── WorkManager.exe
├── 使用说明.txt
└── 第三方许可证说明.txt
```

### 也可以单独下载 EXE

[WorkManager.exe](https://github.com/shuaikun853-dev/work-kanban/releases/download/v0.1.0/WorkManager.exe) 与便携包内的 EXE 完全相同。将它放到 D 盘独立文件夹后运行，首次启动会在同级创建 `data` 目录。已有数据时，也可以只替换新版 EXE 并保留 `data` 目录。

### 运行要求

- Windows 10 64 位。
- Microsoft Edge WebView2 Runtime（常青版，Windows 10 通常已经安装）。
- 程序只允许放在 **D 盘本地目录**，不支持 C 盘、网络盘或 U 盘运行。

### 首次启动与数据位置

无需安装。首次双击 `WorkManager.exe` 后，程序会在 EXE 同级自动创建：

```text
<WorkManager.exe 所在目录>/
├── WorkManager.exe
└── data/
    ├── database/work.db            # 普通 SQLite 数据库（未加密）
    ├── backups/                    # 手动备份
    ├── cache/webview2/             # WebView2 用户数据
    ├── config/  logs/  temp/       # 运行配置、日志、临时文件
```

应用管理的数据库、缓存、日志、临时文件和 WebView2 数据都留在 EXE 同级的 D 盘 `data` 中。整个文件夹复制或移动到另一个 D 盘位置后从新位置启动，数据会自动跟随；移动前请先从托盘菜单「退出」完全关闭程序。

### 备份与升级

- 在设置中手动创建备份，保留最近 5 份，不自动备份。
- 升级前先退出程序并手动备份；保留原 `data` 目录，只替换 `WorkManager.exe`，新版本首次启动会自动升级数据库结构。
- 恢复备份前会显示备份时间、大小和影响范围；恢复会回到备份时的数据状态，请先备份当前库。
- 详细操作见 [使用说明](docs/release/使用说明.txt) 和 [0.1.0 发布说明](docs/release/RELEASE-NOTES-0.1.0.md)。

### 校验下载文件

| 下载文件 | 大小 | SHA-256 |
|---|---|---|
| `WorkManager-portable-0.1.0.zip` | 4,928,527 字节 | `E93B42D85AE82F835F7A8443260F26032570C57F8E1C6354586EB7C74B2E9E46` |
| `WorkManager.exe` | 13,914,112 字节 | `4C15F2F1E3857E6C4AF9A32D7A4019874A3D3C4830D37CB20A9C8698EFB2CFD7` |

对应的校验文件：[ZIP SHA-256](https://github.com/shuaikun853-dev/work-kanban/releases/download/v0.1.0/WorkManager-portable-0.1.0.sha256)、[EXE SHA-256](https://github.com/shuaikun853-dev/work-kanban/releases/download/v0.1.0/WorkManager-0.1.0.exe.sha256)。在 PowerShell 中可用 `Get-FileHash .\WorkManager-portable-0.1.0.zip -Algorithm SHA256` 核对。

## 已知限制

- 第一版面向个人单机使用：没有账号、云同步、多用户协作、自动更新或安装器。
- 数据库是**普通 SQLite，未加密**；拥有文件访问权限的人可以直接读取其中内容。
- 仅支持 Windows 10 64 位和 D 盘本地目录。
- 只有手动备份，没有自动备份或云端备份。
- 附件仅保存原始绝对路径；程序目录移动后，外部附件文件不会自动跟随。
- 第一版不提供应用密码、锁屏、数据库加密、重复/周期任务或截止日期自动提醒。
- Windows Toast 仅显示通用提醒文案，不包含工作标题、客户或项目内容。
- 详细的功能边界和已知风险见 [M6 测试报告](docs/testing/reports/M6-REPORT.md) 和 [使用说明](docs/release/使用说明.txt)。

## 技术栈

**Tauri 2 + Rust + Svelte 5 + TypeScript + Vite + SQLite**

- `src/`：Svelte 5 前端，通过类型安全 Bridge 调用受限 Tauri 命令，不直接访问 SQLite。
- `src-tauri/`：Rust 适配层，负责窗口、托盘、提醒、WebView2 数据目录和受限 IPC。
- `crates/workmanager-core/`：独立的业务 Core，包含路径信任边界、数据库、计划、复盘、报表、附件、备份恢复和清理逻辑。
- `crates/workmanager-core/migrations/`：版本化 SQLite migration，当前 schema 版本 15。

## 文档与开发

- [产品需求规格说明书（PRD）](docs/requirements/PRD.md)
- [技术架构设计](docs/architecture/TECHNICAL_DESIGN.md)
- [已确认决策记录](docs/decisions/DECISIONS.md)
- [开发计划书](docs/development/DEVELOPMENT_PLAN.md)
- [当前开发状态](docs/STATUS.md)
- [开发理念与工程规范](AGENTS.md)
- [Release 验证脚本说明](scripts/verify/README.md)
- [2026-12-17 最终验证证据](docs/testing/reports/M6-assets/final-20261217/README.md)

### 本地构建

前置条件：Node.js 22 + npm、Rust stable（MSVC 工具链）、Visual Studio Build Tools 2022、Windows SDK、WebView2 Runtime；工程须位于 D 盘。

```powershell
npm install

npm run check
npm run build

cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo test --workspace

# Release 构建（输出 target\release\workmanager.exe）
npm run tauri -- build --no-bundle

# 绿色便携包（输出 target\release\WorkManager-portable-0.1.0.zip）
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\release\build-portable.ps1
```

测试使用 D 盘隔离目录与虚构数据，绝不使用真实工作数据库或真实附件。
