# 流光 · Windows 视频下载器 v0.3.4

Tauri 2 + React 桌面应用。源代码位于本目录；原工作区的三个 Python 脚本与 downloads 未修改。

安装、日常使用和边界请阅读 [使用说明](../../docs/使用说明.md)。实测与未验证项见 [Windows 验收记录](../../docs/qa/windows-acceptance.md)。

v0.2 引入 [Edge 会话同步](../../docs/Edge登录使用说明.md)；v0.2.1 修复重复提交缺少反馈的问题。最新 [站点复现与修复验收](../../docs/qa/site-failures-2026-10-22.md) 区分完整下载、仅解析和未验证项。

v0.3.0 增加手动解析后的画质、字幕、简介及目录选择，自动模式可设默认附加文件。详见 [下载选项验收](../../docs/qa/download-options-acceptance.md)。

v0.3.1 修复历史卡片“文件夹”跳转到错误位置的问题，直接打开实际文件所在目录。详见 [文件夹修复验收](../../docs/qa/folder-open-fix.md)。

## 开发

v0.3.4 增加持久化阶段诊断与脱敏 JSON 导出，并修复非 UTF-8 进程输出导致后续错误丢失的问题。见 [日志说明](../../docs/下载日志说明.md) 与 [验收记录](../../docs/qa/download-diagnostics-acceptance.md)。

v0.3.3 优化配色、阅读层次、响应式排版及抽屉动效，键盘焦点和减少动画同步验证。详见 [UI 验收](../../docs/qa/ui-refinement-acceptance.md)。

v0.3.2 保持两路任务，启用 yt-dlp 原生4分片并发；公网及故障验收见 [分片并发实测](../../docs/qa/fragment-concurrency-acceptance.md)。不对普通MP4直链承诺多连接加速。

需要 Node、Rust MSVC、Microsoft C++ Build Tools 和 Windows SDK。当前机器的 Build Tools 主体在 `D:\BuildTools`；隔离 Rust 在工作区 `.tools`。这些仅是开发工具，不进入产品运行路径。

```powershell
cd F:\ChatGPTf\ytdlp\apps\desktop
npm ci
powershell -NoProfile -File scripts/prepare-engines.ps1
powershell -NoProfile -File scripts/dev.ps1 dev
```

```powershell
npm run typecheck
npm run test:unit
npm run test:ui
powershell -NoProfile -File scripts/dev.ps1 build
```

`test:unit` 调用真实 Rust 测试；`test:ui` 使用本机 Chrome 测试 React（IPC 边界替身，不能代替桌面验收）。`cargo test --test clipboard -- --ignored` 会实际改写 Windows 剪贴板，默认不运行。联网更新回归默认也忽略，显式调用 `cargo test --lib official_staging_and_failure_rollback -- --ignored`。

引擎版本与 SHA256 固定在 `src-tauri/resources/engine-manifest.json`。若上游滚动 FFmpeg 下载地址已变更，准备脚本会拒绝不同摘要；使用已交付安装包内的对应二进制，或明确升级并重新验收。

打包工具缓存使用 `src-tauri/target/.tauri/`（`bundle.useLocalToolsDir`），避免依赖用户全局缓存目录的写权限。已完成 release 编译时，可在本目录执行 `npx tauri bundle --bundles nsis` 单独生成安装包。

## 实现边界

- `quality.rs`：输入与画质选择；最高预设无上限，按短边、面积、帧率、源质量排序。
- `service.rs`：任务、SQLite、两路并发、两阶段去重、重试、发布与校验。
- `process.rs`：Windows 引擎进程适配边界，挂起创建、Job Object 绑定后恢复，取消/退出杀进程树。
- `clipboard.rs`：Windows 剪贴板事件，不消费启动前内容。
- `updates.rs`：后端选择官方发布资产，校验、预检，下次启动切换，失败回退。
- React 只能调用 `lib.rs` 中固定 IPC；没有通用 shell 或传入可执行路径的接口。

视频在用户选择的目录；任务临时文件位于其中 `.flow-video/<任务 UUID>`；数据在 `%LOCALAPPDATA%\app.flowvideo.desktop\history.sqlite3`。安装目录不保存任务或视频。
