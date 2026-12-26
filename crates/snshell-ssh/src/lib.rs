pub mod client;
pub mod live;
pub mod tunnel;

pub use client::{HostKeyPolicy, MultiplexChannelRole, SshConnectionBuilder, SshError};
pub use live::LiveSshSession;
pub use tunnel::{TunnelRegistry, TunnelRuntimeStatus};

#[cfg(test)]
mod tests {
    use snshell_core::HostInventory;

    use super::*;

    #[test]
    fn builds_russh_config_and_multiplex_plan() {
        let inv = HostInventory::sample_workspace();
        let host = inv.hosts[0].clone();
        let builder = SshConnectionBuilder::from_profile(host.clone());
        let cfg = builder.build_russh_config();
        assert!(cfg.nodelay);

        let plan = builder.default_channel_plan(120, 36);
        assert_eq!(plan.len(), 3);

        let tunnels = TunnelRegistry::from_rules(&host.tunnels);
        assert_eq!(tunnels.items().len(), 1);
        assert!(tunnels.items()[0].active);
    }
}
