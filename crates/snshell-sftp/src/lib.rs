pub mod entry;
pub mod transfer;

pub use entry::{RemoteEntry, RemoteFileKind, VirtualRemoteFs, resolve_posix_path};
pub use transfer::{TransferDirection, TransferItem, TransferQueue, TransferStatus};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_posix_navigation_paths() {
        assert_eq!(resolve_posix_path("/etc/nginx", ".."), "/etc");
        assert_eq!(resolve_posix_path("/etc", "../var/log/"), "/var/log");
        assert_eq!(resolve_posix_path("/", ".."), "/");
        assert_eq!(resolve_posix_path("/var/log", "~"), "/root");
    }

    #[test]
    fn lists_virtual_remote_directories() {
        let entries = VirtualRemoteFs::list_dir("/etc/nginx");
        assert!(entries.iter().any(|e| e.name == ".."));
        assert!(entries.iter().any(|e| e.name == "nginx.conf"));
    }
}
