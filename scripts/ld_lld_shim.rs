//! Minimal `ld.exe` shim invoking rustup's bundled `rust-lld.exe -flavor gnu`,
//! resolving bare CRT object filenames (`crt2.o`, `crtbegin.o`, `crtend.o`, etc.)
//! from rustup's `self-contained` library directory.

use std::{env, ffi::OsString, path::{Path, PathBuf}, process};

fn main() {
    let rustup_home = env::var_os("RUSTUP_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"D:\Rust\rustup"));
    let rust_lld = rustup_home.join(
        r"toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\rust-lld.exe",
    );
    let self_contained_lib = rustup_home.join(
        r"toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\lib\self-contained",
    );

    let mapped_args: Vec<OsString> = env::args_os()
        .skip(1)
        .map(|arg| {
            let p = Path::new(&arg);
            if p.components().count() == 1 && !Path::new(&arg).exists() {
                let candidate = self_contained_lib.join(p);
                if candidate.exists() {
                    return candidate.into_os_string();
                }
            }
            arg
        })
        .collect();

    let status = process::Command::new(&rust_lld)
        .arg("-flavor")
        .arg("gnu")
        .arg(format!("-L{}", self_contained_lib.display()))
        .args(mapped_args)
        .status()
        .unwrap_or_else(|e| {
            eprintln!("ld-shim: failed invoking {:?}: {}", rust_lld, e);
            process::exit(1);
        });

    process::exit(status.code().unwrap_or(1));
}
