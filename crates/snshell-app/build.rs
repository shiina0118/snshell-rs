use std::{env, fmt::Write, fs, path::PathBuf};

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let icons_dir = manifest_dir.join("../../assets/icons");
    println!("cargo:rerun-if-changed={}", icons_dir.display());
    println!("cargo:rerun-if-changed=build.rs");

    let mut entries: Vec<(String, String)> = Vec::new();
    if let Ok(read_dir) = fs::read_dir(&icons_dir) {
        for entry in read_dir.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("svg")
                && let Some(file_name) = path.file_name().and_then(|n| n.to_str())
            {
                println!("cargo:rerun-if-changed={}", path.display());
                let asset_key = format!("icons/{file_name}");
                let abs = path.canonicalize().unwrap_or(path);
                let abs_str = abs
                    .to_string_lossy()
                    .replace('\\', "/")
                    .trim_start_matches("//?/")
                    .to_string();
                entries.push((asset_key, abs_str));
            }
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut out = String::from("pub static BUNDLED_ICONS: &[(&str, &[u8])] = &[\n");
    for (key, abs_path) in &entries {
        writeln!(out, "    ({key:?}, include_bytes!({abs_path:?})),").unwrap();
    }
    out.push_str("];\n");

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::write(out_dir.join("bundled_icons.rs"), out).unwrap();
}
