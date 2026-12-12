//! Win32 system tray icon, right-click menu, single-instance wakeup,
//! TaskbarCreated recovery, and Frosted Glass Control Window message loop.

#![cfg(windows)]

use std::collections::HashSet;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use uuid::Uuid;

use crate::autostart::{is_autostart_enabled, set_autostart_enabled};
use crate::config::{save_config, FolderEntry};
use crate::dlna_server::DlnaContext;
use crate::glass::{apply_frosted_backdrop, Canvas32, Rect};
use crate::i18n::{detect_system_lang, strings, Lang};
use crate::icon::create_tray_icon;
use crate::net_utils::has_wired_ethernet;
use crate::ui::{
    hit_test, EditField, FolderEditorState, HitAction, HitRegion, UiRenderer, UiSnapshot, UiTab,
    TITLE_H, WIN_H, WIN_W,
};
use crate::updater::{
    check_latest_release, download_and_spawn_replace, should_run_weekly_check, unix_now_secs,
    UpdateState,
};
use crate::web_server::WebContext;
use crate::win32::{
    load_arrow_cursor, load_hand_cursor, open_shell_target, pick_folder_dialog,
    register_taskbar_created_msg, to_wide,
};

pub const TRAY_WINDOW_CLASS: &str = "DlnaPlusTrayWindowClass";
pub const SETTINGS_WINDOW_CLASS: &str = "DlnaPlusSettingsWindowClass";

pub const WM_APP_TRAY: u32 = 0x8000 + 1;
pub const WM_APP_WAKEUP: u32 = 0x8000 + 2;
pub const WM_APP_UI_REFRESH: u32 = 0x8000 + 3;
pub const WM_APP_UPDATE_DONE: u32 = 0x8000 + 4;
pub const WM_APP_SHOW_ABOUT: u32 = 0x8000 + 5;

const CMD_OPEN: usize = 1001;
const CMD_WEB: usize = 1002;
const CMD_RESCAN: usize = 1003;
const CMD_TOGGLE_DLNA: usize = 1004;
const CMD_ABOUT: usize = 1005;
const CMD_EXIT: usize = 1006;

const GITHUB_REPO_URL: &str = "https://github.com/88888x88888x88888-ops/dlna-plus-mini-server";

pub struct AppState {
    pub dlna: Arc<DlnaContext>,
    pub web: Arc<WebContext>,
    pub config_path: PathBuf,
    pub shutdown: Arc<AtomicBool>,
    pub update_state: Mutex<UpdateState>,
    pub tray_hwnd: AtomicIsize,
    pub settings_hwnd: AtomicIsize,
    pub active_tab: AtomicUsize,
}

impl AppState {
    pub fn lang(&self) -> Lang {
        let cfg = self.dlna.cfg.read().unwrap();
        cfg.lang
            .as_deref()
            .and_then(Lang::from_config)
            .unwrap_or_else(detect_system_lang)
    }

    pub fn post_tray(&self, msg: u32) {
        let h = self.tray_hwnd.load(Ordering::Relaxed);
        if h != 0 {
            unsafe {
                win::PostMessageW(h as win::Hwnd, msg, 0, 0);
            }
        }
    }

    pub fn set_tab(&self, tab: UiTab) {
        self.active_tab.store(tab as usize, Ordering::Relaxed);
        self.post_tray(WM_APP_UI_REFRESH);
    }

    pub fn current_tab(&self) -> UiTab {
        match self.active_tab.load(Ordering::Relaxed) {
            0 => UiTab::Status,
            1 => UiTab::Folders,
            2 => UiTab::Server,
            3 => UiTab::Logs,
            4 => UiTab::Updates,
            _ => UiTab::About,
        }
    }
}

#[allow(dead_code)]
mod win {
    use std::ffi::c_void;

    pub type Hwnd = *mut c_void;
    pub type Hinstance = *mut c_void;
    pub type Hmenu = *mut c_void;
    pub type Hicon = *mut c_void;
    pub type Hdc = *mut c_void;
    pub type Hbrush = *mut c_void;
    pub type WndProc = Option<unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize>;

    pub const WS_POPUP: u32 = 0x8000_0000;
    pub const WS_CLIPCHILDREN: u32 = 0x0200_0000;
    pub const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
    pub const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    pub const WS_EX_APPWINDOW: u32 = 0x0004_0000;

    pub const SW_HIDE: i32 = 0;
    pub const SW_SHOW: i32 = 5;
    pub const SW_RESTORE: i32 = 9;

    pub const WM_CREATE: u32 = 0x0001;
    pub const WM_DESTROY: u32 = 0x0002;
    pub const WM_CLOSE: u32 = 0x0010;
    pub const WM_PAINT: u32 = 0x000F;
    pub const WM_ERASEBKGND: u32 = 0x0014;
    pub const WM_SETCURSOR: u32 = 0x0020;
    pub const WM_COMMAND: u32 = 0x0111;
    pub const WM_NCLBUTTONDOWN: u32 = 0x00A1;
    pub const WM_MOUSEMOVE: u32 = 0x0200;
    pub const WM_LBUTTONDOWN: u32 = 0x0201;
    pub const WM_LBUTTONUP: u32 = 0x0202;
    pub const WM_LBUTTONDBLCLK: u32 = 0x0203;
    pub const WM_RBUTTONUP: u32 = 0x0205;
    pub const WM_MOUSELEAVE: u32 = 0x02A3;
    pub const WM_KEYDOWN: u32 = 0x0100;
    pub const WM_CHAR: u32 = 0x0102;
    pub const VK_BACK: usize = 0x08;
    pub const VK_TAB: usize = 0x09;
    pub const VK_RETURN: usize = 0x0D;
    pub const VK_CONTROL: i32 = 0x11;
    pub const VK_ESCAPE: usize = 0x1B;
    pub const CF_UNICODETEXT: u32 = 13;
    pub const HTCAPTION: usize = 2;

    pub const GWLP_USERDATA: i32 = -21;
    pub const SM_CXSCREEN: i32 = 0;
    pub const SM_CYSCREEN: i32 = 1;

    pub const NIM_ADD: u32 = 0x0000_0000;
    pub const NIM_MODIFY: u32 = 0x0000_0001;
    pub const NIM_DELETE: u32 = 0x0000_0002;
    pub const NIF_MESSAGE: u32 = 0x0000_0001;
    pub const NIF_ICON: u32 = 0x0000_0002;
    pub const NIF_TIP: u32 = 0x0000_0004;

    pub const MF_STRING: u32 = 0x0000_0000;
    pub const MF_SEPARATOR: u32 = 0x0000_0800;
    pub const TPM_RIGHTALIGN: u32 = 0x0008;
    pub const TPM_BOTTOMALIGN: u32 = 0x0020;
    pub const TPM_NONOTIFY: u32 = 0x0080;
    pub const TPM_RETURNCMD: u32 = 0x0100;

    pub const TME_LEAVE: u32 = 0x0000_0002;

    #[repr(C)]
    pub struct WndClassExW {
        pub cb_size: u32,
        pub style: u32,
        pub lpfn_wnd_proc: WndProc,
        pub cb_cls_extra: i32,
        pub cb_wnd_extra: i32,
        pub h_instance: Hinstance,
        pub h_icon: Hicon,
        pub h_cursor: *mut c_void,
        pub hbr_background: Hbrush,
        pub lpsz_menu_name: *const u16,
        pub lpsz_class_name: *const u16,
        pub h_icon_sm: Hicon,
    }

    #[repr(C)]
    pub struct Point {
        pub x: i32,
        pub y: i32,
    }

    #[repr(C)]
    pub struct Msg {
        pub hwnd: Hwnd,
        pub message: u32,
        pub w_param: usize,
        pub l_param: isize,
        pub time: u32,
        pub pt: Point,
        pub l_private: u32,
    }

    #[repr(C)]
    pub struct PaintStruct {
        pub hdc: Hdc,
        pub f_erase: i32,
        pub rc_paint: RectWin,
        pub f_restore: i32,
        pub f_inc_update: i32,
        pub rgb_reserved: [u8; 32],
    }

    #[repr(C)]
    pub struct RectWin {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }

    #[repr(C)]
    pub struct TrackMouseEvent {
        pub cb_size: u32,
        pub dw_flags: u32,
        pub hwnd_track: Hwnd,
        pub dw_hover_time: u32,
    }

    #[repr(C)]
    pub struct NotifyIconDataW {
        pub cb_size: u32,
        pub hwnd: Hwnd,
        pub u_id: u32,
        pub u_flags: u32,
        pub u_callback_message: u32,
        pub h_icon: Hicon,
        pub sz_tip: [u16; 128],
        pub dw_state: u32,
        pub dw_state_mask: u32,
        pub sz_info: [u16; 256],
        pub u_timeout_or_version: u32,
        pub sz_info_title: [u16; 64],
        pub dw_info_flags: u32,
        pub guid_item: [u8; 16],
        pub h_balloon_icon: Hicon,
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetModuleHandleW(lp_module_name: *const u16) -> Hinstance;
    }

    #[link(name = "user32")]
    extern "system" {
        pub fn RegisterClassExW(lpwcx: *const WndClassExW) -> u16;
        pub fn CreateWindowExW(
            dw_ex_style: u32,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: u32,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            hwnd_parent: Hwnd,
            h_menu: Hmenu,
            h_instance: Hinstance,
            lp_param: *mut c_void,
        ) -> Hwnd;
        pub fn DestroyWindow(hwnd: Hwnd) -> i32;
        pub fn DefWindowProcW(hwnd: Hwnd, msg: u32, w_param: usize, l_param: isize) -> isize;
        pub fn PostQuitMessage(n_exit_code: i32);
        pub fn PostMessageW(hwnd: Hwnd, msg: u32, w_param: usize, l_param: isize) -> i32;
        pub fn SendMessageW(hwnd: Hwnd, msg: u32, w_param: usize, l_param: isize) -> isize;
        pub fn GetMessageW(lp_msg: *mut Msg, hwnd: Hwnd, w_msg_filter_min: u32, w_msg_filter_max: u32) -> i32;
        pub fn TranslateMessage(lp_msg: *const Msg) -> i32;
        pub fn DispatchMessageW(lp_msg: *const Msg) -> isize;
        pub fn SetWindowLongPtrW(hwnd: Hwnd, n_index: i32, dw_new_long: isize) -> isize;
        pub fn GetWindowLongPtrW(hwnd: Hwnd, n_index: i32) -> isize;
        pub fn ShowWindow(hwnd: Hwnd, n_cmd_show: i32) -> i32;
        pub fn SetForegroundWindow(hwnd: Hwnd) -> i32;
        pub fn IsWindowVisible(hwnd: Hwnd) -> i32;
        pub fn InvalidateRect(hwnd: Hwnd, lp_rect: *const RectWin, b_erase: i32) -> i32;
        pub fn BeginPaint(hwnd: Hwnd, lp_paint: *mut PaintStruct) -> Hdc;
        pub fn EndPaint(hwnd: Hwnd, lp_paint: *const PaintStruct) -> i32;
        pub fn GetSystemMetrics(n_index: i32) -> i32;
        pub fn GetCursorPos(lp_point: *mut Point) -> i32;
        pub fn CreatePopupMenu() -> Hmenu;
        pub fn DestroyMenu(h_menu: Hmenu) -> i32;
        pub fn AppendMenuW(h_menu: Hmenu, u_flags: u32, u_id_new_item: usize, lp_new_item: *const u16) -> i32;
        pub fn SetMenuDefaultItem(h_menu: Hmenu, u_item: u32, f_by_pos: u32) -> i32;
        pub fn TrackPopupMenuEx(
            h_menu: Hmenu,
            u_flags: u32,
            x: i32,
            y: i32,
            hwnd: Hwnd,
            lptpm: *const c_void,
        ) -> i32;
        pub fn SetCursor(h_cursor: *mut c_void) -> *mut c_void;
        pub fn ReleaseCapture() -> i32;
        pub fn TrackMouseEvent(lp_event_track: *mut TrackMouseEvent) -> i32;
        pub fn DestroyIcon(h_icon: Hicon) -> i32;
        pub fn GetKeyState(n_virt_key: i32) -> i16;
        pub fn OpenClipboard(h_wnd_new_owner: Hwnd) -> i32;
        pub fn CloseClipboard() -> i32;
        pub fn GetClipboardData(u_format: u32) -> *mut c_void;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GlobalLock(h_mem: *mut c_void) -> *const u16;
        pub fn GlobalUnlock(h_mem: *mut c_void) -> i32;
    }

    #[link(name = "shell32")]
    extern "system" {
        pub fn Shell_NotifyIconW(dw_message: u32, lp_data: *const NotifyIconDataW) -> i32;
    }
}

struct SettingsWinData {
    state: Arc<AppState>,
    canvas: Canvas32,
    renderer: UiRenderer,
    hits: Vec<HitRegion>,
    hover_id: Option<usize>,
    tracking_leave: bool,
    editor: Option<FolderEditorState>,
    server_name_draft: Option<String>,
}

struct TrayWinData {
    state: Arc<AppState>,
    icon: win::Hicon,
    wm_taskbar_created: u32,
}

pub fn run_tray_loop(state: Arc<AppState>, start_minimized: bool) {
    unsafe {
        let h_inst = win::GetModuleHandleW(null());
        let arrow = load_arrow_cursor();

        // Register Settings window class
        let settings_cls = to_wide(SETTINGS_WINDOW_CLASS);
        let swc = win::WndClassExW {
            cb_size: std::mem::size_of::<win::WndClassExW>() as u32,
            style: 0x0002 | 0x0001, // CS_HREDRAW | CS_VREDRAW
            lpfn_wnd_proc: Some(settings_wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: h_inst,
            h_icon: null_mut(),
            h_cursor: arrow,
            hbr_background: null_mut(),
            lpsz_menu_name: null(),
            lpsz_class_name: settings_cls.as_ptr(),
            h_icon_sm: null_mut(),
        };
        win::RegisterClassExW(&swc);

        // Register Tray hidden helper class
        let tray_cls = to_wide(TRAY_WINDOW_CLASS);
        let twc = win::WndClassExW {
            cb_size: std::mem::size_of::<win::WndClassExW>() as u32,
            style: 0,
            lpfn_wnd_proc: Some(tray_wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: h_inst,
            h_icon: null_mut(),
            h_cursor: arrow,
            hbr_background: null_mut(),
            lpsz_menu_name: null(),
            lpsz_class_name: tray_cls.as_ptr(),
            h_icon_sm: null_mut(),
        };
        win::RegisterClassExW(&twc);

        // Create hidden tray window
        let tray_icon = create_tray_icon();
        let tray_data = Box::new(TrayWinData {
            state: Arc::clone(&state),
            icon: tray_icon,
            wm_taskbar_created: register_taskbar_created_msg(),
        });
        let tray_data_ptr = Box::into_raw(tray_data);
        let tray_title = to_wide("DLNA+ mini-server Tray");
        let tray_hwnd = win::CreateWindowExW(
            win::WS_EX_TOOLWINDOW,
            tray_cls.as_ptr(),
            tray_title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            h_inst,
            tray_data_ptr as *mut c_void,
        );
        state.tray_hwnd.store(tray_hwnd as isize, Ordering::Relaxed);
        win::SetWindowLongPtrW(tray_hwnd, win::GWLP_USERDATA, tray_data_ptr as isize);
        add_or_update_tray_icon(tray_hwnd, tray_icon, &state, false);

        // Create Settings Frosted Glass window centered on primary screen
        let scr_w = win::GetSystemMetrics(win::SM_CXSCREEN);
        let scr_h = win::GetSystemMetrics(win::SM_CYSCREEN);
        let wx = ((scr_w - WIN_W) / 2).max(20);
        let wy = ((scr_h - WIN_H) / 2).max(20);

        let canvas = Canvas32::new(WIN_W, WIN_H).expect("Canvas32 alloc failed");
        let settings_data = Box::new(SettingsWinData {
            state: Arc::clone(&state),
            canvas,
            renderer: UiRenderer::new(),
            hits: Vec::new(),
            hover_id: None,
            tracking_leave: false,
            editor: None,
            server_name_draft: None,
        });
        let settings_ptr = Box::into_raw(settings_data);
        let settings_title = to_wide("DLNA+ mini-server");
        let settings_hwnd = win::CreateWindowExW(
            win::WS_EX_APPWINDOW,
            settings_cls.as_ptr(),
            settings_title.as_ptr(),
            win::WS_POPUP | win::WS_CLIPCHILDREN | win::WS_CLIPSIBLINGS,
            wx,
            wy,
            WIN_W,
            WIN_H,
            null_mut(),
            null_mut(),
            h_inst,
            null_mut(),
        );
        state.settings_hwnd.store(settings_hwnd as isize, Ordering::Relaxed);
        win::SetWindowLongPtrW(settings_hwnd, win::GWLP_USERDATA, settings_ptr as isize);
        apply_frosted_backdrop(settings_hwnd);

        // Hook WebContext refresh callback into GUI repaint
        {
            let st_weak = Arc::downgrade(&state);
            *state.web.ui_refresh_cb.lock().unwrap() = Some(Box::new(move || {
                if let Some(st) = st_weak.upgrade() {
                    st.post_tray(WM_APP_UI_REFRESH);
                }
            }));
        }

        if !start_minimized {
            win::ShowWindow(settings_hwnd, win::SW_SHOW);
            win::SetForegroundWindow(settings_hwnd);
            win::InvalidateRect(settings_hwnd, null(), 0);
        }

        // Weekly automatic GitHub Releases check (wired Ethernet only)
        let bg_st = Arc::clone(&state);
        thread::spawn(move || {
            thread::sleep(std::time::Duration::from_secs(20));
            while !bg_st.shutdown.load(Ordering::Relaxed) {
                let last_ts = bg_st.dlna.cfg.read().unwrap().last_update_check_ts;
                let now = unix_now_secs();
                if should_run_weekly_check(last_ts, now) && has_wired_ethernet() {
                    let cur = bg_st.update_state.lock().unwrap().clone();
                    if !matches!(cur, UpdateState::Checking) {
                        let res = check_latest_release();
                        if !matches!(res, UpdateState::Error) {
                            let mut cfg = bg_st.dlna.cfg.write().unwrap();
                            cfg.last_update_check_ts = now;
                            let _ = save_config(&bg_st.config_path, &cfg);
                        }
                        if let UpdateState::Available { ref version, .. } = res {
                            let lang = bg_st.lang();
                            let title = if matches!(lang, Lang::Ru) {
                                format!("DLNA+ mini-server: доступна v{version}")
                            } else {
                                format!("DLNA+ mini-server v{version} available")
                            };
                            let body = if matches!(lang, Lang::Ru) {
                                "Откройте Настройки → Обновления для установки."
                            } else {
                                "Open Settings → Updates to install."
                            };
                            let th = bg_st.tray_hwnd.load(Ordering::Relaxed) as win::Hwnd;
                            if !th.is_null() {
                                show_tray_balloon(th, &title, body);
                            }
                        }
                        *bg_st.update_state.lock().unwrap() = res;
                        bg_st.post_tray(WM_APP_UPDATE_DONE);
                    }
                }
                thread::sleep(std::time::Duration::from_secs(6 * 3600));
            }
        });

        let mut msg: win::Msg = std::mem::zeroed();
        while win::GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            win::TranslateMessage(&msg);
            win::DispatchMessageW(&msg);
        }
    }
}

unsafe fn add_or_update_tray_icon(
    hwnd: win::Hwnd,
    hicon: win::Hicon,
    state: &AppState,
    modify: bool,
) {
    let dlna_on = state.dlna.dlna_running.load(Ordering::Relaxed);
    let ip = state.dlna.lan_ip.read().unwrap().clone();
    let port = state.dlna.cfg.read().unwrap().server.port;
    let tip = if dlna_on {
        format!("DLNA+ mini-server — http://{ip}:{port}")
    } else {
        "DLNA+ mini-server (Paused)".to_string()
    };
    let mut nid: win::NotifyIconDataW = std::mem::zeroed();
    nid.cb_size = std::mem::size_of::<win::NotifyIconDataW>() as u32;
    nid.hwnd = hwnd;
    nid.u_id = 1;
    nid.u_flags = win::NIF_MESSAGE | win::NIF_ICON | win::NIF_TIP;
    nid.u_callback_message = WM_APP_TRAY;
    nid.h_icon = hicon;
    let wide = to_wide(&tip);
    let copy_len = wide.len().min(nid.sz_tip.len() - 1);
    nid.sz_tip[..copy_len].copy_from_slice(&wide[..copy_len]);
    win::Shell_NotifyIconW(if modify { win::NIM_MODIFY } else { win::NIM_ADD }, &nid);
}

unsafe fn remove_tray_icon(hwnd: win::Hwnd) {
    let mut nid: win::NotifyIconDataW = std::mem::zeroed();
    nid.cb_size = std::mem::size_of::<win::NotifyIconDataW>() as u32;
    nid.hwnd = hwnd;
    nid.u_id = 1;
    win::Shell_NotifyIconW(win::NIM_DELETE, &nid);
}

unsafe fn show_tray_balloon(hwnd: win::Hwnd, title: &str, body: &str) {
    const NIF_INFO: u32 = 0x10;
    let mut nid: win::NotifyIconDataW = std::mem::zeroed();
    nid.cb_size = std::mem::size_of::<win::NotifyIconDataW>() as u32;
    nid.hwnd = hwnd;
    nid.u_id = 1;
    nid.u_flags = NIF_INFO;
    nid.dw_info_flags = 1; // NIIF_INFO
    let title_w = to_wide(title);
    let tn = title_w.len().min(nid.sz_info_title.len() - 1);
    nid.sz_info_title[..tn].copy_from_slice(&title_w[..tn]);
    let body_w = to_wide(body);
    let bn = body_w.len().min(nid.sz_info.len() - 1);
    nid.sz_info[..bn].copy_from_slice(&body_w[..bn]);
    win::Shell_NotifyIconW(win::NIM_MODIFY, &nid);
}

unsafe fn show_settings_window(state: &AppState, tab: Option<UiTab>) {
    if let Some(t) = tab {
        state.active_tab.store(t as usize, Ordering::Relaxed);
    }
    let sh = state.settings_hwnd.load(Ordering::Relaxed) as win::Hwnd;
    if !sh.is_null() {
        win::ShowWindow(sh, win::SW_RESTORE);
        win::ShowWindow(sh, win::SW_SHOW);
        win::SetForegroundWindow(sh);
        win::InvalidateRect(sh, null(), 0);
    }
}

unsafe fn open_tray_context_menu(hwnd: win::Hwnd, state: &AppState) {
    let s = strings(state.lang());
    let dlna_on = state.dlna.dlna_running.load(Ordering::Relaxed);

    let hmenu = win::CreatePopupMenu();
    if hmenu.is_null() {
        return;
    }

    let append = |flags: u32, id: usize, text: &str| {
        let w = to_wide(text);
        win::AppendMenuW(hmenu, flags, id, w.as_ptr());
    };

    append(win::MF_STRING, CMD_OPEN, s.menu_open);
    append(win::MF_STRING, CMD_WEB, s.menu_web);
    append(win::MF_STRING, CMD_RESCAN, s.menu_rescan);
    win::AppendMenuW(hmenu, win::MF_SEPARATOR, 0, null());
    append(
        win::MF_STRING,
        CMD_TOGGLE_DLNA,
        if dlna_on { s.menu_pause } else { s.menu_resume },
    );
    win::AppendMenuW(hmenu, win::MF_SEPARATOR, 0, null());
    append(win::MF_STRING, CMD_ABOUT, s.menu_about);
    append(win::MF_STRING, CMD_EXIT, s.menu_exit);
    win::SetMenuDefaultItem(hmenu, CMD_OPEN as u32, 0);

    let mut pt = win::Point { x: 0, y: 0 };
    win::GetCursorPos(&mut pt);
    win::SetForegroundWindow(hwnd);
    let cmd = win::TrackPopupMenuEx(
        hmenu,
        win::TPM_RIGHTALIGN | win::TPM_BOTTOMALIGN | win::TPM_NONOTIFY | win::TPM_RETURNCMD,
        pt.x,
        pt.y,
        hwnd,
        null(),
    ) as usize;
    win::DestroyMenu(hmenu);

    match cmd {
        CMD_OPEN => show_settings_window(state, None),
        CMD_WEB => {
            let port = state.dlna.cfg.read().unwrap().server.web_ui_port;
            open_shell_target(&format!("http://127.0.0.1:{port}"));
        }
        CMD_RESCAN => {
            let dlna = Arc::clone(&state.dlna);
            let tray_h = state.tray_hwnd.load(Ordering::Relaxed);
            thread::spawn(move || {
                let cfg = dlna.cfg.read().unwrap().clone();
                dlna.library.scan(&cfg);
                win::PostMessageW(tray_h as win::Hwnd, WM_APP_UI_REFRESH, 0, 0);
            });
        }
        CMD_TOGGLE_DLNA => {
            let cur = state.dlna.dlna_running.load(Ordering::Relaxed);
            state.dlna.dlna_running.store(!cur, Ordering::Relaxed);
            let td = win::GetWindowLongPtrW(hwnd, win::GWLP_USERDATA) as *const TrayWinData;
            if !td.is_null() {
                add_or_update_tray_icon(hwnd, (*td).icon, state, true);
            }
            win::PostMessageW(hwnd, WM_APP_UI_REFRESH, 0, 0);
        }
        CMD_ABOUT => show_settings_window(state, Some(UiTab::About)),
        CMD_EXIT => {
            state.shutdown.store(true, Ordering::Relaxed);
            remove_tray_icon(hwnd);
            let sh = state.settings_hwnd.load(Ordering::Relaxed) as win::Hwnd;
            if !sh.is_null() {
                win::DestroyWindow(sh);
            }
            win::DestroyWindow(hwnd);
            win::PostQuitMessage(0);
        }
        _ => {}
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: win::Hwnd,
    msg: u32,
    w_param: usize,
    l_param: isize,
) -> isize {
    let ptr = win::GetWindowLongPtrW(hwnd, win::GWLP_USERDATA) as *mut TrayWinData;
    if !ptr.is_null() {
        let data = &mut *ptr;
        if data.wm_taskbar_created != 0 && msg == data.wm_taskbar_created {
            add_or_update_tray_icon(hwnd, data.icon, &data.state, false);
            return 0;
        }
        match msg {
            WM_APP_TRAY => {
                let ev = (l_param & 0xFFFF) as u32;
                if ev == win::WM_LBUTTONUP || ev == win::WM_LBUTTONDBLCLK {
                    show_settings_window(&data.state, None);
                } else if ev == win::WM_RBUTTONUP {
                    open_tray_context_menu(hwnd, &data.state);
                }
                return 0;
            }
            WM_APP_WAKEUP => {
                add_or_update_tray_icon(hwnd, data.icon, &data.state, false);
                show_settings_window(&data.state, None);
                return crate::win32::WAKE_ACK_MAGIC as isize;
            }
            WM_APP_SHOW_ABOUT => {
                show_settings_window(&data.state, Some(UiTab::About));
                return 0;
            }
            WM_APP_UI_REFRESH | WM_APP_UPDATE_DONE => {
                add_or_update_tray_icon(hwnd, data.icon, &data.state, true);
                let sh = data.state.settings_hwnd.load(Ordering::Relaxed) as win::Hwnd;
                if !sh.is_null() && win::IsWindowVisible(sh) != 0 {
                    win::InvalidateRect(sh, null(), 0);
                }
                return 0;
            }
            win::WM_DESTROY => {
                remove_tray_icon(hwnd);
                if !data.icon.is_null() {
                    win::DestroyIcon(data.icon);
                }
                win::SetWindowLongPtrW(hwnd, win::GWLP_USERDATA, 0);
                drop(Box::from_raw(ptr));
                return 0;
            }
            _ => {}
        }
    }
    win::DefWindowProcW(hwnd, msg, w_param, l_param)
}

unsafe fn handle_click_action(hwnd: win::Hwnd, data: &mut SettingsWinData, action: HitAction) {
    match action {
        HitAction::Close => {
            win::ShowWindow(hwnd, win::SW_HIDE);
        }
        HitAction::SelectTab(tab) => {
            if data.server_name_draft.is_some() {
                commit_server_name_draft(data);
            }
            data.state.set_tab(tab);
            win::InvalidateRect(hwnd, null(), 0);
        }
        HitAction::ToggleDlna => {
            let cur = data.state.dlna.dlna_running.load(Ordering::Relaxed);
            data.state.dlna.dlna_running.store(!cur, Ordering::Relaxed);
            data.state.post_tray(WM_APP_UI_REFRESH);
            win::InvalidateRect(hwnd, null(), 0);
        }
        HitAction::SetLang(lang) => {
            {
                let mut cfg = data.state.dlna.cfg.write().unwrap();
                cfg.lang = Some(lang.as_str().to_string());
                let _ = save_config(&data.state.config_path, &cfg);
            }
            data.state.post_tray(WM_APP_UI_REFRESH);
            win::InvalidateRect(hwnd, null(), 0);
        }
        HitAction::ToggleAutostart => {
            let next = !is_autostart_enabled();
            let _ = set_autostart_enabled(next);
            win::InvalidateRect(hwnd, null(), 0);
        }
        HitAction::RescanLibrary => {
            let dlna = Arc::clone(&data.state.dlna);
            let st = Arc::clone(&data.state);
            thread::spawn(move || {
                let cfg = dlna.cfg.read().unwrap().clone();
                dlna.library.scan(&cfg);
                st.post_tray(WM_APP_UI_REFRESH);
            });
        }
        HitAction::OpenWebUi => {
            let port = data.state.dlna.cfg.read().unwrap().server.web_ui_port;
            open_shell_target(&format!("http://127.0.0.1:{port}"));
        }
        HitAction::AddFolder => {
            let s = strings(data.state.lang());
            if let Some(picked) = pick_folder_dialog(hwnd, s.folder_dialog_title) {
                let name = picked
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|n| !n.is_empty())
                    .unwrap_or("Media")
                    .to_string();
                let path_str = picked.to_string_lossy().to_string();
                data.editor = Some(FolderEditorState {
                    folder_id: None,
                    name,
                    path: path_str,
                    pin: String::new(),
                    pin_mode: "hidden".to_string(),
                    enabled: true,
                    active_field: EditField::Name,
                });
                win::InvalidateRect(hwnd, null(), 0);
            }
        }
        HitAction::EditFolder(id) => {
            let found = {
                let cfg = data.state.dlna.cfg.read().unwrap();
                cfg.folders.iter().find(|f| f.id == id).cloned()
            };
            if let Some(f) = found {
                data.editor = Some(FolderEditorState {
                    folder_id: Some(f.id),
                    name: f.name,
                    path: f.path,
                    pin: f.pin.unwrap_or_default(),
                    pin_mode: if f.pin_mode == "prompt" {
                        "prompt".to_string()
                    } else {
                        "hidden".to_string()
                    },
                    enabled: f.enabled,
                    active_field: EditField::Name,
                });
                win::InvalidateRect(hwnd, null(), 0);
            }
        }
        HitAction::ModalFocus(field) => {
            if let Some(ref mut ed) = data.editor {
                ed.active_field = field;
                win::InvalidateRect(hwnd, null(), 0);
            }
        }
        HitAction::ModalBrowsePath => {
            let s = strings(data.state.lang());
            if let Some(picked) = pick_folder_dialog(hwnd, s.folder_dialog_title) {
                let p_str = picked.to_string_lossy().to_string();
                if let Some(ref mut ed) = data.editor {
                    ed.path = p_str;
                    if ed.name.trim().is_empty() {
                        if let Some(bn) = picked.file_name().and_then(|n| n.to_str()) {
                            ed.name = bn.to_string();
                        }
                    }
                }
                win::InvalidateRect(hwnd, null(), 0);
            }
        }
        HitAction::ModalSetPinMode(mode) => {
            if let Some(ref mut ed) = data.editor {
                ed.pin_mode = mode;
                win::InvalidateRect(hwnd, null(), 0);
            }
        }
        HitAction::ModalToggleEnabled => {
            if let Some(ref mut ed) = data.editor {
                ed.enabled = !ed.enabled;
                win::InvalidateRect(hwnd, null(), 0);
            }
        }
        HitAction::ModalCancel => {
            data.editor = None;
            win::InvalidateRect(hwnd, null(), 0);
        }
        HitAction::ModalSave => {
            save_folder_editor(hwnd, data);
        }
        HitAction::RemoveFolder(id) => {
            {
                let mut cfg = data.state.dlna.cfg.write().unwrap();
                cfg.folders.retain(|f| f.id != id);
                let _ = save_config(&data.state.config_path, &cfg);
            }
            let dlna = Arc::clone(&data.state.dlna);
            let st = Arc::clone(&data.state);
            thread::spawn(move || {
                let cfg = dlna.cfg.read().unwrap().clone();
                dlna.library.scan(&cfg);
                st.post_tray(WM_APP_UI_REFRESH);
            });
            win::InvalidateRect(hwnd, null(), 0);
        }
        HitAction::ToggleTranscode => {
            let mut cfg = data.state.dlna.cfg.write().unwrap();
            cfg.transcoding.enabled = !cfg.transcoding.enabled;
            let _ = save_config(&data.state.config_path, &cfg);
            win::InvalidateRect(hwnd, null(), 0);
        }
        HitAction::ToggleCopyHevc => {
            let mut cfg = data.state.dlna.cfg.write().unwrap();
            cfg.transcoding.copy_hevc = !cfg.transcoding.copy_hevc;
            let _ = save_config(&data.state.config_path, &cfg);
            win::InvalidateRect(hwnd, null(), 0);
        }
        HitAction::FocusServerName => {
            if data.server_name_draft.is_none() {
                let cur = data.state.dlna.cfg.read().unwrap().server.name.clone();
                data.server_name_draft = Some(cur);
            }
            win::InvalidateRect(hwnd, null(), 0);
        }
        HitAction::SaveServerName => {
            commit_server_name_draft(data);
            win::InvalidateRect(hwnd, null(), 0);
        }
        HitAction::ClearLogs => {
            data.state.dlna.logs.lock().unwrap().clear();
            win::InvalidateRect(hwnd, null(), 0);
        }
        HitAction::CheckOrInstallUpdate => {
            let cur = data.state.update_state.lock().unwrap().clone();
            match cur {
                UpdateState::Checking => {}
                UpdateState::Available { download_url, .. } => {
                    *data.state.update_state.lock().unwrap() = UpdateState::Checking;
                    win::InvalidateRect(hwnd, null(), 0);
                    let st = Arc::clone(&data.state);
                    thread::spawn(move || {
                        if download_and_spawn_replace(&download_url).is_ok() {
                            std::process::exit(0);
                        } else {
                            *st.update_state.lock().unwrap() = UpdateState::Error;
                            st.post_tray(WM_APP_UPDATE_DONE);
                        }
                    });
                }
                _ => {
                    *data.state.update_state.lock().unwrap() = UpdateState::Checking;
                    win::InvalidateRect(hwnd, null(), 0);
                    let st = Arc::clone(&data.state);
                    thread::spawn(move || {
                        let res = check_latest_release();
                        if !matches!(res, UpdateState::Error) {
                            let mut cfg = st.dlna.cfg.write().unwrap();
                            cfg.last_update_check_ts = unix_now_secs();
                            let _ = save_config(&st.config_path, &cfg);
                        }
                        *st.update_state.lock().unwrap() = res;
                        st.post_tray(WM_APP_UPDATE_DONE);
                    });
                }
            }
        }
        HitAction::OpenGitHub => {
            open_shell_target(GITHUB_REPO_URL);
        }
    }
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: win::Hwnd,
    msg: u32,
    w_param: usize,
    l_param: isize,
) -> isize {
    let ptr = win::GetWindowLongPtrW(hwnd, win::GWLP_USERDATA) as *mut SettingsWinData;
    if !ptr.is_null() {
        let data = &mut *ptr;
        match msg {
            win::WM_ERASEBKGND => return 1,
            win::WM_PAINT => {
                let mut ps: win::PaintStruct = std::mem::zeroed();
                let hdc = win::BeginPaint(hwnd, &mut ps);
                let lang = data.state.lang();
                let active_tab = data.state.current_tab();
                let upd = data.state.update_state.lock().unwrap().clone();
                let snap = UiSnapshot {
                    dlna: &data.state.dlna,
                    lang,
                    active_tab,
                    hover_id: data.hover_id,
                    update_state: &upd,
                    folder_editor: data.editor.as_ref(),
                    server_name_draft: data.server_name_draft.as_deref(),
                };
                data.hits = data.renderer.render(&mut data.canvas, &snap, &data.state.update_state);
                data.canvas.present(hdc);
                win::EndPaint(hwnd, &ps);
                return 0;
            }
            win::WM_SETCURSOR => {
                if (l_param & 0xFFFF) as i32 == 1 {
                    let cur = if data.hover_id.is_some() {
                        load_hand_cursor()
                    } else {
                        load_arrow_cursor()
                    };
                    win::SetCursor(cur);
                    return 1;
                }
            }
            win::WM_MOUSEMOVE => {
                if !data.tracking_leave {
                    let mut tme = win::TrackMouseEvent {
                        cb_size: std::mem::size_of::<win::TrackMouseEvent>() as u32,
                        dw_flags: win::TME_LEAVE,
                        hwnd_track: hwnd,
                        dw_hover_time: 0,
                    };
                    win::TrackMouseEvent(&mut tme);
                    data.tracking_leave = true;
                }
                let x = (l_param & 0xFFFF) as i16 as i32;
                let y = ((l_param >> 16) & 0xFFFF) as i16 as i32;
                let next_hover = hit_test(&data.hits, x, y).map(|h| h.id);
                if next_hover != data.hover_id {
                    data.hover_id = next_hover;
                    win::InvalidateRect(hwnd, null(), 0);
                }
                return 0;
            }
            win::WM_MOUSELEAVE => {
                data.tracking_leave = false;
                if data.hover_id.is_some() {
                    data.hover_id = None;
                    win::InvalidateRect(hwnd, null(), 0);
                }
                return 0;
            }
            win::WM_LBUTTONDOWN => {
                let x = (l_param & 0xFFFF) as i16 as i32;
                let y = ((l_param >> 16) & 0xFFFF) as i16 as i32;
                if let Some(hit) = hit_test(&data.hits, x, y).cloned() {
                    handle_click_action(hwnd, data, hit.action);
                    return 0;
                }
                // Drag titlebar area when clicking outside interactive controls
                if Rect::xywh(0, 0, WIN_W, TITLE_H).contains(x, y) {
                    win::ReleaseCapture();
                    win::SendMessageW(hwnd, win::WM_NCLBUTTONDOWN, win::HTCAPTION, 0);
                    return 0;
                }
            }
            win::WM_CHAR => {
                if let Some(ref mut ed) = data.editor {
                    let code = w_param as u32;
                    if code >= 0x20 {
                        if let Some(ch) = char::from_u32(code) {
                            match ed.active_field {
                                EditField::Name => {
                                    if ed.name.chars().count() < 64 {
                                        ed.name.push(ch);
                                    }
                                }
                                EditField::Pin => {
                                    if ch.is_ascii_digit() && ed.pin.len() < 8 {
                                        ed.pin.push(ch);
                                    }
                                }
                            }
                            win::InvalidateRect(hwnd, null(), 0);
                        }
                    }
                    return 0;
                } else if let Some(ref mut draft) = data.server_name_draft {
                    let code = w_param as u32;
                    if code >= 0x20 {
                        if let Some(ch) = char::from_u32(code) {
                            if draft.chars().count() < 48 {
                                draft.push(ch);
                                win::InvalidateRect(hwnd, null(), 0);
                            }
                        }
                    }
                    return 0;
                }
            }
            win::WM_KEYDOWN => {
                if data.editor.is_some() {
                    let ctrl_down = (win::GetKeyState(win::VK_CONTROL) as u16 & 0x8000) != 0;
                    if w_param == win::VK_ESCAPE {
                        data.editor = None;
                        win::InvalidateRect(hwnd, null(), 0);
                        return 0;
                    } else if w_param == win::VK_RETURN {
                        save_folder_editor(hwnd, data);
                        return 0;
                    } else if w_param == win::VK_TAB {
                        if let Some(ref mut ed) = data.editor {
                            ed.active_field = match ed.active_field {
                                EditField::Name => EditField::Pin,
                                EditField::Pin => EditField::Name,
                            };
                        }
                        win::InvalidateRect(hwnd, null(), 0);
                        return 0;
                    } else if w_param == win::VK_BACK {
                        if let Some(ref mut ed) = data.editor {
                            if ctrl_down {
                                match ed.active_field {
                                    EditField::Name => ed.name.clear(),
                                    EditField::Pin => ed.pin.clear(),
                                }
                            } else {
                                match ed.active_field {
                                    EditField::Name => {
                                        ed.name.pop();
                                    }
                                    EditField::Pin => {
                                        ed.pin.pop();
                                    }
                                }
                            }
                        }
                        win::InvalidateRect(hwnd, null(), 0);
                        return 0;
                    } else if ctrl_down && (w_param == b'V' as usize || w_param == b'v' as usize) {
                        if let Some(txt) = read_clipboard_unicode(hwnd) {
                            if let Some(ref mut ed) = data.editor {
                                match ed.active_field {
                                    EditField::Name => {
                                        for c in txt.chars().filter(|c| !c.is_control()) {
                                            if ed.name.chars().count() >= 64 {
                                                break;
                                            }
                                            ed.name.push(c);
                                        }
                                    }
                                    EditField::Pin => {
                                        for c in txt.chars().filter(|c| c.is_ascii_digit()) {
                                            if ed.pin.len() >= 8 {
                                                break;
                                            }
                                            ed.pin.push(c);
                                        }
                                    }
                                }
                            }
                            win::InvalidateRect(hwnd, null(), 0);
                        }
                        return 0;
                    }
                } else if data.server_name_draft.is_some() {
                    let ctrl_down = (win::GetKeyState(win::VK_CONTROL) as u16 & 0x8000) != 0;
                    if w_param == win::VK_ESCAPE {
                        data.server_name_draft = None;
                        win::InvalidateRect(hwnd, null(), 0);
                        return 0;
                    } else if w_param == win::VK_RETURN {
                        commit_server_name_draft(data);
                        win::InvalidateRect(hwnd, null(), 0);
                        return 0;
                    } else if w_param == win::VK_BACK {
                        if let Some(ref mut draft) = data.server_name_draft {
                            if ctrl_down {
                                draft.clear();
                            } else {
                                draft.pop();
                            }
                        }
                        win::InvalidateRect(hwnd, null(), 0);
                        return 0;
                    } else if ctrl_down && (w_param == b'V' as usize || w_param == b'v' as usize) {
                        if let Some(txt) = read_clipboard_unicode(hwnd) {
                            if let Some(ref mut draft) = data.server_name_draft {
                                for c in txt.chars().filter(|c| !c.is_control()) {
                                    if draft.chars().count() >= 48 {
                                        break;
                                    }
                                    draft.push(c);
                                }
                            }
                            win::InvalidateRect(hwnd, null(), 0);
                        }
                        return 0;
                    }
                } else if w_param == win::VK_ESCAPE {
                    win::ShowWindow(hwnd, win::SW_HIDE);
                    return 0;
                }
            }
            win::WM_CLOSE => {
                win::ShowWindow(hwnd, win::SW_HIDE);
                return 0;
            }
            win::WM_DESTROY => {
                win::SetWindowLongPtrW(hwnd, win::GWLP_USERDATA, 0);
                drop(Box::from_raw(ptr));
                return 0;
            }
            _ => {}
        }
    }
    win::DefWindowProcW(hwnd, msg, w_param, l_param)
}

unsafe fn save_folder_editor(hwnd: win::Hwnd, data: &mut SettingsWinData) {
    let Some(ed) = data.editor.take() else {
        return;
    };
    let clean_name = if ed.name.trim().is_empty() {
        PathBuf::from(&ed.path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Media")
            .to_string()
    } else {
        ed.name.trim().to_string()
    };
    let clean_pin = {
        let p: String = ed.pin.chars().filter(|c| c.is_ascii_digit()).collect();
        if p.is_empty() {
            None
        } else {
            Some(p)
        }
    };
    let clean_mode = if ed.pin_mode == "prompt" {
        "prompt".to_string()
    } else {
        "hidden".to_string()
    };

    {
        let mut cfg = data.state.dlna.cfg.write().unwrap();
        if let Some(ref fid) = ed.folder_id {
            if let Some(existing) = cfg.folders.iter_mut().find(|f| &f.id == fid) {
                existing.name = clean_name;
                existing.path = ed.path;
                existing.pin = clean_pin;
                existing.pin_mode = clean_mode;
                existing.enabled = ed.enabled;
            }
        } else {
            let seen: HashSet<String> = cfg.folders.iter().map(|f| f.path.to_lowercase()).collect();
            if !seen.contains(&ed.path.to_lowercase()) {
                cfg.folders.push(FolderEntry {
                    id: Uuid::new_v4().to_string()[..8].to_string(),
                    name: clean_name,
                    path: ed.path,
                    pin: clean_pin,
                    pin_mode: clean_mode,
                    enabled: ed.enabled,
                });
            }
        }
        let _ = save_config(&data.state.config_path, &cfg);
    }

    let dlna = Arc::clone(&data.state.dlna);
    let st = Arc::clone(&data.state);
    thread::spawn(move || {
        let cfg = dlna.cfg.read().unwrap().clone();
        dlna.library.scan(&cfg);
        st.post_tray(WM_APP_UI_REFRESH);
    });
    win::InvalidateRect(hwnd, null(), 0);
}

unsafe fn read_clipboard_unicode(hwnd: win::Hwnd) -> Option<String> {
    if win::OpenClipboard(hwnd) == 0 {
        return None;
    }
    let h = win::GetClipboardData(win::CF_UNICODETEXT);
    let out = if !h.is_null() {
        let ptr = win::GlobalLock(h);
        let text = if !ptr.is_null() {
            let mut len = 0usize;
            while *ptr.add(len) != 0 && len < 256 {
                len += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
            win::GlobalUnlock(h);
            Some(s)
        } else {
            None
        };
        text
    } else {
        None
    };
    win::CloseClipboard();
    out
}

unsafe fn commit_server_name_draft(data: &mut SettingsWinData) {
    let Some(raw) = data.server_name_draft.take() else {
        return;
    };
    let clean = raw.trim().to_string();
    if clean.is_empty() {
        return;
    }
    {
        let mut cfg = data.state.dlna.cfg.write().unwrap();
        if cfg.server.name != clean {
            cfg.server.name = clean;
            let _ = save_config(&data.state.config_path, &cfg);
            data.state.dlna.library.bump_update_id();
        }
    }
    data.state.post_tray(WM_APP_UI_REFRESH);
}
