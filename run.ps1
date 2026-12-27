param(
    [ValidateSet("run", "test", "check", "release")]
    [string]$Mode = "run"
)

$ErrorActionPreference = "Stop"

# Auto-detect rustup toolchain paths on D:\Rust (or standard %USERPROFILE%\.rustup)
$rustupBase = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } elseif (Test-Path "D:\Rust\rustup") { "D:\Rust\rustup" } else { Join-Path $HOME ".rustup" }
$cargoHome  = if ($env:CARGO_HOME)  { $env:CARGO_HOME }  elseif (Test-Path "D:\Rust\cargo")  { "D:\Rust\cargo" }  else { Join-Path $HOME ".cargo" }
$cargoBin   = Join-Path $cargoHome "bin"

if (Test-Path $cargoBin) {
    $env:Path = "$cargoBin;$env:Path"
}
$env:RUSTUP_HOME = $rustupBase
$env:CARGO_HOME  = $cargoHome
if (-not $env:RUST_MIN_STACK) {
    $env:RUST_MIN_STACK = "33554432"
}

$toolchainBin = Join-Path $rustupBase "toolchains\stable-x86_64-pc-windows-gnu\bin"
$rustlibBin   = Join-Path $rustupBase "toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin"
$llvmAr       = Join-Path $rustlibBin "llvm-ar.exe"
$shimDir      = Join-Path $PSScriptRoot "target\llvm-shim"

# On x86_64-pc-windows-gnu without external MSYS2/MinGW or Windows SDK installed,
# automatically provision llvm-dlltool, rust-lld linker shims, COFF windres shim, and d3dcompiler_47 fxc shim.
if (Test-Path $rustlibBin) {
    New-Item -ItemType Directory -Force $shimDir | Out-Null
    $hasSystemFxc = [bool](Get-Command fxc.exe -ErrorAction SilentlyContinue)
    $env:Path = "$shimDir;$rustlibBin;$toolchainBin;$env:Path"

    if (Test-Path $llvmAr) {
        $shimDlltool = Join-Path $shimDir "dlltool.exe"
        if (-not (Test-Path $shimDlltool)) {
            Copy-Item -Force $llvmAr $shimDlltool
        }

        $shimLd  = Join-Path $shimDir "ld.exe"
        $ldSrc   = Join-Path $PSScriptRoot "scripts\ld_lld_shim.rs"
        if ((Test-Path $ldSrc) -and -not (Test-Path $shimLd)) {
            & rustc --edition 2024 $ldSrc -O -o $shimLd
        }

        $shimLinker = Join-Path $shimDir "lld-gcc.exe"
        $linkerSrc  = Join-Path $PSScriptRoot "scripts\lld_gcc_shim.rs"
        if ((Test-Path $linkerSrc) -and -not (Test-Path $shimLinker)) {
            & rustc --edition 2024 $linkerSrc -O -o $shimLinker
        }

        if (-not $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER -and (Test-Path $shimLinker)) {
            $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = $shimLinker
        }
        if (-not $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS) {
            $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS = "-C link-self-contained=yes"
        }
    }

    if (-not (Get-Command windres.exe -ErrorAction SilentlyContinue)) {
        $shimWindres = Join-Path $shimDir "windres.exe"
        $windresSrc  = Join-Path $PSScriptRoot "scripts\windres_shim.rs"
        if ((Test-Path $windresSrc) -and -not (Test-Path $shimWindres)) {
            & rustc --edition 2024 $windresSrc -O -o $shimWindres
        }
    }

    if (-not $env:GPUI_FXC_PATH -and -not $hasSystemFxc) {
        $shimFxc = Join-Path $shimDir "fxc.exe"
        $fxcSrc  = Join-Path $PSScriptRoot "scripts\fxc_shim.rs"
        if ((Test-Path $fxcSrc) -and -not (Test-Path $shimFxc)) {
            & rustc --edition 2024 $fxcSrc -O -o $shimFxc
        }
        if (Test-Path $shimFxc) {
            $env:GPUI_FXC_PATH = $shimFxc
        }
    }
}

Push-Location $PSScriptRoot
try {
    switch ($Mode) {
        "run"     { cargo run -p snshell-app }
        "test"    { cargo test --workspace }
        "check"   { cargo check --workspace }
        "release" { cargo build --release -p snshell-app }
    }
}
finally {
    Pop-Location
}
