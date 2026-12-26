use std::{sync::Arc, time::Duration};

use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Selectable as _, Sizable as _, Theme, ThemeMode, TitleBar,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{InputEvent, InputState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use snshell_core::{
    AppConfig, AuthMethod, ConnectionState, HostProfile, SessionDescriptor, SessionId, SessionKind,
    ThemePreference,
};
use snshell_monitor::ServerSnapshot;
use snshell_sftp::{RemoteEntry, TransferQueue, TransferStatus, VirtualRemoteFs};
use snshell_ssh::{LiveSshSession, TunnelRegistry};
use snshell_terminal::{
    LiveLocalPtySession, LocalShellFlavor, SharedTerminalState, TerminalRenderSnapshot,
};

use crate::{
    host_form::{HostEditorModal, render_host_editor_modal},
    host_panel::render_host_panel,
    monitor_panel::render_micro_status_bar,
    palette::ArcPalette,
    sftp_panel::render_sftp_drawer,
    terminal_view::render_terminal_pane,
};

actions!(
    snshell_workbench,
    [
        ToggleHostSidebar,
        ToggleSftpDrawer,
        NewLocalTab,
        CloseActiveTab
    ]
);

/// Concrete session execution backend backing a workbench tab.
pub enum SessionBackend {
    /// Real local Windows ConPTY process (`powershell.exe` / `cmd.exe` / `wsl.exe`).
    LocalPty(LiveLocalPtySession),
    /// Real async `russh` SSHv2 multiplexed PTY + `/proc` telemetry session.
    LiveSsh {
        host_id: String,
        session: LiveSshSession,
    },
    /// Built-in sample showcase host (`is_demo = true`) until user saves real SSH credentials.
    DemoSandbox {
        host_id: String,
        term: Arc<SharedTerminalState>,
        line_buf: String,
        demo_snapshot: ServerSnapshot,
    },
}

/// Per-tab runtime state combining live VTE terminal, SFTP, SSH Tunnels, and telemetry.
pub struct SessionTabState {
    pub descriptor: SessionDescriptor,
    pub backend: SessionBackend,
    pub sftp_dir: String,
    pub sftp_entries: Vec<RemoteEntry>,
    pub tunnels: TunnelRegistry,
    pub last_rendered_rev: u64,
}

impl SessionTabState {
    pub fn spawn_local_powershell(index: usize) -> Self {
        let title = if index == 1 {
            "本地 PowerShell".to_string()
        } else {
            format!("本地 PowerShell #{index}")
        };

        let backend = match LiveLocalPtySession::spawn(LocalShellFlavor::PowerShell, 118, 30) {
            Ok(pty) => SessionBackend::LocalPty(pty),
            Err(err) => {
                let fallback = SharedTerminalState::new(118, 30);
                let _ = fallback.ingest(
                    format!("\x1b[1;31m启动本地 ConPTY 失败: {err}\x1b[0m\r\n").as_bytes(),
                );
                SessionBackend::DemoSandbox {
                    host_id: String::new(),
                    term: fallback,
                    line_buf: String::new(),
                    demo_snapshot: ServerSnapshot::demo_for_host("local", "127.0.0.1", "Windows", 0),
                }
            }
        };

        Self {
            descriptor: SessionDescriptor {
                id: SessionId::new(),
                title,
                subtitle: "Windows PowerShell · 本地真实 ConPTY 终端".into(),
                kind: SessionKind::LocalShell {
                    shell_name: "powershell.exe".into(),
                },
                state: ConnectionState::Connected { latency_ms: 1 },
                follow_terminal_cwd: false,
                current_dir: "D:\\snshell-rs".into(),
            },
            backend,
            sftp_dir: "/".into(),
            sftp_entries: VirtualRemoteFs::list_dir("/"),
            tunnels: TunnelRegistry::default(),
            last_rendered_rev: 0,
        }
    }

    pub fn from_host(host: &HostProfile, tick: u64) -> Self {
        let initial_dir = host.default_remote_dir.clone();
        let sftp_entries = VirtualRemoteFs::list_dir(&initial_dir);

        if !host.is_demo {
            let live = LiveSshSession::connect(host.clone(), 118, 30);
            return Self {
                descriptor: SessionDescriptor {
                    id: SessionId::new(),
                    title: host.name.clone(),
                    subtitle: format!("{} · 真实 SSHv2 会话", host.endpoint()),
                    kind: SessionKind::SshRemote {
                        host_id: host.id.clone(),
                    },
                    state: ConnectionState::Connecting,
                    follow_terminal_cwd: true,
                    current_dir: initial_dir.clone(),
                },
                backend: SessionBackend::LiveSsh {
                    host_id: host.id.clone(),
                    session: live,
                },
                sftp_dir: initial_dir,
                sftp_entries,
                tunnels: TunnelRegistry::from_rules(&host.tunnels),
                last_rendered_rev: 0,
            };
        }

        // Sample demo host with crisp ANSI VTE greeting + interactive sandbox echo
        let term = SharedTerminalState::new(118, 30);
        let banner = format!(
            "\x1b[1;36m● {}\x1b[0m ({}) · {}\r\n\
             \x1b[90m当前为内置示例主机沙箱。点击右上角「填写凭据并真实连接」或左侧 `+` 号即可发起真实 russh SSH 连接。\x1b[0m\r\n\r\n\
             \x1b[1;32m{}@{}\x1b[0m:\x1b[1;34m{}\x1b[0m# ",
            host.name,
            host.endpoint(),
            host.os_hint,
            host.username,
            host.name,
            initial_dir
        );
        let _ = term.ingest(banner.as_bytes());
        let demo_snapshot =
            ServerSnapshot::demo_for_host(&host.name, &host.host, &host.os_hint, tick);

        Self {
            descriptor: SessionDescriptor {
                id: SessionId::new(),
                title: host.name.clone(),
                subtitle: format!("{} · {} (示例沙箱)", host.endpoint(), host.os_hint),
                kind: SessionKind::SshRemote {
                    host_id: host.id.clone(),
                },
                state: ConnectionState::Connected { latency_ms: 9 },
                follow_terminal_cwd: true,
                current_dir: initial_dir.clone(),
            },
            backend: SessionBackend::DemoSandbox {
                host_id: host.id.clone(),
                term,
                line_buf: String::new(),
                demo_snapshot,
            },
            sftp_dir: initial_dir,
            sftp_entries,
            tunnels: TunnelRegistry::from_rules(&host.tunnels),
            last_rendered_rev: 0,
        }
    }

    pub fn shared_terminal(&self) -> &Arc<SharedTerminalState> {
        match &self.backend {
            SessionBackend::LocalPty(pty) => &pty.shared,
            SessionBackend::LiveSsh { session, .. } => &session.terminal,
            SessionBackend::DemoSandbox { term, .. } => term,
        }
    }

    pub fn app_cursor_mode(&self) -> bool {
        self.shared_terminal()
            .engine
            .lock()
            .map(|e| e.app_cursor_mode())
            .unwrap_or(false)
    }

    pub fn bracketed_paste_mode(&self) -> bool {
        self.shared_terminal()
            .engine
            .lock()
            .map(|e| e.bracketed_paste_mode())
            .unwrap_or(false)
    }

    pub fn render_vte_snapshot(&self, is_dark: bool) -> TerminalRenderSnapshot {
        self.shared_terminal()
            .engine
            .lock()
            .map(|e| e.snapshot(is_dark))
            .unwrap_or_else(|_| TerminalRenderSnapshot {
                rows: Vec::new(),
                display_offset: 0,
                title: None,
                detected_cwd: None,
            })
    }

    pub fn current_connection_state(&self) -> ConnectionState {
        match &self.backend {
            SessionBackend::LocalPty(pty) => {
                if pty.shared.exited.load(std::sync::atomic::Ordering::Acquire) {
                    ConnectionState::Disconnected
                } else {
                    ConnectionState::Connected { latency_ms: 1 }
                }
            }
            SessionBackend::LiveSsh { session, .. } => session.current_state(),
            SessionBackend::DemoSandbox { .. } => self.descriptor.state.clone(),
        }
    }

    pub fn current_snapshot(&self) -> Option<ServerSnapshot> {
        match &self.backend {
            SessionBackend::LocalPty(_) => None,
            SessionBackend::LiveSsh { session, .. } => session.latest_snapshot(),
            SessionBackend::DemoSandbox { demo_snapshot, .. } => Some(demo_snapshot.clone()),
        }
    }

    pub fn transport_summary(&self) -> &'static str {
        match &self.backend {
            SessionBackend::LocalPty(_) => "· Windows ConPTY (portable-pty + alacritty VTE)",
            SessionBackend::LiveSsh { .. } => "· SSHv2 ChaCha20-Poly1305 (nordisk-russh)",
            SessionBackend::DemoSandbox { .. } => "· 示例沙箱 (点击右上角填写凭据可连真实服务器)",
        }
    }

    pub fn send_input(&mut self, bytes: &[u8]) -> Option<String> {
        match &mut self.backend {
            SessionBackend::LocalPty(pty) => {
                pty.write_input(bytes);
                None
            }
            SessionBackend::LiveSsh { session, .. } => {
                session.write_input(bytes);
                None
            }
            SessionBackend::DemoSandbox { term, line_buf, .. } => {
                let mut changed_cwd = None;
                for &b in bytes {
                    match b {
                        b'\r' | b'\n' => {
                            let cmd = line_buf.trim().to_string();
                            line_buf.clear();
                            let _ = term.ingest(b"\r\n");
                            if cmd == "clear" {
                                let _ = term.ingest(b"\x1b[2J\x1b[H");
                            } else if let Some(rest) = cmd.strip_prefix("cd ") {
                                let next = snshell_sftp::resolve_posix_path(&self.sftp_dir, rest);
                                self.descriptor.current_dir = next.clone();
                                changed_cwd = Some(next);
                            } else if cmd == "ls" || cmd == "ls -la" || cmd == "ll" {
                                let _ = term.ingest(
                                    b"\x1b[1;34mconf.d\x1b[0m  \x1b[1;34mssl\x1b[0m  nginx.conf  proxy_params\r\n",
                                );
                            } else if !cmd.is_empty() {
                                let msg = format!(
                                    "\x1b[90m[沙箱回显] `{cmd}` — 填写服务器真实密码/私钥后将在远端 PTY 执行\x1b[0m\r\n"
                                );
                                let _ = term.ingest(msg.as_bytes());
                            }
                            let prompt = format!(
                                "\x1b[1;32mroot@{}\x1b[0m:\x1b[1;34m{}\x1b[0m# ",
                                self.descriptor.title, self.descriptor.current_dir
                            );
                            let _ = term.ingest(prompt.as_bytes());
                        }
                        0x7f | 0x08 => {
                            if line_buf.pop().is_some() {
                                let _ = term.ingest(b"\x08 \x08");
                            }
                        }
                        0x03 => {
                            line_buf.clear();
                            let prompt = format!(
                                "^C\r\n\x1b[1;32mroot@{}\x1b[0m:\x1b[1;34m{}\x1b[0m# ",
                                self.descriptor.title, self.descriptor.current_dir
                            );
                            let _ = term.ingest(prompt.as_bytes());
                        }
                        ch if ch >= 0x20 => {
                            line_buf.push(ch as char);
                            let _ = term.ingest(&[ch]);
                        }
                        _ => {}
                    }
                }
                changed_cwd
            }
        }
    }
}

/// Root GPUI Kit Workbench View (Phase 1: Live ConPTY + Live russh SSHv2 + High-Contrast Arc UI).
pub struct SnShellWorkbench {
    pub config: AppConfig,
    pub tabs: Vec<SessionTabState>,
    pub active_tab_ix: usize,
    pub sample_tick: u64,
    pub local_tab_seq: usize,
    pub transfer_queue: TransferQueue,
    pub host_search_input: Entity<InputState>,
    pub host_filter_query: String,
    pub terminal_focus: FocusHandle,
    pub host_modal: Option<HostEditorModal>,
    _subscriptions: Vec<Subscription>,
    _frame_pump_task: Task<()>,
    _telemetry_task: Task<()>,
}

impl SnShellWorkbench {
    pub fn new(config: AppConfig, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let host_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("搜索主机或 IP..."));
        let terminal_focus = cx.focus_handle();
        terminal_focus.focus(window, cx);

        let search_sub = cx.subscribe(&host_search_input, |this, input, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.host_filter_query = input.read(cx).value().trim().to_string();
                cx.notify();
            }
        });

        // Tab #1 on launch: Real live Windows PowerShell ConPTY!
        let mut tabs = vec![SessionTabState::spawn_local_powershell(1)];
        // Also open any user-configured real SSH host or first sample tab in background
        if let Some(first_host) = config.inventory.hosts.first() {
            tabs.push(SessionTabState::from_host(first_host, 0));
        }

        // High-frequency 30ms VTE dirty-revision watcher (zero redraws when terminal output is idle!)
        let frame_pump_task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(30))
                    .await;
                let alive = this.update(cx, |this, cx| {
                    this.poll_live_terminal_updates(cx);
                });
                if alive.is_err() {
                    break;
                }
            }
        });

        let telemetry_task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(2500))
                    .await;
                if this
                    .update(cx, |this, cx| {
                        this.refresh_telemetry_tick(cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        });

        Self {
            config,
            tabs,
            active_tab_ix: 0,
            sample_tick: 0,
            local_tab_seq: 1,
            transfer_queue: TransferQueue::sample_queue(),
            host_search_input,
            host_filter_query: String::new(),
            terminal_focus,
            host_modal: None,
            _subscriptions: vec![search_sub],
            _frame_pump_task: frame_pump_task,
            _telemetry_task: telemetry_task,
        }
    }

    pub fn active_tab(&self) -> Option<&SessionTabState> {
        self.tabs.get(self.active_tab_ix)
    }

    fn poll_live_terminal_updates(&mut self, cx: &mut Context<Self>) {
        let mut dirty = false;
        for tab in &mut self.tabs {
            let rev = tab.shared_terminal().current_revision();
            if rev != tab.last_rendered_rev {
                tab.last_rendered_rev = rev;
                dirty = true;

                // Sync remote shell OSC-7 / prompt title CWD changes into SFTP Path Follow
                if tab.descriptor.follow_terminal_cwd {
                    let detected = tab
                        .shared_terminal()
                        .engine
                        .lock()
                        .ok()
                        .and_then(|eng| eng.snapshot(true).detected_cwd);
                    if let Some(snap_cwd) = detected
                        && snap_cwd != tab.sftp_dir
                    {
                        tab.sftp_dir = snap_cwd.clone();
                        tab.descriptor.current_dir = snap_cwd;
                        tab.sftp_entries = VirtualRemoteFs::list_dir(&tab.sftp_dir);
                    }
                }
            }

            let latest_state = tab.current_connection_state();
            if latest_state != tab.descriptor.state {
                tab.descriptor.state = latest_state;
                dirty = true;
            }
        }
        if dirty {
            cx.notify();
        }
    }

    pub fn send_bytes_to_active_tab(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.get_mut(self.active_tab_ix) {
            if let Some(new_cwd) = tab.send_input(bytes)
                && tab.descriptor.follow_terminal_cwd
            {
                tab.sftp_dir = new_cwd.clone();
                tab.sftp_entries = VirtualRemoteFs::list_dir(&new_cwd);
            }
            cx.notify();
        }
    }

    pub fn paste_from_clipboard(&mut self, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };
        if text.is_empty() {
            return;
        }
        let bracketed = self
            .active_tab()
            .map(|t| t.bracketed_paste_mode())
            .unwrap_or(false);
        if bracketed {
            let mut payload = Vec::with_capacity(text.len() + 12);
            payload.extend_from_slice(b"\x1b[200~");
            payload.extend_from_slice(text.as_bytes());
            payload.extend_from_slice(b"\x1b[201~");
            self.send_bytes_to_active_tab(&payload, cx);
        } else {
            self.send_bytes_to_active_tab(text.as_bytes(), cx);
        }
    }

    pub fn scroll_active_terminal(&mut self, delta_lines: i32, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.get(self.active_tab_ix) {
            if let Ok(mut eng) = tab.shared_terminal().engine.lock() {
                eng.scroll_lines(delta_lines);
            }
            tab.shared_terminal().bump_revision();
            cx.notify();
        }
    }

    pub fn open_or_focus_host(&mut self, host_id: &str, cx: &mut Context<Self>) {
        if let Some(existing_ix) = self.tabs.iter().position(|tab| {
            matches!(&tab.descriptor.kind, SessionKind::SshRemote { host_id: id } if id == host_id)
        }) {
            self.active_tab_ix = existing_ix;
            cx.notify();
            return;
        }

        if let Some(profile) = self.config.inventory.find_host(host_id).cloned() {
            self.tabs
                .push(SessionTabState::from_host(&profile, self.sample_tick));
            self.active_tab_ix = self.tabs.len() - 1;
            cx.notify();
        }
    }

    pub fn reconnect_ssh_tab(&mut self, host_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(profile) = self.config.inventory.find_host(host_id).cloned() else {
            return;
        };
        if let Some(ix) = self.tabs.iter().position(|tab| {
            matches!(&tab.descriptor.kind, SessionKind::SshRemote { host_id: id } if id == host_id)
        }) {
            self.tabs[ix] = SessionTabState::from_host(&profile, self.sample_tick);
            self.active_tab_ix = ix;
        } else {
            self.tabs
                .push(SessionTabState::from_host(&profile, self.sample_tick));
            self.active_tab_ix = self.tabs.len() - 1;
        }
        self.terminal_focus.focus(window, cx);
        cx.notify();
    }

    pub fn open_new_host_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let default_grp = self
            .config
            .inventory
            .groups
            .first()
            .map(|g| g.id.clone())
            .unwrap_or_else(|| "grp-prod".into());
        let modal = HostEditorModal::new_blank(default_grp, window, cx);
        let focus = modal.host_input.read(cx).focus_handle(cx);
        focus.focus(window, cx);
        self.host_modal = Some(modal);
        cx.notify();
    }

    pub fn open_edit_host_modal(
        &mut self,
        host_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(profile) = self.config.inventory.find_host(host_id).cloned() {
            let modal = HostEditorModal::from_existing(&profile, window, cx);
            let focus = modal.secret_input.read(cx).focus_handle(cx);
            focus.focus(window, cx);
            self.host_modal = Some(modal);
            cx.notify();
        }
    }

    pub fn close_host_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.host_modal = None;
        self.terminal_focus.focus(window, cx);
        cx.notify();
    }

    pub fn save_host_modal_and_connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(modal) = &mut self.host_modal else {
            return;
        };

        let host_addr = modal.host_input.read(cx).value().trim().to_string();
        if host_addr.is_empty() {
            modal.validation_error = Some("请填写服务器 IP 或域名".into());
            cx.notify();
            return;
        }

        let port: u16 = modal
            .port_input
            .read(cx)
            .value()
            .trim()
            .parse()
            .unwrap_or(22);
        let username = {
            let u = modal.user_input.read(cx).value().trim().to_string();
            if u.is_empty() { "root".into() } else { u }
        };
        let display_name = {
            let n = modal.name_input.read(cx).value().trim().to_string();
            if n.is_empty() { host_addr.clone() } else { n }
        };
        let remote_dir = {
            let d = modal.remote_dir_input.read(cx).value().trim().to_string();
            if d.is_empty() { "/root".into() } else { d }
        };
        let secret = modal.secret_input.read(cx).value().to_string();
        if secret.trim().is_empty() {
            modal.validation_error = Some(if modal.use_private_key {
                "请填写私钥文件路径".into()
            } else {
                "请填写 SSH 登录密码".into()
            });
            cx.notify();
            return;
        }

        let auth = if modal.use_private_key {
            AuthMethod::PrivateKey {
                key_path: secret.trim().to_string(),
                passphrase: None,
            }
        } else {
            AuthMethod::Password {
                password: secret,
                remember: true,
            }
        };

        let id = modal
            .editing_id
            .clone()
            .unwrap_or_else(|| format!("host-{}", SessionId::new().0));
        let group_id = modal.group_id.clone();

        let existing_tunnels = self
            .config
            .inventory
            .find_host(&id)
            .map(|h| h.tunnels.clone())
            .unwrap_or_default();

        let profile = HostProfile {
            id: id.clone(),
            group_id,
            name: display_name,
            host: host_addr,
            port,
            username,
            os_hint: "Linux SSH".into(),
            region_tag: "Live".into(),
            auth,
            jump_host_id: None,
            default_remote_dir: remote_dir,
            favorite: true,
            is_demo: false,
            tunnels: existing_tunnels,
        };

        self.config.inventory.upsert_host(profile);
        let _ = self.config.save_default();
        self.host_modal = None;
        self.reconnect_ssh_tab(&id, window, cx);
    }

    pub fn delete_host(&mut self, host_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.config.inventory.remove_host(host_id);
        let _ = self.config.save_default();
        self.host_modal = None;
        if let Some(ix) = self.tabs.iter().position(|tab| {
            matches!(&tab.descriptor.kind, SessionKind::SshRemote { host_id: id } if id == host_id)
        }) && self.tabs.len() > 1
        {
            self.close_tab_at(ix, cx);
        }
        self.terminal_focus.focus(window, cx);
        cx.notify();
    }

    pub fn open_local_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.local_tab_seq += 1;
        self.tabs
            .push(SessionTabState::spawn_local_powershell(self.local_tab_seq));
        self.active_tab_ix = self.tabs.len() - 1;
        self.terminal_focus.focus(window, cx);
        cx.notify();
    }

    pub fn close_tab_at(&mut self, ix: usize, cx: &mut Context<Self>) {
        if self.tabs.len() <= 1 || ix >= self.tabs.len() {
            return;
        }
        self.tabs.remove(ix);
        if self.active_tab_ix >= self.tabs.len() {
            self.active_tab_ix = self.tabs.len() - 1;
        } else if ix < self.active_tab_ix {
            self.active_tab_ix -= 1;
        }
        cx.notify();
    }

    pub fn toggle_group(&mut self, group_id: &str, cx: &mut Context<Self>) {
        if let Some(grp) = self
            .config
            .inventory
            .groups
            .iter_mut()
            .find(|g| g.id == group_id)
        {
            grp.expanded = !grp.expanded;
            cx.notify();
        }
    }

    pub fn navigate_sftp(&mut self, path: String, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.get_mut(self.active_tab_ix) {
            tab.sftp_dir = path.clone();
            tab.sftp_entries = VirtualRemoteFs::list_dir(&path);
            cx.notify();
        }
    }

    pub fn toggle_path_follow(&mut self, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.get_mut(self.active_tab_ix) {
            tab.descriptor.follow_terminal_cwd = !tab.descriptor.follow_terminal_cwd;
            cx.notify();
        }
    }

    pub fn download_remote_file(
        &mut self,
        file_name: String,
        remote_path: String,
        size_bytes: u64,
        cx: &mut Context<Self>,
    ) {
        self.transfer_queue
            .enqueue_download(&file_name, &remote_path, size_bytes);
        cx.notify();
    }

    pub fn refresh_telemetry_tick(&mut self, cx: &mut Context<Self>) {
        self.sample_tick = self.sample_tick.wrapping_add(1);
        let tick = self.sample_tick;
        let inventory = &self.config.inventory;

        for tab in &mut self.tabs {
            if let SessionBackend::DemoSandbox {
                host_id,
                demo_snapshot,
                ..
            } = &mut tab.backend
                && let Some(host) = inventory.find_host(host_id)
            {
                *demo_snapshot =
                    ServerSnapshot::demo_for_host(&host.name, &host.host, &host.os_hint, tick);
            }
        }
        self.transfer_queue.advance_active();
        cx.notify();
    }

    pub fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next_mode = if cx.theme().is_dark() {
            self.config.theme = ThemePreference::Light;
            ThemeMode::Light
        } else {
            self.config.theme = ThemePreference::Dark;
            ThemeMode::Dark
        };
        Theme::change(next_mode, Some(window), cx);
        let _ = self.config.save_default();
        cx.notify();
    }
}

impl Render for SnShellWorkbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = ArcPalette::for_theme(is_dark);

        let show_hosts = self.config.layout.show_host_sidebar;
        let show_sftp = self.config.layout.show_sftp_panel;
        let show_metrics = self.config.layout.show_bottom_metrics;
        let can_close = self.tabs.len() > 1;
        let has_active_xfer = self
            .transfer_queue
            .items()
            .iter()
            .any(|i| i.status == TransferStatus::Transferring);

        // High-contrast Fusion Pill Tabs in Top Bar (`13px`)
        let pill_tabs: Vec<AnyElement> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(ix, tab)| {
                let selected = ix == self.active_tab_ix;
                let state = tab.current_connection_state();
                let dot_color = if !state.is_online() && !state.is_connecting() {
                    pal.danger
                } else {
                    match tab.descriptor.kind {
                        SessionKind::SshRemote { .. } => pal.emerald,
                        SessionKind::LocalShell { .. } => pal.accent,
                    }
                };

                h_flex()
                    .id(SharedString::from(format!("arc-pill-tab-{ix}")))
                    .cursor_pointer()
                    .h(px(28.))
                    .pl_2p5()
                    .pr(if can_close { px(6.) } else { px(10.) })
                    .rounded(px(7.))
                    .border_1()
                    .border_color(if selected {
                        pal.pill_active_border
                    } else {
                        gpui_kit::transparent_white()
                    })
                    .items_center()
                    .gap_1p5()
                    .when(selected, |this| this.bg(pal.pill_active))
                    .when(!selected, |this| {
                        this.hover(move |s| s.bg(pal.pill_hover))
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.active_tab_ix = ix;
                        this.terminal_focus.focus(window, cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .w(px(6.5))
                            .h(px(6.5))
                            .rounded(px(99.))
                            .bg(dot_color),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if selected {
                                pal.ink_primary
                            } else {
                                pal.ink_secondary
                            })
                            .child(tab.descriptor.title.clone()),
                    )
                    .when(can_close, |this| {
                        this.child(
                            div()
                                .id(SharedString::from(format!("arc-tab-close-{ix}")))
                                .w(px(18.))
                                .h(px(18.))
                                .rounded(px(4.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(move |s| s.bg(pal.pill_hover))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.close_tab_at(ix, cx);
                                }))
                                .child(
                                    Icon::new(IconName::Close)
                                        .size(px(11.))
                                        .text_color(pal.ink_secondary),
                                ),
                        )
                    })
                    .into_any_element()
            })
            .collect();

        let top_bar = TitleBar::new().bg(pal.shell_bg).border_b_0().child(
            h_flex()
                .w_full()
                .pr_2()
                .justify_between()
                .items_center()
                .child(
                    h_flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            Button::new("arc-btn-sidebar")
                                .xsmall()
                                .ghost()
                                .tooltip("切换主机侧栏 (Ctrl+B)")
                                .icon(if show_hosts {
                                    IconName::PanelLeftClose
                                } else {
                                    IconName::PanelLeftOpen
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.config.layout.show_host_sidebar =
                                        !this.config.layout.show_host_sidebar;
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .px_1p5()
                                .text_size(px(13.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(pal.ink_primary)
                                .child("snshell"),
                        )
                        .child(h_flex().items_center().gap_1().children(pill_tabs))
                        .child(
                            Button::new("arc-btn-new-tab")
                                .xsmall()
                                .ghost()
                                .tooltip("新建本地 PowerShell 终端 (Ctrl+T)")
                                .icon(IconName::Plus)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_local_terminal(window, cx);
                                })),
                        ),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            h_flex()
                                .items_center()
                                .child(
                                    Button::new("arc-btn-sftp-drawer")
                                        .xsmall()
                                        .ghost()
                                        .selected(show_sftp)
                                        .tooltip("SFTP 远程文件抽屉 (Ctrl+E)")
                                        .icon(if show_sftp {
                                            IconName::FolderOpen
                                        } else {
                                            IconName::Folder
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.config.layout.show_sftp_panel =
                                                !this.config.layout.show_sftp_panel;
                                            cx.notify();
                                        })),
                                )
                                .when(has_active_xfer, |this| {
                                    this.child(
                                        div()
                                            .ml(px(-5.))
                                            .mt(px(-8.))
                                            .w(px(5.5))
                                            .h(px(5.5))
                                            .rounded(px(99.))
                                            .bg(pal.accent),
                                    )
                                }),
                        )
                        .child(
                            Button::new("arc-btn-theme")
                                .xsmall()
                                .ghost()
                                .tooltip("切换明暗外观")
                                .icon(if is_dark {
                                    IconName::Sun
                                } else {
                                    IconName::Moon
                                })
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_theme(window, cx);
                                })),
                        ),
                ),
        );

        let terminal_pane = render_terminal_pane(self, pal, window, cx);
        let floating_canvas = h_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .rounded(px(13.))
            .border_1()
            .border_color(pal.canvas_ring)
            .bg(pal.canvas_bg)
            .overflow_hidden()
            .child(terminal_pane)
            .when(show_sftp, |this| {
                this.child(render_sftp_drawer(self, pal, cx))
            });

        let workspace_body = h_flex()
            .flex_1()
            .min_h_0()
            .pr_2p5()
            .when(!show_hosts, |this| this.pl_2p5())
            .when(show_hosts, |this| {
                this.child(render_host_panel(self, pal, cx))
            })
            .child(floating_canvas);

        let modal_overlay = self
            .host_modal
            .as_ref()
            .map(|modal| render_host_editor_modal(self, modal, pal, cx));

        v_flex()
            .id("snshell-arc-root")
            .relative()
            .key_context("SnShellWorkbench")
            .on_action(cx.listener(|this, _: &ToggleHostSidebar, _, cx| {
                this.config.layout.show_host_sidebar = !this.config.layout.show_host_sidebar;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleSftpDrawer, _, cx| {
                this.config.layout.show_sftp_panel = !this.config.layout.show_sftp_panel;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &NewLocalTab, window, cx| {
                this.open_local_terminal(window, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseActiveTab, _, cx| {
                let ix = this.active_tab_ix;
                this.close_tab_at(ix, cx);
            }))
            .size_full()
            .bg(pal.shell_bg)
            .text_color(pal.ink_primary)
            .when(!show_metrics, |this| this.pb_2p5())
            .child(top_bar)
            .child(workspace_body)
            .when(show_metrics, |this| {
                this.child(render_micro_status_bar(self, pal))
            })
            .when_some(modal_overlay, |this, overlay| this.child(overlay))
    }
}
