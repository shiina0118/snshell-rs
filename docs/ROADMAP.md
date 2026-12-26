# SnShell-RS 研发里程碑与迭代路线图

## Phase 0 — 立项与架构原型基线（当前已完成）

- [x] 建立 `D:\snshell-rs` Cargo Workspace 七层解耦工程结构（Edition 2024）
- [x] 打通纯 Rust 编译链路（`gpui-kit 1.1.0` + `nordisk-russh` + `alacritty_terminal` + `portable-pty`）
- [x] 完成主机资产、会话状态、SFTP 目录/传输队列、无 Agent `/proc` 解析核心模型与单元测试
- [x] 交付可编译运行的 FinalShell 经典四区联动 GPUI Kit 桌面工作台原型窗口（支持可拖拽分屏、多标签管理、动态遥测仪表盘、终端交互与 SFTP 路径跟随、暗色/浅色主题切换）

---

## Phase 1 — 真实终端与 SSH 核心闭环（已完成）

- [x] **高对比度清晰色板与 CJK 字号重调**：升级为 WCAG AA/AAA 级高对比 Arc 悬浮圆角画布色板（`13px~14px` 清晰字号与鲜明激活胶囊边框）
- [x] **真实 GPUI × `alacritty_terminal` VTE 字符网格渲染器**：支持 24-bit TrueColor / 256 色 / ANSI 高对比色表、粗体与反色、实时块状光标、10,000 行鼠标滚轮历史回溯、全套 VT 按键映射（方向键/`APP_CURSOR`、`Ctrl+C/D/L/Z`、Tab 补全、Bracketed Paste 剪贴板粘贴）
- [x] **本地真实 Windows ConPTY 终端闭环**：启动即直连本地真实 `powershell.exe`（`portable-pty` 独立读写线程 + 30ms 按需脏帧唤醒，空闲零重绘）
- [x] **远程真实 `russh` SSHv2 异步连接与 `/proc` 实时采集闭环**：支持密码与私钥认证、同连接复用后台 `REMOTE_PROBE_SCRIPT` 探针定时采集远端 CPU/内存/负载/网卡上下行/磁盘微指标，以及可视化「新建 / 编辑 SSH 主机」弹窗与 `.snshell/config.json` 本地持久化

---

## Phase 2 — 完整 SFTP 文件操作与实时监控上线（v0.3）

1. **SFTP v3 协议完整对接**
   - 接入 `russh-sftp` 异步客户端，实现远端目录懒加载、新建/重命名/删除/chmod 权限编辑、右键菜单（`PopupMenu`）及本地资源管理器拖拽上传。
   - 实现断点续传与多并发流控传输队列，支持大目录打包或并发队列限速。
   - 支持点击远端小体积配置文件（如 `nginx.conf`、`*.env`）直接在内置 `gpui_kit::component::input::Editor` 标签页高亮编辑并保存回传。
2. **无 Agent 真实服务器监控闭环**
   - 对接后台 `MonitorExecProbe` 通道定时拉取远端 `/proc` 数据，补充 `/proc/net/dev` 字节速率差分计算、TCP 连接状态统计（`ESTABLISHED` / `TIME_WAIT`）以及磁盘 IOPS 展示。
   - 利用 `gpui_kit::component::chart` / `plot` 绘制平滑双轴历史面积图。

---

## Phase 3 — 高级运维生产力套件（v0.4 ~ v1.0）

1. **SSH 隧道与跳板机可视化编排**
   - 多级 ProxyJump 跳板链路连接支持。
   - 可视化端口转发管理器（本地 `-L`、远端 `-R`、动态 SOCKS5 `-D`），实时展示活跃连接数与流量统计。
2. **多机广播与快捷命令中心**
   - 支持对多个打开的集群标签页开启「同步输入广播（Broadcast Input）」，一次输入多机同步执行。
   - 支持变量占位符的快捷命令模板库导入/导出。
3. **跨平台打包与性能基准**
   - Windows（MSI / Portable `.exe`）、macOS（Universal `.dmg`）、Linux（AppImage / `.deb`）自动化构建流水线。
   - 设定严格性能红线：空载启动时间 `< 150ms`，单会话（含实时监控 + SFTP）常驻内存 `< 45MB`。
