//! Minimal pure-Rust PE/COFF x86_64 `windres` replacement for `RT_MANIFEST` `.rc` files
//! when building GPUI on `x86_64-pc-windows-gnu` without full MSYS2/MinGW binutils installed.

use std::{env, fs, path::{Path, PathBuf}, process};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "-V" || a == "--version" || a == "/?") {
        println!("GNU windres (snshell-rs pure-rust coff manifest shim) 2.42");
        return;
    }

    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut include_dirs: Vec<PathBuf> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--input" | "-i" => {
                i += 1;
                if i < args.len() {
                    input = Some(PathBuf::from(&args[i]));
                }
            }
            "--output" | "-o" => {
                i += 1;
                if i < args.len() {
                    output = Some(PathBuf::from(&args[i]));
                }
            }
            "--include-dir" | "-I" => {
                i += 1;
                if i < args.len() {
                    include_dirs.push(PathBuf::from(&args[i]));
                }
            }
            arg if arg.starts_with("-I") && arg.len() > 2 => {
                include_dirs.push(PathBuf::from(&arg[2..]));
            }
            "--target" | "-F" | "-c" | "-D" | "--output-format" | "-O" => {
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }

    let rc_path = input.unwrap_or_else(|| {
        eprintln!("windres-shim: missing --input");
        process::exit(1);
    });
    let out_path = output.unwrap_or_else(|| {
        eprintln!("windres-shim: missing --output");
        process::exit(1);
    });

    if let Some(parent) = rc_path.parent() {
        include_dirs.insert(0, parent.to_path_buf());
    }

    let rc_text = fs::read_to_string(&rc_path).unwrap_or_else(|e| {
        eprintln!("windres-shim: failed reading {:?}: {}", rc_path, e);
        process::exit(1);
    });

    // Extract referenced manifest filename (e.g., `1 RT_MANIFEST "gpui.manifest.xml"`)
    let mut manifest_bytes: Vec<u8> = Vec::new();
    for line in rc_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }
        if let (Some(first_q), Some(last_q)) = (trimmed.find('"'), trimmed.rfind('"'))
            && last_q > first_q
        {
            let rel = &trimmed[first_q + 1..last_q];
            if let Some(found) = resolve_file(rel, &include_dirs) {
                manifest_bytes = fs::read(&found).unwrap_or_else(|e| {
                    eprintln!("windres-shim: failed reading {:?}: {}", found, e);
                    process::exit(1);
                });
                break;
            }
        }
    }

    let coff = build_amd64_manifest_coff(&manifest_bytes);
    fs::write(&out_path, coff).unwrap_or_else(|e| {
        eprintln!("windres-shim: failed writing {:?}: {}", out_path, e);
        process::exit(1);
    });
}

fn resolve_file(rel: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let direct = Path::new(rel);
    if direct.exists() {
        return Some(direct.to_path_buf());
    }
    for dir in dirs {
        let candidate = dir.join(rel);
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

fn push_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn build_amd64_manifest_coff(manifest: &[u8]) -> Vec<u8> {
    let xml_len = manifest.len() as u32;
    let padded_xml_len = (manifest.len() + 7) & !7;

    // Layout:
    // [0..20]    COFF Header
    // [20..60]   Section 1 Header (.rsrc$01, 88 bytes)
    // [60..100]  Section 2 Header (.rsrc$02, padded_xml_len bytes)
    // [100..188] .rsrc$01 Data (88 bytes)
    // [188..198] .rsrc$01 Relocations (10 bytes)
    // [198..198+padded_xml_len] .rsrc$02 Data
    // [sym_off..sym_off+18] 1 COFF Symbol
    // [sym_off+18..sym_off+22] String Table (4 bytes)
    let sec1_raw_off: u32 = 100;
    let sec1_raw_len: u32 = 88;
    let sec1_rel_off: u32 = sec1_raw_off + sec1_raw_len; // 188
    let sec2_raw_off: u32 = sec1_rel_off + 10; // 198
    let sec2_raw_len: u32 = padded_xml_len as u32;
    let sym_off: u32 = sec2_raw_off + sec2_raw_len;

    let mut out = Vec::with_capacity((sym_off + 22) as usize);

    // 1. COFF File Header (20 bytes)
    push_u16(&mut out, 0x8664); // IMAGE_FILE_MACHINE_AMD64
    push_u16(&mut out, 2);      // NumberOfSections
    push_u32(&mut out, 0);      // TimeDateStamp
    push_u32(&mut out, sym_off);// PointerToSymbolTable
    push_u32(&mut out, 1);      // NumberOfSymbols
    push_u16(&mut out, 0);      // SizeOfOptionalHeader
    push_u16(&mut out, 0);      // Characteristics

    // 2. Section Header 1: .rsrc$01 (40 bytes)
    out.extend_from_slice(b".rsrc$01");
    push_u32(&mut out, 0);            // VirtualSize
    push_u32(&mut out, 0);            // VirtualAddress
    push_u32(&mut out, sec1_raw_len); // SizeOfRawData
    push_u32(&mut out, sec1_raw_off); // PointerToRawData
    push_u32(&mut out, sec1_rel_off); // PointerToRelocations
    push_u32(&mut out, 0);            // PointerToLinenumbers
    push_u16(&mut out, 1);            // NumberOfRelocations
    push_u16(&mut out, 0);            // NumberOfLinenumbers
    push_u32(&mut out, 0x4030_0040);  // CNT_INITIALIZED_DATA | ALIGN_4BYTES | MEM_READ

    // 3. Section Header 2: .rsrc$02 (40 bytes)
    out.extend_from_slice(b".rsrc$02");
    push_u32(&mut out, 0);
    push_u32(&mut out, 0);
    push_u32(&mut out, sec2_raw_len);
    push_u32(&mut out, sec2_raw_off);
    push_u32(&mut out, 0);
    push_u32(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u32(&mut out, 0x4030_0040);

    // 4. .rsrc$01 Raw Data (88 bytes)
    // Level 1 Directory (Type = 24 RT_MANIFEST)
    out.extend_from_slice(&[0u8; 12]);
    push_u16(&mut out, 0);
    push_u16(&mut out, 1);
    push_u32(&mut out, 24);
    push_u32(&mut out, 0x8000_0000 | 24);

    // Level 2 Directory (ID = 1 CREATEPROCESS_MANIFEST_RESOURCE_ID)
    out.extend_from_slice(&[0u8; 12]);
    push_u16(&mut out, 0);
    push_u16(&mut out, 1);
    push_u32(&mut out, 1);
    push_u32(&mut out, 0x8000_0000 | 48);

    // Level 3 Directory (Language = 0x0409)
    out.extend_from_slice(&[0u8; 12]);
    push_u16(&mut out, 0);
    push_u16(&mut out, 1);
    push_u32(&mut out, 0x0409);
    push_u32(&mut out, 72);

    // IMAGE_RESOURCE_DATA_ENTRY at offset 72
    push_u32(&mut out, 0);       // OffsetToData (relocated via ADDR32NB)
    push_u32(&mut out, xml_len); // Size
    push_u32(&mut out, 65001);   // CodePage (UTF-8)
    push_u32(&mut out, 0);       // Reserved

    // 5. .rsrc$01 Relocation (10 bytes)
    push_u32(&mut out, 72);      // VirtualAddress inside .rsrc$01
    push_u32(&mut out, 0);       // SymbolTableIndex = 0 ($R000000)
    push_u16(&mut out, 0x0003);  // IMAGE_REL_AMD64_ADDR32NB

    // 6. .rsrc$02 Raw Data (padded_xml_len bytes)
    out.extend_from_slice(manifest);
    out.resize(out.len() + (padded_xml_len - manifest.len()), 0);

    // 7. Symbol Table (18 bytes) + Empty String Table (4 bytes)
    out.extend_from_slice(b"$R000000");
    push_u32(&mut out, 0);   // Value = offset 0 in section 2
    push_u16(&mut out, 2);   // SectionNumber = 2 (.rsrc$02)
    push_u16(&mut out, 0);   // Type
    out.push(3);             // StorageClass = IMAGE_SYM_CLASS_STATIC
    out.push(0);             // NumberOfAuxSymbols
    push_u32(&mut out, 4);   // String table byte size

    out
}
