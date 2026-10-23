# v0.3.1 文件夹跳转修复

日期：2026-10-22；Windows 11 x64。

## 原因与修复

任务卡片已正确传递任务 ID，后端也读取了任务的 outputPath，而不是全局保存目录。错误发生在系统调用：旧实现通过 Command.arg 传入整个 `/select,<文件路径>`，路径包含空格时的引号形式不符合 Explorer 的路径解析。在隔离夹具上复现：返回成功，但实际打开“文档”。

改为以任务实际输出文件的父目录调用 ShellExecuteW(open)，不再拼 Explorer 命令行。字幕/简介的“打开附加文件位置”共用修复；“打开文件”仍打开文件本身。文件已移动或删除时保留明确错误，不跳到默认目录。接口仍只接受任务 ID 和固定操作，不增加任意路径或命令 IPC。

接口依据：[Microsoft ShellExecuteW 文档](https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shellexecutew)。

## 验证证据

- `reveal-before.log`：真实 Service.action(reveal) 打开含中文、空格、逗号和括号的隔离夹具，旧实现打开“文档”。
- `reveal-red-tests.log`：父目录回归先失败，实际得到文件路径。
- `reveal-green-tests.log`：34 项后端测试通过，2 项原有外部条件测试忽略。新增路径回归覆盖中文、空格、逗号、括号、正斜杠、盘符根目录、UNC路径，以及打开文件与打开目录的区别。
- `reveal-after.log`：同一真实 Service.action 调用，修复后资源管理器标题及地址栏均为 `F:\ChatGPTf\ytdlp\docs\qa\reveal-fixture\中文 空格,括号 (1)`，目录显示夹具文件。
- 测试夹具只验证目录跳转，不是可播放媒体；没有重新下载或修改用户视频。

## 安装交付

- NSIS 构建成功：`v031-package.log`；已升级至原目录 `F:\ChatGPTf\ytdlp\docs\qa\installed`，安装退出码0，FileVersion/ProductVersion均0.3.1，并重新启动。
- 安装前核对无活动下载；安装前后原生 SQLite 审计的历史、设置摘要一致：`v031-native-history-before.json`、`v031-native-history-after.json`。用户当前唯一一条旧记录的文件在升级前已不存在，升级没有删除文件或历史。
- 安装包：`releases/windows-v0.3.1/Flow-Video-0.3.1-windows-x64-setup.exe`；SHA-256：`b1508dff7e3e365dc9a65ebc02f940f0199888af3f18af3743df41bcca8ae6cc`。同目录交付源码ZIP、扩展ZIP和校验清单。扩展仍0.2.0，无功能修改。
- 真实目录验证通过生产 Service 的隔离验收程序完成；安装版完成了升级及启动验证，没有将旧记录中不存在的文件宣称为可打开。

## 验证范围

此次只修复本地文件夹操作，下载引擎及第三方依赖未升级。UNC 路径仅验证了路径转换，没有网络共享服务器实测；Windows 10 未实测。本次未重复运行与此修复无关的 UI 下载/站点回归。
