//! Win32 helpers: single-instance mutex, TaskbarCreated message, standard cursors,
//! native folder picker, and shell open.

use std::path::PathBuf;

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
mod ffi {
    use std::ffi::c_void;

    pub type Hwnd = *mut c_void;
    pub type Handle = *mut c_void;
    pub type Hinstance = *mut c_void;
    pub const ERROR_ALREADY_EXISTS: u32 = 183;
    pub const PROCESS_TERMINATE: u32 = 0x0001;
    pub const SYNCHRONIZE: u32 = 0x0010_0000;
    pub const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    pub const SMTO_BLOCK: u32 = 0x0001;
    pub const SMTO_ABORTIFHUNG: u32 = 0x0002;
    pub const BIF_RETURNONLYFSDIRS: u32 = 0x0001;
    pub const BIF_NEWDIALOGSTYLE: u32 = 0x0040;
    pub const IDC_ARROW: usize = 32512;
    pub const IDC_HAND: usize = 32649;

    #[repr(C)]
    pub struct BrowseInfoW {
        pub hwnd_owner: Hwnd,
        pub pidl_root: *const c_void,
        pub psz_display_name: *mut u16,
        pub lpsz_title: *const u16,
        pub ul_flags: u32,
        pub lpfn: *const c_void,
        pub l_param: isize,
        pub i_image: i32,
    }

    #[repr(C)]
    pub struct ProcessEntry32W {
        pub dw_size: u32,
        pub cnt_usage: u32,
        pub th32_process_id: u32,
        pub th32_default_heap_id: usize,
        pub th32_module_id: u32,
        pub cnt_threads: u32,
        pub th32_parent_process_id: u32,
        pub pc_pri_class_base: i32,
        pub dw_flags: u32,
        pub sz_exe_file: [u16; 260],
    }

    #[link(name = "user32")]
    extern "system" {
        pub fn LoadCursorW(h_instance: Hinstance, lp_cursor_name: *const u16) -> *mut c_void;
        pub fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> Hwnd;
        #[allow(dead_code)]
        pub fn PostMessageW(h_wnd: Hwnd, msg: u32, w_param: usize, l_param: isize) -> i32;
        pub fn SendMessageTimeoutW(
            h_wnd: Hwnd,
            msg: u32,
            w_param: usize,
            l_param: isize,
            fu_flags: u32,
            u_timeout: u32,
            lpdw_result: *mut usize,
        ) -> isize;
        pub fn GetWindowThreadProcessId(hwnd: Hwnd, lpdw_process_id: *mut u32) -> u32;
        pub fn AllowSetForegroundWindow(dw_process_id: u32) -> i32;
        pub fn RegisterWindowMessageW(lp_string: *const u16) -> u32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetCurrentProcessId() -> u32;
        pub fn CreateToolhelp32Snapshot(dw_flags: u32, th32_process_id: u32) -> Handle;
        pub fn Process32FirstW(h_snapshot: Handle, lppe: *mut ProcessEntry32W) -> i32;
        pub fn Process32NextW(h_snapshot: Handle, lppe: *mut ProcessEntry32W) -> i32;
        pub fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> Handle;
        pub fn TerminateProcess(h_process: Handle, u_exit_code: u32) -> i32;
        pub fn WaitForSingleObject(h_handle: Handle, dw_milliseconds: u32) -> u32;
        pub fn CreateMutexW(
            lp_mutex_attributes: *const c_void,
            b_initial_owner: i32,
            lp_name: *const u16,
        ) -> Handle;
        pub fn CloseHandle(h_object: Handle) -> i32;
        pub fn GetLastError() -> u32;
    }

    #[link(name = "shell32")]
    extern "system" {
        pub fn SHBrowseForFolderW(lpbi: *mut BrowseInfoW) -> *mut c_void;
        pub fn SHGetPathFromIDListW(pidl: *const c_void, psz_path: *mut u16) -> i32;
        pub fn ShellExecuteW(
            hwnd: Hwnd,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> Hinstance;
    }

    #[link(name = "ole32")]
    extern "system" {
        pub fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
        pub fn CoTaskMemFree(pv: *mut c_void);
    }
}

#[cfg(windows)]
pub fn load_arrow_cursor() -> *mut std::ffi::c_void {
    unsafe { ffi::LoadCursorW(std::ptr::null_mut(), ffi::IDC_ARROW as *const u16) }
}

#[cfg(windows)]
pub fn load_hand_cursor() -> *mut std::ffi::c_void {
    unsafe { ffi::LoadCursorW(std::ptr::null_mut(), ffi::IDC_HAND as *const u16) }
}

#[cfg(windows)]
pub fn register_taskbar_created_msg() -> u32 {
    let w = to_wide("TaskbarCreated");
    unsafe { ffi::RegisterWindowMessageW(w.as_ptr()) }
}

pub const WAKE_ACK_MAGIC: usize = 0x444C_4E41;

#[cfg(windows)]
pub fn terminate_stale_instances() -> usize {
    let target_name = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()))
        .unwrap_or_else(|| "dlna-plus-mini-server.exe".to_string());
    let self_pid = unsafe { ffi::GetCurrentProcessId() };

    let snap = unsafe { ffi::CreateToolhelp32Snapshot(ffi::TH32CS_SNAPPROCESS, 0) };
    if snap.is_null() || snap as isize == -1 {
        return 0;
    }

    let mut entry: ffi::ProcessEntry32W = unsafe { std::mem::zeroed() };
    entry.dw_size = std::mem::size_of::<ffi::ProcessEntry32W>() as u32;
    let mut killed = 0usize;

    let mut has_item = unsafe { ffi::Process32FirstW(snap, &mut entry) } != 0;
    while has_item {
        let len = entry
            .sz_exe_file
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.sz_exe_file.len());
        let proc_name = String::from_utf16_lossy(&entry.sz_exe_file[..len]).to_ascii_lowercase();
        if entry.th32_process_id != self_pid && proc_name == target_name {
            let h = unsafe {
                ffi::OpenProcess(
                    ffi::PROCESS_TERMINATE | ffi::SYNCHRONIZE,
                    0,
                    entry.th32_process_id,
                )
            };
            if !h.is_null() {
                unsafe {
                    ffi::TerminateProcess(h, 1);
                    ffi::WaitForSingleObject(h, 3000);
                    ffi::CloseHandle(h);
                }
                killed += 1;
            }
        }
        has_item = unsafe { ffi::Process32NextW(snap, &mut entry) } != 0;
    }

    unsafe {
        ffi::CloseHandle(snap);
    }
    killed
}

#[cfg(windows)]
pub fn acquire_single_instance(tray_class: &str, wakeup_msg: u32) -> Option<*mut std::ffi::c_void> {
    unsafe {
        let name = to_wide("Local\\88_DLNAPlusMiniServer_SingleInstance");
        let handle = ffi::CreateMutexW(std::ptr::null(), 1, name.as_ptr());
        if handle.is_null() {
            return None;
        }
        if ffi::GetLastError() == ffi::ERROR_ALREADY_EXISTS {
            ffi::CloseHandle(handle);
            let cls = to_wide(tray_class);
            let existing = ffi::FindWindowW(cls.as_ptr(), std::ptr::null());
            let mut woke = false;
            if !existing.is_null() {
                let mut pid: u32 = 0;
                ffi::GetWindowThreadProcessId(existing, &mut pid);
                if pid != 0 {
                    ffi::AllowSetForegroundWindow(pid);
                }
                let mut ack: usize = 0;
                let ok = ffi::SendMessageTimeoutW(
                    existing,
                    wakeup_msg,
                    0,
                    0,
                    ffi::SMTO_BLOCK | ffi::SMTO_ABORTIFHUNG,
                    2000,
                    &mut ack,
                );
                if ok != 0 && ack == WAKE_ACK_MAGIC {
                    woke = true;
                }
            }
            if woke {
                return None;
            }
            terminate_stale_instances();
            for _ in 0..15 {
                let retry = ffi::CreateMutexW(std::ptr::null(), 1, name.as_ptr());
                if !retry.is_null() && ffi::GetLastError() != ffi::ERROR_ALREADY_EXISTS {
                    return Some(retry);
                }
                if !retry.is_null() {
                    ffi::CloseHandle(retry);
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            return Some(std::ptr::null_mut());
        }
        Some(handle)
    }
}

#[cfg(windows)]
pub fn open_shell_target(target: &str) {
    unsafe {
        let verb = to_wide("open");
        let t = to_wide(target);
        ffi::ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            t.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        );
    }
}

#[cfg(windows)]
pub fn pick_folder_dialog(owner: *mut std::ffi::c_void, title: &str) -> Option<PathBuf> {
    unsafe {
        let _ = ffi::CoInitializeEx(std::ptr::null_mut(), 0x2);
        let mut display = [0u16; 260];
        let title_w = to_wide(title);
        let mut bi = ffi::BrowseInfoW {
            hwnd_owner: owner,
            pidl_root: std::ptr::null(),
            psz_display_name: display.as_mut_ptr(),
            lpsz_title: title_w.as_ptr(),
            ul_flags: ffi::BIF_RETURNONLYFSDIRS | ffi::BIF_NEWDIALOGSTYLE,
            lpfn: std::ptr::null(),
            l_param: 0,
            i_image: 0,
        };
        let pidl = ffi::SHBrowseForFolderW(&mut bi);
        if pidl.is_null() {
            return None;
        }
        let mut path_buf = [0u16; 1024];
        let ok = ffi::SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr());
        ffi::CoTaskMemFree(pidl);
        if ok != 0 {
            let len = path_buf.iter().position(|&c| c == 0).unwrap_or(path_buf.len());
            let s = String::from_utf16_lossy(&path_buf[..len]);
            if !s.is_empty() {
                return Some(PathBuf::from(s));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::WAKE_ACK_MAGIC;

    #[test]
    fn wake_ack_magic_is_nonzero() {
        assert_ne!(WAKE_ACK_MAGIC, 0);
    }
}
