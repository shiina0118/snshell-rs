use serde::{Deserialize, Serialize};

/// Sentinel `group_id` for top-level (ungrouped) hosts rendered outside any group folder.
pub const UNGROUPED_GROUP_ID: &str = "";

/// Authentication strategies supported by an SSH host profile.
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

/// Connection profile for a remote SSH host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostProfile {
    pub id: String,
    #[serde(default)]
    pub group_id: String,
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
    pub is_demo: bool,
    #[serde(default)]
    pub tunnels: Vec<PortForwardRule>,
}

impl HostProfile {
    pub fn endpoint(&self) -> String {
        format!("{}@{}:{}", self.username, self.host, self.port)
    }

    /// Case-insensitive substring match against display name, host, region tag, and OS hint.
    pub fn matches_query(&self, normalized_query: &str) -> bool {
        normalized_query.is_empty()
            || self.name.to_ascii_lowercase().contains(normalized_query)
            || self.host.to_ascii_lowercase().contains(normalized_query)
            || self
                .region_tag
                .to_ascii_lowercase()
                .contains(normalized_query)
            || self.os_hint.to_ascii_lowercase().contains(normalized_query)
    }
}

/// Reusable quick command snippet shown in the terminal toolbar / command drawer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickCommand {
    pub id: String,
    pub label: String,
    pub command: String,
    pub category: String,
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

    /// Built-in sample workspace; user-created or edited hosts have `is_demo = false` and use live `russh`.
    pub fn sample_workspace() -> Self {
        let groups = vec![
            HostGroup {
                id: "grp-prod".into(),
                name: "生产核心集群".into(),
                description: "华东主可用区高可用业务节点".into(),
                expanded: true,
            },
            HostGroup {
                id: "grp-edge".into(),
                name: "海外与边缘网关".into(),
                description: "BGP 接入层与跨境加速代理".into(),
                expanded: true,
            },
            HostGroup {
                id: "grp-stage".into(),
                name: "预发与容器实验区".into(),
                description: "K8s 测试节点与构建机".into(),
                expanded: true,
            },
        ];

        let hosts = vec![
            HostProfile {
                id: "host-prod-api-01".into(),
                group_id: "grp-prod".into(),
                name: "prod-api-gateway-01".into(),
                host: "10.24.1.11".into(),
                port: 22,
                username: "root".into(),
                os_hint: "Ubuntu 24.04 LTS".into(),
                region_tag: "CN-Shanghai".into(),
                auth: AuthMethod::PrivateKey {
                    key_path: "~/.ssh/id_ed25519".into(),
                    passphrase: None,
                },
                jump_host_id: None,
                default_remote_dir: "/etc/nginx".into(),
                favorite: true,
                is_demo: true,
                tunnels: vec![PortForwardRule {
                    name: "Prometheus Metrics".into(),
                    kind: PortForwardKind::Local,
                    bind_addr: "127.0.0.1".into(),
                    bind_port: 19090,
                    target_host: "127.0.0.1".into(),
                    target_port: 9090,
                    auto_start: true,
                }],
            },
            HostProfile {
                id: "host-prod-db-01".into(),
                group_id: "grp-prod".into(),
                name: "prod-pg17-primary".into(),
                host: "10.24.1.20".into(),
                port: 2222,
                username: "postgres".into(),
                os_hint: "Rocky Linux 9.5".into(),
                region_tag: "CN-Shanghai".into(),
                auth: AuthMethod::PrivateKey {
                    key_path: "~/.ssh/id_ed25519".into(),
                    passphrase: None,
                },
                jump_host_id: Some("host-prod-api-01".into()),
                default_remote_dir: "/data/backups".into(),
                favorite: true,
                is_demo: true,
                tunnels: Vec::new(),
            },
            HostProfile {
                id: "host-hk-bgp".into(),
                group_id: "grp-edge".into(),
                name: "hk-bgp-edge-02".into(),
                host: "47.242.88.16".into(),
                port: 36022,
                username: "root".into(),
                os_hint: "Alpine 3.21".into(),
                region_tag: "HK-ZoneB".into(),
                auth: AuthMethod::PrivateKey {
                    key_path: "~/.ssh/id_ed25519".into(),
                    passphrase: None,
                },
                jump_host_id: None,
                default_remote_dir: "/opt/app".into(),
                favorite: true,
                is_demo: true,
                tunnels: Vec::new(),
            },
            HostProfile {
                id: "host-stage-k8s".into(),
                group_id: "grp-stage".into(),
                name: "stage-k8s-worker-01".into(),
                host: "192.168.50.101".into(),
                port: 22,
                username: "ubuntu".into(),
                os_hint: "Ubuntu 24.04 LTS".into(),
                region_tag: "LAN-Lab".into(),
                auth: AuthMethod::Password {
                    password: String::new(),
                    remember: true,
                },
                jump_host_id: None,
                default_remote_dir: "/opt/app".into(),
                favorite: false,
                is_demo: true,
                tunnels: Vec::new(),
            },
        ];

        let quick_commands = vec![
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
        ];

        Self {
            groups,
            hosts,
            quick_commands,
            recent_host_ids: Vec::new(),
        }
    }
}
