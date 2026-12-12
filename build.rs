//! Generates the DLNA+ mini-server Master Icon (.ico -> .res) and VS_VERSION_INFO
//! and links them into the Windows .exe without external crates.

use std::env;
use std::fs;
use std::path::PathBuf;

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

/// Signed distance to an arc centered at `(cx, cy)`.
fn sd_broadcast_arc(px: f32, py: f32, cx: f32, cy: f32, radius: f32, half_thick: f32, min_ang: f32, max_ang: f32) -> f32 {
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

/// Renders the Modern Frosted Media Play Prism + Cast Wave Arcs + Emerald Live Dot Master Icon at `size x size`.
fn render_icon_dib(size: usize) -> Vec<u8> {
    let mut bgra = vec![0u8; size * size * 4];
    let scale = 32.0 / size as f32;
    let aa = (scale * 0.85).max(0.14);
    let ss = if size <= 32 { 6 } else if size <= 48 { 4 } else { 2 };
    let ss_f = ss as f32;

    for y in 0..size {
        for x in 0..size {
            let mut acc = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for sy in 0..ss {
                for sx in 0..ss {
                    let px = (x as f32 + (sx as f32 + 0.5) / ss_f) * scale;
                    let py = (y as f32 + (sy as f32 + 0.5) / ss_f) * scale;
                    let mut col = (0.0f32, 0.0f32, 0.0f32, 0.0f32);

                    // 1. Unified smoked obsidian glass squircle (#111A2E -> #070B14)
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

                    // 2. Soft elevation shadow behind play prism
                    let d_play_sh = sd_triangle(px - 0.35, py - 0.75, 7.2, 12.6, 7.2, 23.2, 15.6, 17.9) - 1.3;
                    let cov_sh = smoothstep(aa * 2.2, -aa, d_play_sh);
                    if cov_sh > 0.001 && cov_sq > 0.001 {
                        col = blend(col, (4.0, 7.0, 14.0, cov_sh * 0.55));
                    }

                    // 3. Sleek rounded frosted-white Play Prism (#FFFFFF -> #CBD5E1)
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

                    // 4. Two luminous Mint-Teal -> Sky Cast Wave Arcs (#5EEAD4 -> #38BDF8)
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

                    // 5. Signature Emerald (#22C55E) Live-Broadcast Dot at (23.0, 9.2)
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
            let dst_y = size - 1 - y;
            let idx = (dst_y * size + x) * 4;
            if a > 0.001 {
                bgra[idx] = (acc.2 / acc.3).round().clamp(0.0, 255.0) as u8;
                bgra[idx + 1] = (acc.1 / acc.3).round().clamp(0.0, 255.0) as u8;
                bgra[idx + 2] = (acc.0 / acc.3).round().clamp(0.0, 255.0) as u8;
                bgra[idx + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    let and_row_bytes = (size.div_ceil(32)) * 4;
    let and_mask = vec![0u8; and_row_bytes * size];

    let mut dib = Vec::with_capacity(40 + bgra.len() + and_mask.len());
    dib.extend_from_slice(&40u32.to_le_bytes());
    dib.extend_from_slice(&(size as i32).to_le_bytes());
    dib.extend_from_slice(&((size * 2) as i32).to_le_bytes());
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&32u16.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    dib.extend_from_slice(&((bgra.len() + and_mask.len()) as u32).to_le_bytes());
    dib.extend_from_slice(&0i32.to_le_bytes());
    dib.extend_from_slice(&0i32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    dib.extend_from_slice(&bgra);
    dib.extend_from_slice(&and_mask);
    dib
}

fn push_utf16z(out: &mut Vec<u8>, s: &str) {
    for unit in s.encode_utf16() {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out.extend_from_slice(&0u16.to_le_bytes());
}

fn pad4(out: &mut Vec<u8>) {
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

fn build_ver_node(key: &str, value_type: u16, value_len_units: u16, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&value_len_units.to_le_bytes());
    out.extend_from_slice(&value_type.to_le_bytes());
    push_utf16z(&mut out, key);
    pad4(&mut out);
    if !value.is_empty() {
        out.extend_from_slice(value);
        pad4(&mut out);
    }
    for child in children {
        pad4(&mut out);
        out.extend_from_slice(child);
    }
    let total = out.len() as u16;
    out[0..2].copy_from_slice(&total.to_le_bytes());
    out
}

fn build_ver_string(key: &str, val: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    push_utf16z(&mut bytes, val);
    let len_words = (bytes.len() / 2) as u16;
    build_ver_node(key, 1, len_words, &bytes, &[])
}

fn build_version_info_bytes() -> Vec<u8> {
    let pkg_ver = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "1.0.0".to_string());
    let mut parts = pkg_ver.split('.').map(|p| p.parse::<u16>().unwrap_or(0));
    let maj = parts.next().unwrap_or(1);
    let min = parts.next().unwrap_or(0);
    let pat = parts.next().unwrap_or(0);
    let build = 0u16;

    let ver_ms = ((maj as u32) << 16) | (min as u32);
    let ver_ls = ((pat as u32) << 16) | (build as u32);
    let file_ver_str = format!("{maj}.{min}.{pat}.{build}");

    let mut fixed = Vec::with_capacity(52);
    fixed.extend_from_slice(&0xFEEF_04BDu32.to_le_bytes());
    fixed.extend_from_slice(&0x0001_0000u32.to_le_bytes());
    fixed.extend_from_slice(&ver_ms.to_le_bytes());
    fixed.extend_from_slice(&ver_ls.to_le_bytes());
    fixed.extend_from_slice(&ver_ms.to_le_bytes());
    fixed.extend_from_slice(&ver_ls.to_le_bytes());
    fixed.extend_from_slice(&0x0000_003Fu32.to_le_bytes());
    fixed.extend_from_slice(&0x0000_0000u32.to_le_bytes());
    fixed.extend_from_slice(&0x0004_0004u32.to_le_bytes());
    fixed.extend_from_slice(&0x0000_0001u32.to_le_bytes());
    fixed.extend_from_slice(&0x0000_0000u32.to_le_bytes());
    fixed.extend_from_slice(&0x0000_0000u32.to_le_bytes());
    fixed.extend_from_slice(&0x0000_0000u32.to_le_bytes());

    let strings = vec![
        build_ver_string("CompanyName", "88"),
        build_ver_string(
            "FileDescription",
            "DLNA+ mini-server — Native DLNA/UPnP Media Server",
        ),
        build_ver_string("FileVersion", &file_ver_str),
        build_ver_string("InternalName", "dlna-plus-mini-server"),
        build_ver_string("LegalCopyright", "Copyright © 2026 88"),
        build_ver_string("OriginalFilename", "dlna-plus-mini-server.exe"),
        build_ver_string("ProductName", "DLNA+ mini-server"),
        build_ver_string("ProductVersion", &pkg_ver),
        build_ver_string(
            "Comments",
            "https://github.com/88888x88888x88888-ops/dlna-plus-mini-server",
        ),
    ];

    let string_table = build_ver_node("000004B0", 1, 0, &[], &strings);
    let string_file_info = build_ver_node("StringFileInfo", 1, 0, &[], &[string_table]);

    let mut translation = Vec::with_capacity(4);
    translation.extend_from_slice(&0x0000u16.to_le_bytes());
    translation.extend_from_slice(&0x04B0u16.to_le_bytes());
    let var_node = build_ver_node("Translation", 0, 4, &translation, &[]);
    let var_file_info = build_ver_node("VarFileInfo", 1, 0, &[], &[var_node]);

    build_ver_node(
        "VS_VERSION_INFO",
        0,
        fixed.len() as u16,
        &fixed,
        &[string_file_info, var_file_info],
    )
}

fn push_res_record(out: &mut Vec<u8>, res_type: u16, res_id: u16, data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&32u32.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&res_type.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&res_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0x1030u16.to_le_bytes());
    out.extend_from_slice(&0x0409u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(data);
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

fn build_res_bytes() -> Vec<u8> {
    let mut res = Vec::new();
    res.extend_from_slice(&0u32.to_le_bytes());
    res.extend_from_slice(&32u32.to_le_bytes());
    res.extend_from_slice(&0xFFFFu16.to_le_bytes());
    res.extend_from_slice(&0u16.to_le_bytes());
    res.extend_from_slice(&0xFFFFu16.to_le_bytes());
    res.extend_from_slice(&0u16.to_le_bytes());
    res.extend_from_slice(&0u32.to_le_bytes());
    res.extend_from_slice(&0u16.to_le_bytes());
    res.extend_from_slice(&0u16.to_le_bytes());
    res.extend_from_slice(&0u32.to_le_bytes());
    res.extend_from_slice(&0u32.to_le_bytes());

    let sizes: [usize; 4] = [16, 32, 48, 256];
    let mut grp = Vec::new();
    grp.extend_from_slice(&0u16.to_le_bytes());
    grp.extend_from_slice(&1u16.to_le_bytes());
    grp.extend_from_slice(&(sizes.len() as u16).to_le_bytes());

    for (idx, &sz) in sizes.iter().enumerate() {
        let icon_id = (idx + 1) as u16;
        let dib = render_icon_dib(sz);
        push_res_record(&mut res, 3, icon_id, &dib);

        let dim_byte = if sz >= 256 { 0u8 } else { sz as u8 };
        grp.push(dim_byte);
        grp.push(dim_byte);
        grp.push(0);
        grp.push(0);
        grp.extend_from_slice(&1u16.to_le_bytes());
        grp.extend_from_slice(&32u16.to_le_bytes());
        grp.extend_from_slice(&(dib.len() as u32).to_le_bytes());
        grp.extend_from_slice(&icon_id.to_le_bytes());
    }

    push_res_record(&mut res, 14, 1, &grp);
    let ver = build_version_info_bytes();
    push_res_record(&mut res, 16, 1, &ver);
    res
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
        let res_path = out_dir.join("app_icon.res");
        let bytes = build_res_bytes();
        fs::write(&res_path, bytes).expect("write app_icon.res");
        println!("cargo:rustc-link-arg-bins={}", res_path.display());
    }
}
