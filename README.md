# 流光 · Flow Video

Windows 视频下载器，当前源码版本为 **0.3.4**。使用 Tauri 2、React、TypeScript 和 Rust，下载与媒体验证由 yt-dlp、FFmpeg、FFprobe 和 Deno 完成。

Windows x64 安装包、源码包、Edge 扩展和 SHA-256 校验清单见 [v0.3.4 Release](https://github.com/jinitaimei474/ytdlp/releases/tag/v0.3.4)。

v0.3.4 增加按任务与尝试次数保存的阶段诊断、失败分类和脱敏日志导出。操作见 [下载日志说明](docs/下载日志说明.md)，验证范围见 [诊断验收](docs/qa/download-diagnostics-acceptance.md)。

v0.3.3 优化深浅色对比、任务层次和抽屉动效，详见 [UI 验收](docs/qa/ui-refinement-acceptance.md)。

## 功能

- 手动解析链接，选择画质、字幕、简介和保存目录。
- 剪贴板自动识别、下载队列、取消重试、历史记录和重复任务提示。
- 同时处理2个任务，原生DASH/HLS下载使用4分片并发；具体收益取决于源协议和网络。
- 默认选择最高可用原始画质，保留源编码和音轨；独立音视频合并为 MKV。
- 引擎退出、最终文件和 FFprobe 流检查通过后才标记完成。
- 可选 Edge 扩展与本地 Native Messaging 宿主同步指定站点会话。

站点能否下载取决于源内容、网络、账号权限与上游提取器。支持列表不代表每个站点均已完成实测。

## 文档

- [使用说明](docs/使用说明.md)
- [开发说明](apps/desktop/README.md)
- [Edge 登录使用说明](docs/Edge登录使用说明.md)
- [支持站点清单](docs/支持站点清单.md)
- [依赖与许可清单](docs/依赖清单.md)
- [Windows 验收记录](docs/qa/windows-acceptance.md)
- [v0.3.1 文件夹修复记录](docs/qa/folder-open-fix.md)
- [v0.3.2 分片并发实测](docs/qa/fragment-concurrency-acceptance.md)

验收文档记录的是当时的测试范围；引用的原始日志、数据库、浏览器资料和下载文件保留在本地，未公开上传。

## 本地开发

需要 Windows、Node.js/npm、Rust MSVC 工具链、Microsoft C++ Build Tools 和 Windows SDK。安装后的桌面应用还需要 WebView2。

在仓库根目录执行：

```powershell
cd apps/desktop
npm ci
powershell -NoProfile -File scripts/prepare-engines.ps1
npm run typecheck
npm run test:extension
powershell -NoProfile -File scripts/dev.ps1 dev
```

构建安装包：

```powershell
powershell -NoProfile -File scripts/dev.ps1 build
```

引擎版本和摘要固定在 `apps/desktop/src-tauri/resources/engine-manifest.json`。准备脚本拒绝与锁定摘要不符的文件；若上游滚动下载地址发生变化，需要取得匹配版本，或明确升级并重新验证。

## 公开仓库范围

包含桌面应用源码、测试代码、构建脚本、锁文件、第三方许可、设计文档和文字验收记录。原始个人 Python 脚本、下载内容、用户历史、浏览器资料、会话凭据、开发工具缓存和安装包不进入 Git。

本仓库未单独授予项目源码的开源许可证；public 表示可以查看源码。第三方组件遵循各自的许可，详见依赖清单及 `apps/desktop/src-tauri/resources/licenses/`。
