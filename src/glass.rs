//! Frosted Translucent Acrylic Glass 2D renderer + gamma-corrected GDI typography
//! matching the unified PinShot UI aesthetic (`13px` uniform text, matte smoked glass).

use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::{null, null_mut};

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RgbaCol {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl RgbaCol {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
    #[allow(dead_code)]
    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    #[allow(dead_code)]
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }
    pub const fn xywh(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        }
    }
    pub const fn width(&self) -> i32 {
        let d = self.right - self.left;
        if d > 0 { d } else { 0 }
    }
    pub const fn height(&self) -> i32 {
        let d = self.bottom - self.top;
        if d > 0 { d } else { 0 }
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
    pub fn inset(&self, dx: i32, dy: i32) -> Self {
        Self {
            left: self.left + dx,
            top: self.top + dy,
            right: (self.right - dx).max(self.left + dx),
            bottom: (self.bottom - dy).max(self.top + dy),
        }
    }
}

// Unified Smoked Frosted Glass palette
pub const GLASS_BASE: RgbaCol = RgbaCol::rgba(12, 16, 24, 18);
pub const SIDEBAR_TINT: RgbaCol = RgbaCol::rgba(8, 12, 19, 64);
pub const TITLEBAR_TINT: RgbaCol = RgbaCol::rgba(10, 14, 22, 34);
pub const GLASS_RIM: RgbaCol = RgbaCol::rgba(255, 255, 255, 30);
pub const GLASS_HAIRLINE: RgbaCol = RgbaCol::rgba(255, 255, 255, 22);
pub const PILL_ACTIVE_BG: RgbaCol = RgbaCol::rgba(255, 255, 255, 28);
pub const PILL_HOVER_BG: RgbaCol = RgbaCol::rgba(255, 255, 255, 16);
pub const CARD_BG: RgbaCol = RgbaCol::rgba(255, 255, 255, 14);
pub const CARD_HOVER_BG: RgbaCol = RgbaCol::rgba(255, 255, 255, 22);

pub const ACCENT_CYAN: RgbaCol = RgbaCol::rgb(56, 189, 248);
pub const ACCENT_EMERALD: RgbaCol = RgbaCol::rgb(52, 211, 153);
pub const ACCENT_AMBER: RgbaCol = RgbaCol::rgb(245, 158, 11);
pub const ACCENT_RED: RgbaCol = RgbaCol::rgb(248, 113, 113);

pub const TEXT_TITLE: RgbaCol = RgbaCol::rgb(246, 249, 253);
pub const TEXT_PRIMARY: RgbaCol = RgbaCol::rgb(232, 237, 245);
pub const TEXT_SECONDARY: RgbaCol = RgbaCol::rgba(218, 226, 238, 190);
pub const TEXT_MUTED: RgbaCol = RgbaCol::rgba(196, 208, 226, 132);
pub const TEXT_DARK: RgbaCol = RgbaCol::rgb(12, 16, 24);

pub const BTN_PRIMARY_BG: RgbaCol = RgbaCol::rgb(244, 247, 251);
pub const BTN_PRIMARY_HOVER: RgbaCol = RgbaCol::rgb(255, 255, 255);
pub const BTN_SECONDARY_BG: RgbaCol = RgbaCol::rgba(255, 255, 255, 20);
pub const BTN_SECONDARY_HOVER: RgbaCol = RgbaCol::rgba(255, 255, 255, 34);
pub const BTN_DANGER_BG: RgbaCol = RgbaCol::rgba(248, 113, 113, 30);
pub const BTN_DANGER_HOVER: RgbaCol = RgbaCol::rgba(248, 113, 113, 48);

pub const SWITCH_ON: RgbaCol = RgbaCol::rgb(56, 189, 248);
pub const SWITCH_ON_HOVER: RgbaCol = RgbaCol::rgb(96, 205, 252);
pub const SWITCH_OFF: RgbaCol = RgbaCol::rgba(255, 255, 255, 28);
pub const SWITCH_OFF_HOVER: RgbaCol = RgbaCol::rgba(255, 255, 255, 42);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiIcon {
    Broadcast,
    Folder,
    Server,
    List,
    Refresh,
    Info,
    Close,
    ExternalLink,
    Plus,
    Trash,
    Lock,
    #[allow(dead_code)]
    Sliders,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    pub type Hwnd = *mut c_void;
    pub type Hdc = *mut c_void;
    pub type Hbitmap = *mut c_void;
    pub type Hfont = *mut c_void;
    pub type Hgdiobj = *mut c_void;

    #[repr(C)]
    pub struct Margins {
        pub cx_left_width: i32,
        pub cx_right_width: i32,
        pub cy_top_height: i32,
        pub cy_bottom_height: i32,
    }

    #[repr(C)]
    pub struct AccentPolicy {
        pub accent_state: u32,
        pub accent_flags: u32,
        pub gradient_color: u32,
        pub animation_id: u32,
    }

    #[repr(C)]
    pub struct WindowCompositionAttribData {
        pub attrib: u32,
        pub pv_data: *mut c_void,
        pub cb_data: usize,
    }

    #[repr(C)]
    pub struct BitmapInfoHeader {
        pub bi_size: u32,
        pub bi_width: i32,
        pub bi_height: i32,
        pub bi_planes: u16,
        pub bi_bit_count: u16,
        pub bi_compression: u32,
        pub bi_size_image: u32,
        pub bi_x_pels_per_meter: i32,
        pub bi_y_pels_per_meter: i32,
        pub bi_clr_used: u32,
        pub bi_clr_important: u32,
    }

    #[repr(C)]
    pub struct BitmapInfo {
        pub bmi_header: BitmapInfoHeader,
        pub bmi_colors: [u32; 1],
    }

    #[repr(C)]
    pub struct WinRect {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }

    #[repr(C)]
    pub struct Size {
        pub cx: i32,
        pub cy: i32,
    }

    #[link(name = "dwmapi")]
    extern "system" {
        pub fn DwmSetWindowAttribute(
            hwnd: Hwnd,
            dw_attribute: u32,
            pv_attribute: *const c_void,
            cb_attribute: u32,
        ) -> i32;
        pub fn DwmExtendFrameIntoClientArea(hwnd: Hwnd, p_mar_inset: *const Margins) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        pub fn DrawTextW(hdc: Hdc, lpch_text: *const u16, cch_text: i32, lprc: *mut WinRect, format: u32) -> i32;
        pub fn LoadLibraryW(lp_lib_file_name: *const u16) -> *mut c_void;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetModuleHandleW(lp_module_name: *const u16) -> *mut c_void;
        pub fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *const c_void;
    }

    #[link(name = "gdi32")]
    extern "system" {
        pub fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
        pub fn DeleteDC(hdc: Hdc) -> i32;
        pub fn CreateDIBSection(
            hdc: Hdc,
            pbmi: *const BitmapInfo,
            usage: u32,
            ppv_bits: *mut *mut u8,
            h_section: *mut c_void,
            offset: u32,
        ) -> Hbitmap;
        pub fn SelectObject(hdc: Hdc, h: Hgdiobj) -> Hgdiobj;
        pub fn DeleteObject(ho: Hgdiobj) -> i32;
        pub fn CreateFontW(
            c_height: i32,
            c_width: i32,
            c_escapement: i32,
            c_orientation: i32,
            c_weight: i32,
            b_italic: u32,
            b_underline: u32,
            b_strike_out: u32,
            i_char_set: u32,
            i_out_precision: u32,
            i_clip_precision: u32,
            i_quality: u32,
            i_pitch_and_family: u32,
            psz_face_name: *const u16,
        ) -> Hfont;
        pub fn SetTextColor(hdc: Hdc, color: u32) -> u32;
        pub fn SetBkMode(hdc: Hdc, mode: i32) -> i32;
        pub fn GetTextExtentPoint32W(hdc: Hdc, lp_string: *const u16, c: i32, psizl: *mut Size) -> i32;
        pub fn BitBlt(
            hdc: Hdc,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            hdc_src: Hdc,
            x1: i32,
            y1: i32,
            rop: u32,
        ) -> i32;
    }

    pub const SRCCOPY: u32 = 0x00CC_0020;
}

/// Applies genuine always-on Frosted Acrylic backdrop to a popup window.
#[cfg(windows)]
pub fn apply_frosted_backdrop(hwnd: *mut c_void) {
    unsafe {
        let dark: i32 = 1;
        let _ = win::DwmSetWindowAttribute(hwnd, 20, &dark as *const i32 as *const c_void, 4);

        let corner: i32 = 2; // DWMWCP_ROUND
        let _ = win::DwmSetWindowAttribute(hwnd, 33, &corner as *const i32 as *const c_void, 4);

        let margins = win::Margins {
            cx_left_width: -1,
            cx_right_width: -1,
            cy_top_height: -1,
            cy_bottom_height: -1,
        };
        let _ = win::DwmExtendFrameIntoClientArea(hwnd, &margins);

        let user32_name = to_wide("user32.dll");
        let h_mod = win::GetModuleHandleW(user32_name.as_ptr());
        let proc_name = b"SetWindowCompositionAttribute\0";
        let fn_ptr = if !h_mod.is_null() {
            win::GetProcAddress(h_mod, proc_name.as_ptr())
        } else {
            let loaded = win::LoadLibraryW(user32_name.as_ptr());
            if loaded.is_null() {
                null()
            } else {
                win::GetProcAddress(loaded, proc_name.as_ptr())
            }
        };

        if !fn_ptr.is_null() {
            type SetWcaFn = unsafe extern "system" fn(
                hwnd: win::Hwnd,
                data: *mut win::WindowCompositionAttribData,
            ) -> i32;
            let set_wca: SetWcaFn = std::mem::transmute(fn_ptr);
            let mut policy = win::AccentPolicy {
                accent_state: 4, // ACCENT_ENABLE_ACRYLICBLURBEHIND (stays translucent even unfocused)
                accent_flags: 2,
                gradient_color: 0x7A18_100B, // ABGR dark smoked tint
                animation_id: 0,
            };
            let mut data = win::WindowCompositionAttribData {
                attrib: 19, // WCA_ACCENT_POLICY
                pv_data: &mut policy as *mut win::AccentPolicy as *mut c_void,
                cb_data: std::mem::size_of::<win::AccentPolicy>(),
            };
            let _ = set_wca(hwnd, &mut data);
        }
    }
}

#[cfg(not(windows))]
pub fn apply_frosted_backdrop(_hwnd: *mut c_void) {}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn sd_rbox(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hx - r);
    let qy = (py - cy).abs() - (hy - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

#[inline]
fn dist_point_to_seg(px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let vx = x2 - x1;
    let vy = y2 - y1;
    let len2 = vx * vx + vy * vy;
    if len2 < 1e-6 {
        return (px - x1).hypot(py - y1);
    }
    let t = (((px - x1) * vx + (py - y1) * vy) / len2).clamp(0.0, 1.0);
    let proj_x = x1 + t * vx;
    let proj_y = y1 + t * vy;
    (px - proj_x).hypot(py - proj_y)
}

/// Premultiplied 32-bit BGRA canvas backed by a Win32 DIBSection + scratch GDI text DIB.
pub struct Canvas32 {
    pub width: i32,
    pub height: i32,
    #[cfg(windows)]
    mem_dc: win::Hdc,
    #[cfg(windows)]
    hbmp: win::Hbitmap,
    #[cfg(windows)]
    old_bmp: win::Hgdiobj,
    #[cfg(windows)]
    bits: *mut u8,
    #[cfg(windows)]
    text_dc: win::Hdc,
    #[cfg(windows)]
    text_bmp: win::Hbitmap,
    #[cfg(windows)]
    old_text_bmp: win::Hgdiobj,
    #[cfg(windows)]
    text_bits: *mut u8,
    #[cfg(windows)]
    text_w: i32,
    #[cfg(windows)]
    text_h: i32,
    #[cfg(windows)]
    fonts: HashMap<(i32, i32, bool), win::Hfont>,
    #[cfg(not(windows))]
    pixels: Vec<u8>,
}

impl Canvas32 {
    #[cfg(windows)]
    pub fn new(width: i32, height: i32) -> Option<Self> {
        let w = width.max(1);
        let h = height.max(1);
        unsafe {
            let mem_dc = win::CreateCompatibleDC(null_mut());
            if mem_dc.is_null() {
                return None;
            }
            let mut bits: *mut u8 = null_mut();
            let bmi = win::BitmapInfo {
                bmi_header: win::BitmapInfoHeader {
                    bi_size: std::mem::size_of::<win::BitmapInfoHeader>() as u32,
                    bi_width: w,
                    bi_height: -h, // top-down
                    bi_planes: 1,
                    bi_bit_count: 32,
                    bi_compression: 0,
                    bi_size_image: 0,
                    bi_x_pels_per_meter: 0,
                    bi_y_pels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                },
                bmi_colors: [0],
            };
            let hbmp = win::CreateDIBSection(mem_dc, &bmi, 0, &mut bits, null_mut(), 0);
            if hbmp.is_null() || bits.is_null() {
                win::DeleteDC(mem_dc);
                return None;
            }
            let old_bmp = win::SelectObject(mem_dc, hbmp);

            let tw = w;
            let th = 120;
            let text_dc = win::CreateCompatibleDC(null_mut());
            let mut text_bits: *mut u8 = null_mut();
            let tbmi = win::BitmapInfo {
                bmi_header: win::BitmapInfoHeader {
                    bi_size: std::mem::size_of::<win::BitmapInfoHeader>() as u32,
                    bi_width: tw,
                    bi_height: -th,
                    bi_planes: 1,
                    bi_bit_count: 32,
                    bi_compression: 0,
                    bi_size_image: 0,
                    bi_x_pels_per_meter: 0,
                    bi_y_pels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                },
                bmi_colors: [0],
            };
            let text_bmp = win::CreateDIBSection(text_dc, &tbmi, 0, &mut text_bits, null_mut(), 0);
            if text_bmp.is_null() || text_bits.is_null() {
                win::DeleteDC(text_dc);
                win::SelectObject(mem_dc, old_bmp);
                win::DeleteObject(hbmp);
                win::DeleteDC(mem_dc);
                return None;
            }
            let old_text_bmp = win::SelectObject(text_dc, text_bmp);
            win::SetBkMode(text_dc, 1); // TRANSPARENT
            win::SetTextColor(text_dc, 0x00FF_FFFF);

            Some(Self {
                width: w,
                height: h,
                mem_dc,
                hbmp,
                old_bmp,
                bits,
                text_dc,
                text_bmp,
                old_text_bmp,
                text_bits,
                text_w: tw,
                text_h: th,
                fonts: HashMap::new(),
            })
        }
    }

    #[cfg(not(windows))]
    pub fn new(width: i32, height: i32) -> Option<Self> {
        let w = width.max(1);
        let h = height.max(1);
        Some(Self {
            width: w,
            height: h,
            pixels: vec![0; (w * h * 4) as usize],
        })
    }

    #[cfg(windows)]
    fn buf_mut(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.width * self.height * 4) as usize) }
    }

    #[cfg(not(windows))]
    fn buf_mut(&mut self) -> &mut [u8] {
        &mut self.pixels
    }

    pub fn clear(&mut self, base: RgbaCol) {
        let a = base.a as f32 / 255.0;
        let b = (base.b as f32 * a).round() as u8;
        let g = (base.g as f32 * a).round() as u8;
        let r = (base.r as f32 * a).round() as u8;
        let al = base.a;
        let buf = self.buf_mut();
        for px in buf.chunks_exact_mut(4) {
            px[0] = b;
            px[1] = g;
            px[2] = r;
            px[3] = al;
        }
    }

    #[inline]
    pub fn blend_px(&mut self, x: i32, y: i32, col: RgbaCol, cov: f32) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return;
        }
        let eff_a = (col.a as f32 / 255.0) * cov.clamp(0.0, 1.0);
        if eff_a <= 0.002 {
            return;
        }
        let inv = 1.0 - eff_a;
        let idx = ((y * self.width + x) * 4) as usize;
        let buf = self.buf_mut();
        let db = buf[idx] as f32;
        let dg = buf[idx + 1] as f32;
        let dr = buf[idx + 2] as f32;
        let da = buf[idx + 3] as f32;

        buf[idx] = (col.b as f32 * eff_a + db * inv).round().clamp(0.0, 255.0) as u8;
        buf[idx + 1] = (col.g as f32 * eff_a + dg * inv).round().clamp(0.0, 255.0) as u8;
        buf[idx + 2] = (col.r as f32 * eff_a + dr * inv).round().clamp(0.0, 255.0) as u8;
        buf[idx + 3] = (255.0 * eff_a + da * inv).round().clamp(0.0, 255.0) as u8;
    }

    pub fn fill_rect(&mut self, rc: Rect, col: RgbaCol) {
        let x0 = rc.left.max(0);
        let y0 = rc.top.max(0);
        let x1 = rc.right.min(self.width);
        let y1 = rc.bottom.min(self.height);
        for y in y0..y1 {
            for x in x0..x1 {
                self.blend_px(x, y, col, 1.0);
            }
        }
    }

    pub fn fill_round_rect(
        &mut self,
        rc: Rect,
        radius: f32,
        fill: Option<RgbaCol>,
        border: Option<RgbaCol>,
    ) {
        let rw = rc.width() as f32;
        let rh = rc.height() as f32;
        if rw <= 0.5 || rh <= 0.5 {
            return;
        }
        let rad = radius.min(rw * 0.5).min(rh * 0.5).max(0.0);
        let cx = rc.left as f32 + rw * 0.5;
        let cy = rc.top as f32 + rh * 0.5;
        let hx = rw * 0.5;
        let hy = rh * 0.5;

        let x0 = (rc.left - 1).max(0);
        let y0 = (rc.top - 1).max(0);
        let x1 = (rc.right + 1).min(self.width);
        let y1 = (rc.bottom + 1).min(self.height);

        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let d = sd_rbox(px, py, cx, cy, hx, hy, rad);
                if let Some(fcol) = fill {
                    let cov = smoothstep(0.65, -0.65, d);
                    if cov > 0.002 {
                        self.blend_px(x, y, fcol, cov);
                    }
                }
                if let Some(bcol) = border {
                    let ring_cov = smoothstep(0.65, -0.35, (d + 0.5).abs() - 0.55);
                    if ring_cov > 0.002 {
                        self.blend_px(x, y, bcol, ring_cov);
                    }
                }
            }
        }
    }

    pub fn fill_circle(
        &mut self,
        cx: f32,
        cy: f32,
        r: f32,
        fill: Option<RgbaCol>,
        border: Option<RgbaCol>,
    ) {
        let x0 = ((cx - r - 2.0).floor() as i32).max(0);
        let y0 = ((cy - r - 2.0).floor() as i32).max(0);
        let x1 = ((cx + r + 2.0).ceil() as i32).min(self.width);
        let y1 = ((cy + r + 2.0).ceil() as i32).min(self.height);
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let d = (px - cx).hypot(py - cy) - r;
                if let Some(fcol) = fill {
                    let cov = smoothstep(0.65, -0.65, d);
                    if cov > 0.002 {
                        self.blend_px(x, y, fcol, cov);
                    }
                }
                if let Some(bcol) = border {
                    let ring_cov = smoothstep(0.65, -0.35, (d + 0.45).abs() - 0.55);
                    if ring_cov > 0.002 {
                        self.blend_px(x, y, bcol, ring_cov);
                    }
                }
            }
        }
    }

    pub fn draw_line_aa(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, thickness: f32, col: RgbaCol) {
        let half = (thickness * 0.5).max(0.45);
        let pad = (half + 2.0).ceil() as i32;
        let min_x = (x1.min(x2).floor() as i32 - pad).max(0);
        let max_x = (x1.max(x2).ceil() as i32 + pad).min(self.width - 1);
        let min_y = (y1.min(y2).floor() as i32 - pad).max(0);
        let max_y = (y1.max(y2).ceil() as i32 + pad).min(self.height - 1);

        for y in min_y..=max_y {
            let py = y as f32 + 0.5;
            for x in min_x..=max_x {
                let px = x as f32 + 0.5;
                let d = dist_point_to_seg(px, py, x1, y1, x2, y2);
                let cov = smoothstep(half + 0.65, half - 0.55, d);
                if cov > 0.002 {
                    self.blend_px(x, y, col, cov);
                }
            }
        }
    }

    pub fn draw_toggle_switch(&mut self, rc: Rect, on: bool, hover: bool) {
        let h = rc.height() as f32;
        let r = h * 0.5;
        let track_col = match (on, hover) {
            (true, true) => SWITCH_ON_HOVER,
            (true, false) => SWITCH_ON,
            (false, true) => SWITCH_OFF_HOVER,
            (false, false) => SWITCH_OFF,
        };
        let border = if on { None } else { Some(GLASS_RIM) };
        self.fill_round_rect(rc, r, Some(track_col), border);

        let knob_r = (h - 6.0) * 0.5;
        let knob_cx = if on {
            rc.right as f32 - r
        } else {
            rc.left as f32 + r
        };
        let knob_cy = rc.top as f32 + r;
        self.fill_circle(knob_cx, knob_cy, knob_r, Some(TEXT_TITLE), None);
    }

    pub fn draw_segmented_control(
        &mut self,
        rc: Rect,
        labels: &[&str],
        active_idx: usize,
        hover_idx: Option<usize>,
        font_px: i32,
    ) {
        self.fill_round_rect(rc, 9.0, Some(CARD_BG), Some(GLASS_HAIRLINE));
        if labels.is_empty() {
            return;
        }
        let n = labels.len() as i32;
        let inner = rc.inset(3, 3);
        let seg_w = inner.width() / n;
        for (i, label) in labels.iter().enumerate() {
            let sx = inner.left + seg_w * i as i32;
            let sw = if i + 1 == labels.len() {
                inner.right - sx
            } else {
                seg_w
            };
            let srect = Rect::xywh(sx, inner.top, sw, inner.height());
            let is_act = i == active_idx;
            let is_hov = hover_idx == Some(i);
            if is_act {
                self.fill_round_rect(srect, 7.0, Some(BTN_PRIMARY_BG), None);
            } else if is_hov {
                self.fill_round_rect(srect, 7.0, Some(PILL_HOVER_BG), None);
            }
            let tcol = if is_act { TEXT_DARK } else { TEXT_SECONDARY };
            let weight = if is_act { 600 } else { 400 };
            self.draw_text(srect, label, font_px, weight, false, tcol, TextAlign::Center, false);
        }
    }

    pub fn blit_rgba_rounded(
        &mut self,
        dst: Rect,
        src_rgba: &[u8],
        sw: i32,
        sh: i32,
        radius: f32,
        force_opaque: bool,
    ) {
        let dw = dst.width();
        let dh = dst.height();
        if dw <= 0 || dh <= 0 || sw <= 0 || sh <= 0 {
            return;
        }
        if src_rgba.len() < (sw * sh * 4) as usize {
            return;
        }
        let cx = dst.left as f32 + dw as f32 * 0.5;
        let cy = dst.top as f32 + dh as f32 * 0.5;
        let hx = dw as f32 * 0.5;
        let hy = dh as f32 * 0.5;
        let rad = radius.min(hx).min(hy).max(0.0);

        let x0 = dst.left.max(0);
        let y0 = dst.top.max(0);
        let x1 = dst.right.min(self.width);
        let y1 = dst.bottom.min(self.height);

        for y in y0..y1 {
            let sy_f = ((y - dst.top) as f32 + 0.5) * sh as f32 / dh as f32 - 0.5;
            let sy0 = (sy_f.floor() as i32).clamp(0, sh - 1);
            let sy1 = (sy0 + 1).clamp(0, sh - 1);
            let fy = (sy_f - sy0 as f32).clamp(0.0, 1.0);

            for x in x0..x1 {
                let cov = if rad > 0.1 {
                    let d = sd_rbox(x as f32 + 0.5, y as f32 + 0.5, cx, cy, hx, hy, rad);
                    smoothstep(0.65, -0.65, d)
                } else {
                    1.0
                };
                if cov <= 0.002 {
                    continue;
                }
                let sx_f = ((x - dst.left) as f32 + 0.5) * sw as f32 / dw as f32 - 0.5;
                let sx0 = (sx_f.floor() as i32).clamp(0, sw - 1);
                let sx1 = (sx0 + 1).clamp(0, sw - 1);
                let fx = (sx_f - sx0 as f32).clamp(0.0, 1.0);

                let i00 = ((sy0 * sw + sx0) * 4) as usize;
                let i10 = ((sy0 * sw + sx1) * 4) as usize;
                let i01 = ((sy1 * sw + sx0) * 4) as usize;
                let i11 = ((sy1 * sw + sx1) * 4) as usize;

                let bilerp = |ch: usize| -> f32 {
                    let top = src_rgba[i00 + ch] as f32 * (1.0 - fx) + src_rgba[i10 + ch] as f32 * fx;
                    let bot = src_rgba[i01 + ch] as f32 * (1.0 - fx) + src_rgba[i11 + ch] as f32 * fx;
                    top * (1.0 - fy) + bot * fy
                };

                let r = bilerp(0).round().clamp(0.0, 255.0) as u8;
                let g = bilerp(1).round().clamp(0.0, 255.0) as u8;
                let b = bilerp(2).round().clamp(0.0, 255.0) as u8;
                let a = if force_opaque {
                    255
                } else {
                    bilerp(3).round().clamp(0.0, 255.0) as u8
                };
                self.blend_px(x, y, RgbaCol::rgba(r, g, b, a), cov);
            }
        }
    }

    pub fn draw_icon(&mut self, kind: UiIcon, cx: f32, cy: f32, size: f32, col: RgbaCol) {
        let r = size * 0.5;
        let t = (size * 0.088).max(1.25);

        match kind {
            UiIcon::Broadcast => {
                // Tower mast + signal waves
                self.fill_circle(cx, cy + r * 0.10, t * 1.15, Some(col), None);
                self.draw_line_aa(cx, cy + r * 0.16, cx, cy + r * 0.72, t, col);
                self.draw_line_aa(cx - r * 0.34, cy + r * 0.72, cx + r * 0.34, cy + r * 0.72, t, col);
                self.draw_arc_aa(cx, cy + r * 0.08, r * 0.44, std::f32::consts::PI * 1.22, std::f32::consts::PI * 1.78, t, col);
                self.draw_arc_aa(cx, cy + r * 0.08, r * 0.76, std::f32::consts::PI * 1.22, std::f32::consts::PI * 1.78, t, col);
            }
            UiIcon::Folder => {
                let l = cx - r * 0.72;
                let rt = cx + r * 0.72;
                let top = cy - r * 0.54;
                let bot = cy + r * 0.58;
                self.draw_line_aa(l, top, l + r * 0.55, top, t, col);
                self.draw_line_aa(l + r * 0.55, top, l + r * 0.75, top + r * 0.24, t, col);
                self.draw_line_aa(l + r * 0.75, top + r * 0.24, rt, top + r * 0.24, t, col);
                self.draw_line_aa(rt, top + r * 0.24, rt, bot, t, col);
                self.draw_line_aa(rt, bot, l, bot, t, col);
                self.draw_line_aa(l, bot, l, top, t, col);
            }
            UiIcon::Server => {
                let l = cx - r * 0.70;
                let rt = cx + r * 0.70;
                self.draw_rect_outline(l, cy - r * 0.62, rt, cy - r * 0.10, t, col);
                self.draw_rect_outline(l, cy + r * 0.12, rt, cy + r * 0.64, t, col);
                self.fill_circle(l + r * 0.26, cy - r * 0.36, t * 0.7, Some(col), None);
                self.fill_circle(l + r * 0.26, cy + r * 0.38, t * 0.7, Some(col), None);
            }
            UiIcon::Sliders => {
                for &(y_off, knob_x) in &[(-0.42, -0.25), (0.0, 0.30), (0.42, -0.10)] {
                    let y = cy + r * y_off;
                    let kx = cx + r * knob_x;
                    self.draw_line_aa(cx - r * 0.78, y, kx - r * 0.24, y, t, col);
                    self.draw_line_aa(kx + r * 0.24, y, cx + r * 0.78, y, t, col);
                    self.draw_circle_outline(kx, y, r * 0.22, t, col);
                }
            }
            UiIcon::List => {
                for &y_off in &[-0.44, 0.0, 0.44] {
                    let y = cy + r * y_off;
                    self.fill_circle(cx - r * 0.62, y, t * 0.75, Some(col), None);
                    self.draw_line_aa(cx - r * 0.28, y, cx + r * 0.68, y, t, col);
                }
            }
            UiIcon::Refresh => {
                self.draw_arc_aa(cx, cy, r * 0.64, 0.4, std::f32::consts::PI * 1.78, t, col);
                let ax = cx + r * 0.64 * 0.4f32.cos();
                let ay = cy + r * 0.64 * 0.4f32.sin();
                self.draw_line_aa(ax, ay, ax - r * 0.30, ay + r * 0.04, t, col);
                self.draw_line_aa(ax, ay, ax + r * 0.02, ay + r * 0.32, t, col);
            }
            UiIcon::Info => {
                self.draw_circle_outline(cx, cy, r * 0.76, t, col);
                self.fill_circle(cx, cy - r * 0.34, t * 0.62, Some(col), None);
                self.draw_line_aa(cx, cy - r * 0.06, cx, cy + r * 0.40, t, col);
            }
            UiIcon::Close => {
                let e = r * 0.50;
                self.draw_line_aa(cx - e, cy - e, cx + e, cy + e, t, col);
                self.draw_line_aa(cx + e, cy - e, cx - e, cy + e, t, col);
            }
            UiIcon::ExternalLink => {
                self.draw_line_aa(cx + r * 0.55, cy, cx + r * 0.55, cy + r * 0.58, t, col);
                self.draw_line_aa(cx + r * 0.55, cy + r * 0.58, cx - r * 0.58, cy + r * 0.58, t, col);
                self.draw_line_aa(cx - r * 0.58, cy + r * 0.58, cx - r * 0.58, cy - r * 0.55, t, col);
                self.draw_line_aa(cx - r * 0.58, cy - r * 0.55, cx, cy - r * 0.55, t, col);
                self.draw_line_aa(cx - r * 0.08, cy + r * 0.08, cx + r * 0.62, cy - r * 0.62, t, col);
                self.draw_line_aa(cx + r * 0.18, cy - r * 0.62, cx + r * 0.62, cy - r * 0.62, t, col);
                self.draw_line_aa(cx + r * 0.62, cy - r * 0.62, cx + r * 0.62, cy - r * 0.18, t, col);
            }
            UiIcon::Plus => {
                let e = r * 0.56;
                self.draw_line_aa(cx - e, cy, cx + e, cy, t, col);
                self.draw_line_aa(cx, cy - e, cx, cy + e, t, col);
            }
            UiIcon::Trash => {
                let e = r * 0.52;
                self.draw_line_aa(cx - e * 1.15, cy - r * 0.42, cx + e * 1.15, cy - r * 0.42, t, col);
                self.draw_line_aa(cx - e * 0.45, cy - r * 0.64, cx + e * 0.45, cy - r * 0.64, t, col);
                self.draw_rect_outline(cx - e * 0.85, cy - r * 0.42, cx + e * 0.85, cy + r * 0.68, t, col);
            }
            UiIcon::Lock => {
                let e = r * 0.52;
                self.draw_rect_outline(cx - e, cy - r * 0.08, cx + e, cy + r * 0.64, t, col);
                self.draw_arc_aa(cx, cy - r * 0.10, e * 0.64, std::f32::consts::PI, std::f32::consts::PI * 2.0, t, col);
            }
        }
    }

    fn draw_circle_outline(&mut self, cx: f32, cy: f32, radius: f32, thickness: f32, col: RgbaCol) {
        let half = (thickness * 0.5).max(0.45);
        let pad = (radius + half + 2.0).ceil() as i32;
        let x0 = (cx.floor() as i32 - pad).max(0);
        let x1 = (cx.ceil() as i32 + pad).min(self.width - 1);
        let y0 = (cy.floor() as i32 - pad).max(0);
        let y1 = (cy.ceil() as i32 + pad).min(self.height - 1);
        for y in y0..=y1 {
            let py = y as f32 + 0.5;
            for x in x0..=x1 {
                let px = x as f32 + 0.5;
                let d = ((px - cx).hypot(py - cy) - radius).abs();
                let cov = smoothstep(half + 0.65, half - 0.55, d);
                if cov > 0.002 {
                    self.blend_px(x, y, col, cov);
                }
            }
        }
    }

    fn draw_rect_outline(&mut self, l: f32, t: f32, r: f32, b: f32, thickness: f32, col: RgbaCol) {
        self.draw_line_aa(l, t, r, t, thickness, col);
        self.draw_line_aa(r, t, r, b, thickness, col);
        self.draw_line_aa(r, b, l, b, thickness, col);
        self.draw_line_aa(l, b, l, t, thickness, col);
    }

    fn draw_arc_aa(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        start_ang: f32,
        end_ang: f32,
        thickness: f32,
        col: RgbaCol,
    ) {
        let steps = 20;
        for i in 0..steps {
            let t0 = start_ang + (end_ang - start_ang) * (i as f32 / steps as f32);
            let t1 = start_ang + (end_ang - start_ang) * ((i + 1) as f32 / steps as f32);
            self.draw_line_aa(
                cx + radius * t0.cos(),
                cy + radius * t0.sin(),
                cx + radius * t1.cos(),
                cy + radius * t1.sin(),
                thickness,
                col,
            );
        }
    }

    #[cfg(windows)]
    fn resolve_gdi_font(&mut self, px: i32, weight: i32, mono: bool) -> win::Hfont {
        let key = (px, weight, mono);
        if let Some(&h) = self.fonts.get(&key) {
            return h;
        }
        // Map weight 500..699 to "Segoe UI Semibold" with GDI weight 400 (avoids synthetic 700 bolding).
        let (face_str, gdi_weight) = if mono {
            ("Consolas", weight)
        } else if (500..700).contains(&weight) {
            ("Segoe UI Semibold", 400)
        } else {
            ("Segoe UI", weight)
        };
        let face = to_wide(face_str);
        let h = unsafe {
            win::CreateFontW(
                -px,
                0,
                0,
                0,
                gdi_weight,
                0,
                0,
                0,
                1, // DEFAULT_CHARSET
                0,
                0,
                4, // ANTIALIASED_QUALITY
                0,
                face.as_ptr(),
            )
        };
        self.fonts.insert(key, h);
        h
    }

    #[cfg(windows)]
    pub fn measure_text_width(&mut self, text: &str, px: i32, weight: i32, mono: bool) -> i32 {
        if text.is_empty() {
            return 0;
        }
        let hfont = self.resolve_gdi_font(px, weight, mono);
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let old = win::SelectObject(self.text_dc, hfont);
            let mut sz = win::Size { cx: 0, cy: 0 };
            win::GetTextExtentPoint32W(self.text_dc, wide.as_ptr(), wide.len() as i32, &mut sz);
            win::SelectObject(self.text_dc, old);
            sz.cx
        }
    }

    #[cfg(not(windows))]
    pub fn measure_text_width(&mut self, text: &str, px: i32, _weight: i32, _mono: bool) -> i32 {
        (text.chars().count() as i32) * (px / 2).max(5)
    }

    #[cfg(windows)]
    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &mut self,
        rc: Rect,
        text: &str,
        px: i32,
        weight: i32,
        mono: bool,
        col: RgbaCol,
        align: TextAlign,
        multiline: bool,
    ) {
        if text.is_empty() || rc.width() <= 1 || rc.height() <= 1 {
            return;
        }
        let bw = rc.width().min(self.text_w);
        let bh = rc.height().min(self.text_h);
        if bw <= 0 || bh <= 0 {
            return;
        }

        // Clear only the sub-region we'll rasterize into.
        let tslice = unsafe {
            std::slice::from_raw_parts_mut(self.text_bits, (self.text_w * self.text_h * 4) as usize)
        };
        for ty in 0..bh {
            let row_start = (ty * self.text_w * 4) as usize;
            let row_end = row_start + (bw * 4) as usize;
            tslice[row_start..row_end].fill(0);
        }

        let hfont = self.resolve_gdi_font(px, weight, mono);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let align_flag: u32 = match align {
            TextAlign::Left => 0x0000,   // DT_LEFT
            TextAlign::Center => 0x0001, // DT_CENTER
            TextAlign::Right => 0x0002,  // DT_RIGHT
        };
        let flags = if multiline {
            align_flag | 0x0010 | 0x0800 // DT_WORDBREAK | DT_NOPREFIX
        } else {
            align_flag | 0x0020 | 0x0004 | 0x0800 | 0x0000_8000 // DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS
        };

        let mut draw_rc = win::WinRect {
            left: 0,
            top: 0,
            right: bw,
            bottom: bh,
        };
        unsafe {
            let old = win::SelectObject(self.text_dc, hfont);
            win::SetTextColor(self.text_dc, 0x00FF_FFFF);
            win::DrawTextW(self.text_dc, wide.as_ptr(), wide.len() as i32, &mut draw_rc, flags);
            win::SelectObject(self.text_dc, old);
        }

        for ty in 0..bh {
            let dy = rc.top + ty;
            if dy < 0 || dy >= self.height {
                continue;
            }
            for tx in 0..bw {
                let dx = rc.left + tx;
                if dx < 0 || dx >= self.width {
                    continue;
                }
                let tidx = ((ty * self.text_w + tx) * 4) as usize;
                let tb = unsafe { *self.text_bits.add(tidx) } as f32;
                let tg = unsafe { *self.text_bits.add(tidx + 1) } as f32;
                let tr = unsafe { *self.text_bits.add(tidx + 2) } as f32;
                let lum = (tr * 0.2126 + tg * 0.7152 + tb * 0.0722) / 255.0;
                if lum <= 0.005 {
                    continue;
                }
                let cov = lum.clamp(0.0, 1.0).powf(1.85);
                self.blend_px(dx, dy, col, cov);
            }
        }
    }

    #[cfg(not(windows))]
    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &mut self,
        _rc: Rect,
        _text: &str,
        _px: i32,
        _weight: i32,
        _mono: bool,
        _col: RgbaCol,
        _align: TextAlign,
        _multiline: bool,
    ) {
    }

    #[cfg(windows)]
    pub fn present(&self, target_dc: *mut c_void) {
        unsafe {
            win::BitBlt(
                target_dc,
                0,
                0,
                self.width,
                self.height,
                self.mem_dc,
                0,
                0,
                win::SRCCOPY,
            );
        }
    }

    #[cfg(not(windows))]
    pub fn present(&self, _target_dc: *mut c_void) {}
}

#[cfg(windows)]
impl Drop for Canvas32 {
    fn drop(&mut self) {
        unsafe {
            for (_, hfont) in self.fonts.drain() {
                win::DeleteObject(hfont);
            }
            win::SelectObject(self.text_dc, self.old_text_bmp);
            win::DeleteObject(self.text_bmp);
            win::DeleteDC(self.text_dc);
            win::SelectObject(self.mem_dc, self.old_bmp);
            win::DeleteObject(self.hbmp);
            win::DeleteDC(self.mem_dc);
        }
    }
}
