<div align="center">

<img src="assets/logo.png" width="112" height="112" alt="SnShell-RS Logo" />

# SnShell-RS

**基于 Rust (Edition 2024) 与 GPUI Kit 构建的下一代跨平台 GPU 加速 SSH / RDP 终端与 SFTP 运维工作台**

[![Rust 2024](https://img.shields.io/badge/Rust-Edition%202024-18181B?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![GPUI Kit](https://img.shields.io/badge/UI-GPUI%20Kit%201.1-18181B?style=flat-square)](https://crates.io/crates/gpui-kit)
[![Pure Rust SSH](https://img.shields.io/badge/SSHv2-nordisk--russh-16A34A?style=flat-square)](https://crates.io/crates/nordisk-russh)
[![License](https://img.shields.io/badge/License-Apache--2.0%20%2F%20MIT-52525B?style=flat-square)](#许可证)

*原生性能 · 极低内存占用 · Monochrome Arc 悬浮极简美学 · 100% 纯 Rust 构建栈*

</div>

---

## 设计哲学（Monochrome Arc 悬浮画布）

传统桌面运维工具往往充斥着厚重的多栏边框与常驻仪表盘，严重挤压终端主视野。**SnShell-RS** 采用 **Arc 风格双层柔和底色 + 悬浮圆角主画布** 的克制设计，把 100% 注意力还给终端与高效操作：

- **融合式无边框标题栏与胶囊标签（Fusion Pill Tabs）**：在一体化标题栏中直接承载概览入口、侧栏开关、在线状态微圆点、会话胶囊标签与明暗外观切换。
- **克制的单色体系 + 语义微色点**：整体保持纯净黑白灰层级，仅在连接状态（翡翠绿 / 琥珀黄 / 警示红）与关键负载阈值处温和显色，全套图标统一为 `1.75px` 描边 Lucide 矢量风格。
- **按需展开，零空间浪费**：左侧主机分组树（`Ctrl+B`）与右侧可拖拽调宽的 SFTP 文件抽屉（`Ctrl+E`）均可一键收起，瞬间进入纯净沉浸式终端。

---

## 核心特性

### 1. GPU 加速真实 SSHv2 终端
- **纯 Rust 加密传输**：基于 `nordisk-russh`（Pure RustCrypto：ChaCha20-Poly1305 / AES-GCM / Ed25519 / RSA）单连接多路复用，同时驱动交互式 `xterm-256color` PTY、SFTP 文件通道与实时监控探针。
- **完整 VTE 仿真与原生选区**：集成 `alacritty_terminal`，支持 24-bit TrueColor、窗口缩放自适应 `cols × rows`、鼠标拖拽选区、双击选词、三击选行、滚轮历史回溯及一键回到底部。
- **顺手剪贴板交互**：支持 `Ctrl+Shift+C` / `Ctrl+Shift+V`、智能 `Ctrl+C`（有选区时复制，无选区发送 `SIGINT`）、普通命令行下智能 `Ctrl+V`（`vim`/TUI 交替屏下自动透传 `0x16`），以及右键复制/粘贴。
- **快捷指令栏与 CRUD 管理**：按需展开的快捷命令胶囊栏，内置管理弹窗支持添加、编辑、排序、删除以及自定义是否自动附带回车执行。

### 2. 实时 SFTP 文件管理与完整右键菜单
- **灵活浏览与联动**：右侧抽屉支持左边缘自由拖拽调宽、可编辑远端路径栏回车直达、开启「跟随」后自动解析终端 `cd` 路径同步刷新目录。
- **流式上传与下载**：支持点击「上传」选择多文件，或直接从操作系统资源管理器将本地文件拖入 SFTP 面板上传；底部实时展示传输进度条与速率（MB/s）。
- **完整右键上下文菜单**：
  - **文件 / 文件夹右键**：`打开目录` / `下载到本地`、`终端进入此目录`（直接向终端发送安全转义的 `cd` 命令）、`复制`、`剪切`、`粘贴`（同目录复制自动生成 `_copy` / `_copy_2` 避免覆盖）、`复制路径`、`重命名`、`权限设置`（可视化 3×3 Owner/Group/Other 权限矩阵 + 八进制双向同步 + `644/755/600/777` 预设 + 目录递归 `chmod -R`）、`删除`（内联二次确认防误删）。
  - **目录空白处右键**：`新建文件夹`、`新建文件`、`上传本地文件`、`粘贴`、`复制当前路径`、`终端进入此目录`、`刷新目录`。

### 3. Windows 原生 RDP 远程桌面集成
- 主机资产原生支持 **SSH** 与 **Windows RDP** 双协议统一管理。
- 通过 Win32 `CredWriteW` 无黑框静默注入凭据至 Windows 凭据管理器并唤起原生 `mstsc.exe`，支持动态分辨率自适应、剪贴板/本地驱动器重定向、管理员会话（`/admin`）以及 RDP 进程存活状态实时追踪。

### 4. 主机资产分组与快速连接概览
- **快速连接启动页**：支持直接输入 `user@host:port`、`IP`、`ssh://`、`rdp://host` 或 `mstsc /v:host` 回车一键匹配已有主机或预填表单直连，并展示近期连接卡片。
- **自定义分组管理**：支持分组新建、重命名、备注、折叠展开与删除（可选保留主机至顶层或连同主机删除），编辑主机时内置可搜索分组下拉框与即时建组。
- **密码与私钥认证**：支持密码认证（可选记住密码）与本地 SSH 私钥文件（支持口令与文件选择器浏览）。

### 5. 无 Agent `/proc` 实时微遥测底栏
- 无需在目标服务器安装任何监控 Agent，通过复用的 SSH 通道每 3 秒静默采集 `/proc/stat`、`/proc/meminfo`、`/proc/loadavg`、`/proc/net/dev` 与 `df -Pk`。
- 在底部以低对比度等宽数字轻盈呈现 `CPU` · `MEM` · `LOAD` · `↓/↑ 网速` · `DISK`，仅在高负载时变色提醒。

---

## 工程结构（Cargo Workspace）

```text
snshell-rs/
├── Cargo.toml                      # Workspace 根配置与统一依赖版本管理
├── run.ps1                         # Windows 一键编译/测试/运行脚本（自动挂载 rust-lld 与 fxc shim）
├── assets/
│   ├── logo.png                    # 项目应用图标（512×512 透明 PNG）
│   └── icons/                      # 统一 1.75px 描边 Lucide SVG 图标集（编译期嵌入）
├── scripts/                        # Windows GNU 工具链零外部依赖轻量 Shim（fxc / lld-gcc / ld / windres）
├── docs/
│   ├── ARCHITECTURE.md             # 分层架构、单连接多通道复用与 GPUI × Tokio 线程模型
│   └── ROADMAP.md                  # 演进路线图与验收标准
└── crates/
    ├── snshell-core/               # 核心领域模型：主机资产、分组、快捷指令、配置持久化与原生 RDP 引擎
    ├── snshell-ssh/                # SSH 异步传输层：nordisk-russh 多通道复用、远端文件命令与隧道注册表
    ├── snshell-sftp/               # SFTP 远程目录解析、POSIX 路径/权限/副本名工具与流式传输队列
    ├── snshell-terminal/           # 终端仿真层：alacritty_terminal VTE 24-bit 网格与选区引擎
    ├── snshell-monitor/            # 无 Agent /proc 遥测采集脚本与差分指标解析器
    ├── snshell-ui/                 # GPUI Kit 工作台视图层（主页、主机侧栏、VTE 终端、SFTP 抽屉与右键菜单）
    └── snshell-app/                # 桌面应用入口二进制（bin: snshell）
```

---

## 快速编译与运行

> 本项目默认采用 **100% 纯 Rust 编译依赖栈**（以 `nordisk-russh` 纯 RustCrypto 替代依赖 CMake/NASM 的 `aws-lc-rs`/`ring`），并在 `run.ps1` 中内置纯 Rust 的 `d3dcompiler_47` HLSL 着色器编译与 `rust-lld` 链接封装，在 Windows `x86_64-pc-windows-gnu` 与 `x86_64-pc-windows-msvc` 下均可开箱编译。

### Windows 推荐方式（使用内置脚本）

```powershell
# 编译并启动 SnShell-RS 桌面工作台
.\run.ps1

# 运行全工作区单元测试
.\run.ps1 test

# 静态类型检查
.\run.ps1 check

# 构建 Release 高性能可执行文件
.\run.ps1 release
```

### 标准 Cargo 方式

```bash
cargo test --workspace
cargo run -p snshell-app
```

---

## 快捷键与交互速查

| 快捷键 / 操作 | 功能说明 |
| :--- | :--- |
| `Ctrl + B` | 显隐左侧主机分组侧边栏（一键沉浸全屏终端） |
| `Ctrl + E` | 展开 / 收起右侧 SFTP 远程文件管理抽屉 |
| `Ctrl + T` | 新建远程主机连接（支持 SSH / RDP） |
| `Ctrl + W` | 关闭当前激活会话标签页 |
| `Ctrl + Q` | 退出应用 |
| `Ctrl + Shift + C` / `Ctrl + C`（有选区） | 复制终端选中文本 |
| `Ctrl + Shift + V` / `Ctrl + V`（非交替屏） | 粘贴剪贴板内容到终端 |
| 终端右键 | 有选区时复制并清除选区；无选区时直接粘贴 |
| 左侧主机行右键 / `⋮` | 编辑主机、连接/重连、复制 SSH/RDP 命令、删除主机 |
| 右侧 SFTP 行 / 空白处右键 | 下载、终端进入此目录、复制/剪切/粘贴、重命名、权限设置、新建、删除 |
| 拖入本地文件到 SFTP 面板 | 直接流式上传至当前远端目录 |

---

## 进阶文档

- [系统架构设计书（ARCHITECTURE.md）](docs/ARCHITECTURE.md)
- [演进路线图（ROADMAP.md）](docs/ROADMAP.md)

## 许可证

本项目采用 **Apache-2.0 OR MIT** 双许可协议开源。
