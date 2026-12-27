//! Windows taskbar & titlebar icon support via native Win32 `CreateIconFromResourceEx` + `WM_SETICON`.

#[cfg(target_os = "windows")]
mod imp {
    use std::{ffi::c_void, sync::OnceLock};

    const APP_ICON_PNG: &[u8] = include_bytes!("../../../assets/logo-256.png");

    const WM_SETICON: u32 = 0x0080;
    const ICON_SMALL: usize = 0;
    const ICON_BIG: usize = 1;
    const GCLP_HICON: i32 = -14;
    const GCLP_HICONSM: i32 = -34;
    const SM_CXICON: i32 = 11;
    const SM_CYICON: i32 = 12;
    const SM_CXSMICON: i32 = 49;
    const SM_CYSMICON: i32 = 50;
    const GW_OWNER: u32 = 4;

    type Hwnd = *mut c_void;
    type Hicon = *mut c_void;
    type EnumWindowsProc = unsafe extern "system" fn(Hwnd, isize) -> i32;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn CreateIconFromResourceEx(
            presbits: *const u8,
            dw_res_size: u32,
            f_icon: i32,
            dw_ver: u32,
            cx_desired: i32,
            cy_desired: i32,
            flags: u32,
        ) -> Hicon;
        fn GetSystemMetrics(n_index: i32) -> i32;
        fn EnumWindows(lp_enum_func: EnumWindowsProc, l_param: isize) -> i32;
        fn GetWindowThreadProcessId(hwnd: Hwnd, lpdw_process_id: *mut u32) -> u32;
        fn GetWindow(hwnd: Hwnd, u_cmd: u32) -> Hwnd;
        fn SendMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn SetClassLongPtrW(hwnd: Hwnd, n_index: i32, dw_new_long: isize) -> isize;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcessId() -> u32;
    }

    #[derive(Clone, Copy)]
    struct IconPair {
        big: usize,
        small: usize,
    }

    static APP_ICONS: OnceLock<Option<IconPair>> = OnceLock::new();

    fn get_or_create_icons() -> Option<IconPair> {
        *APP_ICONS.get_or_init(|| unsafe {
            let big_w = GetSystemMetrics(SM_CXICON).max(32);
            let big_h = GetSystemMetrics(SM_CYICON).max(32);
            let small_w = GetSystemMetrics(SM_CXSMICON).max(16);
            let small_h = GetSystemMetrics(SM_CYSMICON).max(16);

            let big = CreateIconFromResourceEx(
                APP_ICON_PNG.as_ptr(),
                APP_ICON_PNG.len() as u32,
                1,
                0x0003_0000,
                big_w,
                big_h,
                0,
            );
            let small = CreateIconFromResourceEx(
                APP_ICON_PNG.as_ptr(),
                APP_ICON_PNG.len() as u32,
                1,
                0x0003_0000,
                small_w,
                small_h,
                0,
            );
            if big.is_null() && small.is_null() {
                tracing::warn!("CreateIconFromResourceEx returned null for logo-256.png");
                return None;
            }
            let big_val = if !big.is_null() { big } else { small } as usize;
            let small_val = if !small.is_null() { small } else { big } as usize;
            Some(IconPair {
                big: big_val,
                small: small_val,
            })
        })
    }

    struct EnumContext {
        pid: u32,
        icons: IconPair,
    }

    unsafe extern "system" fn enum_window_cb(hwnd: Hwnd, lparam: isize) -> i32 {
        unsafe {
            let ctx = &*(lparam as *const EnumContext);
            let mut win_pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut win_pid);
            if win_pid == ctx.pid && GetWindow(hwnd, GW_OWNER).is_null() {
                SetClassLongPtrW(hwnd, GCLP_HICON, ctx.icons.big as isize);
                SetClassLongPtrW(hwnd, GCLP_HICONSM, ctx.icons.small as isize);
                SendMessageW(hwnd, WM_SETICON, ICON_BIG, ctx.icons.big as isize);
                SendMessageW(hwnd, WM_SETICON, ICON_SMALL, ctx.icons.small as isize);
            }
        }
        1
    }

    /// Applies the embedded SnShell-RS logo icon to all top-level windows of the current process.
    pub fn apply_process_window_icons() {
        let Some(icons) = get_or_create_icons() else {
            return;
        };
        unsafe {
            let ctx = EnumContext {
                pid: GetCurrentProcessId(),
                icons,
            };
            EnumWindows(enum_window_cb, (&ctx as *const EnumContext) as isize);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn creates_valid_win32_icons_from_embedded_png() {
            let pair = get_or_create_icons().expect("Win32 HICON creation should succeed");
            assert_ne!(pair.big, 0);
            assert_ne!(pair.small, 0);
        }
    }
}

#[cfg(target_os = "windows")]
pub use imp::apply_process_window_icons;

#[cfg(not(target_os = "windows"))]
pub fn apply_process_window_icons() {}
