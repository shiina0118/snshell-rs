use std::{
    fs::File,
    io::{Read, Write},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, bail};
use russh::{
    Channel, ChannelMsg, Disconnect,
    client::{self, Msg},
    keys::{PrivateKeyWithHashAlg, PublicKeyOrCertificate, load_secret_key},
};
use snshell_core::{AuthMethod, ConnectionState, HostProfile};
use snshell_monitor::{LiveProbeTracker, REMOTE_PROBE_SCRIPT, ServerSnapshot};
use snshell_sftp::{
    RemoteEntry, TransferDirection, parse_remote_ls_output, posix_shell_quote, resolve_posix_path,
    split_filename_for_copy,
};
use snshell_terminal::SharedTerminalState;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use uuid::Uuid;

use crate::tar_stream::{
    TAR_EOF_TRAILER, TarWalkKind, build_tar_header_blocks, collect_directory_entries, padding_len,
};

/// Asynchronous remote file / transfer events emitted by multiplexed SSH channels.
#[derive(Debug, Clone)]
pub enum SftpEvent {
    DirLoaded {
        dir: String,
        entries: Vec<RemoteEntry>,
    },
    DirError {
        dir: String,
        error: String,
    },
    TransferProgress {
        id: Uuid,
        transferred_bytes: u64,
        total_bytes: u64,
        speed_mbps: f32,
    },
    TransferCompleted {
        id: Uuid,
        direction: TransferDirection,
        file_name: String,
        remote_dir: String,
    },
    TransferFailed {
        id: Uuid,
        file_name: String,
        error: String,
    },
    ActionCompleted {
        message: String,
        refresh_dir: String,
    },
    ActionFailed {
        error: String,
    },
}

enum SshCommand {
    Input(Vec<u8>),
    Resize {
        cols: u16,
        rows: u16,
    },
    ListDir {
        dir: String,
    },
    UploadFile {
        id: Uuid,
        local_path: PathBuf,
        remote_dir: String,
        file_name: String,
    },
    UploadDir {
        id: Uuid,
        local_path: PathBuf,
        remote_dir: String,
        folder_name: String,
    },
    DownloadFile {
        id: Uuid,
        remote_path: String,
        local_path: PathBuf,
        file_name: String,
        total_bytes: u64,
    },
    ExecSftpAction {
        script: String,
        success_msg: String,
        refresh_dir: String,
        timeout_secs: u64,
    },
    Disconnect,
}

struct LiveClientHandler;

impl client::Handler for LiveClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        _server_public_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        Ok(true)
    }
}

/// Shared event sink for multiplexed remote directory listings and streaming transfers.
#[derive(Default)]
struct SftpEventQueue {
    events: Mutex<Vec<SftpEvent>>,
    revision: AtomicU64,
}

impl SftpEventQueue {
    fn push(&self, ev: SftpEvent) {
        if let Ok(mut guard) = self.events.lock() {
            guard.push(ev);
            self.revision.fetch_add(1, Ordering::Release);
        }
    }
}

/// Real async multiplexed SSHv2 session driving an interactive `xterm-256color` PTY channel,
/// live remote file listing & streaming upload/download channels, and periodic `/proc` telemetry
/// over a single TCP connection.
pub struct LiveSshSession {
    pub terminal: Arc<SharedTerminalState>,
    pub state: Arc<Mutex<ConnectionState>>,
    pub snapshot: Arc<Mutex<Option<ServerSnapshot>>>,
    sftp_queue: Arc<SftpEventQueue>,
    cmd_tx: UnboundedSender<SshCommand>,
}

impl LiveSshSession {
    pub fn connect(profile: HostProfile, cols: u16, rows: u16) -> Self {
        let terminal = SharedTerminalState::new(cols, rows);
        let state = Arc::new(Mutex::new(ConnectionState::Connecting));
        let snapshot = Arc::new(Mutex::new(None));
        let sftp_queue = Arc::new(SftpEventQueue::default());
        let (cmd_tx, cmd_rx) = unbounded_channel();

        let t_term = terminal.clone();
        let t_state = state.clone();
        let t_snap = snapshot.clone();
        let t_sftp = sftp_queue.clone();

        let _ = thread::Builder::new()
            .name(format!("snshell-ssh-{}", profile.name))
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(e) => {
                        set_state(&t_state, ConnectionState::Failed(e.to_string()));
                        write_banner(
                            &t_term,
                            &format!("\r\n\x1b[1;31m[错误] 无法初始化异步运行时: {e}\x1b[0m\r\n"),
                        );
                        return;
                    }
                };

                rt.block_on(async move {
                    if let Err(err) = run_ssh_session(
                        profile, cols, rows, &t_term, &t_state, &t_snap, &t_sftp, cmd_rx,
                    )
                    .await
                    {
                        let msg = format!("{err:#}");
                        set_state(&t_state, ConnectionState::Failed(short_err(&msg)));
                        write_banner(
                            &t_term,
                            &format!(
                                "\r\n\x1b[1;31m✗ SSH 连接中断或认证失败:\x1b[0m {msg}\r\n\
                                 \x1b[90m提示: 可在左侧主机列表右键选择「编辑主机」核对 IP、端口、密码或私钥后重连。\x1b[0m\r\n"
                            ),
                        );
                    }
                });
            });

        Self {
            terminal,
            state,
            snapshot,
            sftp_queue,
            cmd_tx,
        }
    }

    pub fn write_input(&self, bytes: &[u8]) {
        if let Ok(mut eng) = self.terminal.engine.lock() {
            eng.scroll_to_bottom();
        }
        let _ = self.cmd_tx.send(SshCommand::Input(bytes.to_vec()));
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        let cols = cols.max(20);
        let rows = rows.max(5);
        if let Ok(mut eng) = self.terminal.engine.lock() {
            if eng.dimensions() == (cols, rows) {
                return;
            }
            eng.resize(cols, rows);
        }
        self.terminal.bump_revision();
        let _ = self.cmd_tx.send(SshCommand::Resize { cols, rows });
    }

    pub fn request_list_dir(&self, dir: impl Into<String>) {
        let _ = self.cmd_tx.send(SshCommand::ListDir { dir: dir.into() });
    }

    pub fn request_upload_file(
        &self,
        id: Uuid,
        local_path: PathBuf,
        remote_dir: String,
        file_name: String,
    ) {
        let _ = self.cmd_tx.send(SshCommand::UploadFile {
            id,
            local_path,
            remote_dir,
            file_name,
        });
    }

    pub fn request_upload_dir(
        &self,
        id: Uuid,
        local_path: PathBuf,
        remote_dir: String,
        folder_name: String,
    ) {
        let _ = self.cmd_tx.send(SshCommand::UploadDir {
            id,
            local_path,
            remote_dir,
            folder_name,
        });
    }

    pub fn request_download_file(
        &self,
        id: Uuid,
        remote_path: String,
        local_path: PathBuf,
        file_name: String,
        total_bytes: u64,
    ) {
        let _ = self.cmd_tx.send(SshCommand::DownloadFile {
            id,
            remote_path,
            local_path,
            file_name,
            total_bytes,
        });
    }

    pub fn request_rename_entry(
        &self,
        old_path: String,
        new_path: String,
        new_name: String,
        refresh_dir: String,
    ) {
        let old_q = posix_shell_quote(&old_path);
        let new_q = posix_shell_quote(&new_path);
        let script = format!(
            "if [ -e {new_q} ] || [ -L {new_q} ]; then echo '目标名称已存在' >&2; exit 1; fi; mv -- {old_q} {new_q}"
        );
        let _ = self.cmd_tx.send(SshCommand::ExecSftpAction {
            script,
            success_msg: format!("已重命名为「{new_name}」"),
            refresh_dir,
            timeout_secs: 15,
        });
    }

    pub fn request_copy_entry(
        &self,
        source_path: String,
        target_dir: String,
        source_name: String,
        refresh_dir: String,
    ) {
        let dest_path = resolve_posix_path(&target_dir, &source_name);
        let (stem, ext) = split_filename_for_copy(&source_name);
        let stem_copy_path = resolve_posix_path(&target_dir, &format!("{stem}_copy"));
        let src_q = posix_shell_quote(&source_path);
        let dest_q = posix_shell_quote(&dest_path);
        let stem_q = posix_shell_quote(&stem_copy_path);
        let ext_q = posix_shell_quote(ext);
        let script = format!(
            "src={src_q}; dest={dest_q}; \
             if [ -e \"$dest\" ] || [ -L \"$dest\" ]; then \
               n=1; \
               while :; do \
                 if [ \"$n\" -eq 1 ]; then cand={stem_q}{ext_q}; else cand={stem_q}_\"$n\"{ext_q}; fi; \
                 if [ ! -e \"$cand\" ] && [ ! -L \"$cand\" ]; then dest=\"$cand\"; break; fi; \
                 n=$((n + 1)); \
               done; \
             fi; \
             cp -Rp -- \"$src\" \"$dest\""
        );
        let _ = self.cmd_tx.send(SshCommand::ExecSftpAction {
            script,
            success_msg: format!("已粘贴「{source_name}」"),
            refresh_dir,
            timeout_secs: 120,
        });
    }

    pub fn request_move_entry(
        &self,
        source_path: String,
        target_dir: String,
        source_name: String,
        refresh_dir: String,
    ) {
        let dest_path = resolve_posix_path(&target_dir, &source_name);
        let src_q = posix_shell_quote(&source_path);
        let dest_q = posix_shell_quote(&dest_path);
        let script = format!(
            "if [ -e {dest_q} ] || [ -L {dest_q} ]; then echo '目标位置已存在同名项' >&2; exit 1; fi; mv -- {src_q} {dest_q}"
        );
        let _ = self.cmd_tx.send(SshCommand::ExecSftpAction {
            script,
            success_msg: format!("已移动「{source_name}」"),
            refresh_dir,
            timeout_secs: 60,
        });
    }

    pub fn request_delete_entry(
        &self,
        remote_path: String,
        is_dir: bool,
        name: String,
        refresh_dir: String,
    ) {
        let normalized = resolve_posix_path("/", &remote_path);
        if normalized == "/" || normalized.is_empty() {
            self.sftp_queue.push(SftpEvent::ActionFailed {
                error: "拒绝删除根目录 /".into(),
            });
            return;
        }
        let path_q = posix_shell_quote(&normalized);
        let script = if is_dir {
            format!("rm -rf -- {path_q}")
        } else {
            format!("rm -f -- {path_q}")
        };
        let _ = self.cmd_tx.send(SshCommand::ExecSftpAction {
            script,
            success_msg: format!("已删除「{name}」"),
            refresh_dir,
            timeout_secs: 90,
        });
    }

    pub fn request_chmod_entry(
        &self,
        remote_path: String,
        mode_octal: String,
        recursive: bool,
        name: String,
        refresh_dir: String,
    ) {
        let path_q = posix_shell_quote(&remote_path);
        let flag = if recursive { "-R " } else { "" };
        let script = format!("chmod {flag}{mode_octal} -- {path_q}");
        let _ = self.cmd_tx.send(SshCommand::ExecSftpAction {
            script,
            success_msg: format!("已将「{name}」权限修改为 {mode_octal}"),
            refresh_dir,
            timeout_secs: 60,
        });
    }

    pub fn request_create_dir(&self, parent_dir: String, folder_name: String) {
        let dest = resolve_posix_path(&parent_dir, &folder_name);
        let dest_q = posix_shell_quote(&dest);
        let script = format!(
            "if [ -e {dest_q} ] || [ -L {dest_q} ]; then echo '目标名称已存在' >&2; exit 1; fi; mkdir -- {dest_q}"
        );
        let _ = self.cmd_tx.send(SshCommand::ExecSftpAction {
            script,
            success_msg: format!("已新建文件夹「{folder_name}」"),
            refresh_dir: parent_dir,
            timeout_secs: 15,
        });
    }

    pub fn request_create_file(&self, parent_dir: String, file_name: String) {
        let dest = resolve_posix_path(&parent_dir, &file_name);
        let dest_q = posix_shell_quote(&dest);
        let script = format!(
            "if [ -e {dest_q} ] || [ -L {dest_q} ]; then echo '目标名称已存在' >&2; exit 1; fi; : > {dest_q}"
        );
        let _ = self.cmd_tx.send(SshCommand::ExecSftpAction {
            script,
            success_msg: format!("已新建文件「{file_name}」"),
            refresh_dir: parent_dir,
            timeout_secs: 15,
        });
    }

    pub fn sftp_revision(&self) -> u64 {
        self.sftp_queue.revision.load(Ordering::Acquire)
    }

    pub fn drain_sftp_events(&self) -> Vec<SftpEvent> {
        self.sftp_queue
            .events
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default()
    }

    pub fn current_state(&self) -> ConnectionState {
        self.state
            .lock()
            .map(|s| s.clone())
            .unwrap_or(ConnectionState::Disconnected)
    }

    pub fn latest_snapshot(&self) -> Option<ServerSnapshot> {
        self.snapshot.lock().ok().and_then(|s| s.clone())
    }
}

impl Drop for LiveSshSession {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(SshCommand::Disconnect);
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_ssh_session(
    profile: HostProfile,
    cols: u16,
    rows: u16,
    term: &Arc<SharedTerminalState>,
    state: &Arc<Mutex<ConnectionState>>,
    snapshot: &Arc<Mutex<Option<ServerSnapshot>>>,
    sftp_queue: &Arc<SftpEventQueue>,
    mut cmd_rx: UnboundedReceiver<SshCommand>,
) -> Result<()> {
    write_banner(
        term,
        &format!(
            "\x1b[1;36m→ 正在建立 SSHv2 加密连接\x1b[0m {}@{}:{} ({}) ...\r\n",
            profile.username,
            profile.host,
            profile.port,
            profile.auth.short_label()
        ),
    );

    let cfg = Arc::new(client::Config {
        inactivity_timeout: Some(Duration::from_secs(180)),
        keepalive_interval: Some(Duration::from_secs(20)),
        nodelay: true,
        ..Default::default()
    });

    let t0 = Instant::now();
    let addr = (profile.host.as_str(), profile.port);
    let mut session = tokio::time::timeout(
        Duration::from_secs(10),
        client::connect(cfg, addr, LiveClientHandler),
    )
    .await
    .context("TCP/SSH 握手超时 (10s)")?
    .context("无法连接到远端 SSH 端口")?;

    let latency_ms = t0.elapsed().as_millis().clamp(1, 9999) as u32;

    // Authenticate
    match &profile.auth {
        AuthMethod::Password { password, .. } => {
            if password.is_empty() {
                bail!("尚未填写登录密码，请在左侧主机列表右键「编辑主机」输入密码");
            }
            let res = session
                .authenticate_password(&profile.username, password)
                .await
                .context("密码认证请求失败")?;
            if !res.success() {
                bail!("服务器拒绝了用户名 `{}` 的密码认证", profile.username);
            }
        }
        AuthMethod::PrivateKey {
            key_path,
            passphrase,
        } => {
            let expanded = expand_tilde(key_path);
            let key_pair = load_secret_key(&expanded, passphrase.as_deref())
                .with_context(|| format!("读取私钥文件失败: {}", expanded.display()))?;
            let best_hash = session
                .best_supported_rsa_hash()
                .await
                .ok()
                .flatten()
                .flatten();
            let res = session
                .authenticate_publickey(
                    &profile.username,
                    PrivateKeyWithHashAlg::new(Arc::new(key_pair), best_hash),
                )
                .await
                .context("公钥认证请求失败")?;
            if !res.success() {
                bail!("服务器拒绝了私钥 `{}` 的公钥认证", expanded.display());
            }
        }
        AuthMethod::SshAgent => {
            bail!("当前主机配置为 SSH Agent 模式，请在「编辑主机」中切换为密码或私钥文件");
        }
    }

    set_state(state, ConnectionState::Connected { latency_ms });
    write_banner(
        term,
        &format!(
            "\x1b[1;32m✓ 已建立加密会话 ({latency_ms} ms)\x1b[0m · 正在打开 xterm-256color 终端与 /proc 实时探针...\r\n"
        ),
    );

    let mut pty_channel = session
        .channel_open_session()
        .await
        .context("打开 SSH 会话通道失败")?;
    pty_channel
        .request_pty(
            false,
            "xterm-256color",
            cols as u32,
            rows as u32,
            0,
            0,
            &[],
        )
        .await
        .context("请求远端 PTY 失败")?;
    pty_channel
        .request_shell(true)
        .await
        .context("启动远端交互 Shell 失败")?;

    // Immediately kick off initial remote directory listing on a multiplexed background channel
    let initial_dir = if profile.default_remote_dir.trim().is_empty() {
        "~".to_string()
    } else {
        profile.default_remote_dir.clone()
    };
    if let Ok(ch) = tokio::time::timeout(Duration::from_secs(4), session.channel_open_session()).await
        && let Ok(ch) = ch
    {
        let q = sftp_queue.clone();
        tokio::spawn(async move {
            run_remote_list_dir_task(ch, initial_dir, q).await;
        });
    }

    let mut probe_tracker = LiveProbeTracker::default();
    let mut probe_interval = tokio::time::interval(Duration::from_secs(3));
    probe_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            msg_opt = pty_channel.wait() => {
                match msg_opt {
                    Some(ChannelMsg::Data { data }) => {
                        let replies = term.ingest(&data);
                        for rep in replies {
                            let _ = pty_channel.data(rep.as_bytes()).await;
                        }
                    }
                    Some(ChannelMsg::ExtendedData { data, .. }) => {
                        let _ = term.ingest(&data);
                    }
                    Some(ChannelMsg::Eof | ChannelMsg::Close) | None => {
                        set_state(state, ConnectionState::Disconnected);
                        write_banner(term, "\r\n\x1b[90m[远端会话已关闭]\x1b[0m\r\n");
                        break;
                    }
                    _ => {}
                }
            }
            cmd_opt = cmd_rx.recv() => {
                match cmd_opt {
                    Some(SshCommand::Input(bytes)) => {
                        pty_channel.data(&bytes[..]).await.context("发送按键数据失败")?;
                    }
                    Some(SshCommand::Resize { cols, rows }) => {
                        let _ = pty_channel.window_change(cols as u32, rows as u32, 0, 0).await;
                    }
                    Some(SshCommand::ListDir { dir }) => {
                        match tokio::time::timeout(Duration::from_secs(5), session.channel_open_session()).await {
                            Ok(Ok(ch)) => {
                                let q = sftp_queue.clone();
                                tokio::spawn(async move {
                                    run_remote_list_dir_task(ch, dir, q).await;
                                });
                            }
                            _ => {
                                sftp_queue.push(SftpEvent::DirError {
                                    dir,
                                    error: "打开远端目录通道超时".into(),
                                });
                            }
                        }
                    }
                    Some(SshCommand::UploadFile {
                        id,
                        local_path,
                        remote_dir,
                        file_name,
                    }) => {
                        match tokio::time::timeout(Duration::from_secs(8), session.channel_open_session()).await {
                            Ok(Ok(ch)) => {
                                let q = sftp_queue.clone();
                                tokio::spawn(async move {
                                    run_remote_upload_task(ch, id, local_path, remote_dir, file_name, q).await;
                                });
                            }
                            _ => {
                                sftp_queue.push(SftpEvent::TransferFailed {
                                    id,
                                    file_name,
                                    error: "无法打开 SSH 文件上传通道".into(),
                                });
                            }
                        }
                    }
                    Some(SshCommand::UploadDir {
                        id,
                        local_path,
                        remote_dir,
                        folder_name,
                    }) => {
                        match tokio::time::timeout(Duration::from_secs(8), session.channel_open_session()).await {
                            Ok(Ok(ch)) => {
                                let q = sftp_queue.clone();
                                tokio::spawn(async move {
                                    run_remote_upload_dir_task(
                                        ch,
                                        id,
                                        local_path,
                                        remote_dir,
                                        folder_name,
                                        q,
                                    )
                                    .await;
                                });
                            }
                            _ => {
                                sftp_queue.push(SftpEvent::TransferFailed {
                                    id,
                                    file_name: format!("{folder_name}/"),
                                    error: "无法打开 SSH 目录上传通道".into(),
                                });
                            }
                        }
                    }
                    Some(SshCommand::DownloadFile {
                        id,
                        remote_path,
                        local_path,
                        file_name,
                        total_bytes,
                    }) => {
                        match tokio::time::timeout(Duration::from_secs(8), session.channel_open_session()).await {
                            Ok(Ok(ch)) => {
                                let q = sftp_queue.clone();
                                tokio::spawn(async move {
                                    run_remote_download_task(
                                        ch,
                                        id,
                                        remote_path,
                                        local_path,
                                        file_name,
                                        total_bytes,
                                        q,
                                    )
                                    .await;
                                });
                            }
                            _ => {
                                sftp_queue.push(SftpEvent::TransferFailed {
                                    id,
                                    file_name,
                                    error: "无法打开 SSH 文件下载通道".into(),
                                });
                            }
                        }
                    }
                    Some(SshCommand::ExecSftpAction {
                        script,
                        success_msg,
                        refresh_dir,
                        timeout_secs,
                    }) => {
                        match tokio::time::timeout(Duration::from_secs(6), session.channel_open_session()).await {
                            Ok(Ok(ch)) => {
                                let q = sftp_queue.clone();
                                tokio::spawn(async move {
                                    run_remote_sftp_action_task(
                                        ch,
                                        script,
                                        success_msg,
                                        refresh_dir,
                                        timeout_secs,
                                        q,
                                    )
                                    .await;
                                });
                            }
                            _ => {
                                sftp_queue.push(SftpEvent::ActionFailed {
                                    error: "打开远端操作通道超时".into(),
                                });
                            }
                        }
                    }
                    Some(SshCommand::Disconnect) | None => {
                        let _ = pty_channel.eof().await;
                        let _ = session.disconnect(Disconnect::ByApplication, "", "en").await;
                        break;
                    }
                }
            }
            _ = probe_interval.tick() => {
                if let Ok(raw_probe) = run_single_probe(&session).await
                    && let Some(snap) = probe_tracker.ingest_bundle(
                        &profile.name,
                        &profile.host,
                        &profile.os_hint,
                        &raw_probe,
                    )
                    && let Ok(mut slot) = snapshot.lock()
                {
                    *slot = Some(snap);
                }
            }
        }
    }

    Ok(())
}

async fn run_remote_list_dir_task(
    mut ch: Channel<Msg>,
    dir: String,
    queue: Arc<SftpEventQueue>,
) {
    let target_expr = if dir.trim() == "~" || dir.trim().is_empty() {
        "\"$HOME\"".to_string()
    } else {
        posix_shell_quote(&dir)
    };
    let script = format!(
        "cd -- {target_expr} && printf '__SNSHELL_PWD__:%s\\n' \"$(pwd -P)\" && LC_ALL=C ls -la"
    );

    if tokio::time::timeout(Duration::from_secs(6), ch.exec(true, script.as_str()))
        .await
        .ok()
        .and_then(Result::ok)
        .is_none()
    {
        queue.push(SftpEvent::DirError {
            dir,
            error: "执行远端目录读取请求失败".into(),
        });
        return;
    }

    let mut stdout = Vec::with_capacity(8192);
    let mut stderr = Vec::new();
    let mut exit_code: Option<u32> = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(8);

    while let Ok(Some(msg)) = tokio::time::timeout_at(deadline, ch.wait()).await {
        match msg {
            ChannelMsg::Data { data } => stdout.extend_from_slice(&data),
            ChannelMsg::ExtendedData { data, .. } => stderr.extend_from_slice(&data),
            ChannelMsg::ExitStatus { exit_status } => exit_code = Some(exit_status),
            ChannelMsg::Eof | ChannelMsg::Close => break,
            _ => {}
        }
    }

    let raw_out = String::from_utf8_lossy(&stdout);
    if exit_code.is_some_and(|code| code != 0) && !raw_out.contains("__SNSHELL_PWD__:") {
        let err_txt = String::from_utf8_lossy(&stderr).trim().to_string();
        queue.push(SftpEvent::DirError {
            dir: dir.clone(),
            error: if err_txt.is_empty() {
                format!("无法打开目录 `{dir}` (不存在或权限不足)")
            } else {
                short_err(&err_txt)
            },
        });
        return;
    }

    let (resolved_dir, entries) = parse_remote_ls_output(&dir, &raw_out);
    queue.push(SftpEvent::DirLoaded {
        dir: resolved_dir,
        entries,
    });
}

async fn run_remote_upload_task(
    mut ch: Channel<Msg>,
    id: Uuid,
    local_path: PathBuf,
    remote_dir: String,
    file_name: String,
    queue: Arc<SftpEventQueue>,
) {
    let mut file = match File::open(&local_path) {
        Ok(f) => f,
        Err(e) => {
            queue.push(SftpEvent::TransferFailed {
                id,
                file_name,
                error: format!("读取本地文件失败: {e}"),
            });
            return;
        }
    };
    let total_bytes = file.metadata().map(|m| m.len()).unwrap_or(0);
    let remote_target = resolve_posix_path(&remote_dir, &file_name);
    let cmd = format!("cat > {}", posix_shell_quote(&remote_target));

    if let Err(e) = ch.exec(true, cmd.as_str()).await {
        queue.push(SftpEvent::TransferFailed {
            id,
            file_name,
            error: format!("启动远端写入失败: {e}"),
        });
        return;
    }

    let mut buf = vec![0u8; 64 * 1024];
    let mut sent_bytes: u64 = 0;
    let started_at = Instant::now();
    let mut last_report = Instant::now();

    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if let Err(e) = ch.data(&buf[..n]).await {
                    queue.push(SftpEvent::TransferFailed {
                        id,
                        file_name,
                        error: format!("上传中断: {e}"),
                    });
                    return;
                }
                sent_bytes += n as u64;
                if last_report.elapsed() >= Duration::from_millis(80) || sent_bytes == total_bytes {
                    let secs = started_at.elapsed().as_secs_f32().max(0.001);
                    let speed_mbps = (sent_bytes as f32 / (1024.0 * 1024.0)) / secs;
                    queue.push(SftpEvent::TransferProgress {
                        id,
                        transferred_bytes: sent_bytes,
                        total_bytes,
                        speed_mbps,
                    });
                    last_report = Instant::now();
                }
            }
            Err(e) => {
                queue.push(SftpEvent::TransferFailed {
                    id,
                    file_name,
                    error: format!("本地磁盘读取异常: {e}"),
                });
                return;
            }
        }
    }

    let _ = ch.eof().await;

    let mut stderr = Vec::new();
    let mut exit_code: Option<u32> = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while let Ok(Some(msg)) = tokio::time::timeout_at(deadline, ch.wait()).await {
        match msg {
            ChannelMsg::ExtendedData { data, .. } => stderr.extend_from_slice(&data),
            ChannelMsg::ExitStatus { exit_status } => exit_code = Some(exit_status),
            ChannelMsg::Close => break,
            _ => {}
        }
    }

    if exit_code.is_some_and(|c| c != 0) {
        let err_msg = String::from_utf8_lossy(&stderr).trim().to_string();
        queue.push(SftpEvent::TransferFailed {
            id,
            file_name,
            error: if err_msg.is_empty() {
                "远端写入失败 (请检查目录写入权限或磁盘空间)".into()
            } else {
                short_err(&err_msg)
            },
        });
        return;
    }

    queue.push(SftpEvent::TransferCompleted {
        id,
        direction: TransferDirection::Upload,
        file_name,
        remote_dir,
    });
}

async fn run_remote_upload_dir_task(
    mut ch: Channel<Msg>,
    id: Uuid,
    local_path: PathBuf,
    remote_dir: String,
    folder_name: String,
    queue: Arc<SftpEventQueue>,
) {
    let display_name = format!("{folder_name}/");
    let (entries, total_bytes) = match collect_directory_entries(&local_path, &folder_name) {
        Ok(res) => res,
        Err(e) => {
            queue.push(SftpEvent::TransferFailed {
                id,
                file_name: display_name,
                error: short_err(&format!("{e:#}")),
            });
            return;
        }
    };

    queue.push(SftpEvent::TransferProgress {
        id,
        transferred_bytes: 0,
        total_bytes,
        speed_mbps: 0.0,
    });

    let remote_dir_q = posix_shell_quote(&remote_dir);
    let cmd = format!("mkdir -p -- {remote_dir_q} && cd -- {remote_dir_q} && tar -xf -");
    if let Err(e) = ch.exec(true, cmd.as_str()).await {
        queue.push(SftpEvent::TransferFailed {
            id,
            file_name: display_name,
            error: format!("启动远端目录解包失败: {e}"),
        });
        return;
    }

    let mut buf = vec![0u8; 64 * 1024];
    let mut sent_bytes: u64 = 0;
    let started_at = Instant::now();
    let mut last_report = Instant::now();

    for entry in entries {
        match entry.kind {
            TarWalkKind::Directory => {
                let header = build_tar_header_blocks(&entry.rel_path, true, 0, entry.mtime);
                if let Err(e) = ch.data(header.as_slice()).await {
                    queue.push(SftpEvent::TransferFailed {
                        id,
                        file_name: display_name,
                        error: format!("目录上传中断: {e}"),
                    });
                    return;
                }
            }
            TarWalkKind::File { local_path, size } => {
                let mut file = match File::open(&local_path) {
                    Ok(f) => f,
                    Err(e) => {
                        queue.push(SftpEvent::TransferFailed {
                            id,
                            file_name: display_name,
                            error: format!("读取本地文件失败 ({}): {e}", entry.rel_path),
                        });
                        return;
                    }
                };
                // Re-read current length right before writing header so tar alignment is exact.
                let exact_size = file.metadata().map(|m| m.len()).unwrap_or(size);
                let header =
                    build_tar_header_blocks(&entry.rel_path, false, exact_size, entry.mtime);
                if let Err(e) = ch.data(header.as_slice()).await {
                    queue.push(SftpEvent::TransferFailed {
                        id,
                        file_name: display_name,
                        error: format!("目录上传中断: {e}"),
                    });
                    return;
                }

                let mut remaining = exact_size;
                while remaining > 0 {
                    let to_read = (remaining as usize).min(buf.len());
                    match file.read(&mut buf[..to_read]) {
                        Ok(0) => {
                            // File was truncated concurrently; zero-pad to preserve tar framing.
                            buf[..to_read].fill(0);
                            if let Err(e) = ch.data(&buf[..to_read]).await {
                                queue.push(SftpEvent::TransferFailed {
                                    id,
                                    file_name: display_name,
                                    error: format!("目录上传中断: {e}"),
                                });
                                return;
                            }
                            remaining -= to_read as u64;
                            sent_bytes = sent_bytes.saturating_add(to_read as u64);
                        }
                        Ok(n) => {
                            if let Err(e) = ch.data(&buf[..n]).await {
                                queue.push(SftpEvent::TransferFailed {
                                    id,
                                    file_name: display_name,
                                    error: format!("目录上传中断: {e}"),
                                });
                                return;
                            }
                            remaining -= n as u64;
                            sent_bytes = sent_bytes.saturating_add(n as u64);
                            if last_report.elapsed() >= Duration::from_millis(80)
                                || sent_bytes >= total_bytes
                            {
                                let secs = started_at.elapsed().as_secs_f32().max(0.001);
                                let speed_mbps = (sent_bytes as f32 / (1024.0 * 1024.0)) / secs;
                                queue.push(SftpEvent::TransferProgress {
                                    id,
                                    transferred_bytes: sent_bytes.min(total_bytes.max(sent_bytes)),
                                    total_bytes: total_bytes.max(sent_bytes),
                                    speed_mbps,
                                });
                                last_report = Instant::now();
                            }
                        }
                        Err(e) => {
                            queue.push(SftpEvent::TransferFailed {
                                id,
                                file_name: display_name,
                                error: format!("本地磁盘读取异常: {e}"),
                            });
                            return;
                        }
                    }
                }

                let pad = padding_len(exact_size);
                if pad > 0 {
                    let zeros = [0u8; 512];
                    if let Err(e) = ch.data(&zeros[..pad]).await {
                        queue.push(SftpEvent::TransferFailed {
                            id,
                            file_name: display_name,
                            error: format!("目录上传中断: {e}"),
                        });
                        return;
                    }
                }
            }
        }
    }

    if let Err(e) = ch.data(&TAR_EOF_TRAILER[..]).await {
        queue.push(SftpEvent::TransferFailed {
            id,
            file_name: display_name,
            error: format!("结束目录流写入失败: {e}"),
        });
        return;
    }

    let _ = ch.eof().await;

    let mut stderr = Vec::new();
    let mut exit_code: Option<u32> = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    while let Ok(Some(msg)) = tokio::time::timeout_at(deadline, ch.wait()).await {
        match msg {
            ChannelMsg::ExtendedData { data, .. } => stderr.extend_from_slice(&data),
            ChannelMsg::ExitStatus { exit_status } => exit_code = Some(exit_status),
            ChannelMsg::Close => break,
            _ => {}
        }
    }

    if exit_code.is_some_and(|c| c != 0) {
        let err_msg = String::from_utf8_lossy(&stderr).trim().to_string();
        queue.push(SftpEvent::TransferFailed {
            id,
            file_name: display_name,
            error: if err_msg.is_empty() {
                "远端解包目录失败 (请检查目录权限或 tar 命令)".into()
            } else {
                short_err(&err_msg)
            },
        });
        return;
    }

    queue.push(SftpEvent::TransferCompleted {
        id,
        direction: TransferDirection::Upload,
        file_name: display_name,
        remote_dir,
    });
}

async fn run_remote_download_task(
    mut ch: Channel<Msg>,
    id: Uuid,
    remote_path: String,
    local_path: PathBuf,
    file_name: String,
    total_bytes: u64,
    queue: Arc<SftpEventQueue>,
) {
    let cmd = format!("cat -- {}", posix_shell_quote(&remote_path));
    if let Err(e) = ch.exec(true, cmd.as_str()).await {
        queue.push(SftpEvent::TransferFailed {
            id,
            file_name,
            error: format!("请求远端文件失败: {e}"),
        });
        return;
    }

    let mut out_file = match File::create(&local_path) {
        Ok(f) => f,
        Err(e) => {
            queue.push(SftpEvent::TransferFailed {
                id,
                file_name,
                error: format!("创建本地保存文件失败: {e}"),
            });
            return;
        }
    };

    let mut received_bytes: u64 = 0;
    let mut stderr = Vec::new();
    let mut exit_code: Option<u32> = None;
    let started_at = Instant::now();
    let mut last_report = Instant::now();

    while let Some(msg) = ch.wait().await {
        match msg {
            ChannelMsg::Data { data } => {
                if let Err(e) = out_file.write_all(&data) {
                    queue.push(SftpEvent::TransferFailed {
                        id,
                        file_name,
                        error: format!("写入本地磁盘失败: {e}"),
                    });
                    return;
                }
                received_bytes += data.len() as u64;
                if last_report.elapsed() >= Duration::from_millis(80) {
                    let secs = started_at.elapsed().as_secs_f32().max(0.001);
                    let speed_mbps = (received_bytes as f32 / (1024.0 * 1024.0)) / secs;
                    queue.push(SftpEvent::TransferProgress {
                        id,
                        transferred_bytes: received_bytes,
                        total_bytes: total_bytes.max(received_bytes),
                        speed_mbps,
                    });
                    last_report = Instant::now();
                }
            }
            ChannelMsg::ExtendedData { data, .. } => stderr.extend_from_slice(&data),
            ChannelMsg::ExitStatus { exit_status } => exit_code = Some(exit_status),
            ChannelMsg::Close => break,
            _ => {}
        }
    }

    let _ = out_file.flush();
    if exit_code.is_some_and(|c| c != 0) {
        let _ = std::fs::remove_file(&local_path);
        let err_msg = String::from_utf8_lossy(&stderr).trim().to_string();
        queue.push(SftpEvent::TransferFailed {
            id,
            file_name,
            error: if err_msg.is_empty() {
                "下载失败 (无读取权限或文件不存在)".into()
            } else {
                short_err(&err_msg)
            },
        });
        return;
    }

    queue.push(SftpEvent::TransferCompleted {
        id,
        direction: TransferDirection::Download,
        file_name,
        remote_dir: String::new(),
    });
}

async fn run_remote_sftp_action_task(
    mut ch: Channel<Msg>,
    script: String,
    success_msg: String,
    refresh_dir: String,
    timeout_secs: u64,
    queue: Arc<SftpEventQueue>,
) {
    if tokio::time::timeout(Duration::from_secs(6), ch.exec(true, script.as_str()))
        .await
        .ok()
        .and_then(Result::ok)
        .is_none()
    {
        queue.push(SftpEvent::ActionFailed {
            error: "执行远端文件操作失败".into(),
        });
        return;
    }

    let mut stderr = Vec::new();
    let mut exit_code: Option<u32> = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_secs.max(10));

    while let Ok(Some(msg)) = tokio::time::timeout_at(deadline, ch.wait()).await {
        match msg {
            ChannelMsg::ExtendedData { data, .. } => stderr.extend_from_slice(&data),
            ChannelMsg::ExitStatus { exit_status } => exit_code = Some(exit_status),
            ChannelMsg::Eof | ChannelMsg::Close => break,
            _ => {}
        }
    }

    if exit_code.is_some_and(|code| code != 0) {
        let err_txt = String::from_utf8_lossy(&stderr).trim().to_string();
        queue.push(SftpEvent::ActionFailed {
            error: if err_txt.is_empty() {
                "远端文件操作失败（请检查权限或路径）".into()
            } else {
                short_err(&err_txt)
            },
        });
        return;
    }

    queue.push(SftpEvent::ActionCompleted {
        message: success_msg,
        refresh_dir,
    });
}

async fn run_single_probe(session: &client::Handle<LiveClientHandler>) -> Result<String> {
    let mut ch =
        tokio::time::timeout(Duration::from_secs(3), session.channel_open_session()).await??;
    tokio::time::timeout(Duration::from_secs(3), ch.exec(true, REMOTE_PROBE_SCRIPT)).await??;

    let mut out = Vec::with_capacity(4096);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    while let Ok(Some(msg)) = tokio::time::timeout_at(deadline, ch.wait()).await {
        match msg {
            ChannelMsg::Data { data } => out.extend_from_slice(&data),
            ChannelMsg::Eof | ChannelMsg::Close => break,
            _ => {}
        }
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

fn expand_tilde(raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\"))
        && let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(raw)
}

fn set_state(slot: &Arc<Mutex<ConnectionState>>, next: ConnectionState) {
    if let Ok(mut guard) = slot.lock() {
        *guard = next;
    }
}

fn write_banner(term: &Arc<SharedTerminalState>, msg: &str) {
    let _ = term.ingest(msg.as_bytes());
}

fn short_err(full: &str) -> String {
    let first = full.lines().next().unwrap_or("连接异常");
    if first.chars().count() > 38 {
        let truncated: String = first.chars().take(38).collect();
        format!("{truncated}...")
    } else {
        first.to_string()
    }
}
