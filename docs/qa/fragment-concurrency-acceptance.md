# v0.3.2 分片并发速度与稳定性验收

日期：2026-10-25；Windows 11 x64。用户确认范围：同时2个任务，每个视频使用4分片并发，实际对比后更新安装版。

## 实现

- 生产 Service 的可信引擎参数加入固定 `--concurrent-fragments 4`，通过参数数组传递。队列 `n < 2` 上限保持原样；没有开放任意命令或下载器来源。
- 仍选择原始画质、保留音轨，不转码，不改变输出容器策略、登录会话、取消进程树和媒体验证。
- 原生 DASH/HLS 分片下载使用此参数；普通单文件HTTP下载不因此变成4连接。未新增代理、低速自动重提取或调度分离。
- 依赖未升级：yt-dlp 2026.08.19、FFmpeg/FFprobe 9.0.2、Deno 2.9.7。参数作用范围见 [yt-dlp官方文档](https://github.com/yt-dlp/yt-dlp#download-options)。

## 公网实际测速

源：[Mux公开HLS测试页](https://test-streams.mux.dev/) 提供的 Big Buck Bunny 480p 测试流：`https://test-streams.mux.dev/x36xhzz/url_6/193039199_mp4_h264_aac_hq_7.m3u8`。

同一台机器、同一引擎、同一源和格式0；原生m3u8下载，64个分片。固定顺序 **1、4、4、1、1、4**，逐次运行，每次全新目录并禁用续传，未使用用户Cookie。网络/CDN缓存和机器负载无法完全固定，因此列出每次结果而不是承诺普适倍数。

总耗时从启动yt-dlp至其退出，包含解析、下载和引擎封装；不包含随后独立的FFprobe/内容摘要验证。“下载阶段”取结构化finished进度中的elapsed；输出到达时间不能替代该值。

| 次序 | 分片并发 | 总耗时（秒） | 下载阶段（秒） | 结果 |
|---|---:|---:|---:|---|
| 1 | 1 | 68.287 | 63.422 | 成功 |
| 2 | 4 | 12.080 | 7.044 | 成功 |
| 3 | 4 | 12.152 | 8.380 | 成功 |
| 4 | 1 | 21.344 | 17.530 | 成功 |
| 5 | 1 | 51.162 | 45.801 | 成功 |
| 6 | 4 | 13.253 | 8.919 | 成功 |

- 总耗时中位数：**51.162秒 → 12.152秒**，本轮约为原来的23.8%（缩短76.2%，约4.21倍处理速度）。一分片波动明显，不能把该倍数外推到所有视频。
- 下载阶段中位数：45.801秒 → 8.380秒。
- 两组各3/3成功；观察到的重试诊断为0。仅6次测试，不能推断长期失败率。
- 所有输出均66,978,180字节；FFprobe：848×480、H.264、AAC、634.623秒。6次视频和音频包内容SHA-256分别完全一致，未丢音轨或降低分辨率。未进行新的人工作品播放验收。
- 证据：`fragment-benchmark/public.log`、`fragment-benchmark/public/results.json`、每次目录中的 `engine.log` 与媒体文件。

## 原创受控测试（不作为公网加速比例）

FFmpeg生成48秒640×360/30fps测试图与440Hz声音，H.264+AAC，48个一秒HLS分片；本地服务每个分片人为延迟200ms。原始内容、服务脚本和每轮输出均在工作区隔离目录。

| 测试 | 1分片 | 4分片 | 验证 |
|---|---:|---:|---|
| 正常下载总耗时中位数，3次/组 | 13.564秒 | 5.215秒 | 6/6成功，音视频包内容摘要完全一致 |
| 正常下载阶段中位数 | 11.079秒 | 2.674秒 | 服务端请求峰值分别为1、4 |
| 首次请求第4片返回HTTP503，1次/组 | 13.815秒 | 5.421秒 | 各收到49次分片请求、1次503、48片成功，媒体摘要与正常完整文件一致 |

HTTP503是在本地服务注入的真实响应。引擎恢复成功；引擎没有为这次底层HTTP重试输出可计数的Retrying文本，因此以服务端计数为证据。

生产队列验收（真实Service、yt-dlp、FFmpeg、FFprobe，不是IPC替身）：

- 同时提交3个不同任务，持续采样队列运行数，最大值为2，观察到两个下载阶段重叠。
- 三个任务各实际请求48片、每任务请求峰值4；最终全部为完整48秒视频+音轨。
- 受控慢速分片下载中取消，89ms内清理工作线程/进程树，取消时未发布最终文件；重试第2次完成，全部48片及音视频流通过验证。
- 证据：`fragment-benchmark/service.log`、`fragment-benchmark/service/result.json`、`local-final/results.json`、`fault/results.json`。

## 回归与环境

- 35项后端测试通过，2项原有外部条件测试默认忽略；`fragment-green.log`。包括旧画质/音轨、队列占满、取消、历史、文件夹和认证回归。
- `fragment-red-pure.log`：旧参数缺少4分片，回归先失败；加入参数后通过。
- 最初将Service初始化放进lib单元测试会触发Common Controls入口点缺失，尚未运行到断言；改为纯参数生成函数测试，并把真实Service验收放在已有清单配置的example目标中。没有改Windows环境或产品依赖。
- 最初受限沙箱的本地服务连接出现EACCES/超时；这两次环境失败不计入功能测速。将夹具服务和客户端放到同一正常用户执行环境后，重跑得到上表结果。
- 验收程序曾有一次日志格式编译错误，修正后完成运行；没有把编译失败当作产品失败或通过证据。
- 基准脚本：`apps/desktop/scripts/benchmark-fragments.mjs`、`fragment-benchmark-server.mjs`；真实队列例程：`src-tauri/examples/fragment_acceptance.rs`。

## 安装交付

- `v032-package.log`：前端类型检查、Vite、Rust release及NSIS构建成功，安装包104.01MiB。
- 已在确认无活动下载后升级到原目录 `F:\ChatGPTf\ytdlp\docs\qa\installed`。安装退出码0，FileVersion/ProductVersion均0.3.2，已重新启动，进程窗口标题为“流光 · 视频下载器”。
- `v032-history-before.json`、`v032-history-after.json`：升级前后的历史与设置摘要完全一致。两条原有记录的文件在升级前即不存在，没有把缺失文件宣称为仍可打开。
- 四个已安装引擎的SHA-256均匹配锁定manifest。程序与构建产物仅有Tauri预期的3字节差异：安装包标记UNK被打包器改为NSS；按本地tauri-utils源码核实其代表NSIS，其余字节完全一致。证据 `v032-installed-binary.json`。最初直接比较完整摘要触发了核验中止，定位该预期差异后继续；没有忽略未知差异。
- 安装包：`releases/windows-v0.3.2/Flow-Video-0.3.2-windows-x64-setup.exe`，SHA-256：`11fada4b56169e01812299d81a943f871fcfea5ef71a16f2a913d5e79d0db664`。
- 同目录交付源码ZIP、扩展ZIP和 `SHA256SUMS.txt`。扩展代码仍0.2.0，未改其行为。本次没有重复安装版GUI下载流程；下载和稳定性验收由生产Service及真实引擎完成，安装版验证了升级、启动、版本、代码与引擎完整性。

## 限制

- 本次公网速度证据来自上述公开HLS测试流；未对YouTube、Bilibili、抖音或Pornhub做同条件测速，不承诺这些网站有同样收益。
- 未新增真实DASH公网对比；原DASH相关画质与合并逻辑未改，参数由yt-dlp按支持协议生效。
- 两任务四分片仅描述任务槽位和原生下载器的分片工作数，不是全进程所有HTTP请求的严格总连接上限。
- 未验证Windows10、干净系统或长期下载失败率；未改进网站限流、账号权限或网络线路本身。

## 复现入口

在仓库根目录运行。BIN为包含可信yt-dlp/FFmpeg/FFprobe/Deno的绝对目录，OUT每轮使用全新目录。测速脚本拒绝复用已有任务目录。

```powershell
node apps/desktop/scripts/benchmark-fragments.mjs BIN OUT public
```

本地HLS生成命令（先创建OUT目录，使用本机可信FFmpeg）：

```powershell
ffmpeg -hide_banner -loglevel error -f lavfi -i testsrc2=size=640x360:rate=30 -f lavfi -i sine=frequency=440:sample_rate=48000 -t 48 -c:v libx264 -preset ultrafast -crf 32 -g 30 -keyint_min 30 -sc_threshold 0 -c:a aac -b:a 96k -f hls -hls_time 1 -hls_list_size 0 -hls_segment_filename OUT/seg%03d.ts OUT/manifest.m3u8
node apps/desktop/scripts/fragment-benchmark-server.mjs OUT
```

保持该服务运行，在另一终端运行测速脚本的 `local` 或 `fault` 模式；生产队列例程接受 `BIN DATA` 两个参数，其中DATA必须是隔离的新目录。服务仅监听127.0.0.1:18422，验收结束后关闭。
