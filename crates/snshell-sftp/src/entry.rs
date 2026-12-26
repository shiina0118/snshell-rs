use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RemoteFileKind {
    ParentDir,
    Directory,
    RegularFile,
    Symlink,
}

impl RemoteFileKind {
    pub fn is_dir_like(self) -> bool {
        matches!(self, Self::ParentDir | Self::Directory)
    }

    pub fn badge_text(self) -> &'static str {
        match self {
            Self::ParentDir => "UP",
            Self::Directory => "DIR",
            Self::RegularFile => "FILE",
            Self::Symlink => "LINK",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteEntry {
    pub name: String,
    pub full_path: String,
    pub kind: RemoteFileKind,
    pub size_bytes: u64,
    pub permissions: String,
    pub owner: String,
    pub modified_at: String,
}

impl RemoteEntry {
    pub fn human_size(&self) -> String {
        if self.kind.is_dir_like() {
            return "--".into();
        }
        const KB: f64 = 1024.0;
        const MB: f64 = KB * 1024.0;
        const GB: f64 = MB * 1024.0;
        let b = self.size_bytes as f64;
        if b >= GB {
            format!("{:.2} GB", b / GB)
        } else if b >= MB {
            format!("{:.1} MB", b / MB)
        } else if b >= KB {
            format!("{:.1} KB", b / KB)
        } else {
            format!("{} B", self.size_bytes)
        }
    }
}

/// Normalizes POSIX remote paths (`cd ..`, relative segments, trailing slashes).
pub fn resolve_posix_path(current_dir: &str, target: &str) -> String {
    let target = target.trim();
    if target.is_empty() || target == "." {
        return normalize_segments(current_dir);
    }
    if target == "~" {
        return "/root".into();
    }
    let combined = if target.starts_with('/') {
        target.to_string()
    } else if current_dir == "/" {
        format!("/{target}")
    } else {
        format!("{current_dir}/{target}")
    };
    normalize_segments(&combined)
}

fn normalize_segments(path: &str) -> String {
    let mut stack: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                stack.pop();
            }
            other => stack.push(other),
        }
    }
    if stack.is_empty() {
        "/".into()
    } else {
        format!("/{}", stack.join("/"))
    }
}

/// Interactive SFTP directory model backing the prototype workbench before a live SFTP stream attaches.
pub struct VirtualRemoteFs;

impl VirtualRemoteFs {
    pub fn list_dir(dir: &str) -> Vec<RemoteEntry> {
        let normalized = resolve_posix_path(dir, ".");
        let mut entries = Vec::new();

        if normalized != "/" {
            let parent = resolve_posix_path(&normalized, "..");
            entries.push(RemoteEntry {
                name: "..".into(),
                full_path: parent,
                kind: RemoteFileKind::ParentDir,
                size_bytes: 0,
                permissions: "drwxr-xr-x".into(),
                owner: "root:root".into(),
                modified_at: "--".into(),
            });
        }

        let children: Vec<(&str, RemoteFileKind, u64, &str, &str, &str)> = match normalized.as_str()
        {
            "/" => vec![
                ("etc", RemoteFileKind::Directory, 0, "drwxr-xr-x", "root:root", "2026-12-20 09:15"),
                ("var", RemoteFileKind::Directory, 0, "drwxr-xr-x", "root:root", "2026-12-26 18:40"),
                ("opt", RemoteFileKind::Directory, 0, "drwxr-xr-x", "root:root", "2026-12-18 14:22"),
                ("data", RemoteFileKind::Directory, 0, "drwxr-x---", "postgres:postgres", "2026-12-26 04:00"),
                ("root", RemoteFileKind::Directory, 0, "drwx------", "root:root", "2026-12-26 17:10"),
            ],
            "/etc" => vec![
                ("nginx", RemoteFileKind::Directory, 0, "drwxr-xr-x", "root:root", "2026-12-25 11:30"),
                ("hosts", RemoteFileKind::RegularFile, 642, "-rw-r--r--", "root:root", "2026-10-02 08:00"),
                ("os-release", RemoteFileKind::Symlink, 48, "lrwxrwxrwx", "root:root", "2026-09-12 12:00"),
                ("sysctl.conf", RemoteFileKind::RegularFile, 3_480, "-rw-r--r--", "root:root", "2026-11-19 16:04"),
            ],
            "/etc/nginx" => vec![
                ("conf.d", RemoteFileKind::Directory, 0, "drwxr-xr-x", "root:root", "2026-12-25 11:30"),
                ("ssl", RemoteFileKind::Directory, 0, "drwx------", "root:root", "2026-12-01 03:00"),
                ("nginx.conf", RemoteFileKind::RegularFile, 4_892, "-rw-r--r--", "root:root", "2026-12-25 11:28"),
                ("mime.types", RemoteFileKind::RegularFile, 5_349, "-rw-r--r--", "root:root", "2026-08-14 10:00"),
                ("proxy_params", RemoteFileKind::RegularFile, 1_120, "-rw-r--r--", "root:root", "2026-11-05 19:45"),
            ],
            "/var" => vec![
                ("log", RemoteFileKind::Directory, 0, "drwxr-xr-x", "root:syslog", "2026-12-26 19:05"),
                ("lib", RemoteFileKind::Directory, 0, "drwxr-xr-x", "root:root", "2026-12-10 10:12"),
            ],
            "/var/log" => vec![
                ("nginx", RemoteFileKind::Directory, 0, "drwxr-x---", "www-data:adm", "2026-12-26 19:00"),
                ("syslog", RemoteFileKind::RegularFile, 18_452_910, "-rw-r-----", "syslog:adm", "2026-12-26 19:06"),
                ("auth.log", RemoteFileKind::RegularFile, 2_341_120, "-rw-r-----", "syslog:adm", "2026-12-26 19:04"),
                ("kern.log", RemoteFileKind::RegularFile, 912_480, "-rw-r-----", "syslog:adm", "2026-12-26 15:30"),
                ("dpkg.log", RemoteFileKind::RegularFile, 158_200, "-rw-r--r--", "root:root", "2026-12-21 09:10"),
            ],
            "/opt/app" | "/opt" => vec![
                ("releases", RemoteFileKind::Directory, 0, "drwxr-xr-x", "ops:ops", "2026-12-26 12:00"),
                ("snshell-agentless.env", RemoteFileKind::RegularFile, 1_240, "-rw-------", "ops:ops", "2026-12-24 20:15"),
                ("gateway-service", RemoteFileKind::RegularFile, 42_680_320, "-rwxr-xr-x", "ops:ops", "2026-12-26 11:58"),
                ("docker-compose.yml", RemoteFileKind::RegularFile, 3_910, "-rw-r--r--", "ops:ops", "2026-12-22 14:32"),
            ],
            "/data/backups" | "/data" => vec![
                ("wal_archive", RemoteFileKind::Directory, 0, "drwxr-x---", "postgres:postgres", "2026-12-26 18:00"),
                ("pg17_full_20261226.dump.zst", RemoteFileKind::RegularFile, 1_642_850_304, "-rw-r-----", "postgres:postgres", "2026-12-26 04:00"),
                ("pg17_full_20261225.dump.zst", RemoteFileKind::RegularFile, 1_598_120_960, "-rw-r-----", "postgres:postgres", "2026-12-25 04:00"),
                ("verify_checksum.sha256", RemoteFileKind::RegularFile, 256, "-rw-r--r--", "postgres:postgres", "2026-12-26 04:02"),
            ],
            _ => vec![
                (".bashrc", RemoteFileKind::RegularFile, 3_771, "-rw-r--r--", "root:root", "2026-09-01 12:00"),
                (".ssh", RemoteFileKind::Directory, 0, "drwx------", "root:root", "2026-12-15 10:20"),
                ("deploy.sh", RemoteFileKind::RegularFile, 2_480, "-rwxr-xr-x", "root:root", "2026-12-24 18:30"),
            ],
        };

        for (name, kind, size_bytes, permissions, owner, modified_at) in children {
            let full_path = resolve_posix_path(&normalized, name);
            entries.push(RemoteEntry {
                name: name.into(),
                full_path,
                kind,
                size_bytes,
                permissions: permissions.into(),
                owner: owner.into(),
                modified_at: modified_at.into(),
            });
        }

        entries
    }
}
