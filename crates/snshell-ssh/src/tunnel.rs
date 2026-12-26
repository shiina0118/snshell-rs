use serde::{Deserialize, Serialize};
use snshell_core::{PortForwardKind, PortForwardRule};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TunnelRuntimeStatus {
    pub rule: PortForwardRule,
    pub active: bool,
    pub open_streams: usize,
    pub transferred_kb: u64,
}

impl TunnelRuntimeStatus {
    pub fn summary_badge(&self) -> String {
        let mode = match self.rule.kind {
            PortForwardKind::Local => "L",
            PortForwardKind::Remote => "R",
            PortForwardKind::DynamicSocks5 => "D",
        };
        format!(
            "[{}] {}:{} -> {}:{}",
            mode,
            self.rule.bind_addr,
            self.rule.bind_port,
            self.rule.target_host,
            self.rule.target_port
        )
    }
}

/// Registry tracking SSH port-forwarding tunnels per session.
#[derive(Debug, Clone, Default)]
pub struct TunnelRegistry {
    items: Vec<TunnelRuntimeStatus>,
}

impl TunnelRegistry {
    pub fn from_rules(rules: &[PortForwardRule]) -> Self {
        let items = rules
            .iter()
            .cloned()
            .map(|rule| {
                let active = rule.auto_start;
                TunnelRuntimeStatus {
                    rule,
                    active,
                    open_streams: if active { 1 } else { 0 },
                    transferred_kb: if active { 128 } else { 0 },
                }
            })
            .collect();
        Self { items }
    }

    pub fn items(&self) -> &[TunnelRuntimeStatus] {
        &self.items
    }
}
