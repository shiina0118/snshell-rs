pub mod client;
pub mod live;
pub mod tar_stream;
pub mod tunnel;

pub use client::{HostKeyPolicy, MultiplexChannelRole, SshConnectionBuilder, SshError};
pub use live::{LiveSshSession, SftpEvent};
pub use tunnel::{TunnelRegistry, TunnelRuntimeStatus};

#[cfg(test)]
mod tests {
    use snshell_core::{
        AuthMethod, HostProfile, HostProtocol, PortForwardKind, PortForwardRule, RdpOptions,
        UNGROUPED_GROUP_ID,
    };

    use super::*;

    #[test]
    fn builds_russh_config_and_multiplex_plan() {
        let host = HostProfile {
            id: "host-real-01".into(),
            group_id: UNGROUPED_GROUP_ID.into(),
            protocol: HostProtocol::Ssh,
            name: "prod-gateway".into(),
            host: "10.0.0.10".into(),
            port: 22,
            username: "root".into(),
            os_hint: "Linux SSH".into(),
            region_tag: "Live".into(),
            auth: AuthMethod::PrivateKey {
                key_path: "~/.ssh/id_ed25519".into(),
                passphrase: None,
            },
            jump_host_id: None,
            default_remote_dir: "/root".into(),
            favorite: true,
            rdp: RdpOptions::default(),
            tunnels: vec![PortForwardRule {
                name: "Metrics".into(),
                kind: PortForwardKind::Local,
                bind_addr: "127.0.0.1".into(),
                bind_port: 19090,
                target_host: "127.0.0.1".into(),
                target_port: 9090,
                auto_start: true,
            }],
        };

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
