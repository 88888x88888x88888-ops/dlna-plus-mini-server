//! DLNA+ mini-server Master Icon (squircle for header/About), 48x48 PNG encoder (for /dlna/icon.png),
//! and transparent-background 32x32 Tray HICON.

#[cfg(windows)]
use std::ffi::c_void;

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

#[inline]
fn blend(bg: (f32, f32, f32, f32), fg: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    let a = fg.3 + bg.3 * (1.0 - fg.3);
    if a <= 0.0001 {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let r = (fg.0 * fg.3 + bg.0 * bg.3 * (1.0 - fg.3)) / a;
    let g = (fg.1 * fg.3 + bg.1 * bg.3 * (1.0 - fg.3)) / a;
    let b = (fg.2 * fg.3 + bg.2 * bg.3 * (1.0 - fg.3)) / a;
    (r, g, b, a)
}

#[inline]
fn sd_rbox(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, rad: f32) -> f32 {
    let qx = (px - cx).abs() - (hx - rad);
    let qy = (py - cy).abs() - (hy - rad);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad
}

fn sd_triangle(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32) -> f32 {
    let e0x = bx - ax;
    let e0y = by - ay;
    let e1x = cx - bx;
    let e1y = cy - by;
    let e2x = ax - cx;
    let e2y = ay - cy;

    let v0x = px - ax;
    let v0y = py - ay;
    let v1x = px - bx;
    let v1y = py - by;
    let v2x = px - cx;
    let v2y = py - cy;

    let pq0t = ((v0x * e0x + v0y * e0y) / (e0x * e0x + e0y * e0y).max(1e-6)).clamp(0.0, 1.0);
    let pq1t = ((v1x * e1x + v1y * e1y) / (e1x * e1x + e1y * e1y).max(1e-6)).clamp(0.0, 1.0);
    let pq2t = ((v2x * e2x + v2y * e2y) / (e2x * e2x + e2y * e2y).max(1e-6)).clamp(0.0, 1.0);

    let d0 = (v0x - e0x * pq0t).powi(2) + (v0y - e0y * pq0t).powi(2);
    let d1 = (v1x - e1x * pq1t).powi(2) + (v1y - e1y * pq1t).powi(2);
    let d2 = (v2x - e2x * pq2t).powi(2) + (v2y - e2y * pq2t).powi(2);

    let s = (e0x * e2y - e0y * e2x).signum();
    let s0 = s * (v0x * e0y - v0y * e0x);
    let s1 = s * (v1x * e1y - v1y * e1x);
    let s2 = s * (v2x * e2y - v2y * e2x);

    let min_d = d0.min(d1).min(d2).sqrt();
    if s0.min(s1).min(s2) > 0.0 {
        -min_d
    } else {
        min_d
    }
}

fn sd_broadcast_arc(
    px: f32,
    py: f32,
    cx: f32,
    cy: f32,
    radius: f32,
    half_thick: f32,
    min_ang: f32,
    max_ang: f32,
) -> f32 {
    let dx = px - cx;
    let dy = py - cy;
    let r = dx.hypot(dy);
    let ang = dy.atan2(dx);
    if ang >= min_ang && ang <= max_ang {
        (r - radius).abs() - half_thick
    } else {
        let ax = cx + radius * min_ang.cos();
        let ay = cy + radius * min_ang.sin();
        let bx = cx + radius * max_ang.cos();
        let by = cy + radius * max_ang.sin();
        (px - ax).hypot(py - ay).min((px - bx).hypot(py - by)) - half_thick
    }
}

pub fn render_master_icon_rgba(size: usize) -> Vec<u8> {
    let mut out = vec![0u8; size * size * 4];
    let scale = 32.0 / size as f32;
    let aa = (scale * 0.85).max(0.14);
    let ss = if size <= 48 { 4 } else { 2 };
    let ss_f = ss as f32;

    for y in 0..size {
        for x in 0..size {
            let mut acc = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for sy in 0..ss {
                for sx in 0..ss {
                    let px = (x as f32 + (sx as f32 + 0.5) / ss_f) * scale;
                    let py = (y as f32 + (sy as f32 + 0.5) / ss_f) * scale;
                    let mut col = (0.0f32, 0.0f32, 0.0f32, 0.0f32);

                    let d_sq = sd_rbox(px, py, 16.0, 16.0, 14.6, 14.6, 6.8);
                    let cov_sq = smoothstep(aa, -aa, d_sq);
                    if cov_sq > 0.001 {
                        let ty = ((py - 1.4) / 29.2).clamp(0.0, 1.0);
                        let mut bg_r = lerp(17.0, 7.0, ty);
                        let mut bg_g = lerp(26.0, 11.0, ty);
                        let mut bg_b = lerp(46.0, 20.0, ty);

                        let d_tl = (px - 8.5).hypot(py - 8.0);
                        let glow_tl = (1.0 - (d_tl / 16.5)).clamp(0.0, 1.0).powi(2) * 0.16;
                        bg_r = lerp(bg_r, 56.0, glow_tl);
                        bg_g = lerp(bg_g, 189.0, glow_tl);
                        bg_b = lerp(bg_b, 248.0, glow_tl);

                        let d_br = (px - 23.5).hypot(py - 23.5);
                        let glow_br = (1.0 - (d_br / 15.0)).clamp(0.0, 1.0).powi(2) * 0.12;
                        bg_r = lerp(bg_r, 94.0, glow_br);
                        bg_g = lerp(bg_g, 234.0, glow_br);
                        bg_b = lerp(bg_b, 212.0, glow_br);

                        col = (bg_r, bg_g, bg_b, cov_sq);

                        if d_sq > -1.35 {
                            let rim_cov = smoothstep(-1.15, -0.35, d_sq) * cov_sq;
                            let top_highlight = lerp(0.28, 0.07, ty);
                            col = blend(col, (255.0, 255.0, 255.0, rim_cov * top_highlight));
                        }
                    }

                    let d_play_sh = sd_triangle(px - 0.35, py - 0.75, 7.2, 12.6, 7.2, 23.2, 15.6, 17.9) - 1.3;
                    let cov_sh = smoothstep(aa * 2.2, -aa, d_play_sh);
                    if cov_sh > 0.001 && cov_sq > 0.001 {
                        col = blend(col, (4.0, 7.0, 14.0, cov_sh * 0.55));
                    }

                    let d_play = sd_triangle(px, py, 7.2, 12.6, 7.2, 23.2, 15.6, 17.9) - 1.25;
                    let cov_play = smoothstep(aa, -aa, d_play);
                    if cov_play > 0.001 {
                        let t_p = ((px - 6.0 + (py - 11.5)) / 21.0).clamp(0.0, 1.0);
                        col = blend(
                            col,
                            (
                                lerp(255.0, 203.0, t_p),
                                lerp(255.0, 213.0, t_p),
                                lerp(255.0, 225.0, t_p),
                                cov_play,
                            ),
                        );
                    }

                    let cx = 9.8f32;
                    let cy = 18.2f32;
                    let d_arc1 = sd_broadcast_arc(px, py, cx, cy, 9.4, 1.05, -1.32, -0.06);
                    let d_arc2 = sd_broadcast_arc(px, py, cx, cy, 13.6, 1.05, -1.32, -0.06);
                    let d_sig = d_arc1.min(d_arc2);
                    let cov_sig = smoothstep(aa, -aa, d_sig);
                    if cov_sig > 0.001 {
                        let t_sig = ((px - 10.0 + (py - 6.0)) / 26.0).clamp(0.0, 1.0);
                        col = blend(
                            col,
                            (
                                lerp(94.0, 56.0, t_sig),
                                lerp(234.0, 189.0, t_sig),
                                lerp(212.0, 248.0, t_sig),
                                cov_sig,
                            ),
                        );
                    }

                    let d_dot = (px - 23.0).hypot(py - 9.2) - 1.35;
                    let cov_dot = smoothstep(aa, -aa, d_dot);
                    if cov_dot > 0.001 {
                        col = blend(col, (34.0, 197.0, 94.0, cov_dot));
                    }

                    acc.0 += col.0 * col.3;
                    acc.1 += col.1 * col.3;
                    acc.2 += col.2 * col.3;
                    acc.3 += col.3;
                }
            }
            let samples = (ss * ss) as f32;
            let a = (acc.3 / samples).clamp(0.0, 1.0);
            let idx = (y * size + x) * 4;
            if a > 0.001 {
                out[idx] = (acc.0 / acc.3).round().clamp(0.0, 255.0) as u8;
                out[idx + 1] = (acc.1 / acc.3).round().clamp(0.0, 255.0) as u8;
                out[idx + 2] = (acc.2 / acc.3).round().clamp(0.0, 255.0) as u8;
                out[idx + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320u32 & mask);
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in data {
        s1 = (s1 + b as u32) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    (s2 << 16) | s1
}

fn push_png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    let crc_start = out.len();
    out.extend_from_slice(tag);
    out.extend_from_slice(payload);
    let c = crc32(&out[crc_start..]);
    out.extend_from_slice(&c.to_be_bytes());
}

/// Encodes the 48x48 Master Icon as a standard PNG byte buffer for `/dlna/icon.png`.
pub fn render_dlna_icon_png() -> Vec<u8> {
    let size = 48usize;
    let rgba = render_master_icon_rgba(size);
    let mut raw = Vec::with_capacity((size * 4 + 1) * size);
    for y in 0..size {
        raw.push(0); // filter type 0 (None)
        let row_start = y * size * 4;
        raw.extend_from_slice(&rgba[row_start..row_start + size * 4]);
    }

    // Zlib wrapper with uncompressed DEFLATE stored block (len <= 65535; here 48*193 = 9264 bytes)
    let mut zlib = Vec::with_capacity(raw.len() + 11);
    zlib.push(0x78);
    zlib.push(0x01);
    zlib.push(0x01); // BFINAL=1, BTYPE=00 (stored)
    let len = raw.len() as u16;
    zlib.extend_from_slice(&len.to_le_bytes());
    zlib.extend_from_slice(&(!len).to_le_bytes());
    zlib.extend_from_slice(&raw);
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::with_capacity(zlib.len() + 64);
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(size as u32).to_be_bytes());
    ihdr.extend_from_slice(&(size as u32).to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(6); // RGBA
    ihdr.push(0);
    ihdr.push(0);
    ihdr.push(0);
    push_png_chunk(&mut png, b"IHDR", &ihdr);
    push_png_chunk(&mut png, b"IDAT", &zlib);
    push_png_chunk(&mut png, b"IEND", &[]);
    png
}

/// Transparent-background 32x32 Tray Icon (NO squircle): Rounded Play Prism +
/// luminous Mint-Cyan Cast Wave Arcs + Emerald Broadcast Dot.
#[cfg(windows)]
pub unsafe fn create_tray_icon() -> *mut c_void {
    #[repr(C)]
    struct IconInfo {
        f_icon: i32,
        x_hotspot: u32,
        y_hotspot: u32,
        hbm_mask: *mut c_void,
        hbm_color: *mut c_void,
    }
    #[link(name = "user32")]
    extern "system" {
        fn CreateIconIndirect(piconinfo: *const IconInfo) -> *mut c_void;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateBitmap(w: i32, h: i32, planes: u32, bpp: u32, bits: *const c_void) -> *mut c_void;
        fn DeleteObject(ho: *mut c_void) -> i32;
    }

    let w = 32usize;
    let h = 32usize;
    let mut pixels = vec![0u32; w * h];
    let aa = 0.25f32;

    for y in 0..h {
        for x in 0..w {
            let mut acc = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = x as f32 + (sx as f32 + 0.5) * 0.25;
                    let py = y as f32 + (sy as f32 + 0.5) * 0.25;
                    let mut col = (0.0f32, 0.0f32, 0.0f32, 0.0f32);

                    // 1. Rounded Frosted White Play Prism + dark contrast keyline
                    let d_play = sd_triangle(px, py, 4.2, 11.0, 4.2, 25.8, 15.4, 18.4) - 1.5;
                    let cov_play_key = smoothstep(aa, -aa, d_play - 0.7);
                    if cov_play_key > 0.001 {
                        col = blend(col, (6.0, 10.0, 18.0, cov_play_key * 0.65));
                    }
                    let cov_play = smoothstep(aa, -aa, d_play);
                    if cov_play > 0.001 {
                        let t_p = ((px - 3.0 + (py - 9.5)) / 28.0).clamp(0.0, 1.0);
                        col = blend(
                            col,
                            (
                                lerp(255.0, 226.0, t_p),
                                lerp(255.0, 232.0, t_p),
                                lerp(255.0, 240.0, t_p),
                                cov_play,
                            ),
                        );
                    }

                    // 2. Bold luminous Mint-Cyan Cast Wave Arcs + keyline
                    let cx = 8.2f32;
                    let cy = 18.6f32;
                    let d_arc1 = sd_broadcast_arc(px, py, cx, cy, 11.8, 1.45, -1.32, -0.06);
                    let d_arc2 = sd_broadcast_arc(px, py, cx, cy, 16.5, 1.45, -1.32, -0.06);
                    let d_sig = d_arc1.min(d_arc2);

                    let cov_key = smoothstep(aa, -aa, d_sig - 0.65);
                    if cov_key > 0.001 {
                        col = blend(col, (6.0, 10.0, 18.0, cov_key * 0.65));
                    }
                    let cov_sig = smoothstep(aa, -aa, d_sig);
                    if cov_sig > 0.001 {
                        let t_sig = ((px - 8.0 + (py - 2.0)) / 32.0).clamp(0.0, 1.0);
                        col = blend(
                            col,
                            (
                                lerp(94.0, 56.0, t_sig),
                                lerp(234.0, 189.0, t_sig),
                                lerp(212.0, 248.0, t_sig),
                                cov_sig,
                            ),
                        );
                    }

                    // 3. Signature Emerald Live-Broadcast Dot at (26.2, 7.2)
                    let d_dot = (px - 26.2).hypot(py - 7.2) - 2.0;
                    let cov_pk = smoothstep(aa, -aa, d_dot - 0.6);
                    if cov_pk > 0.001 {
                        col = blend(col, (6.0, 10.0, 18.0, cov_pk * 0.65));
                    }
                    let cov_dot = smoothstep(aa, -aa, d_dot);
                    if cov_dot > 0.001 {
                        col = blend(col, (34.0, 197.0, 94.0, cov_dot));
                    }

                    acc.0 += col.0 * col.3;
                    acc.1 += col.1 * col.3;
                    acc.2 += col.2 * col.3;
                    acc.3 += col.3;
                }
            }
            let a = (acc.3 / 16.0).clamp(0.0, 1.0);
            if a > 0.001 {
                let r = (acc.0 / acc.3).round().clamp(0.0, 255.0) as u32;
                let g = (acc.1 / acc.3).round().clamp(0.0, 255.0) as u32;
                let b = (acc.2 / acc.3).round().clamp(0.0, 255.0) as u32;
                let au = (a * 255.0).round().clamp(0.0, 255.0) as u32;
                let pr = (r * au + 127) / 255;
                let pg = (g * au + 127) / 255;
                let pb = (b * au + 127) / 255;
                pixels[y * w + x] = (au << 24) | (pr << 16) | (pg << 8) | pb;
            }
        }
    }

    let mask = vec![0u8; (w * h) / 8];
    let hbm_color = CreateBitmap(w as i32, h as i32, 1, 32, pixels.as_ptr() as *const c_void);
    let hbm_mask = CreateBitmap(w as i32, h as i32, 1, 1, mask.as_ptr() as *const c_void);
    let info = IconInfo {
        f_icon: 1,
        x_hotspot: 0,
        y_hotspot: 0,
        hbm_mask,
        hbm_color,
    };
    let icon = CreateIconIndirect(&info);
    DeleteObject(hbm_color);
    DeleteObject(hbm_mask);
    icon
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn master_icon_renders_squircle_with_transparent_corners() {
        let rgba = render_master_icon_rgba(32);
        assert_eq!(rgba.len(), 32 * 32 * 4);
        assert_eq!(rgba[3], 0);
        let center_idx = (16 * 32 + 16) * 4;
        assert_eq!(rgba[center_idx + 3], 255);
    }

    #[test]
    fn encodes_valid_dlna_png_icon() {
        let png = render_dlna_icon_png();
        assert!(png.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
        assert!(png.windows(4).any(|w| w == b"IHDR"));
        assert!(png.windows(4).any(|w| w == b"IDAT"));
        assert!(png.windows(4).any(|w| w == b"IEND"));
    }
}
