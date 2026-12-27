use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use anyhow::{Context as _, Result};

/// Maximum file size representable in a classic 11-digit octal USTAR header (8 GiB - 1).
const USTAR_MAX_OCTAL_SIZE: u64 = 0o77_777_777_777;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TarWalkKind {
    Directory,
    File { local_path: PathBuf, size: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TarWalkEntry {
    /// POSIX relative path inside the archive (forward slashes; directories end with `/`).
    pub rel_path: String,
    pub mtime: u64,
    pub kind: TarWalkKind,
}

/// Recursively collects a local directory (including the root directory itself and any
/// empty subdirectories) into POSIX-relative tar entries, skipping symlinks to avoid cycles.
pub fn collect_directory_entries(
    local_root: &Path,
    root_folder_name: &str,
) -> Result<(Vec<TarWalkEntry>, u64)> {
    let mut entries = Vec::new();
    let mut total_bytes = 0u64;

    let root_meta = fs::metadata(local_root)
        .with_context(|| format!("读取本地目录失败: {}", local_root.display()))?;
    entries.push(TarWalkEntry {
        rel_path: format!("{root_folder_name}/"),
        mtime: metadata_mtime(&root_meta),
        kind: TarWalkKind::Directory,
    });

    walk_dir_recursive(local_root, root_folder_name, &mut entries, &mut total_bytes)?;
    Ok((entries, total_bytes))
}

fn walk_dir_recursive(
    dir_path: &Path,
    rel_prefix: &str,
    entries: &mut Vec<TarWalkEntry>,
    total_bytes: &mut u64,
) -> Result<()> {
    let mut children: Vec<_> = fs::read_dir(dir_path)
        .with_context(|| format!("读取目录内容失败: {}", dir_path.display()))?
        .filter_map(Result::ok)
        .collect();
    children.sort_by_key(|e| e.file_name());

    for child in children {
        let child_path = child.path();
        let Ok(meta) = fs::symlink_metadata(&child_path) else {
            continue;
        };
        let file_type = meta.file_type();
        if file_type.is_symlink() {
            continue;
        }
        let name = child.file_name().to_string_lossy().to_string();
        if name.is_empty() || name == "." || name == ".." {
            continue;
        }
        let rel_path = format!("{rel_prefix}/{name}");
        let mtime = metadata_mtime(&meta);

        if file_type.is_dir() {
            entries.push(TarWalkEntry {
                rel_path: format!("{rel_path}/"),
                mtime,
                kind: TarWalkKind::Directory,
            });
            walk_dir_recursive(&child_path, &rel_path, entries, total_bytes)?;
        } else if file_type.is_file() {
            let size = meta.len();
            *total_bytes = total_bytes.saturating_add(size);
            entries.push(TarWalkEntry {
                rel_path,
                mtime,
                kind: TarWalkKind::File {
                    local_path: child_path,
                    size,
                },
            });
        }
    }

    Ok(())
}

fn metadata_mtime(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Builds the tar header block(s) for an entry, automatically prepending a POSIX.1-2001 PAX
/// extended header (`typeflag = 'x'`) when the path exceeds 100 bytes, contains non-ASCII
/// UTF-8 characters, or when the file size exceeds 8 GiB.
pub fn build_tar_header_blocks(rel_path: &str, is_dir: bool, size: u64, mtime: u64) -> Vec<u8> {
    let needs_pax_path = rel_path.len() > 100 || !rel_path.is_ascii();
    let needs_pax_size = !is_dir && size > USTAR_MAX_OCTAL_SIZE;

    let mut out = Vec::with_capacity(if needs_pax_path || needs_pax_size {
        1536
    } else {
        512
    });

    if needs_pax_path || needs_pax_size {
        let mut pax_payload = Vec::new();
        if needs_pax_path {
            append_pax_record(&mut pax_payload, "path", rel_path);
        }
        if needs_pax_size {
            append_pax_record(&mut pax_payload, "size", &size.to_string());
        }
        let pax_header = build_ustar_block(
            "PaxHeader/entry",
            0o644,
            pax_payload.len() as u64,
            mtime,
            b'x',
        );
        out.extend_from_slice(&pax_header);
        out.extend_from_slice(&pax_payload);
        let pad = padding_len(pax_payload.len() as u64);
        if pad > 0 {
            out.resize(out.len() + pad, 0);
        }
    }

    let fallback_name = truncate_ustar_name(rel_path, is_dir);
    let mode = if is_dir { 0o755 } else { 0o644 };
    let ustar_size = if is_dir || needs_pax_size { 0 } else { size };
    let typeflag = if is_dir { b'5' } else { b'0' };

    let header = build_ustar_block(&fallback_name, mode, ustar_size, mtime, typeflag);
    out.extend_from_slice(&header);
    out
}

/// Returns the number of zero-padding bytes needed to align `len` to a 512-byte tar block.
pub fn padding_len(len: u64) -> usize {
    let rem = (len % 512) as usize;
    if rem == 0 { 0 } else { 512 - rem }
}

/// Standard 1024-byte (two 512-byte zero blocks) tar end-of-archive trailer.
pub const TAR_EOF_TRAILER: [u8; 1024] = [0u8; 1024];

fn append_pax_record(out: &mut Vec<u8>, key: &str, value: &str) {
    // Format: "<len> <key>=<value>\n", where <len> includes the decimal digits themselves.
    let body_len = 1 + key.len() + 1 + value.len() + 1;
    let mut total_len = body_len + 1;
    loop {
        let digits = decimal_digits(total_len);
        let candidate = body_len + digits;
        if candidate == total_len {
            break;
        }
        total_len = candidate;
    }
    let record = format!("{total_len} {key}={value}\n");
    out.extend_from_slice(record.as_bytes());
}

fn decimal_digits(mut n: usize) -> usize {
    let mut d = 1;
    while n >= 10 {
        n /= 10;
        d += 1;
    }
    d
}

fn truncate_ustar_name(path: &str, is_dir: bool) -> String {
    let max_len = if is_dir { 99 } else { 100 };
    if path.len() <= 100 && path.is_ascii() {
        return path.to_string();
    }
    // Produce an ASCII-safe fallback within 100 bytes; PAX carries the exact UTF-8 path.
    let mut s = String::new();
    for ch in path.chars() {
        let c = if ch.is_ascii() && !ch.is_ascii_control() {
            ch
        } else {
            '_'
        };
        if s.len() >= max_len {
            break;
        }
        s.push(c);
    }
    if s.is_empty() {
        s.push_str("entry");
    }
    if is_dir && !s.ends_with('/') {
        s.push('/');
    }
    s
}

fn build_ustar_block(
    name: &str,
    mode: u32,
    size: u64,
    mtime: u64,
    typeflag: u8,
) -> [u8; 512] {
    let mut block = [0u8; 512];

    let name_bytes = name.as_bytes();
    let copy_len = name_bytes.len().min(100);
    block[..copy_len].copy_from_slice(&name_bytes[..copy_len]);

    write_octal(&mut block[100..108], mode as u64, 7);
    write_octal(&mut block[108..116], 0, 7);
    write_octal(&mut block[116..124], 0, 7);
    write_octal(&mut block[124..136], size, 11);
    write_octal(&mut block[136..148], mtime.min(USTAR_MAX_OCTAL_SIZE), 11);

    // Checksum field must be filled with spaces before computing checksum.
    block[148..156].fill(b' ');
    block[156] = typeflag;

    // USTAR magic + version
    block[257..263].copy_from_slice(b"ustar\0");
    block[263..265].copy_from_slice(b"00");

    let checksum: u32 = block.iter().map(|&b| b as u32).sum();
    let chk = format!("{checksum:06o}\0 ");
    block[148..156].copy_from_slice(chk.as_bytes());

    block
}

fn write_octal(dest: &mut [u8], val: u64, digits: usize) {
    let formatted = format!("{val:0width$o}\0", width = digits);
    let bytes = formatted.as_bytes();
    let len = bytes.len().min(dest.len());
    dest[..len].copy_from_slice(&bytes[..len]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pax_record_length_is_exact() {
        let mut buf = Vec::new();
        append_pax_record(&mut buf, "path", "中文目录/测试文件.txt");
        let text = String::from_utf8(buf).unwrap();
        let (len_str, _) = text.split_once(' ').unwrap();
        assert_eq!(len_str.parse::<usize>().unwrap(), text.len());
    }

    #[test]
    fn builds_valid_ustar_and_pax_headers() {
        // Simple ASCII entry: single 512-byte ustar block
        let simple = build_tar_header_blocks("app/main.rs", false, 1234, 1_700_000_000);
        assert_eq!(simple.len(), 512);
        assert_eq!(&simple[257..263], b"ustar\0");
        assert_eq!(simple[156], b'0');

        // Verify checksum
        let mut copy = [0u8; 512];
        copy.copy_from_slice(&simple);
        let stored = std::str::from_utf8(&copy[148..154]).unwrap();
        let stored_sum = u32::from_str_radix(stored, 8).unwrap();
        copy[148..156].fill(b' ');
        let computed: u32 = copy.iter().map(|&b| b as u32).sum();
        assert_eq!(stored_sum, computed);

        // Non-ASCII UTF-8 directory: PAX header + PAX payload block + ustar header
        let utf8_dir = build_tar_header_blocks("部署包/配置/", true, 0, 1_700_000_000);
        assert_eq!(utf8_dir.len() % 512, 0);
        assert!(utf8_dir.len() >= 1536);
        assert_eq!(utf8_dir[156], b'x');
        assert_eq!(utf8_dir[utf8_dir.len() - 512 + 156], b'5');
    }

    #[test]
    fn collects_nested_and_empty_directories() {
        let temp = std::env::temp_dir().join(format!("snshell_tar_test_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(temp.join("sub/empty")).unwrap();
        fs::write(temp.join("hello.txt"), b"hello").unwrap();
        fs::write(temp.join("sub/nested.bin"), b"1234567890").unwrap();

        let (entries, total) = collect_directory_entries(&temp, "demo").unwrap();
        let _ = fs::remove_dir_all(&temp);

        assert_eq!(total, 15);
        assert!(entries.iter().any(|e| e.rel_path == "demo/" && matches!(e.kind, TarWalkKind::Directory)));
        assert!(entries.iter().any(|e| e.rel_path == "demo/sub/empty/" && matches!(e.kind, TarWalkKind::Directory)));
        assert!(entries.iter().any(|e| e.rel_path == "demo/hello.txt"));
        assert!(entries.iter().any(|e| e.rel_path == "demo/sub/nested.bin"));
    }
}
