use serde::{Deserialize, Serialize};

/// Sentinel `group_id` for top-level (ungrouped) hosts rendered outside any group folder.
pub const UNGROUPED_GROUP_ID: &str = "";

/// Remote connection protocol for a managed host asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HostProtocol {
    #[default]
    Ssh,
    Rdp,
}

impl HostProtocol {
    pub fn short_badge(self) -> &'static str {
        match self {
            Self::Ssh => "SSH",
            Self::Rdp => "RDP",
        }
    }

    pub fn default_port(self) -> u16 {
        match self {
            Self::Ssh => 22,
            Self::Rdp => 3389,
        }
    }

    pub fn default_username(self) -> &'static str {
        match self {
            Self::Ssh => "root",
            Self::Rdp => "Administrator",
        }
    }
}

/// Display resolution / window mode when launching Windows native `mstsc.exe`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RdpDisplayMode {
    #[default]
    Fullscreen,
    Windowed1080p,
    Windowed900p,
}

impl RdpDisplayMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fullscreen => "全屏独占",
            Self::Windowed1080p => "1920×1080 自适应",
            Self::Windowed900p => "1600×900 窗口",
        }
    }

    pub fn dimensions(self) -> Option<(u32, u32)> {
        match self {
            Self::Fullscreen => None,
            Self::Windowed1080p => Some((1920, 1080)),
            Self::Windowed900p => Some((1600, 900)),
        }
    }
}

/// Windows Remote Desktop (`mstsc`) session options attached to a `HostProfile`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RdpOptions {
    #[serde(default)]
    pub domain: String,
    #[serde(default)]
    pub display_mode: RdpDisplayMode,
    #[serde(default = "default_true")]
    pub share_clipboard: bool,
    #[serde(default)]
    pub share_drives: bool,
    #[serde(default)]
    pub admin_console: bool,
}

impl Default for RdpOptions {
    fn default() -> Self {
        Self {
            domain: String::new(),
            display_mode: RdpDisplayMode::Fullscreen,
            share_clipboard: true,
            share_drives: false,
            admin_console: false,
        }
    }
}

/// Authentication strategies supported by an SSH or RDP host profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuthMethod {
    Password {
        #[serde(default)]
        password: String,
        #[serde(default = "default_true")]
        remember: bool,
    },
    PrivateKey {
        key_path: String,
        #[serde(default)]
        passphrase: Option<String>,
    },
    SshAgent,
}

fn default_true() -> bool {
    true
}

impl AuthMethod {
    pub fn short_label(&self) -> &'static str {
        match self {
            Self::Password { .. } => "密码认证",
            Self::PrivateKey { .. } => "私钥认证",
            Self::SshAgent => "SSH Agent",
        }
    }
}

/// SSH port-forwarding mode (`-L`, `-R`, `-D`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PortForwardKind {
    Local,
    Remote,
    DynamicSocks5,
}

/// Declarative SSH tunnel rule attached to a host profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortForwardRule {
    pub name: String,
    pub kind: PortForwardKind,
    pub bind_addr: String,
    pub bind_port: u16,
    pub target_host: String,
    pub target_port: u16,
    pub auto_start: bool,
}

/// Folder group in the host tree manager.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostGroup {
    pub id: String,
    pub name: String,
    pub description: String,
    pub expanded: bool,
}

/// Connection profile for a remote SSH or Windows RDP host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostProfile {
    pub id: String,
    #[serde(default)]
    pub group_id: String,
    #[serde(default)]
    pub protocol: HostProtocol,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub os_hint: String,
    pub region_tag: String,
    pub auth: AuthMethod,
    pub jump_host_id: Option<String>,
    pub default_remote_dir: String,
    pub favorite: bool,
    #[serde(default)]
    pub rdp: RdpOptions,
    #[serde(default)]
    pub tunnels: Vec<PortForwardRule>,
}

impl HostProfile {
    pub fn is_rdp(&self) -> bool {
        self.protocol == HostProtocol::Rdp
    }

    pub fn endpoint(&self) -> String {
        if self.is_rdp() && !self.rdp.domain.trim().is_empty() {
            format!(
                "{}\\{}@{}:{}",
                self.rdp.domain.trim(),
                self.username,
                self.host,
                self.port
            )
        } else {
            format!("{}@{}:{}", self.username, self.host, self.port)
        }
    }

    /// Returns whether this host already has non-empty credentials ready for immediate login.
    pub fn has_usable_credentials(&self) -> bool {
        match &self.auth {
            AuthMethod::Password { password, .. } => !password.trim().is_empty(),
            AuthMethod::PrivateKey { key_path, .. } => {
                !self.is_rdp() && !key_path.trim().is_empty()
            }
            AuthMethod::SshAgent => false,
        }
    }

    /// Case-insensitive substring match against display name, host, protocol, region tag, and OS hint.
    pub fn matches_query(&self, normalized_query: &str) -> bool {
        normalized_query.is_empty()
            || self.name.to_ascii_lowercase().contains(normalized_query)
            || self.host.to_ascii_lowercase().contains(normalized_query)
            || self
                .protocol
                .short_badge()
                .to_ascii_lowercase()
                .contains(normalized_query)
            || self
                .region_tag
                .to_ascii_lowercase()
                .contains(normalized_query)
            || self.os_hint.to_ascii_lowercase().contains(normalized_query)
    }
}

/// Reusable quick command snippet shown in the terminal toolbar / command manager.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickCommand {
    pub id: String,
    pub label: String,
    pub command: String,
    pub category: String,
}

impl QuickCommand {
    /// Whether clicking this quick command automatically sends trailing `\r` to execute immediately.
    pub fn auto_enter(&self) -> bool {
        self.command.ends_with('\r') || self.command.ends_with('\n')
    }

    /// Command text stripped of trailing `\r`/`\n` for clean display and editing.
    pub fn display_command(&self) -> &str {
        self.command.trim_end_matches(['\r', '\n'])
    }
}

/// Complete host asset inventory (groups, server profiles, quick commands).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HostInventory {
    pub groups: Vec<HostGroup>,
    pub hosts: Vec<HostProfile>,
    pub quick_commands: Vec<QuickCommand>,
    #[serde(default)]
    pub recent_host_ids: Vec<String>,
}

impl HostInventory {
    pub fn find_host(&self, host_id: &str) -> Option<&HostProfile> {
        self.hosts.iter().find(|h| h.id == host_id)
    }

    pub fn find_group(&self, group_id: &str) -> Option<&HostGroup> {
        self.groups.iter().find(|g| g.id == group_id)
    }

    /// Creates and appends a new host group, returning the created group.
    pub fn create_group(&mut self, name: impl Into<String>, description: impl Into<String>) -> HostGroup {
        let base_id = format!("grp-{}", crate::SessionId::new().0);
        let group = HostGroup {
            id: base_id,
            name: name.into().trim().to_string(),
            description: description.into().trim().to_string(),
            expanded: true,
        };
        self.groups.push(group.clone());
        group
    }

    /// Renames an existing host group (and optionally updates its description).
    pub fn rename_group(
        &mut self,
        group_id: &str,
        new_name: impl Into<String>,
        new_description: Option<String>,
    ) -> bool {
        let trimmed = new_name.into().trim().to_string();
        if trimmed.is_empty() {
            return false;
        }
        if let Some(grp) = self.groups.iter_mut().find(|g| g.id == group_id) {
            grp.name = trimmed;
            if let Some(desc) = new_description {
                grp.description = desc.trim().to_string();
            }
            true
        } else {
            false
        }
    }

    /// Removes a custom host group.
    ///
    /// When `delete_hosts` is `false`, any hosts belonging to the removed group are
    /// moved to top-level ungrouped (`UNGROUPED_GROUP_ID`). Returns removed host IDs.
    pub fn remove_group(&mut self, group_id: &str, delete_hosts: bool) -> Option<Vec<String>> {
        let pos = self.groups.iter().position(|g| g.id == group_id)?;
        self.groups.remove(pos);

        let mut removed_host_ids = Vec::new();
        if delete_hosts {
            self.hosts.retain(|h| {
                if h.group_id == group_id {
                    removed_host_ids.push(h.id.clone());
                    false
                } else {
                    true
                }
            });
            self.recent_host_ids
                .retain(|rid| !removed_host_ids.contains(rid));
        } else {
            for host in &mut self.hosts {
                if host.group_id == group_id {
                    host.group_id = UNGROUPED_GROUP_ID.to_string();
                }
            }
        }

        Some(removed_host_ids)
    }

    /// Returns top-level hosts that do not belong to any custom group (matching `query`).
    pub fn ungrouped_hosts<'a>(&'a self, query: &str) -> Vec<&'a HostProfile> {
        let normalized = query.trim().to_ascii_lowercase();
        self.hosts
            .iter()
            .filter(|h| {
                h.group_id.is_empty() || !self.groups.iter().any(|g| g.id == h.group_id)
            })
            .filter(|h| h.matches_query(&normalized))
            .collect()
    }

    pub fn upsert_host(&mut self, profile: HostProfile) {
        if let Some(existing) = self.hosts.iter_mut().find(|h| h.id == profile.id) {
            *existing = profile;
        } else {
            self.hosts.insert(0, profile);
        }
    }

    pub fn remove_host(&mut self, host_id: &str) {
        self.hosts.retain(|h| h.id != host_id);
        self.recent_host_ids.retain(|id| id != host_id);
    }

    /// Inserts a new quick command or updates an existing one in-place (preserving order).
    pub fn upsert_quick_command(&mut self, cmd: QuickCommand) {
        if let Some(existing) = self.quick_commands.iter_mut().find(|q| q.id == cmd.id) {
            *existing = cmd;
        } else {
            self.quick_commands.push(cmd);
        }
    }

    /// Removes a quick command by ID, returning `true` if removed.
    pub fn remove_quick_command(&mut self, cmd_id: &str) -> bool {
        let before = self.quick_commands.len();
        self.quick_commands.retain(|q| q.id != cmd_id);
        self.quick_commands.len() != before
    }

    /// Moves a quick command up (`delta = -1`) or down (`delta = 1`) in display order.
    pub fn move_quick_command(&mut self, cmd_id: &str, delta: i32) -> bool {
        let Some(pos) = self.quick_commands.iter().position(|q| q.id == cmd_id) else {
            return false;
        };
        let target = if delta < 0 {
            if pos == 0 {
                return false;
            }
            pos - 1
        } else if delta > 0 {
            if pos + 1 >= self.quick_commands.len() {
                return false;
            }
            pos + 1
        } else {
            return false;
        };
        self.quick_commands.swap(pos, target);
        true
    }

    /// Records a host as most-recently connected (deduplicated, capped at 8 entries).
    pub fn record_recent_host(&mut self, host_id: &str) {
        self.recent_host_ids.retain(|id| id != host_id);
        self.recent_host_ids.insert(0, host_id.to_string());
        self.recent_host_ids.truncate(8);
    }

    /// Returns recently connected hosts in recency order, backfilled with favorite/other hosts.
    pub fn recent_or_suggested_hosts(&self, limit: usize) -> Vec<&HostProfile> {
        let mut out: Vec<&HostProfile> = Vec::new();
        for rid in &self.recent_host_ids {
            if let Some(h) = self.find_host(rid)
                && !out.iter().any(|existing| existing.id == h.id)
            {
                out.push(h);
                if out.len() >= limit {
                    return out;
                }
            }
        }
        for h in &self.hosts {
            if !out.iter().any(|existing| existing.id == h.id) {
                out.push(h);
                if out.len() >= limit {
                    break;
                }
            }
        }
        out
    }

    pub fn hosts_in_group<'a>(&'a self, group_id: &str, query: &str) -> Vec<&'a HostProfile> {
        let normalized = query.trim().to_ascii_lowercase();
        self.hosts
            .iter()
            .filter(|h| h.group_id == group_id && h.matches_query(&normalized))
            .collect()
    }

    /// Clean initial workspace with zero simulated hosts or groups.
    pub fn new_clean() -> Self {
        Self {
            groups: Vec::new(),
            hosts: Vec::new(),
            quick_commands: Self::default_quick_commands(),
            recent_host_ids: Vec::new(),
        }
    }

    /// Purges legacy built-in prototype demo hosts & groups (`host-prod-api-01`, `grp-prod`, etc.)
    /// left behind in older `.snshell/config.json` files, without touching user-created UUID entries.
    pub fn strip_legacy_demo_entries(&mut self) -> bool {
        const LEGACY_DEMO_HOSTS: &[&str] = &[
            "host-prod-api-01",
            "host-prod-db-01",
            "host-hk-bgp",
            "host-stage-k8s",
        ];
        const LEGACY_DEMO_GROUPS: &[&str] = &["grp-prod", "grp-edge", "grp-stage"];

        let before_hosts = self.hosts.len();
        let before_groups = self.groups.len();
        let before_recent = self.recent_host_ids.len();

        self.hosts
            .retain(|h| !LEGACY_DEMO_HOSTS.contains(&h.id.as_str()));
        self.recent_host_ids
            .retain(|id| !LEGACY_DEMO_HOSTS.contains(&id.as_str()));
        self.groups.retain(|g| {
            !LEGACY_DEMO_GROUPS.contains(&g.id.as_str())
                || self.hosts.iter().any(|h| h.group_id == g.id)
        });

        self.hosts.len() != before_hosts
            || self.groups.len() != before_groups
            || self.recent_host_ids.len() != before_recent
    }

    pub fn default_quick_commands() -> Vec<QuickCommand> {
        vec![
            QuickCommand {
                id: "qc-ls".into(),
                label: "目录列表 (ls -la)".into(),
                command: "ls -la\r".into(),
                category: "常用".into(),
            },
            QuickCommand {
                id: "qc-docker".into(),
                label: "容器状态 (docker ps)".into(),
                command: "docker ps\r".into(),
                category: "容器".into(),
            },
            QuickCommand {
                id: "qc-df".into(),
                label: "磁盘空间 (df -h)".into(),
                command: "df -h\r".into(),
                category: "巡检".into(),
            },
            QuickCommand {
                id: "qc-free".into(),
                label: "内存概览 (free -h)".into(),
                command: "free -h\r".into(),
                category: "巡检".into(),
            },
            QuickCommand {
                id: "qc-git".into(),
                label: "Git 状态 (git status)".into(),
                command: "git status\r".into(),
                category: "开发".into(),
            },
        ]
    }
}
