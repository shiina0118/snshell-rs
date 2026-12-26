use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Unique identifier for an open workbench tab / session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SessionId(pub Uuid);

impl SessionId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for SessionId {
    fn default() -> Self {
        Self::new()
    }
}

/// Session backend type opened inside a tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionKind {
    SshRemote {
        host_id: String,
    },
    LocalShell {
        shell_name: String,
    },
}

/// Live transport health indicator for a tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectionState {
    Connecting,
    Connected { latency_ms: u32 },
    Reconnecting { attempt: u32 },
    Failed(String),
    Disconnected,
}

impl ConnectionState {
    pub fn status_text(&self) -> String {
        match self {
            Self::Connecting => "正在连接...".into(),
            Self::Connected { latency_ms } => format!("已连接 · {latency_ms} ms"),
            Self::Reconnecting { attempt } => format!("重连中 (#{attempt})"),
            Self::Failed(reason) => format!("连接失败: {reason}"),
            Self::Disconnected => "已退出".into(),
        }
    }

    pub fn is_online(&self) -> bool {
        matches!(self, Self::Connected { .. })
    }

    pub fn is_connecting(&self) -> bool {
        matches!(self, Self::Connecting | Self::Reconnecting { .. })
    }
}

/// Metadata for an active tab in the workbench.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionDescriptor {
    pub id: SessionId,
    pub title: String,
    pub subtitle: String,
    pub kind: SessionKind,
    pub state: ConnectionState,
    pub follow_terminal_cwd: bool,
    pub current_dir: String,
}
