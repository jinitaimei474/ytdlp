# 站点复现与 v0.2.1 验收

日期：2026-10-22，Windows 11 x64。本次只修复重复任务反馈，不修改画质选择或站点提取器。

## 真实结果

### Bilibili

用户提供 BV1EzJf6JE9U，附带 trackid / spm_id_from / vd_source 参数。原始链接与标准链接均成功解析；没有证据将失败归因于跟踪参数。

使用生产 Service、内置引擎和隔离数据目录完整下载原始链接，经历识别、下载、合并、校验和完成；冷启动重读完成记录通过。输出：

- 1920×1080、30 fps、AV1 视频 + AAC 音轨、MKV。
- 文件：`bili-user-repro/videos/如何长期稳定使用Claude订阅，原理+实操教学 [c24899f4-cce0-4a05-8364-8658a3bc4143].mkv`。
- 证据：`bili-baseline.jsonl`、`bili-download-baseline.log`、`bili-user-repro/result.json`。
- 原安装版用户历史中亦有相同媒体已完成记录，文件存在。没有修改或删除该文件。

随后用标准链接重新解析，媒体身份去重指向上面的完成任务，文件大小未变，后端重复提示正确生成。证据：`bili-duplicate-real.log`、最终版本的 `bili-duplicate-final.log`。

**未复现用户此前的 B 站引擎下载失败，也不能把所有 B 站失败解释为重复任务。** 已确认并修复一个独立问题：原先重复提交静默返回已有 ID；媒体去重后仅显示取消，缺少解释。

### YouTube

用户明确反馈“目前都可以”。本次对公开 Big Buck Bunny 视频 `aqz-KE-bpKQ` 成功提取格式，包含 3840×2160、60 fps；Deno/EJS 正常参与解析。证据：`youtube-bunny-baseline.log`。

这是解析验证，没有完整下载该 YouTube 样片，没有验证账号、年龄或地区限制。旧测试 ID BaW_jenozKc 返回视频不可用，不作为下载器缺陷结论。未改动 YouTube 下载路径。随后只读检查发现用户新增了 3 条 YouTube 完成历史，文件均存在，其中两条为 2160p；这属于用户下载结果的本机记录，不是本次自动化重新完整下载的验收。

### 抖音

提供的 `jingxuan?modal_id=7686106705041640710` 不被当前提取器识别。转换为标准 `/video/7686106705041640710` 后，匿名条件下返回 HTTP 403 / 需要新的 Cookie。证据：`douyin-baseline.jsonl`。

用户确认尚未安装 Edge 扩展，并要求暂缓修复精选页视频，因此本版不改此功能，不声称抖音已可下载。新 Cookie 是否足以解决该视频仍未验证。

## 已实现

- 原始 URL 或媒体身份去重后显示明确提示，区分排队中与已有完成文件。
- “查看已有任务”进入对应列表并打开详情；可关闭提示。
- 媒体身份重复的取消记录保留标题和原因。
- 明确“重新下载”仍创建新文件；成功接收新任务后移除旧重复提示。按提示 ID 比较，避免误删并发更新的提示。
- 未新增第三方依赖；yt-dlp 2026.08.19、FFmpeg/FFprobe 9.0.2、Deno 2.9.7 不变。

## 回归证据

| 项目 | 结果 |
|---|---|
| Rust | 26 项通过、2 项默认忽略；含画质、队列、媒体验证、DPAPI、会话协议。`duplicates-final-tests.log` |
| UI | 10 项通过。`duplicates-ui-green.log`；包含重复提示到历史详情、主题/减少动画等原有用例。IPC 替身测试，不替代桌面或账号实测 |
| TypeScript/Vite | 构建通过，`duplicates-build.log` |
| 首次重复反馈红测试 | `duplicates-red.log`：缺少后端 notice API；`duplicates-ui-red2.log`：提交后没有 status 提示 |
| 复查修正 | 独立只读代码审查发现旧提示会误描述后续提交。`duplicate-stale-red-focused.log` 先失败，最终测试通过“重复 A → 新 B”与“重复 A → 重新下载 A” |
| 测试环境限制 | `duplicate-stale-red.log` 在沙箱临时身份下 DPAPI 存储失败；不作为功能红测试。用真实当前用户权限、临时合成会话重跑完整测试通过 |

## 安装包和实际桌面验证

- NSIS 最终构建成功，103.97 MiB，`v021-package-final.log`。较早的 `v021-package.log` 是复查修正前被主动停止的压缩，未交付。
- 安装到 `F:\ChatGPTf\ytdlp\docs\qa\installed`，安装器退出 0；文件及产品版本均为 0.2.1。应用已重新启动。`v021-install.log`。
- 升级前后的 9 条历史及设置 SHA256 完全一致，完成任务的文件均存在。`v021-history-before.json` / `v021-history-after.json`。
- 当前用户 Edge Native Messaging 注册路径正确；实际安装 EXE 合成会话管道回归通过（DPAPI、隔离文件清理、资料冲突、停用、解除配对）。`v021-host-installed.log`。此测试没有登录真实账号。
- **实际安装版 UI 已验证**：窗口显示 `Windows · v0.2.1`；输入用户的原始 B 站链接并点击添加，出现“此视频已下载完成，未重复下载”提示；点击“查看已有任务”后进入历史并打开该 B 站视频详情，显示 1920×1080、30 fps、AV1 + AAC、MKV。
- 桌面重复提交后再次读取数据库，历史和设置摘要仍与升级前相同，没有新增重复任务。`v021-history-after-ui.json`。
- 安装包：`releases/windows-v0.2.1/Flow-Video-0.2.1-windows-x64-setup.exe`。
- 安装包 SHA-256：`240893c90cbf180adcd756c664acea55053cab7e939bf9383bb21c77653db9d2`。
- 源码和独立扩展 ZIP 同目录交付，摘要见 `SHA256SUMS.txt`；扩展仍为 0.2.0，因为本版没有修改扩展功能。

## 尚未验证

- 常用 Edge 资料中的真实登录、会员/受限格式；用户尚未加载扩展。
- 本次 B 站文件的系统播放器人工播放；此前 v0.1 的 2160p 样片由用户确认画面和声音正常，不能替代本次文件验证。
- 该 YouTube 2160p60 样片的完整下载和播放；其他站点逐条下载。
- Windows 10、干净无开发环境的 Windows、真实系统 DPI 150%/200%。此前 UI CSS 缩放测试不能冒充系统 DPI 验收。

支持站点列表见 `../支持站点清单.md`；应用和扩展使用见 `../使用说明.md` 与 `../Edge登录使用说明.md`。
