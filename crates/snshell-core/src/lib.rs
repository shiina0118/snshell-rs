pub mod config;
pub mod error;
pub mod host;
pub mod session;

pub use config::{AppConfig, ThemePreference, WorkbenchLayoutConfig};
pub use error::{CoreError, CoreResult};
pub use host::{
    AuthMethod, HostGroup, HostInventory, HostProfile, PortForwardKind, PortForwardRule,
    QuickCommand, UNGROUPED_GROUP_ID,
};
pub use session::{ConnectionState, SessionDescriptor, SessionId, SessionKind};

#[cfg(test)]
mod tests {
    use super::*;

    fn make_host(id: &str, group_id: &str, name: &str, host: &str) -> HostProfile {
        HostProfile {
            id: id.into(),
            group_id: group_id.into(),
            name: name.into(),
            host: host.into(),
            port: 22,
            username: "root".into(),
            os_hint: "Linux SSH".into(),
            region_tag: "Live".into(),
            auth: AuthMethod::Password {
                password: "secret".into(),
                remember: true,
            },
            jump_host_id: None,
            default_remote_dir: "/root".into(),
            favorite: false,
            tunnels: Vec::new(),
        }
    }

    #[test]
    fn clean_inventory_supports_host_add_edit_filter_and_delete() {
        let mut inv = HostInventory::new_clean();
        assert!(inv.groups.is_empty());
        assert!(inv.hosts.is_empty());

        let grp = inv.create_group("生产集群", "主节点");
        inv.upsert_host(make_host("h1", &grp.id, "api-01", "10.0.0.11"));
        inv.upsert_host(make_host("h2", UNGROUPED_GROUP_ID, "db-01", "10.0.0.22"));
        assert_eq!(inv.hosts.len(), 2);

        // Edit existing host in-place
        let mut edited = inv.find_host("h1").unwrap().clone();
        edited.name = "api-gateway-prod".into();
        edited.port = 2222;
        inv.upsert_host(edited);
        assert_eq!(inv.hosts.len(), 2);
        assert_eq!(inv.find_host("h1").unwrap().name, "api-gateway-prod");
        assert_eq!(inv.find_host("h1").unwrap().port, 2222);

        // Keyword filtering
        assert_eq!(inv.hosts_in_group(&grp.id, "gateway").len(), 1);
        assert!(inv.hosts_in_group(&grp.id, "nonexistent").is_empty());
        assert_eq!(inv.ungrouped_hosts("10.0.0.22").len(), 1);

        // Delete host
        inv.record_recent_host("h1");
        inv.remove_host("h1");
        assert_eq!(inv.hosts.len(), 1);
        assert!(inv.find_host("h1").is_none());
        assert!(inv.recent_host_ids.is_empty());
    }

    #[test]
    fn app_config_roundtrips_json_cleanly() {
        let cfg = AppConfig::default();
        assert!(cfg.inventory.hosts.is_empty());
        assert!(cfg.inventory.groups.is_empty());
        let json = cfg.to_pretty_json().expect("serialize config");
        let restored = AppConfig::from_json_str(&json).expect("deserialize config");
        assert!(restored.inventory.hosts.is_empty());
        assert_eq!(restored.theme, ThemePreference::Dark);
    }

    #[test]
    fn group_crud_creates_renames_and_reassigns_hosts() {
        let mut inv = HostInventory::new_clean();
        let g_prod = inv.create_group("核心集群", "");
        let g_edge = inv.create_group("边缘网关", "");

        inv.upsert_host(make_host("h1", &g_prod.id, "node-1", "10.0.1.1"));
        inv.upsert_host(make_host("h2", &g_prod.id, "node-2", "10.0.1.2"));
        inv.upsert_host(make_host("h3", &g_edge.id, "edge-1", "10.0.2.1"));

        assert!(inv.rename_group(&g_prod.id, "AI 推理集群", Some("H100".into())));
        assert_eq!(inv.find_group(&g_prod.id).unwrap().name, "AI 推理集群");

        // Deleting a group with delete_hosts = false moves its hosts to top-level ungrouped
        let removed = inv
            .remove_group(&g_prod.id, false)
            .expect("should delete group");
        assert!(removed.is_empty());
        assert_eq!(inv.hosts.len(), 3);
        assert_eq!(inv.ungrouped_hosts("").len(), 2);

        // Deleting a group with delete_hosts = true drops its hosts
        let removed_edge = inv
            .remove_group(&g_edge.id, true)
            .expect("should delete edge group with hosts");
        assert_eq!(removed_edge, vec!["h3".to_string()]);
        assert_eq!(inv.hosts.len(), 2);
        assert!(inv.groups.is_empty());
    }

    #[test]
    fn quick_command_crud_add_edit_reorder_and_delete() {
        let mut inv = HostInventory::new_clean();
        let initial_len = inv.quick_commands.len();

        inv.upsert_quick_command(QuickCommand {
            id: "qc-custom-1".into(),
            label: "Nginx 错误日志".into(),
            command: "tail -f /var/log/nginx/error.log\r".into(),
            category: "自定义".into(),
        });
        assert_eq!(inv.quick_commands.len(), initial_len + 1);
        let added = inv.quick_commands.last().unwrap();
        assert!(added.auto_enter());
        assert_eq!(added.display_command(), "tail -f /var/log/nginx/error.log");

        // Edit in-place (disable auto_enter)
        inv.upsert_quick_command(QuickCommand {
            id: "qc-custom-1".into(),
            label: "重启服务 (待补名)".into(),
            command: "systemctl restart ".into(),
            category: "自定义".into(),
        });
        assert_eq!(inv.quick_commands.len(), initial_len + 1);
        assert!(!inv.quick_commands.last().unwrap().auto_enter());

        // Move up & remove
        assert!(inv.move_quick_command("qc-custom-1", -1));
        assert!(inv.remove_quick_command("qc-custom-1"));
        assert_eq!(inv.quick_commands.len(), initial_len);
    }
}
