# SnShell-RS

基于 **Rust (Edition 2024)** 与 **GPUI Kit (`gpui-kit 1.1`)** 构建的新一代跨平台 GPU 加速 SSH 终端、SFTP 文件管理与无 Agent 服务器实时监控工作台 —— 用原生性能与极低内存占用重塑 **FinalShell** 经典体验。

---

## 核心定位与设计哲学（Arc 极简悬浮画布）

传统运维客户端（如 FinalShell）采用过时的「多栏重边框堆叠 + 大面积常驻仪表盘」布局，严重挤压终端主视野并造成视觉疲劳。`snshell-rs` 彻底摒弃繁杂网格线，改用 **Arc 风格双层柔和底色 + 悬浮圆角主画布** 的现代极简设计：

1. **顶栏融合式胶囊标签（Fusion Pill Tabs）**：在一体化无边框标题栏中直接承载会话胶囊标签、状态微圆点与新建入口，消除传统双层顶栏的高度浪费。
2. **无分割线悬浮主机栏（`Ctrl+B` 一键沉浸）**：左侧主机树直接呼吸于外层柔和画布之上，配备无边框半透明即时搜索胶囊与单行极简主机项；按下 `Ctrl+B` 即可完全收起，进入 100% 纯粹全屏悬浮终端。
3. **纯粹终端画布与内联无框输入**：主区域为带 `13px` 圆角与微光描边的独立悬浮终端画布，底部采用无框内联 `❯` 命令行输入；快捷命令默认隐藏，按需点击「快捷指令」轻量展开。
4. **按需滑出的轻量 SFTP 面板（`Ctrl+E`）**：默认完全隐藏、不占一寸终端空间；点击顶栏文件夹图标或按 `Ctrl+E` 从右侧平滑呼出单栏远程目录列表，支持终端 `cd` 路径自动跟随与极简传输进度条。
5. **极简底栏微指标（Micro-Telemetry）**：彻底去除浮夸的大型环形表盘，在底栏以 `24px` 低对比度等宽数字静默展示实时 `/proc` 指标（`CPU` · `MEM` · `LOAD` · `↓/↑ 网速` · `DISK`），仅在高负载时温和变色提醒。

---

## 工程结构（Cargo Workspace）

```text
D:\snshell-rs
├── Cargo.toml                  # Workspace 根配置与统一依赖版本管理
├── docs/
│   ├── ARCHITECTURE.md         # 分层架构、SSH 多路复用通道与 GPUI 线程模型设计
│   └── ROADMAP.md              # Phase 1 ~ Phase 4 演进路线图与验收标准
└── crates/
    ├── snshell-core/           # 核心领域模型：主机资产、认证策略、隧道规则、会话与配置协议
    ├── snshell-ssh/            # SSH 异步传输层：基于 nordisk-russh (纯 RustCrypto) 的多通道复用与隧道管理
    ├── snshell-sftp/           # SFTP 远程文件系统模型、POSIX 路径解析、路径跟随与传输任务队列
    ├── snshell-terminal/       # 终端仿真层：alacritty_terminal 网格配置、portable-pty 本地终端与命令缓冲
    ├── snshell-monitor/        # 服务器监控层：无 Agent /proc 采集脚本、指标差分解析器与遥测快照模型
    ├── snshell-ui/             # GPUI Kit 视图层：FinalShell 风格可拖拽分屏四区联动桌面工作台
    └── snshell-app/            # 桌面应用入口二进制 (bin: snshell)
```

---

## 快速编译与运行

> 本工程默认选用 **100% 纯 Rust 编译依赖栈**（采用 `nordisk-russh` 纯 RustCrypto 后端替代需要 CMake/NASM 的 `aws-lc-rs`/`ring`），在 Windows `x86_64-pc-windows-gnu` 或 `x86_64-pc-windows-msvc` 下均可开箱直接编译，无需额外配置外部 C/C++ 编译链。

```powershell
cd D:\snshell-rs

# 方式一：使用内置一键启动脚本（自动挂载 rustup GNU self-contained/dlltool 工具链路径）
.\run.ps1          # 编译并启动 GPUI Kit 桌面工作台窗口
.\run.ps1 test     # 运行全工作区单元测试
.\run.ps1 release  # 构建 Release 高性能可执行程序

# 方式二：直接使用 Cargo 命令（若使用 x86_64-pc-windows-gnu，请确保 dlltool.exe 所在目录在 PATH 中）
cargo test --workspace
cargo run -p snshell-app
```

---

## 快捷键与极简交互指南

- **`Ctrl + B`**：显隐左侧悬浮主机列表（一键切换沉浸全屏圆角终端）
- **`Ctrl + E`**：按需呼出 / 收起右侧轻量 SFTP 远程文件抽屉（开启「跟随中」后，终端执行 `cd /var/log` 或 `cd /etc/nginx` 将自动联动跳转）
- **`Ctrl + T`**：新建本地 PowerShell 终端会话标签
- **`Ctrl + W`**：关闭当前激活会话标签
- **`Ctrl + Q`**：退出应用
- **顶栏右上角图标**：一键切换 SFTP 抽屉、切换 **深邃黑曜石（Dark） / 柔和雾白（Light）** 双层悬浮画布主题。
