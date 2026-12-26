use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, bail};
use russh::{
    ChannelMsg, Disconnect, client,
    keys::{PrivateKeyWithHashAlg, PublicKeyOrCertificate, load_secret_key},
};
use snshell_core::{AuthMethod, ConnectionState, HostProfile};
use snshell_monitor::{LiveProbeTracker, REMOTE_PROBE_SCRIPT, ServerSnapshot};
use snshell_terminal::SharedTerminalState;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

enum SshCommand {
    Input(Vec<u8>),
    Resize { cols: u16, rows: u16 },
    Disconnect,
}

struct LiveClientHandler;

impl client::Handler for LiveClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        _server_public_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        // Phase 1: AcceptNew / permissive host key check; StrictKnownHosts store lands in Phase 2.
        Ok(true)
    }
}

/// Real async multiplexed SSHv2 session driving both an interactive `xterm-256color` PTY channel
/// and a periodic agentless `/proc` telemetry probe channel over a single TCP connection.
pub struct LiveSshSession {
    pub terminal: Arc<SharedTerminalState>,
    pub state: Arc<Mutex<ConnectionState>>,
    pub snapshot: Arc<Mutex<Option<ServerSnapshot>>>,
    cmd_tx: UnboundedSender<SshCommand>,
}

impl LiveSshSession {
    pub fn connect(profile: HostProfile, cols: u16, rows: u16) -> Self {
        let terminal = SharedTerminalState::new(cols, rows);
        let state = Arc::new(Mutex::new(ConnectionState::Connecting));
        let snapshot = Arc::new(Mutex::new(None));
        let (cmd_tx, cmd_rx) = unbounded_channel();

        let t_term = terminal.clone();
        let t_state = state.clone();
        let t_snap = snapshot.clone();

        let _ = thread::Builder::new()
            .name(format!("snshell-ssh-{}", profile.name))
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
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
                    if let Err(err) =
                        run_ssh_session(profile, cols, rows, &t_term, &t_state, &t_snap, cmd_rx)
                            .await
                    {
                        let msg = format!("{err:#}");
                        set_state(&t_state, ConnectionState::Failed(short_err(&msg)));
                        write_banner(
                            &t_term,
                            &format!(
                                "\r\n\x1b[1;31m✗ SSH 连接中断或认证失败:\x1b[0m {msg}\r\n\
                                 \x1b[90m提示: 可点击右上角「编辑凭据」核对 IP、端口、密码或私钥路径后一键重连。\x1b[0m\r\n"
                            ),
                        );
                    }
                });
            });

        Self {
            terminal,
            state,
            snapshot,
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

async fn run_ssh_session(
    profile: HostProfile,
    cols: u16,
    rows: u16,
    term: &Arc<SharedTerminalState>,
    state: &Arc<Mutex<ConnectionState>>,
    snapshot: &Arc<Mutex<Option<ServerSnapshot>>>,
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
                bail!("尚未填写登录密码，请点击右上角「编辑凭据」输入密码");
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
            bail!("当前主机配置为 SSH Agent 模式，请在「编辑凭据」中切换为密码或私钥文件");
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

async fn run_single_probe(session: &client::Handle<LiveClientHandler>) -> Result<String> {
    let mut ch = tokio::time::timeout(Duration::from_secs(3), session.channel_open_session()).await??;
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
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            return PathBuf::from(home).join(rest);
        }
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
    if first.chars().count() > 36 {
        let truncated: String = first.chars().take(36).collect();
        format!("{truncated}...")
    } else {
        first.to_string()
    }
}
