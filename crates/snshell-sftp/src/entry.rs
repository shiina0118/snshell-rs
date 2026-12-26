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

/// Safely quotes an arbitrary POSIX file/directory path for single-quoted `sh` arguments.
pub fn posix_shell_quote(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    out.push('\'');
    for ch in raw.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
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

/// Parses the output of `printf '__SNSHELL_PWD__:%s\n' "$(pwd -P)" && LC_ALL=C ls -la`
/// from any Linux server (GNU coreutils, Debian/Ubuntu, RHEL/Rocky, Alpine BusyBox).
pub fn parse_remote_ls_output(requested_dir: &str, raw: &str) -> (String, Vec<RemoteEntry>) {
    let mut resolved_dir = resolve_posix_path(requested_dir, ".");
    let mut dirs: Vec<RemoteEntry> = Vec::new();
    let mut files: Vec<RemoteEntry> = Vec::new();

    for line in raw.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(pwd) = line.strip_prefix("__SNSHELL_PWD__:") {
            let trimmed_pwd = pwd.trim();
            if trimmed_pwd.starts_with('/') {
                resolved_dir = normalize_segments(trimmed_pwd);
            }
            continue;
        }
        if line.is_empty() || line.starts_with("total ") {
            continue;
        }

        let Some((perms, owner, size_bytes, modified_at, raw_name)) = split_ls_la_columns(line)
        else {
            continue;
        };

        let first_char = perms.chars().next().unwrap_or('-');
        let (kind, clean_name) = match first_char {
            'd' => (RemoteFileKind::Directory, raw_name),
            'l' => {
                let link_name = raw_name
                    .split_once(" -> ")
                    .map(|(lhs, _)| lhs)
                    .unwrap_or(raw_name);
                (RemoteFileKind::Symlink, link_name)
            }
            _ => (RemoteFileKind::RegularFile, raw_name),
        };

        if clean_name.is_empty() || clean_name == "." || clean_name == ".." {
            continue;
        }

        let full_path = resolve_posix_path(&resolved_dir, clean_name);
        let entry = RemoteEntry {
            name: clean_name.to_string(),
            full_path,
            kind,
            size_bytes,
            permissions: perms.to_string(),
            owner,
            modified_at,
        };

        if kind == RemoteFileKind::Directory {
            dirs.push(entry);
        } else {
            files.push(entry);
        }
    }

    dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));

    let mut entries = Vec::with_capacity(dirs.len() + files.len() + 1);
    if resolved_dir != "/" {
        let parent = resolve_posix_path(&resolved_dir, "..");
        entries.push(RemoteEntry {
            name: "..".into(),
            full_path: parent,
            kind: RemoteFileKind::ParentDir,
            size_bytes: 0,
            permissions: "drwxr-xr-x".into(),
            owner: String::new(),
            modified_at: String::new(),
        });
    }
    entries.extend(dirs);
    entries.extend(files);

    (resolved_dir, entries)
}

/// Splits a standard `LC_ALL=C ls -la` row into `(permissions, owner:group, size_bytes, modified_at, exact_filename)`
/// preserving all spaces inside `exact_filename`.
fn split_ls_la_columns(line: &str) -> Option<(&str, String, u64, String, &str)> {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut pos = 0;
    let mut tokens: [(usize, usize); 8] = [(0, 0); 8];

    for slot in &mut tokens {
        while pos < len && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= len {
            return None;
        }
        let start = pos;
        while pos < len && !bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        *slot = (start, pos);
    }

    // Skip the single space delimiter before the filename (preserving leading/inner spaces if any remain)
    if pos >= len {
        return None;
    }
    while pos < len && bytes[pos] == b' ' {
        pos += 1;
        break;
    }
    if pos >= len {
        return None;
    }

    let perms = &line[tokens[0].0..tokens[0].1];
    if perms.len() < 4 {
        return None;
    }
    let user = &line[tokens[2].0..tokens[2].1];
    let group = &line[tokens[3].0..tokens[3].1];
    let size_str = &line[tokens[4].0..tokens[4].1];
    let size_bytes = size_str.parse::<u64>().unwrap_or(0);
    let m1 = &line[tokens[5].0..tokens[5].1];
    let m2 = &line[tokens[6].0..tokens[6].1];
    let m3 = &line[tokens[7].0..tokens[7].1];
    let filename = &line[pos..];

    Some((
        perms,
        format!("{user}:{group}"),
        size_bytes,
        format!("{m1} {m2} {m3}"),
        filename,
    ))
}
