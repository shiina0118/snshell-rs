# SnShell-RS 系统架构设计书

## 1. 架构分层视图

`snshell-rs` 采用严格的**单向依赖分层架构**，确保底层网络协议、终端仿真和服务器指标解析完全独立于 UI 渲染框架，既便于编写无头（Headless）集成测试，也为未来扩展 CLI 或跨端远程协同预留空间。

```mermaid
flowchart TD
    App["snshell-app (二进制入口 · 窗口生命周期 · 全局快捷键)"]
    UI["snshell-ui (GPUI Kit 1.1 工作台 · Dock/Resizable 分屏 · 主题系统)"]
    SSH["snshell-ssh (russh 异步连接池 · 跳板机与端口转发隧道)"]
    SFTP["snshell-sftp (SFTP v3 目录缓存 · 路径跟随协调 · 分块传输队列)"]
    Term["snshell-terminal (alacritty_terminal VTE 网格 · portable-pty ConPTY)"]
    Mon["snshell-monitor (无 Agent /proc 探针脚本 · CPU/Mem/Net/Disk 解析)"]
    Core["snshell-core (HostInventory · SessionDescriptor · AppConfig · Error)"]

    App --> UI
    App --> Core
    UI --> SSH
    UI --> SFTP
    UI --> Term
    UI --> Mon
    UI --> Core
    SFTP --> SSH
    SFTP --> Core
    SSH --> Core
    Term --> Core
    Mon --> Core
```

---

## 2. 单连接多通道复用模型（FinalShell 核心机制复刻）

在 FinalShell 的经典工作流中，用户双击一台主机即可同时获得 **交互终端 + 左侧实时监控 + 底部 SFTP 文件树**。为了避免建立 3 条独立 TCP/SSH 握手连接造成认证开销与连接数浪费，`snshell-ssh` 设计了单 SSH 会话多 Channel 复用机制：

1. **Channel #1 — `InteractivePty` (`session` + `pty_request` + `shell`)**
   - 负责交互式终端字节流收发，与 `snshell-terminal` 的 `alacritty_terminal::Term` 双向绑定。
   - 当 GPUI 终端视口发生拖拽缩放（`ResizablePanelEvent`）时，通过 `window_change` 动态同步行列数与像素尺寸。
2. **Channel #2 — `SftpSubsystem` (`session` + `subsystem("sftp")`)**
   - 按需打开长连接 SFTP v3 子系统通道，支撑底部文件浏览、目录预取、权限修改与并发分块读写。
   - 当启用**路径跟随（Path Follow）**时，通过解析终端 OSC 7 转义序列（`\x1b]7;file://host/path\x07`）或命令钩子将最新 `cwd` 投递给 SFTP 面板刷新目录。
3. **Channel #3 — `MonitorExecProbe` (`session` + 周期性 `exec`)**
   - 仅当左侧「实时监控面板」处于展开可见状态时激活采样定时器（默认 2~3 秒一次）。
   - 单次执行 `snshell_monitor::REMOTE_PROBE_SCRIPT`，合并读取 `/proc/loadavg`、`/proc/stat`、`/proc/meminfo`、`/proc/net/dev` 与 `df -Pk`，单次往返报文通常小于 4 KB，对目标服务器 CPU 影响低于 `0.1%`。

---

## 3. 线程与异步运行时边界（GPUI × Tokio）

桌面终端工具极易因高吞吐日志输出（例如 `yes` 或 `cat 100MB.log`）卡死主线程 UI。`snshell-rs` 将渲染与网络/PTY I/O 严格隔离：

| 线程域 | 承载组件 | 职责与通信机制 |
| :--- | :--- | :--- |
| **GPUI 主线程 / 渲染帧循环** | `gpui_kit` 窗口、`SnShellWorkbench` 各面板 Entity | 仅做状态读取与 GPU 图元构建；单帧预算 `< 8ms`（支持 120Hz 高刷屏幕）。 |
| **GPUI Background Executor** | 轻量 UI 定时调度、配置序列化、目录排序过滤 | 通过 `cx.spawn(async move \|this, cx\| ...)` 唤醒 `Entity::update` 并触发 `cx.notify()`。 |
| **Tokio Multi-Thread Runtime** | `snshell-ssh` TCP/SSH 加密流、SFTP 大文件分块 I/O | 独立后台线程池运行；网络字节流先写入后台环形缓冲/VTE 解析器，按 **16ms 帧节流（Frame Coalescing）** 批量通知 GPUI 重绘，杜绝事件风暴。 |
| **OS Native PTY 读写线程** | `portable-pty` (Windows ConPTY / Unix PTY) | 阻塞式 OS 管道读取在专属后台线程完成，通过有界 `mpsc::channel` 向终端状态机投递字节块并施加背压。 |

---

## 4. 安全与凭据存储规划

- **纯 Rust 内存安全加密栈**：默认采用 `nordisk-russh`（基于 RustCrypto 实现 Ed25519、RSA、ECDSA、ChaCha20-Poly1305 与 AES-GCM），既消除 OpenSSL / C 依赖跨平台编译痛点，也具备完整的内存安全保障。
- **主机指纹校验（Known Hosts）**：支持 `StrictKnownHosts`、`AcceptNew` 与首次连接弹窗指纹确认（`PromptInteractive`），防止中间人攻击。
- **敏感凭据分级保护**：主机资产元数据持久化于本地 JSON/TOML 配置，而密码与私钥口令后续接入操作系统原生凭据库（Windows Credential Manager / macOS Keychain / Linux Secret Service，通过 `keyring` crate）或基于 Argon2id 主密码派生密钥加密落盘。
