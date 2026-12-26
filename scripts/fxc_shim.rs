//! Pure-Rust standalone `fxc.exe` replacement powered by Windows built-in `d3dcompiler_47.dll`.
//! Allows building GPUI's Direct3D 11 HLSL shaders on any Windows 10/11 PC without a 6 GB Windows SDK install.

use std::{
    env,
    ffi::{CString, c_void},
    fs,
    path::PathBuf,
    process, ptr, slice,
};

#[repr(C)]
struct ID3DBlobVtbl {
    query_interface: unsafe extern "system" fn(*mut ID3DBlob, *const c_void, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut ID3DBlob) -> u32,
    release: unsafe extern "system" fn(*mut ID3DBlob) -> u32,
    get_buffer_pointer: unsafe extern "system" fn(*mut ID3DBlob) -> *const u8,
    get_buffer_size: unsafe extern "system" fn(*mut ID3DBlob) -> usize,
}

#[repr(C)]
struct ID3DBlob {
    vtbl: *const ID3DBlobVtbl,
}

type D3DCompileFn = unsafe extern "system" fn(
    p_src_data: *const u8,
    src_data_size: usize,
    p_source_name: *const i8,
    p_defines: *const c_void,
    p_include: *mut c_void,
    p_entrypoint: *const i8,
    p_target: *const i8,
    flags1: u32,
    flags2: u32,
    pp_code: *mut *mut ID3DBlob,
    pp_error_msgs: *mut *mut ID3DBlob,
) -> i32;

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn LoadLibraryA(lp_lib_file_name: *const i8) -> *mut c_void;
    fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const i8) -> *const c_void;
}

const D3DCOMPILE_DEBUG: u32 = 1 << 0;
const D3DCOMPILE_SKIP_OPTIMIZATION: u32 = 1 << 2;
const D3DCOMPILE_OPTIMIZATION_LEVEL3: u32 = 1 << 15;

unsafe fn blob_bytes<'a>(blob: *mut ID3DBlob) -> &'a [u8] {
    unsafe {
        let vtbl = &*(*blob).vtbl;
        let ptr = (vtbl.get_buffer_pointer)(blob);
        let len = (vtbl.get_buffer_size)(blob);
        slice::from_raw_parts(ptr, len)
    }
}

unsafe fn release_blob(blob: *mut ID3DBlob) {
    if !blob.is_null() {
        unsafe {
            let vtbl = &*(*blob).vtbl;
            (vtbl.release)(blob);
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut target_profile: Option<String> = None;
    let mut entry_point: Option<String> = None;
    let mut output_file: Option<PathBuf> = None;
    let mut input_file: Option<PathBuf> = None;
    let mut flags1: u32 = 0;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "/nologo" | "-nologo" => {}
            "/T" | "-T" => {
                i += 1;
                if i < args.len() {
                    target_profile = Some(args[i].clone());
                }
            }
            "/E" | "-E" => {
                i += 1;
                if i < args.len() {
                    entry_point = Some(args[i].clone());
                }
            }
            "/Fo" | "-Fo" => {
                i += 1;
                if i < args.len() {
                    output_file = Some(PathBuf::from(&args[i]));
                }
            }
            "/Od" | "-Od" => flags1 |= D3DCOMPILE_SKIP_OPTIMIZATION,
            "/Zi" | "-Zi" => flags1 |= D3DCOMPILE_DEBUG,
            "/O3" | "-O3" => flags1 |= D3DCOMPILE_OPTIMIZATION_LEVEL3,
            other if !other.starts_with('/') && !other.starts_with('-') => {
                input_file = Some(PathBuf::from(other));
            }
            _ => {}
        }
        i += 1;
    }

    let profile = target_profile.unwrap_or_else(|| {
        eprintln!("fxc-shim: missing /T <profile>");
        process::exit(1);
    });
    let entry = entry_point.unwrap_or_else(|| {
        eprintln!("fxc-shim: missing /E <entrypoint>");
        process::exit(1);
    });
    let out_path = output_file.unwrap_or_else(|| {
        eprintln!("fxc-shim: missing /Fo <output>");
        process::exit(1);
    });
    let in_path = input_file.unwrap_or_else(|| {
        eprintln!("fxc-shim: missing input .hlsl file");
        process::exit(1);
    });

    let hlsl_src = fs::read(&in_path).unwrap_or_else(|e| {
        eprintln!("fxc-shim: failed reading {:?}: {}", in_path, e);
        process::exit(1);
    });

    let dll_name = CString::new("d3dcompiler_47.dll").unwrap();
    let proc_name = CString::new("D3DCompile").unwrap();
    let c_source_name = CString::new(in_path.to_string_lossy().as_bytes()).unwrap();
    let c_entry = CString::new(entry.as_str()).unwrap();
    let c_profile = CString::new(profile.as_str()).unwrap();

    unsafe {
        let hmod = LoadLibraryA(dll_name.as_ptr());
        if hmod.is_null() {
            eprintln!("fxc-shim: failed to load C:\\Windows\\System32\\d3dcompiler_47.dll");
            process::exit(1);
        }
        let proc_addr = GetProcAddress(hmod, proc_name.as_ptr());
        if proc_addr.is_null() {
            eprintln!("fxc-shim: D3DCompile not found in d3dcompiler_47.dll");
            process::exit(1);
        }
        let d3d_compile: D3DCompileFn = std::mem::transmute(proc_addr);

        let mut code_blob: *mut ID3DBlob = ptr::null_mut();
        let mut err_blob: *mut ID3DBlob = ptr::null_mut();
        // D3D_COMPILE_STANDARD_FILE_INCLUDE == 1usize
        let std_include = 1usize as *mut c_void;

        let hr = d3d_compile(
            hlsl_src.as_ptr(),
            hlsl_src.len(),
            c_source_name.as_ptr(),
            ptr::null(),
            std_include,
            c_entry.as_ptr(),
            c_profile.as_ptr(),
            flags1,
            0,
            &mut code_blob,
            &mut err_blob,
        );

        if hr < 0 || code_blob.is_null() {
            if !err_blob.is_null() {
                let msg = String::from_utf8_lossy(blob_bytes(err_blob));
                eprintln!("fxc-shim HLSL error (HRESULT 0x{:08x}):\n{}", hr as u32, msg);
                release_blob(err_blob);
            } else {
                eprintln!("fxc-shim: D3DCompile failed with HRESULT 0x{:08x}", hr as u32);
            }
            release_blob(code_blob);
            process::exit(1);
        }

        let compiled_cso = blob_bytes(code_blob);
        if let Err(e) = fs::write(&out_path, compiled_cso) {
            eprintln!("fxc-shim: failed writing {:?}: {}", out_path, e);
            release_blob(code_blob);
            release_blob(err_blob);
            process::exit(1);
        }

        release_blob(code_blob);
        release_blob(err_blob);
    }
}
