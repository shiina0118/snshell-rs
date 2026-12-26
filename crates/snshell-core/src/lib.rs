pub mod config;
pub mod error;
pub mod host;
pub mod session;

pub use config::{AppConfig, ThemePreference, WorkbenchLayoutConfig};
pub use error::{CoreError, CoreResult};
pub use host::{
    AuthMethod, HostGroup, HostInventory, HostProfile, PortForwardKind, PortForwardRule,
    QuickCommand,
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
}
