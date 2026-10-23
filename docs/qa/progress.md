# SDD ledger — plan: docs/superpowers/plans/2026-10-21-windows-video-downloader.md

2026-10-21: 用户批准既有路线与完整实施；画质规则已同步修订。
Ruling: 工作区不是 Git 仓库，无 AGENTS.md；按用户要求直接在 apps/desktop 隔离新应用，不创建另一个工作树。
Pre-flight: 任务 2→3→4→5 使用同一个 Rust TaskService/SQLite 快照；格式由后端选定，前端只显示。任务 6→7 使用资源清单与固定可信来源；不得由前端传入下载地址。
Ruling: 最高画质按短边、面积、帧率与源质量排序；上限按短边适配竖屏，不过滤编码，不转码。
构建预检：Node 24.18.0/npm 11.16.0 可用；未找到 Rust/MSVC，Rust 在 .tools 隔离安装，MSVC 系统组件等待用户答复。
原文件 SHA256: download.py ACE559AC85B4B40B817112CF49723EC75C8C8F8D4570495811E00074F1761262；download_bilibili.py 201CCCD283B2F89B6F8B634AD6BD5C4268B454CD09C243431A09D2D81ACD0841；main.py B7F97E8ABF7D0D0C30058002E3245003355F18183B841BF0E1602DEA239F86EA。

用户批准工具安装；MSVC 主体安装 D:\BuildTools 成功，Rust 隔离于工作区。真实 2160p 单文件、分流合并、取消树、剪贴板、可信更新回退均有独立日志。审查发现的 Generic 身份碰撞和最终文件发布问题已修复并通过回归。最终状态以 windows-acceptance.md 为准。

最终 NSIS 安装器退出 0；安装版真实公网下载完成。四引擎摘要正确。安装 exe 与构建 exe 仅 3 字节包类型标记 NSS/UNK 不同，为 Tauri 打包补丁。安装包 SHA256：14425c60be3b3a05286c19b24a0dcfd811b8e46bb15815c56b037da25b843093。

最终安装版手动公网下载与仅复制链接的自动分流下载均完成；冷启动历史保留。当前保存目录为用户指定目录，自动模式已开启。

2026-10-21：用户确认最终安装版打开的真实 2160p 公网样片画面和声音正常，实际播放验收通过；证据 playback-user-confirmation.md。
