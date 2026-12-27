pub mod entry;
pub mod transfer;

pub use entry::{
    RemoteEntry, RemoteFileKind, parse_octal_mode_str, parse_posix_permissions_mode,
    parse_remote_ls_output, posix_shell_quote, resolve_posix_path, split_filename_for_copy,
    validate_remote_entry_name,
};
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
        assert_eq!(posix_shell_quote("/opt/my 'app'/a.sh"), "'/opt/my '\\''app'\\''/a.sh'");
    }

    #[test]
    fn parses_permissions_octal_and_copy_names() {
        assert_eq!(parse_posix_permissions_mode("-rwxr-xr-x"), Some(0o755));
        assert_eq!(parse_posix_permissions_mode("drwx------"), Some(0o700));
        assert_eq!(parse_posix_permissions_mode("-rw-r--r--"), Some(0o644));
        assert_eq!(parse_posix_permissions_mode("drwxr-sr-t"), Some(0o3755));
        assert_eq!(parse_octal_mode_str("755"), Some(0o755));
        assert_eq!(parse_octal_mode_str("0644"), Some(0o644));
        assert_eq!(parse_octal_mode_str("888"), None);
        assert_eq!(parse_octal_mode_str("75"), None);
        assert_eq!(split_filename_for_copy("install.sh"), ("install", ".sh"));
        assert_eq!(split_filename_for_copy("mengka"), ("mengka", ""));
        assert_eq!(split_filename_for_copy(".env"), (".env", ""));
        assert!(validate_remote_entry_name("ok.txt").is_ok());
        assert!(validate_remote_entry_name("..").is_err());
        assert!(validate_remote_entry_name("a/b").is_err());
    }

    #[test]
    fn parses_real_linux_ls_la_with_spaces_symlinks_and_hidden_files() {
        let raw = "\
__SNSHELL_PWD__:/root
total 44
drwx------  5 root root  4096 Dec 27 03:05 .
drwxr-xr-x 19 root root  4096 Dec 20 09:15 ..
-rw-r--r--  1 root root  3771 Sep  1 12:00 .bashrc
drwx------  2 root root  4096 Dec 15 10:20 .ssh
lrwxrwxrwx  1 root root    22 Nov 10 08:30 current_app -> /opt/releases/app-v2
-rw-r--r--  1 root root 18420 Dec 27 02:10 backup 2026 final.tar.gz
";
        let (dir, entries) = parse_remote_ls_output("~", raw);
        assert_eq!(dir, "/root");
        assert_eq!(entries[0].name, "..");
        assert_eq!(entries[0].full_path, "/");
        assert_eq!(entries[1].name, ".ssh");
        assert_eq!(entries[1].kind, RemoteFileKind::Directory);
        assert!(entries.iter().any(|e| e.name == ".bashrc" && e.size_bytes == 3771));
        assert!(entries.iter().any(|e| e.name == "current_app" && e.kind == RemoteFileKind::Symlink));
        assert!(entries.iter().any(|e| {
            e.name == "backup 2026 final.tar.gz"
                && e.full_path == "/root/backup 2026 final.tar.gz"
                && e.size_bytes == 18420
        }));
    }
}
