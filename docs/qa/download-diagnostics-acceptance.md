# v0.3.4 下载诊断验收

日期：2026-12-10。沿用 Tauri 2 + React、现有引擎和两任务 / 四分片配置。本轮为通用日志改进，不声称修复任何具体站点。

## 已实现

- SQLite 独立诊断表，按任务 / attempt 保存阶段、时间、进程、退出码、耗时、安全原因分类和可确认 HTTP 状态。区分首次解析与下载前重新提取。
- 取消、退出、冷启动中断、字幕/简介警告；已识别原因不因二次脱敏丢失，前面的警告不覆盖后续失败原因。
- 严格白名单导出，无原始 stderr/stdout、URL、参数、路径、标题、站点、Cookie 或认证头。未知诊断保留“未能安全归类”；HTTP 状态不直接推断权限或风控。
- 单任务 200 / 全局 10000 事件上限，20 份 UUID 命名导出上限。删除记录同步删除诊断，不删除视频。写入失败尽可能持久化不完整标记。
- 任务详情查看 / 手动刷新 / JSON 导出 / 打开固定日志目录。旧尝试不补录。导出中的引擎版本明确标记为报告生成时的安装版本。
- Windows 进程输出改为按字节分行、容错解码；非 UTF-8 字节不再导致整个输出管道被提前关闭。

## 已实际验证

- 诊断自动测试包含 HTTP 474、Cookie/URL/路径/标题诱饵不泄漏、真实子进程退出码 7、取消/超时/启动失败、200/10000/20 保留上限、记录删除、多次尝试与重启，以及非 UTF-8 后仍接收状态行和 HTTP 503。
- 使用生产 Service、捆绑 yt-dlp / FFprobe 和自制 2 秒 640×360 H.264 + AAC 样片：本地 HTTP 403 记录为 `extract` 失败；HTTP 474 记录为 `download` 失败；同任务重试 attempt 2 完成并验证视频 / 音频流；损坏媒体记录为 `probe` 失败。日志中诱饵凭据、URL 与文件名均未泄漏。证据：`v034-local-acceptance5.log` 和本地 `diagnostics-v034/run5/acceptance.json`。
- 13 项 Chromium UI 测试通过，覆盖诊断展示 / 导出 IPC、旧任务空态及既有流程、深浅色、100/150/200% CSS 缩放与减少动画。UI 使用模拟 IPC；不能替代安装版验证。证据：`v034-ui-final.log`。

最终 Rust 回归 45 项通过，6 个默认忽略项包含联网更新 / 剪贴板和 4 个仅供父测试启动的子进程夹具；夹具由对应测试实际启动验证。证据：`v034-unit-final.log`。

## 安装与交付核验

- TypeScript、Vite、Rust release 编译通过。NSIS 使用工作区工具缓存打包成功，安装包 109118329 字节（104.06 MiB）；证据 `v034-package-final.log`（编译）和 `v034-bundle-final.log`（最终打包）。
- 本机 Windows 11 家庭版 x64，系统版本 10.0.26300。静默升级退出 0，安装路径仍为 `F:\ChatGPTf\ytdlp\docs\qa\installed`，程序文件版本 0.3.4。
- 安装 EXE 与本次构建 EXE 完全一致（本次构建产物已写入 NSIS 标记），四个内置引擎 SHA-256 均与锁定清单一致；`v034-installed-integrity.json`。
- 升级前无活动任务。启动新版本后 12 条历史的内容摘要、设置摘要及记录引用文件存在状态与升级前一致；`v034-data-preservation.json`。未触发原失败视频下载。
- Computer Use 观察真实安装版显示 v0.3.4，打开“详情”后诊断 IPC 成功返回旧任务空记录提示；刷新 / 导出 / 日志文件夹入口存在，空日志导出正确禁用。没有将私人历史截图装入源码包。原生导出有内容的任务未另行制造，导出功能由真实 Service 验收及 UI IPC 测试覆盖。

交付目录：`releases/windows-v0.3.4/`，包含安装包、源码 ZIP、Edge 扩展 ZIP 和 `SHA256SUMS.txt`。扩展行为与依赖版本没有变更。

安装包 SHA-256：`026482a31407ac00be837de8f036047a2243cb247a4571cbb3a9b98811587bc6`。

## 测试过程与限制

- 非 UTF-8 丢失问题先通过回归测试复现，再修复通过；先前警告覆盖原因、脱敏丢失 HTTP 以及日志不完整标记重启丢失，也分别完成红 / 绿回归。
- 初次本地 HTTP 夹具在 Windows 接受连接后继承非阻塞模式，造成空请求/部分响应；夹具改为阻塞并完整读取请求头后完整验收通过。该夹具问题不解释用户网站失败。
- 最终单元测试首次执行时本地验收 EXE 仍在运行，链接器无法覆盖该文件；待退出后重新运行。不能将该轮链接失败计为测试通过。
- 沙箱构建通过前端和 Rust release 后，无法访问 NSIS 缓存且下载 DNS 失败；正常环境又遇到用户缓存目录拒绝访问。按本地 Tauri schema 启用 `bundle.useLocalToolsDir`，改用工作区 `target/.tauri/` 后，官方打包工具下载、摘要校验及最终 NSIS 打包通过。未改变系统安全设置或用户缓存 ACL。
- 本轮未访问用户失败的视频页面，未重做公网高画质下载、合并或播放验收。合并阶段接线使用既有引擎结构化标记；本地直链样片没有独立音视频合并需求。
- 无法安全分类的原因不会记录原文。此日志设计优先隐私，不能保证每个未知错误都可独立定位。需要用户升级后再重试提供新导出。
- 未在 Windows 10、无开发环境新机器或所有 Windows 原生 DPI 组合重新验证；未发布公网版本。

## 复现

```powershell
npm.cmd --prefix apps/desktop run test:unit
npm.cmd --prefix apps/desktop run test:ui
# 生成自制音视频样片后，用一个尚不存在 history.sqlite3 的数据目录：
cargo run --manifest-path apps/desktop/src-tauri/Cargo.toml --example diagnostics_acceptance --locked -- <引擎目录> <隔离数据目录> <样片.mp4>
./apps/desktop/scripts/dev.ps1 build
```

第三方版本及许可未改变：yt-dlp 2026.08.19、FFmpeg/FFprobe 9.0.2、Deno 2.9.7；详见依赖清单和随安装包附带的 notices / licenses。
