//! Thin linker wrapper for `x86_64-pc-windows-gnu` that delegates to rustup's bundled
//! `x86_64-w64-mingw32-gcc.exe` with `-B.../gcc-ld/ -fuse-ld=lld` so LLVM `rust-lld`
//! links `llvm-dlltool` COFF short import libraries cleanly without GNU BFD ld 2.44 IAT bugs.

use std::{env, path::PathBuf, process};

fn main() {
    let exe = env::current_exe().expect("current_exe");
    let shim_dir = exe.parent().expect("shim parent");
    let rustup_home = env::var_os("RUSTUP_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"D:\Rust\rustup"));
    let rustlib_bin = rustup_home
        .join(r"toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin");
    let self_contained_lib = rustup_home
        .join(r"toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\lib\self-contained");
    let real_gcc = rustlib_bin.join(r"self-contained\x86_64-w64-mingw32-gcc.exe");
    let shim_b_dir = format!("{}/", shim_dir.to_string_lossy().replace('\\', "/"));
    let lib_b_dir = format!("{}/", self_contained_lib.to_string_lossy().replace('\\', "/"));

    // Ensure rust-lld.exe is on PATH for ld.exe
    let mut path_val = format!("{};{}", shim_dir.display(), rustlib_bin.display());
    if let Some(existing) = env::var_os("PATH") {
        path_val = format!("{};{}", path_val, existing.to_string_lossy());
    }

    let status = process::Command::new(&real_gcc)
        .env("PATH", path_val)
        .arg(format!("-B{shim_b_dir}"))
        .arg(format!("-B{lib_b_dir}"))
        .arg("-Wl,--stack,16777216")
        .args(env::args_os().skip(1))
        .status()
        .unwrap_or_else(|e| {
            eprintln!("lld-gcc-shim: failed invoking {:?}: {}", real_gcc, e);
            process::exit(1);
        });

    process::exit(status.code().unwrap_or(1));
}
