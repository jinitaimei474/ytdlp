# Windows 自用视频下载器实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 交付一个界面精致、复制单个视频 URL 后能自动下载的 Windows 自用软件，并保留移动端引擎替换边界。

**Architecture:** React 显示任务与操作，Rust 负责剪贴板、队列、SQLite 和进程管理；通过独立适配器调用 yt-dlp、FFmpeg、FFprobe、Deno。UI 与引擎通过固定数据协议解耦，首版不启动 HTTP 服务。

**Tech Stack:** Tauri 2、React、TypeScript、Vite、CSS/Tailwind、Motion for React、Rust、SQLite、yt-dlp、FFmpeg、FFprobe、Deno；版本在任务 1 中选定并锁定。

**Spec:** [产品与技术方案](../specs/2026-10-21-windows-video-downloader-design.md)。本计划已获用户确认，进入 Windows v0.1 实施；2026-10-21 用户修订要求优先。

## Global Constraints

- 首版按 Windows 11 x64 验收；Windows 10 x64 作为兼容目标，单独测试后再声明支持。
- 现有 `download.py`、`download_bilibili.py` 和 `main.py` 保留原样，新应用放在 `apps/desktop/`。
- 同时执行 2 个下载任务，识别并发 1，下载和后处理共用任务名额；探测超时 30 秒。
- 首版自动模式只处理整段文本为单个 URL 的情况；分享文案、多链接批量导入放到后续版本。
- 首版不显示一个实际无法可靠工作的“暂停”按钮。
- 重启后将未结束任务标为“已中断”，由用户重试；不默默重启全部历史任务。
- 默认不转码，不把容器后缀当作编码转换。
- 不覆盖原有下载文件，不依赖用户 Conda/Python/PATH，不自动获取浏览器登录信息。

## Review Focus

- 签名 URL 和短链接：查询参数不能被错误清理；重试重新提取过期资源地址。由任务 2、4 验证。
- 父子进程与事件竞争：取消后不遗留 FFmpeg，旧尝试事件不能把已取消任务改为完成。由任务 2、3 验证。
- 播放列表和直播：普通自动入口不能意外启动整批下载或无限录制。由任务 2、4 验证。
- 文件与存储异常：非 ASCII、Windows 保留名、重名、只读目录和空间不足都应保留已有文件。由任务 2、3、7 验证。
- 打包与升级漂移：干净系统可启动，更新校验失败可回退，正在运行的任务不被替换引擎。由任务 6、7 验证。

## 阶段与工作量

按一名熟悉 React/Rust 的开发者估算，Windows 首版约 **12–20 个工作日**，包括真实下载验证和界面打磨；这是排期预算，不是完成承诺。若需要边学 Rust 边做，或遇到站点提取器故障，应扩大预算。

| 阶段 | 预算 | 阶段交付 |
| --- | --- | --- |
| 1 工程与接口 | 1–2 天 | 可启动桌面壳、版本锁定、接口约定 |
| 2 引擎闭环 | 2–3 天 | 单链接解析、下载、合并、验证 |
| 3 队列与恢复 | 2–3 天 | 并发调度、SQLite、取消、冷启动恢复 |
| 4 自动入口 | 1–2 天 | 复制即下载、去重、托盘与通知 |
| 5 界面与动效 | 3–4 天 | 完整状态页面、自然过渡、键盘操作 |
| 6 更新与诊断 | 1–2 天 | 引擎检查、独立更新、可回退 |
| 7 打包与实机验收 | 2–4 天 | 安装包、验收记录、使用说明 |

任务 1 后，任务 2 与任务 5 的静态界面可以并行；任务 3 依赖任务 2；任务 4 依赖任务 3；最终连通验证统一收口。先完成 Windows，不把 Android/HarmonyOS 实现塞入首版。

## 目录与接口约定

以下均为计划创建的文件；当前没有搭建这些工程目录。

```text
apps/desktop/
  package.json                    开发与检查命令
  src/
    app/App.tsx                   路由与应用外壳
    contracts.ts                  IPC 数据类型与事件
    services/backend.ts           唯一的 Tauri 调用入口
    features/downloads/           输入框、任务列表、详情与状态
    features/settings/            目录、预设、自动模式与引擎设置
    styles/tokens.css             颜色、间距、字体、动效变量
  src-tauri/
    src/contracts.rs              与前端对应的数据契约
    src/commands.rs               受限 IPC 命令
    src/engine/                   探测、参数生成、事件解析、进程树
    src/tasks/                    调度、状态机、输出验证
    src/storage/                  SQLite 与迁移
    src/platform/windows/         剪贴板、托盘、通知、目录
    src/updates/                  清单、校验、切换与回退
    resources/                    引擎版本清单和已验证二进制
    tests/                        后端行为测试与本地集成测试
  tests/ui/                       交互测试
  tests/fixtures/                 脱敏元数据、进度和错误记录
docs/qa/                          实机验收、样例矩阵和版本记录
```

本计划的 npm 和 cargo 命令均在 `apps/desktop/` 执行。

IPC 数据字段统一为 camelCase。`JobId` 为 UUID 字符串；`Preset` 为 `sourceBest | cap2160 | cap1440 | cap1080 | cap720`；`InputOrigin` 为 `clipboard | manual`。`JobStatus` 使用设计文档中的 11 个状态名称。

`Job` 至少含 `id, sourceUrl, mediaKey?, preset, title?, status, attempt, outputPath?, createdAt, updatedAt, error?`。`JobError` 含 `code, message, retryable`，错误码固定为 `invalid_input, unsupported, requires_auth, network, timeout, disk_full, permission, dependency, extraction, postprocess, verification, unknown`。

`MediaInfo` 含 `extractor, mediaId, title, thumbnailUrl?, duration?, kind, formats`，`kind` 为 `single | collection | live`。`JobEvent` 含 `jobId, attempt, seq, type, payload`，`type` 为 `metadata | state | progress | output | error`。`progress` 的未知总量、速度和 ETA 使用 null，不用假数字占位。

前端后端调用集中在 `services/backend.ts`：

```ts
interface Backend {
  submitUrl(input: { url: string; preset: Preset; origin: InputOrigin }): Promise<Job>;
  cancelJob(jobId: JobId): Promise<void>;
  retryJob(jobId: JobId): Promise<Job>;
  redownloadJob(jobId: JobId): Promise<Job>;
  openJobFile(jobId: JobId): Promise<void>;
  revealJobFile(jobId: JobId): Promise<void>;
  removeHistory(jobId: JobId): Promise<void>;
  deleteJobFile(jobId: JobId): Promise<void>;
  chooseDownloadDir(): Promise<string | null>;
  listJobs(): Promise<Job[]>;
  getSettings(): Promise<Settings>;
  updateSettings(patch: Partial<Settings>): Promise<Settings>;
  subscribeJobs(handler: (event: JobEvent) => void): Promise<() => void>;
}
```

`Settings` 含 `downloadDir, preset, autoCaptureEnabled, launchAtLogin, theme, reducedMotion`；默认自动监听关闭，用户首次设置后开启；开机启动默认关闭，主题跟随系统。并发数、探测超时与 2 秒撤销窗口首版作为内部常量。

文件操作只接受 JobId，由后端查询并验证输出路径。`removeHistory` 仅删除非活动任务记录；`deleteJobFile` 经界面单独确认后删除该任务的实际输出，并保留“文件已移除”的记录。`redownloadJob` 显式绕过已完成记录的去重，新建任务且不覆盖旧文件；同媒体同预设已有活动任务时仍返回现有任务。`retryJob` 用于失败、取消或中断任务，增加 attempt。

## 任务 1 建立工程与契约

**文件：** 创建 `apps/desktop/package.json`、`src/contracts.ts`、`src/services/backend.ts`、`src/app/App.tsx`、`src-tauri/src/contracts.rs`、`src-tauri/src/commands.rs`、`src-tauri/resources/engine-manifest.json`。

**输入：** 设计文档与以上协议。**输出：** 可启动工程、模拟 Backend、已锁定依赖和统一检查命令。

- [ ] 检查 Windows x64 构建工具链和 WebView2；只在新应用内安装依赖。将精确版本写入锁文件，记录已验证的 yt-dlp/FFmpeg/Deno 组合。
- [ ] 建立 Tauri 2 + React 工程，定义 DTO 和事件，限制前端能力；设置 `typecheck`、`test:unit`、`test:ui`、`tauri:dev`、`tauri:build` 命令。
- [ ] 用模拟数据打开空列表、下载中和失败三种状态，验证窗口尺寸与中文显示；此时不接入剪贴板或网络下载。
- [ ] 运行 `npm run typecheck`、`npm run tauri:dev`；通过标准是类型检查成功且桌面窗口实际出现。

## 任务 2 实现 Windows 下载引擎

**文件：** 创建 `src-tauri/src/engine/{mod,probe,args,events,process}.rs`、`src-tauri/src/tasks/verify.rs`、`src-tauri/tests/engine_contract.rs`、`tests/fixtures/engine/`。

**输入：** 网页 URL、预设、任务目录、版本化二进制路径。**输出：** `WindowsEngine::probe(job_id, url) -> Result<MediaInfo>`、`start(job_id, attempt, plan, event_tx) -> Result<RunHandle>`、`cancel(handle) -> Result<()>`。Rust 中 `probe`、`start`、`cancel` 均为 async，统一返回带类型错误的 Result；`RunHandle` 持有进程树控制权。

`DownloadPlan` 含 `sourceUrl, preset, stagingDir, finalDir, expectedVideo, expectedAudio, engineVersion`；`event_tx` 为 `JobEvent` 的发送通道。适配器只能读取受信任版本清单决定可执行文件路径。

- [ ] 先写 `engine_contract` 的行为测试：签名 URL 保持原样；带引号和 shell 符号的标题不改变命令；未知进度字段不导致崩溃；格式选择不丢失预期音轨；集合/直播返回正确 kind；退出码 0 但无输出文件不能完成。运行测试，确认在实现前失败。
- [ ] 使用参数数组调用程序，并屏蔽外部配置与未知插件；实现 30 秒探测超时、结构化记录解析、FFmpeg/FFprobe/Deno 预检和格式策略。
- [ ] 用 Windows Job Object 管理进程树；取消时停止所有后代，保留任务目录。根据最终路径及 FFprobe 内容生成验证结果。
- [ ] 运行 `cargo test --manifest-path src-tauri/Cargo.toml --test engine_contract`；预期全部通过。使用本地可控短媒体完成一次真实 FFmpeg 合并，并核对预期流。
- [ ] 用一个用户有权访问的真实公开视频打通完整流程；记录视频是否真正播放成功、版本和日期。此步骤单独记录，不用模拟测试代替。

## 任务 3 建立队列与持久化

**文件：** 创建 `src-tauri/src/tasks/{scheduler,state,service}.rs`、`src-tauri/src/storage/{mod,migrations}.rs`、`src-tauri/tests/task_lifecycle.rs`。

**输入：** 任务 2 的引擎。**输出：** `TaskService::submit_url(url, preset, origin) -> Result<Job>`、`cancel_job(id) -> Result<()>`、`retry_job(id) -> Result<Job>`、`list_jobs() -> Result<Vec<Job>>`，全部 async；绑定前述 IPC。

- [ ] 先写状态机测试：第三个任务等待；过期 attempt 或 seq 不更新状态；重复提交只生成一条活动任务；短链与完整链接解析为同一媒体且同预设时仅保留一个活动下载，不同预设可分别下载；取消后迟到的成功事件无效；数据库重开后活动任务变 interrupted；重名不覆盖旧文件；无权限与空间不足不能标记完成。
- [ ] 实现 SQLite 迁移、事务、并发 2 的任务队列、独立 attempt、关键状态落盘和输出路径管理。数据库是状态来源，React 只保存显示快照。
- [ ] 实现原始 URL 与媒体身份两阶段去重，在事务内解决多个探测同时结束的竞争；实现重新下载、删除历史与删除文件的独立动作。首版“取消”和“重试”按设计说明，不伪装成无损暂停。
- [ ] 运行 `cargo test --manifest-path src-tauri/Cargo.toml --test task_lifecycle`；全部通过后，实际终止应用、冷启动并检查任务恢复。

## 任务 4 接入剪贴板和系统体验

**文件：** 创建 `src-tauri/src/platform/windows/{clipboard,tray,notification}.rs`、`src-tauri/src/tasks/input.rs`、`src-tauri/tests/capture_flow.rs`。

**输入：** `TaskService` 与 `Settings`。**输出：** `classify_clipboard(text: &str) -> Option<String>`、`start_capture(task_service, settings) -> CaptureHandle`；CaptureHandle 可停止监听并释放资源。自动和手动入口调用同一 TaskService。

- [ ] 先写测试：纯 URL 可进入探测；普通文字、多个 URL、图片和非 HTTP(S) 输入忽略；启动前的旧内容忽略；重复复制 10 次不重复任务；切换监听关闭后不再解析新内容；纯列表进入 needs_input。
- [ ] 使用 Windows 剪贴板事件与序号去重；提供可见开关。识别成功后保持 2 秒 pending，可取消，然后自动排队。
- [ ] 实现单实例、关闭到托盘、明确退出、完成通知；启动时不自动重新下载 interrupted 任务。开机启动由用户设置决定。
- [ ] 运行 `cargo test --manifest-path src-tauri/Cargo.toml --test capture_flow`；再在其他应用中真实复制 URL，验证主窗口隐藏时仍能下载且退出后没有遗留子进程。

## 任务 5 完成界面和自然过渡

**文件：** 创建 `src/features/downloads/{DownloadPage,UrlInput,TaskCard,TaskDetails}.tsx`、`src/features/settings/SettingsPage.tsx`、`src/styles/tokens.css`、`tests/ui/download-flow.spec.ts`。

**输入：** 统一 Backend；初期可使用任务 1 的模拟实现。**输出：** 下载中、已完成、设置三个页面及任务详情抽屉。

- [ ] 按设计 token 完成静态页面；覆盖空、加载、失败、需要选择、合并和完成状态。保留输入框、画质、目录等主要信息，其他参数放进设置。
- [ ] 实现首次设置：通过系统目录选择器指定可写目录、确认预设、说明 URL 会发送到对应网站后由用户开启自动模式。完成设置前不自动探测剪贴板；目录无效时不允许开启。接入打开文件、定位文件、重新下载、删除记录及单独确认删除文件的操作。
- [ ] 接入真实事件，处理组件卸载时取消订阅；限频更新进度，使用稳定任务 ID，避免每次事件重建整张卡片。
- [ ] 实现按钮 80/120ms、开关 180ms、卡片与抽屉 240ms 的过渡；减少动画模式即时切换，命令执行不依赖动画完成。
- [ ] 仅为关键交互添加测试：首次设置完成前不启用监听；提交和取消动作只调用一次；失败后可重试；完成后可打开真实文件；重新下载创建新任务且旧文件保留；删除记录不删除文件；弹层键盘焦点恢复；减少动画模式生效。不为每个 CSS 值写镜像测试。
- [ ] 运行 `npm run typecheck`、`npm run test:ui`；在真实桌面窗口验证 100%/150%/200% 缩放、键盘导航与快速切换。测试截图与交互问题写入 `docs/qa/ui-review.md`。

## 任务 6 建立引擎检查与更新

**文件：** 创建 `src-tauri/src/updates/{manifest,installer,rollback}.rs`、`src-tauri/tests/engine_update.rs`，扩展设置页。

**输入：** 已锁定依赖清单。**输出：** `check_engine_update() -> Result<UpdateOffer>`、`install_engine_update(offer_id) -> Result<EngineVersion>`；UpdateOffer 含版本、可信来源引用、文件校验信息和变化摘要，客户端不能提交任意下载地址。

- [ ] 先写失败用例：下载中断不替换旧引擎；校验不符拒绝安装；预检失败回退；有活动任务时延迟切换；已有任务继续绑定旧版本。
- [ ] 实现“检查更新”按钮、可信源下载、校验、版本目录、依赖预检和回退。更新前显示变化信息，用户点击安装后再执行。
- [ ] 为解析失败提供“重试、检查引擎更新、查看脱敏详情”，不把原始堆栈作为首屏错误文案。
- [ ] 运行 `cargo test --manifest-path src-tauri/Cargo.toml --test engine_update`；验证一次成功升级和一次故障回退，并记录引擎与 UI 版本。

## 任务 7 打包并完成真实验收

**文件：** 创建或完成 `src-tauri/tauri.conf.json`、`resources/THIRD-PARTY-NOTICES.txt`、`docs/qa/windows-acceptance.md`、`docs/qa/site-matrix.md`、`docs/使用说明.md`。

**输入：** 完整应用与各阶段验证记录。**输出：** Windows x64 安装包、校验和、使用说明和真实验收结果。

- [ ] 运行全量必要检查：`npm run typecheck`、`npm run test:unit`、`npm run test:ui`、`cargo test --manifest-path src-tauri/Cargo.toml`；失败项修复后只重跑受影响检查及最终构建。
- [ ] 运行 `npm run tauri:build`；检查实际包内四类依赖、WebView2 安装策略、应用数据路径与第三方许可。记录包体大小和启动用时，不预填漂亮数字。
- [ ] 在无开发环境的 Windows 11 x64 系统安装并验收至少 3 类站点、短链、分流合并、带列表参数、断网、取消、重试、中文文件名、重名、磁盘异常与重启。站点矩阵明确成功、受限、失败及原因。
- [ ] 验证主闭环：复制 → 下载 → 合并 → 播放 → 完全退出 → 冷启动 → 历史和文件仍有效。Windows 10 兼容声明需另附其验收结果。
- [ ] 交付安装包与 SHA-256；默认保留用户下载内容和已有脚本。只有此阶段完成后才能称为“可用的 Windows 首版”。

## 后续移动端实施入口

Windows 完成后，分别建立移动端计划。Android 先用 2–5 天做真机可行性验证，检查 ARM 下载引擎、JS 挑战、FFmpeg 合并、分享入口、长下载与文件保存；通过后再估算正式开发。原生 HarmonyOS 同样先验证运行时和系统能力，再确定完整排期，不以 UI 原型成功代表下载引擎可用。

如果选择手机遥控方案，先定义配对与鉴权协议，文件默认保存在 Windows/NAS；需要手机本地文件时另加下载回传功能。首版不提前暴露远程端口。

开发启动前重点评审三项即可：是否接受 Tauri + React 路线、复制链接自动下载的默认行为、界面风格与首版范围。按本计划逐项实施，移动端不阻塞 Windows 交付。


## 2026-10-21 实施对照

源码、安装包构建、真实下载与证据已落地；各项状态见 [验收记录](../../qa/windows-acceptance.md)。以下为最终实现细化，优先于前文计划中的路径/时间估计：

- 使用自有 CSS 统一样式，不额外引入 Tailwind；Motion 控制界面过渡。
- 提取超时 45 秒；识别串行，两路活动任务共享下载/合并/验证名额。
- process.rs 为 Windows 引擎执行边界，quality.rs 为选择器，service.rs 为固定队列/SQLite 接口。没有移动端实现或 HTTP 下载服务。
- 分离音视频统一合并 MKV，原始编码保留；直接媒体保留容器。未知分辨率直链仅在最高模式接受，完成后 FFprobe 补全实际值。
- 更新以官方 GitHub 资产和官方 SHA256 校验，下次重启使用，损坏回退；FFmpeg/Deno 通过新版安装包更新。
- 安装构建完成不等于验收完成：Windows 10、干净系统、原生 DPI 及若干故障注入仍未验证；真实公网 2160p 样片画面声音已由用户人工确认正常，明确记录在验收文件。前文未勾选的计划细项不作为成功声明。


## 2026-10-22 v0.3.0 执行结果

1. 已实现后端安全下载选项、精确格式+音轨选择、两阶段确认、字幕/简介附加文件及持久化。
2. 已接入 React 下载抽屉、自动模式默认选项、附加文件和警告展示。
3. 已通过 33 项后端测试、11 项 UI 测试；独立复查发现的焦点、默认字幕、目录去重问题均有回归覆盖。
4. 已用真实引擎验证原创中文 VTT、HTTP503 字幕故障、默认字幕缺失和公网 Bilibili 视频+TXT简介；冷启动记录恢复通过。
5. 已生成 Windows x64 NSIS 包并升级安装至原验收目录；详细安装验收、SHA-256、已知限制以 [v0.3.0 验收记录](../../qa/download-options-acceptance.md) 和 releases/windows-v0.3.0 为准。
