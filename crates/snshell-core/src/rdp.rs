use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    process::{Child, Command},
};

use crate::{
    error::{CoreError, CoreResult},
    host::{AuthMethod, HostProfile, RdpDisplayMode},
};

/// Generates a standard `.rdp` configuration payload tailored for `mstsc.exe`
/// with dynamic resolution resizing, self-signed certificate bypass, and auto-credential pickup.
pub fn build_rdp_file_content(profile: &HostProfile) -> String {
    let full_address = if profile.port == 3389 {
        profile.host.trim().to_string()
    } else {
        format!("{}:{}", profile.host.trim(), profile.port)
    };

    let domain = profile.rdp.domain.trim();
    let full_user = if domain.is_empty() {
        profile.username.trim().to_string()
    } else {
        format!("{}\\{}", domain, profile.username.trim())
    };

    let mut lines = Vec::with_capacity(22);
    lines.push(format!("full address:s:{full_address}"));
    lines.push(format!("server port:i:{}", profile.port));
    lines.push(format!("username:s:{full_user}"));
    if !domain.is_empty() {
        lines.push(format!("domain:s:{domain}"));
    }

    match profile.rdp.display_mode {
        RdpDisplayMode::Fullscreen => {
            lines.push("screen mode id:i:2".into());
        }
        RdpDisplayMode::Windowed1080p | RdpDisplayMode::Windowed900p => {
            let (w, h) = profile.rdp.display_mode.dimensions().unwrap_or((1920, 1080));
            lines.push("screen mode id:i:1".into());
            lines.push(format!("desktopwidth:i:{w}"));
            lines.push(format!("desktopheight:i:{h}"));
        }
    }

    // Dynamic resolution & smart sizing: dragging the mstsc window smoothly adapts remote desktop size
    lines.push("smart sizing:i:1".into());
    lines.push("dynamic resolution:i:1".into());
    lines.push("session bpp:i:32".into());
    lines.push("compression:i:1".into());
    lines.push("networkautodetect:i:1".into());
    lines.push("bandwidthautodetect:i:1".into());
    // Do not prompt for credentials when TERMSRV credential is pre-populated in Windows Credential Manager
    lines.push("prompt for credentials:i:0".into());
    lines.push("negotiate security layer:i:1".into());
    lines.push("enablecredsspsupport:i:1".into());
    // Connect smoothly without yellow modal warning on cloud self-signed RDP certificates
    lines.push("authentication level:i:0".into());
    lines.push(format!(
        "redirectclipboard:i:{}",
        u8::from(profile.rdp.share_clipboard)
    ));
    lines.push(format!(
        "redirectdrives:i:{}",
        u8::from(profile.rdp.share_drives)
    ));
    lines.push("audiomode:i:0".into());
    lines.push("autoreconnection enabled:i:1".into());

    // Prepend UTF-8 BOM so Windows mstsc.exe parses non-ASCII usernames/domains accurately
    let mut out = String::from("\u{feff}");
    out.push_str(&lines.join("\r\n"));
    out.push_str("\r\n");
    out
}

/// Returns the `.snshell/rdp/<host_id>.rdp` session file path.
pub fn rdp_session_file_path(host_id: &str) -> PathBuf {
    let safe_id: String = host_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    PathBuf::from(".snshell")
        .join("rdp")
        .join(format!("{safe_id}.rdp"))
}

/// Injects `TERMSRV/<host>` credentials directly into the Windows Credential Manager via Win32 `CredWriteW`
/// (zero console flash, full support for special characters in passwords) and spawns `mstsc.exe`.
pub fn launch_native_rdp(profile: &HostProfile) -> CoreResult<Child> {
    let password = match &profile.auth {
        AuthMethod::Password { password, .. } => password.as_str(),
        _ => "",
    };
    let persist_on_machine = match &profile.auth {
        AuthMethod::Password { remember, .. } => *remember,
        _ => false,
    };

    if !password.is_empty() {
        write_rdp_credential(
            profile.host.trim(),
            profile.port,
            profile.username.trim(),
            profile.rdp.domain.trim(),
            password,
            persist_on_machine,
        )?;
    }

    let rdp_path = rdp_session_file_path(&profile.id);
    if let Some(parent) = rdp_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let content = build_rdp_file_content(profile);
    fs::write(&rdp_path, content)?;

    let mut cmd = Command::new("mstsc.exe");
    cmd.arg(&rdp_path);
    if profile.rdp.admin_console {
        cmd.arg("/admin");
    }

    cmd.spawn().map_err(CoreError::Io)
}

/// Cleans up any persisted `.rdp` file and `TERMSRV/<host>` Windows Credential Manager entries for a deleted host.
pub fn cleanup_rdp_artifacts(profile: &HostProfile) {
    let rdp_path = rdp_session_file_path(&profile.id);
    let _ = fs::remove_file(rdp_path);
    delete_rdp_credential(profile.host.trim(), profile.port);
}

/// Tracks active external `mstsc.exe` child processes per `host_id` so the UI can highlight
/// active RDP sessions with a live green dot until the user closes the Remote Desktop window.
#[derive(Default)]
pub struct RdpProcessTracker {
    children: HashMap<String, Vec<Child>>,
}

impl RdpProcessTracker {
    pub fn register(&mut self, host_id: impl Into<String>, child: Child) {
        self.children.entry(host_id.into()).or_default().push(child);
    }

    /// Polls running `mstsc.exe` handles (non-blocking `try_wait`), pruning exited windows.
    /// Returns `true` if the set of active RDP hosts changed since the previous poll.
    pub fn poll_liveness(&mut self) -> bool {
        let mut changed = false;
        self.children.retain(|_, list| {
            let before = list.len();
            list.retain_mut(|child| matches!(child.try_wait(), Ok(None)));
            if list.len() != before {
                changed = true;
            }
            !list.is_empty()
        });
        changed
    }

    pub fn is_active(&self, host_id: &str) -> bool {
        self.children
            .get(host_id)
            .is_some_and(|list| !list.is_empty())
    }

    pub fn active_count(&self) -> usize {
        self.children.values().filter(|v| !v.is_empty()).count()
    }
}

#[cfg(target_os = "windows")]
mod wincred {
    use core::ffi::c_void;

    use crate::error::{CoreError, CoreResult};

    const CRED_TYPE_GENERIC: u32 = 1;
    const CRED_TYPE_DOMAIN_PASSWORD: u32 = 2;
    const CRED_PERSIST_SESSION: u32 = 1;
    const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;

    #[repr(C)]
    struct FILETIME {
        dw_low_date_time: u32,
        dw_high_date_time: u32,
    }

    #[repr(C)]
    struct CREDENTIALW {
        flags: u32,
        cred_type: u32,
        target_name: *mut u16,
        comment: *mut u16,
        last_written: FILETIME,
        credential_blob_size: u32,
        credential_blob: *mut u8,
        persist: u32,
        attribute_count: u32,
        attributes: *mut c_void,
        target_alias: *mut u16,
        user_name: *mut u16,
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn CredWriteW(credential: *const CREDENTIALW, flags: u32) -> i32;
        fn CredDeleteW(target_name: *const u16, cred_type: u32, flags: u32) -> i32;
    }

    fn to_wide_nul(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(core::iter::once(0)).collect()
    }

    fn write_single_termsrv(
        target: &str,
        full_username: &str,
        password: &str,
        persist_machine: bool,
    ) -> CoreResult<()> {
        let mut target_w = to_wide_nul(target);
        let mut user_w = to_wide_nul(full_username);
        let mut comment_w = to_wide_nul("Managed by SnShell-RS RDP");
        let mut pass_utf16: Vec<u16> = password.encode_utf16().collect();
        let blob_size = (pass_utf16.len() * 2) as u32;

        let cred = CREDENTIALW {
            flags: 0,
            cred_type: CRED_TYPE_GENERIC,
            target_name: target_w.as_mut_ptr(),
            comment: comment_w.as_mut_ptr(),
            last_written: FILETIME {
                dw_low_date_time: 0,
                dw_high_date_time: 0,
            },
            credential_blob_size: blob_size,
            credential_blob: if blob_size == 0 {
                core::ptr::null_mut()
            } else {
                pass_utf16.as_mut_ptr().cast::<u8>()
            },
            persist: if persist_machine {
                CRED_PERSIST_LOCAL_MACHINE
            } else {
                CRED_PERSIST_SESSION
            },
            attribute_count: 0,
            attributes: core::ptr::null_mut(),
            target_alias: core::ptr::null_mut(),
            user_name: user_w.as_mut_ptr(),
        };

        // SAFETY: All pointers in `cred` reference live UTF-16 buffers on the current stack frame
        // for the synchronous duration of `CredWriteW`.
        let ok = unsafe { CredWriteW(&cred, 0) };
        // Zeroize temporary UTF-16 password buffer in memory after writing
        pass_utf16.fill(0);

        if ok == 0 {
            return Err(CoreError::Io(std::io::Error::last_os_error()));
        }
        Ok(())
    }

    pub fn write_termsrv_credential(
        host: &str,
        port: u16,
        username: &str,
        domain: &str,
        password: &str,
        persist_machine: bool,
    ) -> CoreResult<()> {
        let full_user = if domain.is_empty() {
            username.to_string()
        } else {
            format!("{domain}\\{username}")
        };

        write_single_termsrv(
            &format!("TERMSRV/{host}"),
            &full_user,
            password,
            persist_machine,
        )?;
        if port != 3389 {
            let _ = write_single_termsrv(
                &format!("TERMSRV/{host}:{port}"),
                &full_user,
                password,
                persist_machine,
            );
        }
        Ok(())
    }

    pub fn delete_termsrv_credential(host: &str, port: u16) {
        let t1 = to_wide_nul(&format!("TERMSRV/{host}"));
        // SAFETY: `t1` is a valid NUL-terminated UTF-16 string.
        unsafe {
            let _ = CredDeleteW(t1.as_ptr(), CRED_TYPE_GENERIC, 0);
            let _ = CredDeleteW(t1.as_ptr(), CRED_TYPE_DOMAIN_PASSWORD, 0);
        }
        if port != 3389 {
            let t2 = to_wide_nul(&format!("TERMSRV/{host}:{port}"));
            // SAFETY: `t2` is a valid NUL-terminated UTF-16 string.
            unsafe {
                let _ = CredDeleteW(t2.as_ptr(), CRED_TYPE_GENERIC, 0);
                let _ = CredDeleteW(t2.as_ptr(), CRED_TYPE_DOMAIN_PASSWORD, 0);
            }
        }
    }
}

pub fn write_rdp_credential(
    host: &str,
    port: u16,
    username: &str,
    domain: &str,
    password: &str,
    persist_machine: bool,
) -> CoreResult<()> {
    #[cfg(target_os = "windows")]
    {
        wincred::write_termsrv_credential(host, port, username, domain, password, persist_machine)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (host, port, username, domain, password, persist_machine);
        Ok(())
    }
}

pub fn delete_rdp_credential(host: &str, port: u16) {
    #[cfg(target_os = "windows")]
    {
        wincred::delete_termsrv_credential(host, port);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (host, port);
    }
}
