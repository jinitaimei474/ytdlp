# Edge Login Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** 将用户已确认的 Edge 扩展自动会话同步接入真实 Windows 下载流程。
**Architecture:** MV3 扩展→固定 Native Messaging Host（应用自身的独立启动模式）→DPAPI 加密的单站点会话库→任务隔离的 yt-dlp Cookie 文件。React 只见状态摘要。沿用 SQLite、固定 IPC 与现有下载队列。
**Tech Stack:** 已锁定 Tauri/React/Rust；Windows DPAPI、SQLite、Edge cookies/nativeMessaging。
**Spec:** ../specs/2026-10-21-edge-login-design.md（用户已选择扩展方案）。

## Global Constraints
- 四站域白名单；不读取密码、历史、其他浏览器数据库；不记录真实 Cookie。
- 不把存在凭据或公开视频下载成功称为已验证登录。
- 本机通信无 HTTP 监听；同一个 Edge 资料绑定，拒绝其他资料静默覆盖。
- 原下载、脚本与已交付 0.1.0 不覆盖；新版本 0.2.0。

## Review Focus
- 恶意域后缀/路径/换行注入：auth 单元测试。
- 用户撤销后扩展事件重新保存：SQLite 禁用状态测试。
- 登录核验与同步竞争：会话版本条件更新测试。
- 子进程结束后 Cookie 文件泄露：RAII 与冷启动清理测试。
- Edge 断连、会话过期与多资料：协议/扩展测试，未实测处明确标注。

### Task 1: 有边界的会话库
Files: src-tauri/src/auth.rs, tests/auth.rs, Cargo.toml。
Interfaces: site_for_url, validate_cookie, AuthStore::open/receive/status/control/lease, CookieLease::args。
- [x] 先写域隔离、注入、失效、撤销、DPAPI、临时文件清理测试并观察失败。
- [x] 实现固定四站域、加密 SQLite、会话摘要和按站任务文件；测试通过。

### Task 2: Edge 与 Native Host
Files: extensions/edge/*, src-tauri/src/auth_host.rs, src-tauri/src/main.rs, resources/edge-host.json, installer-hooks.nsh。
Interfaces: length-prefixed JSON protocol v1; extension profile UUID; sync/refresh/ack messages。
- [x] 协议测试验证尺寸、来源、拒绝未配对资料；扩展纯函数测试验证筛选/串行发送。
- [x] 实现固定 ID 扩展、会话变化监听、刷新/重连、本机协议；按站权限、禁用与清理。

### Task 3: 下载与 UI 接入
Files: service.rs, lib.rs, src/auth-panel.tsx, contracts.ts, backend.ts, main.tsx, style.css。
Interfaces: auth_status、auth_control、auth_verify 固定 IPC；任务认证摘要不含值。
- [x] 写可验证状态解析、未知状态不误报、UI 单站操作和等待状态测试。
- [x] 下载前请求刷新并复用同一 CookieLease 完成解析+下载；设置页展示四站状态和连接步骤。
- [x] 官方登录响应严格解析；Bilibili/YouTube/Pornhub 有明确响应时验证，抖音缺少可靠响应时保持未验证。

### Task 4: 发布与验收
Files: 构建脚本、版本、releases/windows-v0.2、docs/qa/edge-login-acceptance.md、使用说明。
- [x] 原后端回归、扩展测试、UI、Native Host 管道与加密落盘、无凭据真实下载回归。
- [x] 新 NSIS 安装包+扩展 ZIP+源码 ZIP+SHA256；安装并核对 HKCU 及资源。
- [ ] 用户启用 Edge 扩展后进行真实会话验收，不把测试 Cookie 当作真实登录。

执行：延续本会话由主代理实施，用户已明确选择扩展同步方案；不另建工作区，不修改原脚本。工作区不是 Git 仓库，故无提交步骤。

验收：24 后端测试、2 扩展测试、9 UI 测试通过；实际 release / 安装版 Native Host 管道和隔离 Edge Cookie 变化同步通过。安装退出码 0，原历史保留。真实账号验收由用户启用常用资料扩展后继续，不计为已通过。详见 docs/qa/edge-login-acceptance.md。
审查修正：退出等待、显式重新配对锁、同步 request 确认与自然到期状态，均纳入回归测试。
