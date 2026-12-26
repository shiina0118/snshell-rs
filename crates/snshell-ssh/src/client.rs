use std::{sync::Arc, time::Duration};

use russh::client;
use serde::{Deserialize, Serialize};
use snshell_core::HostProfile;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SshError {
    #[error("SSH transport error: {0}")]
    Transport(String),

    #[error("Authentication rejected for `{0}`")]
    AuthRejected(String),

    #[error("Channel `{0}` closed unexpectedly")]
    ChannelClosed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostKeyPolicy {
    AcceptNew,
    StrictKnownHosts,
    PromptInteractive,
}

/// Logical channel types multiplexed over a single SSH TCP connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MultiplexChannelRole {
    /// Primary interactive PTY terminal (`xterm-256color`).
    InteractivePty { cols: u32, rows: u32 },
    /// Background SFTP subsystem channel (`sftp` v3).
    SftpSubsystem,
    /// Low-overhead periodic `/proc` probe channel for the left monitor panel.
    MonitorExecProbe,
}

/// Connection blueprint built from a `HostProfile`.
#[derive(Debug, Clone)]
pub struct SshConnectionBuilder {
    pub profile: HostProfile,
    pub keepalive_interval: Duration,
    pub inactivity_timeout: Duration,
    pub host_key_policy: HostKeyPolicy,
}

impl SshConnectionBuilder {
    pub fn from_profile(profile: HostProfile) -> Self {
        Self {
            profile,
            keepalive_interval: Duration::from_secs(15),
            inactivity_timeout: Duration::from_secs(120),
            host_key_policy: HostKeyPolicy::AcceptNew,
        }
    }

    /// Builds the `russh::client::Config` used when opening the underlying TCP session.
    pub fn build_russh_config(&self) -> Arc<client::Config> {
        let cfg = client::Config {
            inactivity_timeout: Some(self.inactivity_timeout),
            keepalive_interval: Some(self.keepalive_interval),
            nodelay: true,
            ..Default::default()
        };
        Arc::new(cfg)
    }

    /// Standard FinalShell-style channel plan opened once authentication succeeds.
    pub fn default_channel_plan(&self, cols: u32, rows: u32) -> Vec<MultiplexChannelRole> {
        vec![
            MultiplexChannelRole::InteractivePty { cols, rows },
            MultiplexChannelRole::SftpSubsystem,
            MultiplexChannelRole::MonitorExecProbe,
        ]
    }
}
