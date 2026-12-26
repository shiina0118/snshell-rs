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

    #[test]
    fn sample_inventory_filters_by_keyword() {
        let inv = HostInventory::sample_workspace();
        assert_eq!(inv.groups.len(), 3);

        let hk_matches = inv.hosts_in_group("grp-edge", "alpine");
        assert_eq!(hk_matches.len(), 1);
        assert_eq!(hk_matches[0].name, "hk-bgp-edge-02");

        let empty_matches = inv.hosts_in_group("grp-edge", "nonexistent");
        assert!(empty_matches.is_empty());
    }

    #[test]
    fn app_config_roundtrips_json() {
        let cfg = AppConfig::default();
        let json = cfg.to_pretty_json().expect("serialize config");
        let restored = AppConfig::from_json_str(&json).expect("deserialize config");
        assert_eq!(restored.inventory.hosts.len(), cfg.inventory.hosts.len());
        assert_eq!(restored.theme, ThemePreference::Dark);
    }

    #[test]
    fn group_crud_creates_renames_and_reassigns_hosts() {
        let mut inv = HostInventory::sample_workspace();
        let initial_groups = inv.groups.len();
        let initial_hosts = inv.hosts.len();

        let created = inv.create_group("GPU 算力集群", "A100/H100 节点");
        assert_eq!(inv.groups.len(), initial_groups + 1);
        assert_eq!(inv.find_group(&created.id).unwrap().name, "GPU 算力集群");

        assert!(inv.rename_group(&created.id, "AI 推理集群", None));
        assert_eq!(inv.find_group(&created.id).unwrap().name, "AI 推理集群");

        // Deleting a group with hosts (delete_hosts = false) moves hosts to top-level ungrouped
        let removed = inv
            .remove_group("grp-prod", false)
            .expect("should delete group");
        assert!(removed.is_empty());
        assert_eq!(inv.hosts.len(), initial_hosts);
        assert!(inv.hosts.iter().all(|h| h.group_id != "grp-prod"));
        assert_eq!(inv.ungrouped_hosts("").len(), 2);

        // Deleting with delete_hosts = true drops its hosts
        let removed_edge = inv
            .remove_group("grp-edge", true)
            .expect("should delete edge group with hosts");
        assert_eq!(removed_edge.len(), 1);
        assert_eq!(inv.hosts.len(), initial_hosts - 1);

        // Can delete all custom groups cleanly (remaining hosts become ungrouped)
        while !inv.groups.is_empty() {
            let id = inv.groups[0].id.clone();
            assert!(inv.remove_group(&id, false).is_some());
        }
        assert!(inv.groups.is_empty());
        assert_eq!(inv.ungrouped_hosts("").len(), inv.hosts.len());
    }
}
