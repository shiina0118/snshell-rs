use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Theme, ThemeMode,
    h_flex,
    input::{InputEvent, InputState},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use snshell_core::{
    AppConfig, AuthMethod, ConnectionState, HostProfile, HostProtocol, QuickCommand, RdpOptions,
    RdpProcessTracker, SessionDescriptor, SessionId, SessionKind, ThemePreference,
    UNGROUPED_GROUP_ID, cleanup_rdp_artifacts, delete_rdp_credential, launch_native_rdp,
};
use snshell_monitor::ServerSnapshot;
use snshell_sftp::{
    RemoteEntry, RemoteFileKind, TransferDirection, TransferQueue, parse_octal_mode_str,
    posix_shell_quote, resolve_posix_path, validate_remote_entry_name,
};
use snshell_ssh::{LiveSshSession, SftpEvent, TunnelRegistry};
use snshell_terminal::{SharedTerminalState, TerminalRenderSnapshot};
use uuid::Uuid;

use crate::{
    group_form::{GroupEditorModal, render_group_editor_modal},
    home_view::{parse_quick_connect_spec, render_home_dashboard},
    host_form::{HostEditorModal, InlineGroupMode, render_host_editor_modal},
    host_panel::render_host_panel,
    monitor_panel::render_micro_status_bar,
    palette::ArcPalette,
    quick_command_form::{QuickCommandModal, render_quick_command_modal},
    sftp_menu::{
        SftpActionModal, SftpClipboardItem, SftpClipboardMode, SftpContextMenuState,
        SftpContextMenuTarget, render_sftp_action_modal, render_sftp_context_menu,
    },
    sftp_panel::render_sftp_drawer,
    terminal_view::{TerminalViewportMetrics, render_terminal_pane},
};

actions!(
    snshell_workbench,
    [
        ToggleHostSidebar,
        ToggleSftpDrawer,
        NewHostConnection,
        CloseActiveTab
    ]
);

/// Per-tab runtime state backed exclusively by a real `russh` SSHv2 multiplexed session.
pub struct SessionTabState {
    pub descriptor: SessionDescriptor,
    pub host_id: String,
    pub session: LiveSshSession,
    pub sftp_dir: String,
    pub sftp_entries: Vec<RemoteEntry>,
    pub sftp_loading: bool,
    pub sftp_error: Option<String>,
    pub tunnels: TunnelRegistry,
    pub last_rendered_rev: u64,
    pub last_sftp_rev: u64,
}

impl SessionTabState {
    pub fn connect_live(host: &HostProfile, cols: u16, rows: u16) -> Self {
        let initial_dir = if host.default_remote_dir.trim().is_empty() {
            "/root".to_string()
        } else {
            host.default_remote_dir.clone()
        };
        let session = LiveSshSession::connect(host.clone(), cols, rows);

        Self {
            descriptor: SessionDescriptor {
                id: SessionId::new(),
                title: host.name.clone(),
                subtitle: format!("{} · SSHv2", host.endpoint()),
                kind: SessionKind::SshRemote {
                    host_id: host.id.clone(),
                },
                state: ConnectionState::Connecting,
                follow_terminal_cwd: true,
                current_dir: initial_dir.clone(),
            },
            host_id: host.id.clone(),
            session,
            sftp_dir: initial_dir,
            sftp_entries: Vec::new(),
            sftp_loading: true,
            sftp_error: None,
            tunnels: TunnelRegistry::from_rules(&host.tunnels),
            last_rendered_rev: 0,
            last_sftp_rev: 0,
        }
    }

    pub fn shared_terminal(&self) -> &Arc<SharedTerminalState> {
        &self.session.terminal
    }

    pub fn dimensions(&self) -> (u16, u16) {
        self.shared_terminal()
            .engine
            .lock()
            .map(|e| e.dimensions())
            .unwrap_or((118, 30))
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        self.session.resize(cols, rows);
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

    pub fn alt_screen_mode(&self) -> bool {
        self.shared_terminal()
            .engine
            .lock()
            .map(|e| e.alt_screen_mode())
            .unwrap_or(false)
    }

    pub fn has_selection(&self) -> bool {
        self.shared_terminal()
            .engine
            .lock()
            .map(|e| e.has_selection())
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
                has_selection: false,
            })
    }

    pub fn current_connection_state(&self) -> ConnectionState {
        self.session.current_state()
    }

    pub fn current_snapshot(&self) -> Option<ServerSnapshot> {
        self.session.latest_snapshot()
    }

    pub fn transport_summary(&self) -> &'static str {
        "· SSHv2 ChaCha20-Poly1305 (nordisk-russh)"
    }

    pub fn send_input(&mut self, bytes: &[u8]) {
        self.session.write_input(bytes);
    }
}

/// Root GPUI Kit Workbench View (Quick-Launch Home + Live russh SSHv2 + Monochrome Arc UI).
pub struct SnShellWorkbench {
    pub config: AppConfig,
    pub tabs: Vec<SessionTabState>,
    pub active_tab_ix: Option<usize>,
    pub rdp_tracker: RdpProcessTracker,
    pub transfer_queue: TransferQueue,
    pub host_search_input: Entity<InputState>,
    pub quick_connect_input: Entity<InputState>,
    pub sftp_path_input: Entity<InputState>,
    pub pending_sftp_path_sync: Option<String>,
    pub resizing_sftp_start: Option<(f32, f32)>,
    pub host_filter_query: String,
    pub hovered_group_id: Option<String>,
    pub hovered_host_id: Option<String>,
    pub open_host_menu_id: Option<String>,
    pub confirming_delete_host_id: Option<String>,
    pub viewport_metrics: Arc<Mutex<TerminalViewportMetrics>>,
    pub is_selecting_terminal: bool,
    pub selection_origin_px: Option<Point<Pixels>>,
    pub clipboard_feedback: Option<(String, Instant)>,
    pub terminal_focus: FocusHandle,
    pub host_modal: Option<HostEditorModal>,
    pub group_modal: Option<GroupEditorModal>,
    pub quick_cmd_modal: Option<QuickCommandModal>,
    pub sftp_context_menu: Option<SftpContextMenuState>,
    pub sftp_clipboard: Option<SftpClipboardItem>,
    pub sftp_modal: Option<SftpActionModal>,
    _subscriptions: Vec<Subscription>,
    _frame_pump_task: Task<()>,
    _telemetry_task: Task<()>,
}

impl SnShellWorkbench {
    pub fn new(config: AppConfig, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let host_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("搜索主机或 IP..."));
        let quick_connect_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(
                "快速连接：输入 user@host:port、IP 或 rdp://host 后回车，例如 root@192.168.1.100",
            )
        });
        let sftp_path_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("/root (输入远端目录后回车跳转)"));
        let terminal_focus = cx.focus_handle();

        let search_sub = cx.subscribe(&host_search_input, |this, input, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.host_filter_query = input.read(cx).value().trim().to_string();
                cx.notify();
            }
        });

        let quick_sub = cx.subscribe_in(&quick_connect_input, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.trigger_quick_connect(window, cx);
            }
        });

        let sftp_path_sub =
            cx.subscribe_in(&sftp_path_input, window, |this, input, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let target = input.read(cx).value().trim().to_string();
                    if !target.is_empty() {
                        this.navigate_sftp(target, Some(window), cx);
                    }
                }
            });

        // Launch directly onto the Quick-Launch & Recent SSH Connections dashboard
        let tabs = Vec::new();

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
                    .timer(Duration::from_millis(1000))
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
            active_tab_ix: None,
            rdp_tracker: RdpProcessTracker::default(),
            transfer_queue: TransferQueue::new(),
            host_search_input,
            quick_connect_input,
            sftp_path_input,
            pending_sftp_path_sync: None,
            resizing_sftp_start: None,
            host_filter_query: String::new(),
            hovered_group_id: None,
            hovered_host_id: None,
            open_host_menu_id: None,
            confirming_delete_host_id: None,
            viewport_metrics: Arc::new(Mutex::new(TerminalViewportMetrics::default())),
            is_selecting_terminal: false,
            selection_origin_px: None,
            clipboard_feedback: None,
            terminal_focus,
            host_modal: None,
            group_modal: None,
            quick_cmd_modal: None,
            sftp_context_menu: None,
            sftp_clipboard: None,
            sftp_modal: None,
            _subscriptions: vec![search_sub, quick_sub, sftp_path_sub],
            _frame_pump_task: frame_pump_task,
            _telemetry_task: telemetry_task,
        }
    }

    pub fn active_tab(&self) -> Option<&SessionTabState> {
        self.active_tab_ix.and_then(|ix| self.tabs.get(ix))
    }

    pub fn is_host_active(&self, host_id: &str) -> bool {
        self.tabs.iter().any(|t| t.host_id == host_id) || self.rdp_tracker.is_active(host_id)
    }

    pub fn trigger_quick_connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.quick_connect_input.read(cx).value().trim().to_string();
        let Some((protocol, user, host, port)) = parse_quick_connect_spec(&raw) else {
            self.open_new_host_modal(window, cx);
            return;
        };

        // If an existing host matches protocol+host+port, open it directly!
        if let Some(existing) = self
            .config
            .inventory
            .hosts
            .iter()
            .find(|h| {
                h.protocol == protocol && h.host.eq_ignore_ascii_case(&host) && h.port == port
            })
            .cloned()
        {
            self.quick_connect_input
                .update(cx, |s, cx| s.set_value("", window, cx));
            self.open_or_focus_host(&existing.id, window, cx);
            return;
        }

        let modal = HostEditorModal::new_prefilled(
            UNGROUPED_GROUP_ID.to_string(),
            protocol,
            &user,
            &host,
            port,
            window,
            cx,
        );
        let focus = modal.password_input.read(cx).focus_handle(cx);
        self.quick_connect_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.activate_host_modal(modal, focus, window, cx);
    }

    fn poll_live_terminal_updates(&mut self, cx: &mut Context<Self>) {
        if self.tabs.is_empty() {
            return;
        }
        let mut dirty = false;
        let mut toast_to_show: Option<String> = None;
        let active_ix = self.active_tab_ix;

        for (tab_ix, tab) in self.tabs.iter_mut().enumerate() {
            let rev = tab.shared_terminal().current_revision();
            if rev != tab.last_rendered_rev {
                tab.last_rendered_rev = rev;
                dirty = true;

                // Sync remote shell OSC-7 / prompt title CWD changes into live remote SFTP directory listing
                if tab.descriptor.follow_terminal_cwd {
                    let detected = tab
                        .shared_terminal()
                        .engine
                        .lock()
                        .ok()
                        .and_then(|eng| eng.detected_cwd().map(str::to_string));
                    if let Some(snap_cwd) = detected
                        && snap_cwd != tab.sftp_dir
                    {
                        tab.sftp_dir = snap_cwd.clone();
                        tab.descriptor.current_dir = snap_cwd.clone();
                        tab.sftp_loading = true;
                        tab.sftp_error = None;
                        tab.session.request_list_dir(snap_cwd.clone());
                        if active_ix == Some(tab_ix) {
                            self.pending_sftp_path_sync = Some(snap_cwd);
                        }
                    }
                }
            }

            let sftp_rev = tab.session.sftp_revision();
            if sftp_rev != tab.last_sftp_rev {
                tab.last_sftp_rev = sftp_rev;
                for ev in tab.session.drain_sftp_events() {
                    match ev {
                        SftpEvent::DirLoaded { dir, entries } => {
                            tab.sftp_dir = dir.clone();
                            tab.descriptor.current_dir = dir.clone();
                            tab.sftp_entries = entries;
                            tab.sftp_loading = false;
                            tab.sftp_error = None;
                            if active_ix == Some(tab_ix) {
                                self.pending_sftp_path_sync = Some(dir);
                            }
                        }
                        SftpEvent::DirError { error, .. } => {
                            tab.sftp_loading = false;
                            tab.sftp_error = Some(error);
                        }
                        SftpEvent::TransferProgress {
                            id,
                            transferred_bytes,
                            total_bytes,
                            speed_mbps,
                        } => {
                            self.transfer_queue.update_progress(
                                id,
                                transferred_bytes,
                                total_bytes,
                                speed_mbps,
                            );
                        }
                        SftpEvent::TransferCompleted {
                            id,
                            direction,
                            file_name,
                            remote_dir,
                        } => {
                            self.transfer_queue.complete_transfer(id);
                            match direction {
                                TransferDirection::Upload => {
                                    if !remote_dir.is_empty() {
                                        tab.sftp_loading = true;
                                        tab.session.request_list_dir(remote_dir);
                                    }
                                    toast_to_show = Some(format!("已上传 {file_name}"));
                                }
                                TransferDirection::Download => {
                                    toast_to_show = Some(format!("已下载 {file_name}"));
                                }
                            }
                        }
                        SftpEvent::TransferFailed { id, error, .. } => {
                            self.transfer_queue.fail_transfer(id, error);
                        }
                        SftpEvent::ActionCompleted {
                            message,
                            refresh_dir,
                        } => {
                            let target_refresh = if refresh_dir.is_empty() {
                                tab.sftp_dir.clone()
                            } else {
                                refresh_dir
                            };
                            tab.sftp_loading = true;
                            tab.sftp_error = None;
                            tab.session.request_list_dir(target_refresh);
                            toast_to_show = Some(message);
                        }
                        SftpEvent::ActionFailed { error } => {
                            tab.sftp_loading = false;
                            tab.sftp_error = Some(error.clone());
                            toast_to_show = Some(error);
                        }
                    }
                    dirty = true;
                }
            }

            let latest_state = tab.current_connection_state();
            if latest_state != tab.descriptor.state {
                tab.descriptor.state = latest_state;
                dirty = true;
            }
        }
        if let Some(msg) = toast_to_show {
            self.show_clipboard_feedback(msg, cx);
        } else if dirty {
            cx.notify();
        }
    }

    pub fn current_viewport_grid_size(&self) -> (u16, u16) {
        self.viewport_metrics
            .lock()
            .map(|m| (m.cols, m.rows))
            .unwrap_or((118, 30))
    }

    pub fn apply_terminal_viewport_resize(
        &mut self,
        cols: u16,
        rows: u16,
        cx: &mut Context<Self>,
    ) {
        let mut changed = false;
        for tab in &mut self.tabs {
            if tab.dimensions() != (cols, rows) {
                tab.resize(cols, rows);
                changed = true;
            }
        }
        if changed {
            cx.notify();
        }
    }

    pub fn pixel_to_terminal_cell(&self, pos: Point<Pixels>) -> (usize, usize) {
        let metrics = self
            .viewport_metrics
            .lock()
            .map(|m| *m)
            .unwrap_or_default();
        let rel_x = (pos.x - metrics.bounds.origin.x).as_f32().max(0.0);
        let rel_y = (pos.y - metrics.bounds.origin.y).as_f32().max(0.0);
        let col = ((rel_x / metrics.cell_width.max(2.0)).floor() as usize)
            .min(metrics.cols.saturating_sub(1) as usize);
        let row = ((rel_y / metrics.cell_height.max(4.0)).floor() as usize)
            .min(metrics.rows.saturating_sub(1) as usize);
        (row, col)
    }

    pub fn active_tab_has_selection(&self) -> bool {
        self.active_tab().is_some_and(|t| t.has_selection())
    }

    pub fn begin_terminal_selection_at(
        &mut self,
        view_row: usize,
        col: usize,
        cx: &mut Context<Self>,
    ) {
        if let Some(tab) = self.active_tab() {
            let mut changed = false;
            if let Ok(mut eng) = tab.shared_terminal().engine.lock() {
                changed = eng.begin_selection(view_row, col);
            }
            if changed {
                tab.shared_terminal().bump_revision();
                cx.notify();
            }
        }
    }

    pub fn extend_terminal_selection_at(
        &mut self,
        view_row: usize,
        col: usize,
        allow_single_cell: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(tab) = self.active_tab() {
            let mut changed = false;
            if let Ok(mut eng) = tab.shared_terminal().engine.lock() {
                changed = eng.extend_selection(view_row, col, allow_single_cell);
            }
            if changed {
                tab.shared_terminal().bump_revision();
                cx.notify();
            }
        }
    }

    pub fn select_terminal_word_at(
        &mut self,
        view_row: usize,
        col: usize,
        cx: &mut Context<Self>,
    ) {
        if let Some(tab) = self.active_tab() {
            let mut changed = false;
            if let Ok(mut eng) = tab.shared_terminal().engine.lock() {
                changed = eng.select_word_at(view_row, col);
            }
            if changed {
                tab.shared_terminal().bump_revision();
                cx.notify();
            }
        }
    }

    pub fn select_terminal_line_at(&mut self, view_row: usize, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab() {
            let mut changed = false;
            if let Ok(mut eng) = tab.shared_terminal().engine.lock() {
                changed = eng.select_line_at(view_row);
            }
            if changed {
                tab.shared_terminal().bump_revision();
                cx.notify();
            }
        }
    }

    pub fn copy_terminal_selection(
        &mut self,
        clear_after: bool,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(tab) = self.active_tab() else {
            return false;
        };
        let extracted = tab.shared_terminal().engine.lock().ok().and_then(|mut eng| {
            let text = eng.selected_text();
            if text.is_some() && clear_after {
                eng.clear_selection();
            }
            text
        });
        let Some(text) = extracted else {
            return false;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        if clear_after {
            tab.shared_terminal().bump_revision();
        }
        self.show_clipboard_feedback("已复制选中内容", cx);
        true
    }

    pub fn active_clipboard_feedback(&self) -> Option<&str> {
        self.clipboard_feedback.as_ref().and_then(|(msg, ts)| {
            if ts.elapsed() < Duration::from_millis(1800) {
                Some(msg.as_str())
            } else {
                None
            }
        })
    }

    pub fn show_clipboard_feedback(&mut self, msg: impl Into<String>, cx: &mut Context<Self>) {
        let stamp = Instant::now();
        self.clipboard_feedback = Some((msg.into(), stamp));
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1850))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this
                    .clipboard_feedback
                    .as_ref()
                    .is_some_and(|(_, t)| *t == stamp)
                {
                    this.clipboard_feedback = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn clear_host_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.host_filter_query.clear();
        self.host_search_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        cx.notify();
    }

    pub fn send_bytes_to_active_tab(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        if let Some(ix) = self.active_tab_ix
            && let Some(tab) = self.tabs.get_mut(ix)
        {
            if let Ok(mut eng) = tab.shared_terminal().engine.lock()
                && eng.clear_selection()
            {
                tab.shared_terminal().bump_revision();
            }
            tab.send_input(bytes);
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
        if let Some(ix) = self.active_tab_ix
            && let Some(tab) = self.tabs.get(ix)
        {
            if let Ok(mut eng) = tab.shared_terminal().engine.lock() {
                eng.scroll_lines(delta_lines);
            }
            tab.shared_terminal().bump_revision();
            cx.notify();
        }
    }

    pub fn scroll_active_terminal_to_bottom(&mut self, cx: &mut Context<Self>) {
        if let Some(ix) = self.active_tab_ix
            && let Some(tab) = self.tabs.get(ix)
        {
            if let Ok(mut eng) = tab.shared_terminal().engine.lock() {
                eng.scroll_to_bottom();
            }
            tab.shared_terminal().bump_revision();
            cx.notify();
        }
    }

    fn connect_host_with_profile(
        &mut self,
        profile: &HostProfile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (cols, rows) = self.current_viewport_grid_size();
        if let Some(ix) = self.tabs.iter().position(|tab| tab.host_id == profile.id) {
            self.tabs[ix] = SessionTabState::connect_live(profile, cols, rows);
            self.active_tab_ix = Some(ix);
        } else {
            self.tabs
                .push(SessionTabState::connect_live(profile, cols, rows));
            self.active_tab_ix = Some(self.tabs.len() - 1);
        }
        self.config.inventory.record_recent_host(&profile.id);
        let _ = self.config.save_default();
        if let Some(tab) = self.active_tab() {
            let dir = tab.sftp_dir.clone();
            self.sftp_path_input
                .update(cx, |s, cx| s.set_value(dir, window, cx));
        }
        self.terminal_focus.focus(window, cx);
        cx.notify();
    }

    fn launch_rdp_with_profile(&mut self, profile: &HostProfile, cx: &mut Context<Self>) {
        let _ = self.rdp_tracker.poll_liveness();
        match launch_native_rdp(profile) {
            Ok(child) => {
                self.rdp_tracker.register(profile.id.clone(), child);
                self.config.inventory.record_recent_host(&profile.id);
                let _ = self.config.save_default();
                self.show_clipboard_feedback(
                    format!("已启动远程桌面「{}」", profile.name),
                    cx,
                );
            }
            Err(err) => {
                self.show_clipboard_feedback(format!("启动远程桌面失败: {err}"), cx);
            }
        }
    }

    pub fn open_or_focus_host(&mut self, host_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(profile) = self.config.inventory.find_host(host_id).cloned()
            && profile.is_rdp()
        {
            if !profile.has_usable_credentials() {
                self.open_edit_host_modal(host_id, window, cx);
                if let Some(modal) = &mut self.host_modal {
                    modal.validation_error =
                        Some("请输入 Windows 登录密码后按 Enter 启动远程桌面".into());
                }
                cx.notify();
                return;
            }
            self.launch_rdp_with_profile(&profile, cx);
            return;
        }

        if let Some(existing_ix) = self.tabs.iter().position(|tab| tab.host_id == host_id) {
            self.active_tab_ix = Some(existing_ix);
            let (cols, rows) = self.current_viewport_grid_size();
            self.tabs[existing_ix].resize(cols, rows);
            let dir = self.tabs[existing_ix].sftp_dir.clone();
            self.sftp_path_input
                .update(cx, |s, cx| s.set_value(dir, window, cx));
            self.config.inventory.record_recent_host(host_id);
            let _ = self.config.save_default();
            self.terminal_focus.focus(window, cx);
            cx.notify();
            return;
        }

        if let Some(profile) = self.config.inventory.find_host(host_id).cloned() {
            if !profile.has_usable_credentials() {
                self.open_edit_host_modal(host_id, window, cx);
                if let Some(modal) = &mut self.host_modal {
                    modal.validation_error = Some("请输入 SSH 登录密码后按 Enter 连接".into());
                }
                cx.notify();
                return;
            }
            self.connect_host_with_profile(&profile, window, cx);
        }
    }

    pub fn reconnect_ssh_tab(&mut self, host_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(profile) = self.config.inventory.find_host(host_id).cloned() else {
            return;
        };
        if profile.is_rdp() {
            self.open_or_focus_host(host_id, window, cx);
            return;
        }
        if !profile.has_usable_credentials() {
            self.open_edit_host_modal(host_id, window, cx);
            if let Some(modal) = &mut self.host_modal {
                modal.validation_error = Some("请输入 SSH 登录密码后按 Enter 重新连接".into());
            }
            cx.notify();
            return;
        }
        self.connect_host_with_profile(&profile, window, cx);
    }

    pub fn copy_host_ssh_command(&mut self, host_id: &str, cx: &mut Context<Self>) {
        if let Some(host) = self.config.inventory.find_host(host_id) {
            let (cmd, feedback) = if host.is_rdp() {
                let target = if host.port == 3389 {
                    host.host.clone()
                } else {
                    format!("{}:{}", host.host, host.port)
                };
                let cmd = if host.rdp.admin_console {
                    format!("mstsc /v:{target} /admin")
                } else {
                    format!("mstsc /v:{target}")
                };
                (cmd, "已复制 RDP 命令")
            } else {
                let cmd = if host.port == 22 {
                    format!("ssh {}@{}", host.username, host.host)
                } else {
                    format!("ssh -p {} {}@{}", host.port, host.username, host.host)
                };
                (cmd, "已复制 SSH 命令")
            };
            cx.write_to_clipboard(ClipboardItem::new_string(cmd));
            self.show_clipboard_feedback(feedback, cx);
        }
    }

    fn activate_host_modal(
        &mut self,
        mut modal: HostEditorModal,
        initial_focus: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let submit_fields = [
            modal.name_input.clone(),
            modal.host_input.clone(),
            modal.port_input.clone(),
            modal.user_input.clone(),
            modal.rdp_domain_input.clone(),
            modal.password_input.clone(),
            modal.key_path_input.clone(),
            modal.passphrase_input.clone(),
            modal.remote_dir_input.clone(),
        ];
        let mut subs = Vec::with_capacity(submit_fields.len() + 1);
        for field in &submit_fields {
            subs.push(cx.subscribe_in(field, window, |this, _, ev, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.submit_host_modal_default(window, cx);
                }
            }));
        }
        subs.push(cx.subscribe(&modal.inline_group_input, |this, _, ev, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.commit_inline_group_action(cx);
            }
        }));
        subs.push(cx.subscribe(
            &modal.group_search_input,
            |this, input, ev, cx| {
                if matches!(ev, InputEvent::Change)
                    && let Some(m) = &mut this.host_modal
                {
                    m.group_filter_query = input.read(cx).value().trim().to_string();
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &modal.group_search_input,
            window,
            |this, input, ev, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    let q = input.read(cx).value().trim().to_string();
                    this.confirm_group_dropdown_enter(&q, window, cx);
                }
            },
        ));
        modal._subscriptions = subs;

        initial_focus.focus(window, cx);
        self.group_modal = None;
        self.quick_cmd_modal = None;
        self.sftp_context_menu = None;
        self.sftp_modal = None;
        self.open_host_menu_id = None;
        self.confirming_delete_host_id = None;
        self.host_modal = Some(modal);
        cx.notify();
    }

    pub fn open_new_host_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_new_host_modal_in_group(UNGROUPED_GROUP_ID.to_string(), window, cx);
    }

    pub fn open_new_host_modal_in_group(
        &mut self,
        group_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let modal = HostEditorModal::new_blank(group_id, window, cx);
        let focus = modal.host_input.read(cx).focus_handle(cx);
        self.activate_host_modal(modal, focus, window, cx);
    }

    pub fn open_edit_host_modal(
        &mut self,
        host_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(profile) = self.config.inventory.find_host(host_id).cloned() {
            let modal = HostEditorModal::from_existing(&profile, window, cx);
            let focus = if modal.use_private_key {
                modal.key_path_input.read(cx).focus_handle(cx)
            } else {
                modal.password_input.read(cx).focus_handle(cx)
            };
            self.activate_host_modal(modal, focus, window, cx);
        }
    }

    pub fn browse_private_key_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择 SSH 私钥文件".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(selected_path) = paths.into_iter().next()
            {
                let path_str = selected_path.to_string_lossy().to_string();
                let _ = this.update_in(cx, |this, window, cx| {
                    if let Some(modal) = &mut this.host_modal {
                        modal.use_private_key = true;
                        modal.validation_error = None;
                        modal.key_path_input.update(cx, |s, cx| {
                            s.set_value(path_str, window, cx);
                        });
                        let fh = modal.passphrase_input.read(cx).focus_handle(cx);
                        fh.focus(window, cx);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub fn close_host_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.host_modal = None;
        if self.active_tab().is_some() {
            self.terminal_focus.focus(window, cx);
        }
        cx.notify();
    }

    /// Default Enter-key submission for HostEditorModal:
    /// - If editing a host that currently has an active online SSH tab (or active RDP window), update metadata without dropping/duplicating the session;
    /// - Otherwise, save and immediately initiate an SSH or native RDP connection.
    pub fn submit_host_modal_default(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_editing_live_online = self.host_modal.as_ref().is_some_and(|m| {
            let Some(hid) = m.editing_id.as_deref() else {
                return false;
            };
            if m.protocol == HostProtocol::Rdp {
                self.rdp_tracker.is_active(hid)
            } else {
                self.tabs
                    .iter()
                    .any(|t| t.host_id == hid && t.current_connection_state().is_online())
            }
        });
        self.save_host_modal(!is_editing_live_online, window, cx);
    }

    pub fn save_host_modal(
        &mut self,
        connect_after_save: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(modal) = &mut self.host_modal else {
            return;
        };

        let protocol = modal.protocol;
        let is_rdp = protocol == HostProtocol::Rdp;

        let host_addr = modal.host_input.read(cx).value().trim().to_string();
        if host_addr.is_empty() {
            modal.validation_error = Some("请填写服务器 IP 或域名".into());
            let fh = modal.host_input.read(cx).focus_handle(cx);
            fh.focus(window, cx);
            cx.notify();
            return;
        }

        let port: u16 = match modal.port_input.read(cx).value().trim().parse::<u16>() {
            Ok(p) if p > 0 => p,
            _ => {
                modal.validation_error = Some(if is_rdp {
                    "请填写有效的 RDP 端口号 (1~65535)".into()
                } else {
                    "请填写有效的 SSH 端口号 (1~65535)".into()
                });
                let fh = modal.port_input.read(cx).focus_handle(cx);
                fh.focus(window, cx);
                cx.notify();
                return;
            }
        };
        let username = {
            let u = modal.user_input.read(cx).value().trim().to_string();
            if u.is_empty() {
                protocol.default_username().to_string()
            } else {
                u
            }
        };
        let display_name = {
            let n = modal.name_input.read(cx).value().trim().to_string();
            if n.is_empty() { host_addr.clone() } else { n }
        };
        let remote_dir = if is_rdp {
            String::new()
        } else {
            let d = modal.remote_dir_input.read(cx).value().trim().to_string();
            if d.is_empty() { "/root".into() } else { d }
        };
        let rdp_options = RdpOptions {
            domain: modal.rdp_domain_input.read(cx).value().trim().to_string(),
            display_mode: modal.rdp_display_mode,
            share_clipboard: modal.rdp_share_clipboard,
            share_drives: modal.rdp_share_drives,
            admin_console: modal.rdp_admin_console,
        };

        let (persisted_auth, runtime_auth) = if !is_rdp && modal.use_private_key {
            let key_path = modal.key_path_input.read(cx).value().trim().to_string();
            if key_path.is_empty() {
                modal.validation_error = Some("请填写或浏览选择私钥文件路径".into());
                let fh = modal.key_path_input.read(cx).focus_handle(cx);
                fh.focus(window, cx);
                cx.notify();
                return;
            }
            let raw_pass = modal.passphrase_input.read(cx).value().to_string();
            let passphrase = if raw_pass.is_empty() {
                None
            } else {
                Some(raw_pass)
            };
            let auth = AuthMethod::PrivateKey {
                key_path,
                passphrase,
            };
            (auth.clone(), auth)
        } else {
            let password = modal.password_input.read(cx).value().to_string();
            if connect_after_save && password.trim().is_empty() {
                modal.validation_error = Some(if is_rdp {
                    "请填写 Windows 登录密码（若暂不连接可点「仅保存」）".into()
                } else {
                    "请填写 SSH 登录密码（若暂不连接可点「仅保存」）".into()
                });
                let fh = modal.password_input.read(cx).focus_handle(cx);
                fh.focus(window, cx);
                cx.notify();
                return;
            }
            let remember = modal.remember_password;
            let persisted = AuthMethod::Password {
                password: if remember {
                    password.clone()
                } else {
                    String::new()
                },
                remember,
            };
            let runtime = AuthMethod::Password {
                password,
                remember,
            };
            (persisted, runtime)
        };

        let remember_password = modal.remember_password;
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

        let persisted_profile = HostProfile {
            id: id.clone(),
            group_id,
            protocol,
            name: display_name,
            host: host_addr,
            port,
            username,
            os_hint: if is_rdp {
                "Windows RDP".into()
            } else {
                "Linux SSH".into()
            },
            region_tag: "Live".into(),
            auth: persisted_auth,
            jump_host_id: None,
            default_remote_dir: remote_dir,
            favorite: true,
            rdp: rdp_options,
            tunnels: existing_tunnels,
        };

        let mut runtime_profile = persisted_profile.clone();
        runtime_profile.auth = runtime_auth;

        self.config.inventory.upsert_host(persisted_profile.clone());
        let _ = self.config.save_default();
        self.host_modal = None;

        if is_rdp {
            // If this host was previously open as an SSH tab and got switched to RDP, close the stale SSH tab
            if let Some(ix) = self.tabs.iter().position(|t| t.host_id == id) {
                self.close_tab_at(ix, cx);
            }
            if !remember_password && !connect_after_save {
                delete_rdp_credential(persisted_profile.host.trim(), persisted_profile.port);
            }
        }

        if connect_after_save {
            if is_rdp {
                if self.active_tab().is_some() {
                    self.terminal_focus.focus(window, cx);
                }
                self.launch_rdp_with_profile(&runtime_profile, cx);
            } else {
                self.connect_host_with_profile(&runtime_profile, window, cx);
            }
        } else {
            // Update tab title/subtitle live in-place if this host already has an open tab
            if let Some(tab) = self.tabs.iter_mut().find(|t| t.host_id == id) {
                tab.descriptor.title = persisted_profile.name.clone();
                tab.descriptor.subtitle = format!("{} · SSHv2", persisted_profile.endpoint());
            }
            if self.active_tab().is_some() {
                self.terminal_focus.focus(window, cx);
            }
            self.show_clipboard_feedback(
                format!("已保存主机「{}」", persisted_profile.name),
                cx,
            );
        }
    }

    pub fn delete_host(&mut self, host_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let deleted_profile = self.config.inventory.find_host(host_id).cloned();
        if let Some(ref prof) = deleted_profile
            && prof.is_rdp()
        {
            cleanup_rdp_artifacts(prof);
        }
        let deleted_name = deleted_profile.map(|h| h.name);
        self.config.inventory.remove_host(host_id);
        let _ = self.config.save_default();
        self.host_modal = None;
        if self.hovered_host_id.as_deref() == Some(host_id) {
            self.hovered_host_id = None;
        }
        if self.open_host_menu_id.as_deref() == Some(host_id) {
            self.open_host_menu_id = None;
        }
        if self.confirming_delete_host_id.as_deref() == Some(host_id) {
            self.confirming_delete_host_id = None;
        }
        if let Some(ix) = self.tabs.iter().position(|tab| tab.host_id == host_id) {
            self.close_tab_at(ix, cx);
        }
        if self.active_tab().is_some() {
            self.terminal_focus.focus(window, cx);
        }
        if let Some(name) = deleted_name {
            self.show_clipboard_feedback(format!("已删除主机「{name}」"), cx);
        } else {
            cx.notify();
        }
    }

    fn activate_group_modal(
        &mut self,
        mut modal: GroupEditorModal,
        focus_name: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let sub_name = cx.subscribe_in(&modal.name_input, window, |this, _, ev, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.save_group_modal(window, cx);
            }
        });
        let sub_desc = cx.subscribe_in(&modal.desc_input, window, |this, _, ev, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.save_group_modal(window, cx);
            }
        });
        modal._subscriptions = vec![sub_name, sub_desc];

        if focus_name {
            let focus = modal.name_input.read(cx).focus_handle(cx);
            focus.focus(window, cx);
        }
        self.host_modal = None;
        self.quick_cmd_modal = None;
        self.sftp_context_menu = None;
        self.sftp_modal = None;
        self.open_host_menu_id = None;
        self.confirming_delete_host_id = None;
        self.group_modal = Some(modal);
        cx.notify();
    }

    pub fn open_new_group_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let modal = GroupEditorModal::new_blank(window, cx);
        self.activate_group_modal(modal, true, window, cx);
    }

    pub fn open_edit_group_modal(
        &mut self,
        group_id: &str,
        confirm_delete: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(grp) = self.config.inventory.find_group(group_id).cloned() {
            let modal = GroupEditorModal::from_existing(&grp, confirm_delete, window, cx);
            self.activate_group_modal(modal, !confirm_delete, window, cx);
        }
    }

    pub fn close_group_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.group_modal = None;
        if self.active_tab().is_some() {
            self.terminal_focus.focus(window, cx);
        }
        cx.notify();
    }

    pub fn save_group_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(modal) = &mut self.group_modal else {
            return;
        };

        let name = modal.name_input.read(cx).value().trim().to_string();
        if name.is_empty() {
            modal.validation_error = Some("请填写分组名称".into());
            cx.notify();
            return;
        }
        let desc = modal.desc_input.read(cx).value().trim().to_string();

        if let Some(gid) = modal.editing_id.clone() {
            self.config.inventory.rename_group(&gid, name, Some(desc));
        } else {
            self.config.inventory.create_group(name, desc);
        }
        let _ = self.config.save_default();
        self.group_modal = None;
        if self.active_tab().is_some() {
            self.terminal_focus.focus(window, cx);
        }
        cx.notify();
    }

    pub fn quick_create_and_select_group(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        let created = self.config.inventory.create_group(trimmed, "");
        let _ = self.config.save_default();
        if let Some(m) = &mut self.host_modal {
            m.group_id = created.id;
            m.group_dropdown_open = false;
            m.group_filter_query.clear();
            m.group_search_input
                .update(cx, |s, cx| s.set_value("", window, cx));
            m.validation_error = None;
        }
        cx.notify();
    }

    pub fn confirm_group_dropdown_enter(
        &mut self,
        query: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let q_lower = query.trim().to_lowercase();
        let matched_gid = if q_lower.is_empty() || "不分组".contains(&q_lower) {
            Some(UNGROUPED_GROUP_ID.to_string())
        } else {
            self.config
                .inventory
                .groups
                .iter()
                .find(|g| g.name.to_lowercase().contains(&q_lower))
                .map(|g| g.id.clone())
        };

        if let Some(gid) = matched_gid {
            if let Some(m) = &mut self.host_modal {
                m.group_id = gid;
                m.group_dropdown_open = false;
                m.group_filter_query.clear();
                m.group_search_input
                    .update(cx, |s, cx| s.set_value("", window, cx));
                cx.notify();
            }
        } else if !query.trim().is_empty() {
            self.quick_create_and_select_group(query, window, cx);
        }
    }

    pub fn commit_inline_group_action(&mut self, cx: &mut Context<Self>) {
        let Some(modal) = &mut self.host_modal else {
            return;
        };
        let name = modal.inline_group_input.read(cx).value().trim().to_string();
        if name.is_empty() {
            modal.validation_error = Some("请填写分组名称".into());
            cx.notify();
            return;
        }
        match modal.inline_group_mode {
            InlineGroupMode::Creating => {
                let created = self.config.inventory.create_group(name, "");
                modal.group_id = created.id;
                modal.inline_group_mode = InlineGroupMode::None;
                modal.validation_error = None;
                let _ = self.config.save_default();
            }
            InlineGroupMode::Renaming => {
                let gid = modal.group_id.clone();
                self.config.inventory.rename_group(&gid, name, None);
                modal.inline_group_mode = InlineGroupMode::None;
                modal.validation_error = None;
                let _ = self.config.save_default();
            }
            _ => {}
        }
        cx.notify();
    }

    pub fn delete_group(
        &mut self,
        group_id: &str,
        delete_hosts: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rdp_profiles_to_clean: Vec<HostProfile> = if delete_hosts {
            self.config
                .inventory
                .hosts
                .iter()
                .filter(|h| h.group_id == group_id && h.is_rdp())
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        if let Some(removed_host_ids) = self.config.inventory.remove_group(group_id, delete_hosts) {
            for prof in &rdp_profiles_to_clean {
                cleanup_rdp_artifacts(prof);
            }
            if self.hovered_group_id.as_deref() == Some(group_id) {
                self.hovered_group_id = None;
            }
            for hid in removed_host_ids {
                if self.hovered_host_id.as_deref() == Some(hid.as_str()) {
                    self.hovered_host_id = None;
                }
                if self.open_host_menu_id.as_deref() == Some(hid.as_str()) {
                    self.open_host_menu_id = None;
                }
                if self.confirming_delete_host_id.as_deref() == Some(hid.as_str()) {
                    self.confirming_delete_host_id = None;
                }
                if let Some(ix) = self.tabs.iter().position(|tab| {
                    matches!(&tab.descriptor.kind, SessionKind::SshRemote { host_id: id } if id == &hid)
                }) {
                    self.close_tab_at(ix, cx);
                }
            }
            if let Some(hm) = &mut self.host_modal {
                if hm.group_id == group_id {
                    hm.group_id = UNGROUPED_GROUP_ID.to_string();
                }
                hm.inline_group_mode = InlineGroupMode::None;
            }
            let _ = self.config.save_default();
        }
        self.group_modal = None;
        if self.host_modal.is_none() && self.active_tab().is_some() {
            self.terminal_focus.focus(window, cx);
        }
        cx.notify();
    }

    pub fn close_tab_at(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix >= self.tabs.len() {
            return;
        }
        self.sftp_context_menu = None;
        self.tabs.remove(ix);
        if self.tabs.is_empty() {
            self.active_tab_ix = None;
        } else if let Some(cur) = self.active_tab_ix {
            if cur == ix {
                self.active_tab_ix = Some(cur.min(self.tabs.len() - 1));
            } else if ix < cur {
                self.active_tab_ix = Some(cur - 1);
            }
        }
        cx.notify();
    }

    pub fn show_home_dashboard(&mut self, cx: &mut Context<Self>) {
        self.active_tab_ix = None;
        cx.notify();
    }

    pub fn open_quick_commands_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut modal = QuickCommandModal::new(window, cx);
        let sub_label = cx.subscribe_in(&modal.label_input, window, |this, _, ev, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.save_quick_command_form(window, cx);
            }
        });
        let sub_cmd = cx.subscribe_in(&modal.command_input, window, |this, _, ev, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.save_quick_command_form(window, cx);
            }
        });
        modal._subscriptions = vec![sub_label, sub_cmd];

        let focus = modal.label_input.read(cx).focus_handle(cx);
        focus.focus(window, cx);
        self.host_modal = None;
        self.group_modal = None;
        self.sftp_context_menu = None;
        self.sftp_modal = None;
        self.open_host_menu_id = None;
        self.confirming_delete_host_id = None;
        self.quick_cmd_modal = Some(modal);
        cx.notify();
    }

    pub fn close_quick_commands_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.quick_cmd_modal = None;
        if self.active_tab().is_some() {
            self.terminal_focus.focus(window, cx);
        }
        cx.notify();
    }

    pub fn begin_edit_quick_command(
        &mut self,
        cmd_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(existing) = self
            .config
            .inventory
            .quick_commands
            .iter()
            .find(|q| q.id == cmd_id)
            .cloned()
        else {
            return;
        };
        if let Some(modal) = &mut self.quick_cmd_modal {
            modal.load_for_edit(&existing, window, cx);
            cx.notify();
        }
    }

    pub fn save_quick_command_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(modal) = &mut self.quick_cmd_modal else {
            return;
        };

        let raw_cmd = modal
            .command_input
            .read(cx)
            .value()
            .trim_matches(['\r', '\n'])
            .to_string();
        if raw_cmd.trim().is_empty() {
            modal.validation_error = Some("请填写要发送的终端命令内容".into());
            let fh = modal.command_input.read(cx).focus_handle(cx);
            fh.focus(window, cx);
            cx.notify();
            return;
        }

        let label = {
            let l = modal.label_input.read(cx).value().trim().to_string();
            if l.is_empty() {
                raw_cmd.trim().to_string()
            } else {
                l
            }
        };

        let final_command = if modal.auto_enter {
            format!("{raw_cmd}\r")
        } else {
            raw_cmd
        };

        let id = modal
            .editing_id
            .clone()
            .unwrap_or_else(|| format!("qc-{}", SessionId::new().0));
        let was_editing = modal.editing_id.is_some();

        self.config.inventory.upsert_quick_command(QuickCommand {
            id,
            label: label.clone(),
            command: final_command,
            category: "自定义".into(),
        });
        let _ = self.config.save_default();

        if let Some(m) = &mut self.quick_cmd_modal {
            m.reset_form(window, cx);
        }
        self.show_clipboard_feedback(
            if was_editing {
                format!("已更新指令「{label}」")
            } else {
                format!("已添加指令「{label}」")
            },
            cx,
        );
    }

    pub fn delete_quick_command(
        &mut self,
        cmd_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.config.inventory.remove_quick_command(cmd_id) {
            let _ = self.config.save_default();
        }
        if let Some(modal) = &mut self.quick_cmd_modal {
            modal.confirming_delete_id = None;
            if modal.editing_id.as_deref() == Some(cmd_id) {
                modal.reset_form(window, cx);
            }
        }
        cx.notify();
    }

    pub fn reorder_quick_command(&mut self, cmd_id: &str, delta: i32, cx: &mut Context<Self>) {
        if self.config.inventory.move_quick_command(cmd_id, delta) {
            let _ = self.config.save_default();
            cx.notify();
        }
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
            let _ = self.config.save_default();
            cx.notify();
        }
    }

    pub fn navigate_sftp(
        &mut self,
        path: String,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let normalized = resolve_posix_path(
            &self
                .active_tab()
                .map(|t| t.sftp_dir.clone())
                .unwrap_or_else(|| "/".into()),
            &path,
        );
        if let Some(ix) = self.active_tab_ix
            && let Some(tab) = self.tabs.get_mut(ix)
        {
            self.sftp_context_menu = None;
            tab.sftp_dir = normalized.clone();
            tab.sftp_loading = true;
            tab.sftp_error = None;
            tab.session.request_list_dir(normalized.clone());
            if let Some(win) = window {
                self.sftp_path_input
                    .update(cx, |s, cx| s.set_value(&normalized, win, cx));
            } else {
                self.pending_sftp_path_sync = Some(normalized);
            }
            cx.notify();
        }
    }

    pub fn open_sftp_entry_context_menu(
        &mut self,
        entry: RemoteEntry,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.open_host_menu_id = None;
        self.confirming_delete_host_id = None;
        self.sftp_context_menu = Some(SftpContextMenuState {
            position,
            target: SftpContextMenuTarget::Entry(entry),
            confirming_delete: false,
        });
        cx.notify();
    }

    pub fn open_sftp_blank_context_menu(
        &mut self,
        current_dir: String,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.open_host_menu_id = None;
        self.confirming_delete_host_id = None;
        self.sftp_context_menu = Some(SftpContextMenuState {
            position,
            target: SftpContextMenuTarget::BlankArea { current_dir },
            confirming_delete: false,
        });
        cx.notify();
    }

    pub fn close_sftp_context_menu(&mut self, cx: &mut Context<Self>) {
        if self.sftp_context_menu.take().is_some() {
            cx.notify();
        }
    }

    pub fn cd_terminal_to_sftp_dir(
        &mut self,
        target_dir: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sftp_context_menu = None;
        let normalized = resolve_posix_path("/", &target_dir);
        let cmd = format!("cd -- {}\r", posix_shell_quote(&normalized));
        self.send_bytes_to_active_tab(cmd.as_bytes(), cx);
        self.terminal_focus.focus(window, cx);
        self.show_clipboard_feedback(format!("终端已进入 {normalized}"), cx);
    }

    pub fn set_sftp_clipboard(
        &mut self,
        entry: &RemoteEntry,
        mode: SftpClipboardMode,
        cx: &mut Context<Self>,
    ) {
        let Some(host_id) = self.active_tab().map(|t| t.host_id.clone()) else {
            return;
        };
        self.sftp_context_menu = None;
        self.sftp_clipboard = Some(SftpClipboardItem {
            host_id,
            source_path: entry.full_path.clone(),
            name: entry.name.clone(),
            is_dir: entry.kind == RemoteFileKind::Directory,
            mode,
        });
        let msg = match mode {
            SftpClipboardMode::Copy => format!("已复制「{}」", entry.name),
            SftpClipboardMode::Cut => format!("已剪切「{}」", entry.name),
        };
        self.show_clipboard_feedback(msg, cx);
    }

    pub fn paste_sftp_clipboard_into(&mut self, target_dir: String, cx: &mut Context<Self>) {
        self.sftp_context_menu = None;
        let Some(ix) = self.active_tab_ix else {
            return;
        };
        let Some(active_host_id) = self.tabs.get(ix).map(|t| t.host_id.clone()) else {
            return;
        };
        let Some(clip) = self
            .sftp_clipboard
            .as_ref()
            .filter(|c| c.host_id == active_host_id)
            .cloned()
        else {
            self.show_clipboard_feedback("当前主机暂无可粘贴的远端文件", cx);
            return;
        };

        let normalized_target = resolve_posix_path("/", &target_dir);
        let normalized_src = resolve_posix_path("/", &clip.source_path);
        if clip.is_dir
            && (normalized_target == normalized_src
                || normalized_target.starts_with(&format!("{normalized_src}/")))
        {
            self.show_clipboard_feedback("不能将目录粘贴到其自身内部", cx);
            return;
        }

        let Some(tab) = self.tabs.get_mut(ix) else {
            return;
        };
        let refresh_dir = tab.sftp_dir.clone();
        match clip.mode {
            SftpClipboardMode::Copy => {
                tab.sftp_loading = true;
                tab.sftp_error = None;
                tab.session.request_copy_entry(
                    clip.source_path,
                    normalized_target,
                    clip.name,
                    refresh_dir,
                );
                cx.notify();
            }
            SftpClipboardMode::Cut => {
                let dest = resolve_posix_path(&normalized_target, &clip.name);
                if dest == normalized_src {
                    self.sftp_clipboard = None;
                    self.show_clipboard_feedback("文件已在当前目录中", cx);
                    return;
                }
                tab.sftp_loading = true;
                tab.sftp_error = None;
                tab.session.request_move_entry(
                    clip.source_path,
                    normalized_target,
                    clip.name,
                    refresh_dir,
                );
                self.sftp_clipboard = None;
                cx.notify();
            }
        }
    }

    pub fn delete_sftp_entry(&mut self, entry: RemoteEntry, cx: &mut Context<Self>) {
        self.sftp_context_menu = None;
        let Some(ix) = self.active_tab_ix else {
            return;
        };
        if let Some(clip) = &self.sftp_clipboard
            && clip.source_path == entry.full_path
        {
            self.sftp_clipboard = None;
        }
        if let Some(tab) = self.tabs.get_mut(ix) {
            let refresh_dir = tab.sftp_dir.clone();
            tab.sftp_loading = true;
            tab.sftp_error = None;
            tab.session.request_delete_entry(
                entry.full_path,
                entry.kind == RemoteFileKind::Directory,
                entry.name,
                refresh_dir,
            );
            cx.notify();
        }
    }

    pub fn open_sftp_rename_modal(
        &mut self,
        entry: RemoteEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sftp_context_menu = None;
        self.host_modal = None;
        self.group_modal = None;
        self.quick_cmd_modal = None;

        let name_input = cx.new(|cx| InputState::new(window, cx).placeholder("输入新的名称"));
        name_input.update(cx, |s, cx| s.set_value(&entry.name, window, cx));
        let sub = cx.subscribe_in(&name_input, window, |this, _, ev, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.submit_sftp_modal(window, cx);
            }
        });
        let focus = name_input.read(cx).focus_handle(cx);
        focus.focus(window, cx);
        self.sftp_modal = Some(SftpActionModal::Rename {
            entry,
            name_input,
            validation_error: None,
            _subscriptions: vec![sub],
        });
        cx.notify();
    }

    pub fn open_sftp_chmod_modal(
        &mut self,
        entry: RemoteEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sftp_context_menu = None;
        self.host_modal = None;
        self.group_modal = None;
        self.quick_cmd_modal = None;

        let initial_bits = entry.octal_mode().unwrap_or_else(|| {
            if entry.kind == RemoteFileKind::Directory {
                0o755
            } else {
                0o644
            }
        });
        let initial_str = if initial_bits > 0o777 {
            format!("{initial_bits:04o}")
        } else {
            format!("{initial_bits:03o}")
        };

        let mode_input = cx.new(|cx| InputState::new(window, cx).placeholder("755"));
        mode_input.update(cx, |s, cx| s.set_value(&initial_str, window, cx));

        let sub_change = cx.subscribe(&mode_input, |this, input, ev, cx| {
            if matches!(ev, InputEvent::Change)
                && let Some(SftpActionModal::Chmod {
                    mode_bits,
                    validation_error,
                    ..
                }) = &mut this.sftp_modal
            {
                let raw = input.read(cx).value().to_string();
                if let Some(parsed) = parse_octal_mode_str(&raw) {
                    *mode_bits = parsed;
                    *validation_error = None;
                }
                cx.notify();
            }
        });
        let sub_enter = cx.subscribe_in(&mode_input, window, |this, _, ev, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.submit_sftp_modal(window, cx);
            }
        });

        let focus = mode_input.read(cx).focus_handle(cx);
        focus.focus(window, cx);
        self.sftp_modal = Some(SftpActionModal::Chmod {
            entry,
            mode_bits: initial_bits,
            mode_input,
            recursive: false,
            validation_error: None,
            _subscriptions: vec![sub_change, sub_enter],
        });
        cx.notify();
    }

    pub fn open_sftp_create_modal(
        &mut self,
        parent_dir: String,
        is_dir: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sftp_context_menu = None;
        self.host_modal = None;
        self.group_modal = None;
        self.quick_cmd_modal = None;

        let placeholder = if is_dir {
            "例如: logs、backup"
        } else {
            "例如: config.yaml、deploy.sh"
        };
        let name_input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let sub = cx.subscribe_in(&name_input, window, |this, _, ev, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.submit_sftp_modal(window, cx);
            }
        });
        let focus = name_input.read(cx).focus_handle(cx);
        focus.focus(window, cx);
        self.sftp_modal = Some(SftpActionModal::CreateEntry {
            parent_dir,
            is_dir,
            name_input,
            validation_error: None,
            _subscriptions: vec![sub],
        });
        cx.notify();
    }

    pub fn toggle_sftp_chmod_bit(
        &mut self,
        mask: u16,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next_input_sync = if let Some(SftpActionModal::Chmod {
            mode_bits,
            mode_input,
            validation_error,
            ..
        }) = &mut self.sftp_modal
        {
            *mode_bits ^= mask;
            *validation_error = None;
            let formatted = if *mode_bits > 0o777 {
                format!("{:04o}", *mode_bits)
            } else {
                format!("{:03o}", *mode_bits)
            };
            Some((mode_input.clone(), formatted))
        } else {
            None
        };
        if let Some((input, val)) = next_input_sync {
            input.update(cx, |s, cx| s.set_value(val, window, cx));
            cx.notify();
        }
    }

    pub fn set_sftp_chmod_preset(
        &mut self,
        preset: u16,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next_input_sync = if let Some(SftpActionModal::Chmod {
            mode_bits,
            mode_input,
            validation_error,
            ..
        }) = &mut self.sftp_modal
        {
            *mode_bits = preset;
            *validation_error = None;
            let formatted = format!("{preset:03o}");
            Some((mode_input.clone(), formatted))
        } else {
            None
        };
        if let Some((input, val)) = next_input_sync {
            input.update(cx, |s, cx| s.set_value(val, window, cx));
            cx.notify();
        }
    }

    pub fn close_sftp_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sftp_modal = None;
        if self.active_tab().is_some() {
            self.terminal_focus.focus(window, cx);
        }
        cx.notify();
    }

    pub fn submit_sftp_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        enum PendingOp {
            Rename {
                old_path: String,
                new_path: String,
                new_name: String,
            },
            Chmod {
                remote_path: String,
                mode_octal: String,
                recursive: bool,
                name: String,
            },
            Create {
                parent_dir: String,
                is_dir: bool,
                name: String,
            },
            CloseNoOp,
        }

        let op = match &mut self.sftp_modal {
            Some(SftpActionModal::Rename {
                entry,
                name_input,
                validation_error,
                ..
            }) => {
                let raw = name_input.read(cx).value().to_string();
                let new_name = match validate_remote_entry_name(&raw) {
                    Ok(valid) => valid.to_string(),
                    Err(msg) => {
                        *validation_error = Some(msg.into());
                        cx.notify();
                        return;
                    }
                };
                if new_name == entry.name {
                    PendingOp::CloseNoOp
                } else {
                    let parent = resolve_posix_path(&entry.full_path, "..");
                    let new_path = resolve_posix_path(&parent, &new_name);
                    PendingOp::Rename {
                        old_path: entry.full_path.clone(),
                        new_path,
                        new_name,
                    }
                }
            }
            Some(SftpActionModal::Chmod {
                entry,
                mode_input,
                recursive,
                validation_error,
                ..
            }) => {
                let raw = mode_input.read(cx).value().trim().to_string();
                let Some(parsed) = parse_octal_mode_str(&raw) else {
                    *validation_error =
                        Some("请输入有效的 3~4 位八进制权限（如 644、755、0755）".into());
                    cx.notify();
                    return;
                };
                let canonical = if raw.len() == 4 {
                    format!("{parsed:04o}")
                } else {
                    format!("{parsed:03o}")
                };
                PendingOp::Chmod {
                    remote_path: entry.full_path.clone(),
                    mode_octal: canonical,
                    recursive: *recursive && entry.kind == RemoteFileKind::Directory,
                    name: entry.name.clone(),
                }
            }
            Some(SftpActionModal::CreateEntry {
                parent_dir,
                is_dir,
                name_input,
                validation_error,
                ..
            }) => {
                let raw = name_input.read(cx).value().to_string();
                let name = match validate_remote_entry_name(&raw) {
                    Ok(valid) => valid.to_string(),
                    Err(msg) => {
                        *validation_error = Some(msg.into());
                        cx.notify();
                        return;
                    }
                };
                PendingOp::Create {
                    parent_dir: parent_dir.clone(),
                    is_dir: *is_dir,
                    name,
                }
            }
            None => return,
        };

        self.sftp_modal = None;
        if let Some(ix) = self.active_tab_ix
            && let Some(tab) = self.tabs.get_mut(ix)
        {
            let refresh_dir = tab.sftp_dir.clone();
            match op {
                PendingOp::Rename {
                    old_path,
                    new_path,
                    new_name,
                } => {
                    if let Some(clip) = &mut self.sftp_clipboard
                        && clip.source_path == old_path
                    {
                        clip.source_path = new_path.clone();
                        clip.name = new_name.clone();
                    }
                    tab.sftp_loading = true;
                    tab.sftp_error = None;
                    tab.session
                        .request_rename_entry(old_path, new_path, new_name, refresh_dir);
                }
                PendingOp::Chmod {
                    remote_path,
                    mode_octal,
                    recursive,
                    name,
                } => {
                    tab.sftp_loading = true;
                    tab.sftp_error = None;
                    tab.session.request_chmod_entry(
                        remote_path,
                        mode_octal,
                        recursive,
                        name,
                        refresh_dir,
                    );
                }
                PendingOp::Create {
                    parent_dir,
                    is_dir,
                    name,
                } => {
                    tab.sftp_loading = true;
                    tab.sftp_error = None;
                    if is_dir {
                        tab.session.request_create_dir(parent_dir, name);
                    } else {
                        tab.session.request_create_file(parent_dir, name);
                    }
                }
                PendingOp::CloseNoOp => {}
            }
        }
        if self.active_tab().is_some() {
            self.terminal_focus.focus(window, cx);
        }
        cx.notify();
    }

    pub fn toggle_path_follow(&mut self, cx: &mut Context<Self>) {
        if let Some(ix) = self.active_tab_ix
            && let Some(tab) = self.tabs.get_mut(ix)
        {
            tab.descriptor.follow_terminal_cwd = !tab.descriptor.follow_terminal_cwd;
            cx.notify();
        }
    }

    pub fn prompt_and_upload_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("选择要上传到当前远端目录的文件".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && !paths.is_empty()
            {
                let _ = this.update(cx, |this, cx| {
                    this.upload_local_paths_to_active_sftp(paths, cx);
                });
            }
        })
        .detach();
    }

    pub fn upload_local_paths_to_active_sftp(
        &mut self,
        paths: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let Some(ix) = self.active_tab_ix else {
            return;
        };
        let Some(tab) = self.tabs.get(ix) else {
            return;
        };
        let remote_dir = tab.sftp_dir.clone();
        let mut started_count = 0usize;

        for local_path in paths {
            let Ok(meta) = std::fs::metadata(&local_path) else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let Some(file_name) = local_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
            else {
                continue;
            };
            let total_bytes = meta.len();
            let id = Uuid::new_v4();
            let remote_target = resolve_posix_path(&remote_dir, &file_name);

            self.transfer_queue.begin_transfer(
                id,
                file_name.clone(),
                remote_target,
                local_path.to_string_lossy().to_string(),
                TransferDirection::Upload,
                total_bytes,
            );
            tab.session
                .request_upload_file(id, local_path, remote_dir.clone(), file_name);
            started_count += 1;
        }

        if started_count > 0 {
            self.config.layout.show_sftp_panel = true;
            cx.notify();
        } else {
            self.show_clipboard_feedback("仅支持上传文件（目录请先打包）", cx);
        }
    }

    pub fn prompt_and_download_remote_file(
        &mut self,
        file_name: String,
        remote_path: String,
        size_bytes: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let default_dir = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .map(|home| {
                let dl = home.join("Downloads");
                if dl.is_dir() { dl } else { home }
            })
            .unwrap_or_else(|| PathBuf::from("."));

        let rx = cx.prompt_for_new_path(&default_dir, Some(&file_name));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(save_path))) = rx.await {
                let _ = this.update(cx, |this, cx| {
                    if let Some(ix) = this.active_tab_ix
                        && let Some(tab) = this.tabs.get(ix)
                    {
                        let id = Uuid::new_v4();
                        this.transfer_queue.begin_transfer(
                            id,
                            file_name.clone(),
                            remote_path.clone(),
                            save_path.to_string_lossy().to_string(),
                            TransferDirection::Download,
                            size_bytes,
                        );
                        tab.session.request_download_file(
                            id,
                            remote_path,
                            save_path,
                            file_name,
                            size_bytes,
                        );
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub fn refresh_telemetry_tick(&mut self, cx: &mut Context<Self>) {
        if self.rdp_tracker.poll_liveness() {
            cx.notify();
        }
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
        if let Some(sync_dir) = self.pending_sftp_path_sync.take() {
            let path_focused = self.sftp_path_input.read(cx).focus_handle(cx).is_focused(window);
            if !path_focused {
                self.sftp_path_input
                    .update(cx, |s, cx| s.set_value(sync_dir, window, cx));
            }
        }

        let is_dark = cx.theme().is_dark();
        let pal = ArcPalette::for_theme(is_dark);

        let show_hosts = self.config.layout.show_host_sidebar;
        let has_active_tab = self.active_tab().is_some();
        let show_sftp = self.config.layout.show_sftp_panel && has_active_tab;
        let show_metrics = self.config.layout.show_bottom_metrics && has_active_tab;
        let is_home_active = !has_active_tab;

        // High-contrast Fusion Pill Tabs in Top Bar (`13px`)
        let pill_tabs: Vec<AnyElement> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(ix, tab)| {
                let selected = self.active_tab_ix == Some(ix);
                let state = tab.current_connection_state();
                let dot_color = if !state.is_online() && !state.is_connecting() {
                    pal.danger
                } else if state.is_connecting() {
                    pal.amber
                } else {
                    pal.emerald
                };

                h_flex()
                    .id(SharedString::from(format!("arc-pill-tab-{ix}")))
                    .occlude()
                    .cursor_pointer()
                    .flex_none()
                    .h(px(28.))
                    .pl_2p5()
                    .pr(px(6.))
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
                        this.active_tab_ix = Some(ix);
                        this.sftp_context_menu = None;
                        if let Some(tab) = this.tabs.get(ix) {
                            let dir = tab.sftp_dir.clone();
                            this.sftp_path_input
                                .update(cx, |s, cx| s.set_value(dir, window, cx));
                        }
                        this.terminal_focus.focus(window, cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex_none()
                            .w(px(6.5))
                            .h(px(6.5))
                            .rounded(px(99.))
                            .bg(dot_color),
                    )
                    .child(
                        div()
                            .max_w(px(160.))
                            .truncate()
                            .text_size(px(13.))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(if selected {
                                pal.ink_primary
                            } else {
                                pal.ink_secondary
                            })
                            .child(tab.descriptor.title.clone()),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("arc-tab-close-{ix}")))
                            .occlude()
                            .flex_none()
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
                    .into_any_element()
            })
            .collect();

        let is_maximized = window.is_maximized();
        let is_windows = cfg!(target_os = "windows");
        let tb_hover_bg = if is_dark {
            hsla(0.0, 0.0, 0.155, 1.0)
        } else {
            hsla(0.0, 0.0, 0.885, 1.0)
        };
        let tb_active_bg = if is_dark {
            hsla(0.0, 0.0, 0.20, 1.0)
        } else {
            hsla(0.0, 0.0, 0.84, 1.0)
        };

        let titlebar_icon_btn =
            |id: &'static str, icon: IconName, selected: bool, tip: &'static str| {
                div()
                    .id(id)
                    .cursor_pointer()
                    .w(px(28.))
                    .h(px(28.))
                    .rounded(px(7.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(if selected {
                        pal.ink_primary
                    } else {
                        pal.ink_secondary
                    })
                    .when(selected, |d| d.bg(pal.pill_active))
                    .hover(move |s| s.bg(tb_hover_bg).text_color(pal.ink_primary))
                    .active(move |s| s.bg(tb_active_bg).text_color(pal.ink_primary))
                    .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                    .child(Icon::new(icon).size(px(14.)))
            };

        let win_ctrl_btn = |id: &'static str,
                            icon: IconName,
                            area: WindowControlArea,
                            is_close: bool| {
            let hover_bg = if is_close {
                hsla(0.0, 0.78, 0.52, 1.0)
            } else {
                tb_hover_bg
            };
            let active_bg = if is_close {
                hsla(0.0, 0.78, 0.44, 1.0)
            } else {
                tb_active_bg
            };
            let hover_fg = if is_close {
                gpui_kit::white()
            } else {
                pal.ink_primary
            };

            div()
                .id(id)
                .w(px(28.))
                .h(px(28.))
                .rounded(px(7.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .text_color(pal.ink_secondary)
                .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                .active(move |s| s.bg(active_bg).text_color(hover_fg))
                .when(is_windows, |d| d.window_control_area(area))
                .when(!is_windows, |d| {
                    d.on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                    })
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        match area {
                            WindowControlArea::Min => window.minimize_window(),
                            WindowControlArea::Max => window.zoom_window(),
                            WindowControlArea::Close => window.remove_window(),
                            WindowControlArea::Drag => {}
                        }
                    })
                })
                .child(Icon::new(icon).size(px(14.)))
        };

        let top_bar = h_flex()
            .id("arc-custom-titlebar")
            .flex_none()
            .w_full()
            .h(px(38.))
            .pl_2p5()
            .pr_2()
            .bg(pal.shell_bg)
            .items_center()
            // 1. Left interactive controls & session tabs (pure client area: crisp hover + pointer + tooltip)
            .child(
                h_flex()
                    .flex_none()
                    .max_w(px(960.))
                    .items_center()
                    .gap_1()
                    .child(
                        titlebar_icon_btn(
                            "arc-brand-home",
                            IconName::LayoutDashboard,
                            is_home_active,
                            "工作台概览",
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_home_dashboard(cx);
                        })),
                    )
                    .child(
                        titlebar_icon_btn(
                            "arc-btn-sidebar",
                            if show_hosts {
                                IconName::PanelLeftClose
                            } else {
                                IconName::PanelLeftOpen
                            },
                            false,
                            "切换左侧主机栏 (Ctrl+B)",
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.config.layout.show_host_sidebar =
                                !this.config.layout.show_host_sidebar;
                            let _ = this.config.save_default();
                            cx.notify();
                        })),
                    )
                    .when(!pill_tabs.is_empty(), |row| {
                        row.child(
                            h_flex()
                                .min_w_0()
                                .overflow_hidden()
                                .pl_1()
                                .items_center()
                                .gap_1()
                                .children(pill_tabs),
                        )
                    }),
            )
            // 2. Center pure draggable window caption spacer
            .child(
                div()
                    .id("arc-titlebar-drag")
                    .flex_1()
                    .min_w(px(36.))
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            // 3. Right theme toggle button (pure client area, matching 28×28 rounded hover & tooltip)
            .child(
                titlebar_icon_btn(
                    "arc-btn-theme",
                    if is_dark {
                        IconName::Sun
                    } else {
                        IconName::Moon
                    },
                    false,
                    "切换明暗外观",
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.toggle_theme(window, cx);
                })),
            )
            // 4. Right-most 3 inset rounded window control buttons (Min / Max / Red Rounded Close)
            .child(
                h_flex()
                    .id("arc-window-controls")
                    .flex_none()
                    .ml_2()
                    .items_center()
                    .gap_1()
                    .child(win_ctrl_btn(
                        "arc-win-min",
                        IconName::WindowMinimize,
                        WindowControlArea::Min,
                        false,
                    ))
                    .child(win_ctrl_btn(
                        "arc-win-max",
                        if is_maximized {
                            IconName::WindowRestore
                        } else {
                            IconName::WindowMaximize
                        },
                        WindowControlArea::Max,
                        false,
                    ))
                    .child(win_ctrl_btn(
                        "arc-win-close",
                        IconName::WindowClose,
                        WindowControlArea::Close,
                        true,
                    )),
            );

        let main_pane = if has_active_tab {
            render_terminal_pane(self, pal, window, cx)
        } else {
            render_home_dashboard(self, pal, cx)
        };
        let floating_canvas = h_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .rounded(px(13.))
            .border_1()
            .border_color(pal.canvas_ring)
            .bg(pal.canvas_bg)
            .overflow_hidden()
            .child(main_pane)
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
        let group_modal_overlay = self
            .group_modal
            .as_ref()
            .map(|modal| render_group_editor_modal(self, modal, pal, cx));
        let quick_cmd_modal_overlay = self
            .quick_cmd_modal
            .as_ref()
            .map(|modal| render_quick_command_modal(self, modal, pal, cx));
        let sftp_ctx_menu_overlay = if show_sftp {
            self.sftp_context_menu
                .as_ref()
                .map(|menu| render_sftp_context_menu(self, menu, pal, cx))
        } else {
            None
        };
        let sftp_modal_overlay = self
            .sftp_modal
            .as_ref()
            .map(|modal| render_sftp_action_modal(modal, pal, cx));

        v_flex()
            .id("snshell-arc-root")
            .relative()
            .key_context("SnShellWorkbench")
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if let Some((start_x, start_w)) = this.resizing_sftp_start {
                    if ev.pressed_button != Some(MouseButton::Left) {
                        this.resizing_sftp_start = None;
                        let _ = this.config.save_default();
                        cx.notify();
                        return;
                    }
                    let dx = ev.position.x.as_f32() - start_x;
                    let next_w = (start_w - dx).clamp(240.0, 680.0);
                    if (this.config.layout.sftp_panel_width - next_w).abs() >= 0.5 {
                        this.config.layout.sftp_panel_width = next_w;
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    if this.resizing_sftp_start.take().is_some() {
                        let _ = this.config.save_default();
                        cx.notify();
                    }
                }),
            )
            .on_action(cx.listener(|this, _: &ToggleHostSidebar, _, cx| {
                this.config.layout.show_host_sidebar = !this.config.layout.show_host_sidebar;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleSftpDrawer, _, cx| {
                this.config.layout.show_sftp_panel = !this.config.layout.show_sftp_panel;
                if !this.config.layout.show_sftp_panel {
                    this.sftp_context_menu = None;
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &NewHostConnection, window, cx| {
                this.open_new_host_modal(window, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseActiveTab, _, cx| {
                if let Some(ix) = this.active_tab_ix {
                    this.close_tab_at(ix, cx);
                }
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
            .when_some(group_modal_overlay, |this, overlay| this.child(overlay))
            .when_some(quick_cmd_modal_overlay, |this, overlay| this.child(overlay))
            .when_some(sftp_ctx_menu_overlay, |this, overlay| this.child(overlay))
            .when_some(sftp_modal_overlay, |this, overlay| this.child(overlay))
    }
}
