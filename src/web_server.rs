//! Multi-threaded HTTP Web UI & REST API server on port 8888.

use serde::Deserialize;
use std::fs;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use uuid::Uuid;

use crate::config::{save_config, FolderEntry};
use crate::dlna_server::DlnaContext;
use crate::http_util::{read_http_request, write_json, write_response, HttpRequest};
use crate::net_utils::list_local_ipv4s;

const WEB_UI_HTML: &str = include_str!("web_ui.html");

const FAVICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#111a2e"/><stop offset="1" stop-color="#070b14"/></linearGradient><linearGradient id="a" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#5eead4"/><stop offset="1" stop-color="#38bdf8"/></linearGradient></defs><rect x="1.5" y="1.5" width="29" height="29" rx="7" fill="url(#g)" stroke="rgba(255,255,255,0.16)" stroke-width="1"/><path d="M8 12.2a1.3 1.3 0 0 1 2-.1l6.4 4.1a1.3 1.3 0 0 1 0 2.2L10 22.5a1.3 1.3 0 0 1-2-1.1Z" fill="#f8fafc"/><path d="M12.1 9.1a9.4 9.4 0 0 1 7.1 8.6" fill="none" stroke="url(#a)" stroke-width="2.1" stroke-linecap="round"/><path d="M13.1 5a13.6 13.6 0 0 1 10.3 12.4" fill="none" stroke="url(#a)" stroke-width="2.1" stroke-linecap="round"/><circle cx="23" cy="9.2" r="1.6" fill="#22c55e"/></svg>"##;

pub struct WebContext {
    pub dlna: Arc<DlnaContext>,
    pub config_path: PathBuf,
    pub started_at: Instant,
    pub ui_refresh_cb: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
}

impl WebContext {
    pub fn notify_ui(&self) {
        if let Some(ref cb) = *self.ui_refresh_cb.lock().unwrap() {
            cb();
        }
    }
}

pub fn spawn_web_server(
    host: String,
    port: u16,
    ctx: Arc<WebContext>,
    shutdown: Arc<AtomicBool>,
) -> Result<(), String> {
    let bind_addr = format!("{host}:{port}");
    let mut bound = None;
    let mut last_err = String::new();
    for attempt in 0..10 {
        match TcpListener::bind(&bind_addr) {
            Ok(l) => {
                bound = Some(l);
                break;
            }
            Err(e) => {
                last_err = e.to_string();
                if attempt < 9 {
                    thread::sleep(Duration::from_millis(150));
                }
            }
        }
    }
    let listener = bound.ok_or_else(|| format!("Web bind {bind_addr}: {last_err}"))?;
    let _ = listener.set_nonblocking(true);

    thread::spawn(move || {
        while !shutdown.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let c = Arc::clone(&ctx);
                    thread::spawn(move || handle_web_conn(stream, c));
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(25));
                }
                Err(_) => thread::sleep(Duration::from_millis(100)),
            }
        }
    });
    Ok(())
}

fn handle_web_conn(mut stream: TcpStream, ctx: Arc<WebContext>) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));
    let Some(req) = read_http_request(&mut stream) else {
        return;
    };
    dispatch_web(&mut stream, &req, &ctx);
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ServerPatch {
    name: Option<String>,
    port: Option<u16>,
    web_ui_port: Option<u16>,
    rescan_interval_ms: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TranscodePatch {
    enabled: Option<bool>,
    copy_hevc: Option<bool>,
    preset: Option<String>,
    crf: Option<u32>,
    max_width: Option<u32>,
    max_height: Option<u32>,
    ffmpeg_path: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FolderAddBody {
    name: Option<String>,
    folder_path: Option<String>,
    pin: Option<String>,
    pin_mode: Option<String>,
    enabled: Option<bool>,
}

fn dispatch_web(stream: &mut TcpStream, req: &HttpRequest, ctx: &WebContext) {
    let head = req.method == "HEAD";
    match (req.method.as_str(), req.path.as_str()) {
        ("GET" | "HEAD", "/" | "/index.html") => {
            write_response(
                stream,
                200,
                "OK",
                &[("Content-Type", "text/html; charset=utf-8")],
                WEB_UI_HTML.as_bytes(),
                head,
            );
        }
        ("GET" | "HEAD", "/favicon.ico" | "/favicon.svg") => {
            write_response(
                stream,
                200,
                "OK",
                &[
                    ("Content-Type", "image/svg+xml"),
                    ("Cache-Control", "public, max-age=86400"),
                ],
                FAVICON_SVG.as_bytes(),
                head,
            );
        }
        ("GET", "/api/config") => {
            let cfg = ctx.dlna.cfg.read().unwrap().clone();
            let json = serde_json::to_string(&cfg).unwrap_or_else(|_| "{}".into());
            write_json(stream, 200, &json);
        }
        ("POST", "/api/server") => {
            if let Ok(patch) = serde_json::from_slice::<ServerPatch>(&req.body) {
                let mut cfg = ctx.dlna.cfg.write().unwrap();
                if let Some(n) = patch.name {
                    if !n.is_empty() {
                        cfg.server.name = n;
                    }
                }
                if let Some(p) = patch.port {
                    cfg.server.port = p;
                }
                if let Some(wp) = patch.web_ui_port {
                    cfg.server.web_ui_port = wp;
                }
                if let Some(ri) = patch.rescan_interval_ms {
                    cfg.server.rescan_interval_ms = ri;
                }
                let _ = save_config(&ctx.config_path, &cfg);
                drop(cfg);
                ctx.notify_ui();
                write_json(stream, 200, r#"{"ok":true}"#);
            } else {
                write_json(stream, 400, r#"{"error":"invalid json"}"#);
            }
        }
        ("POST", "/api/transcoding") => {
            if let Ok(patch) = serde_json::from_slice::<TranscodePatch>(&req.body) {
                let mut cfg = ctx.dlna.cfg.write().unwrap();
                if let Some(e) = patch.enabled {
                    cfg.transcoding.enabled = e;
                }
                if let Some(ch) = patch.copy_hevc {
                    cfg.transcoding.copy_hevc = ch;
                }
                if let Some(pr) = patch.preset {
                    cfg.transcoding.preset = pr;
                }
                if let Some(crf) = patch.crf {
                    cfg.transcoding.crf = crf;
                }
                if let Some(w) = patch.max_width {
                    cfg.transcoding.max_width = w;
                }
                if let Some(h) = patch.max_height {
                    cfg.transcoding.max_height = h;
                }
                if let Some(fp) = patch.ffmpeg_path {
                    cfg.transcoding.ffmpeg_path = fp;
                }
                let _ = save_config(&ctx.config_path, &cfg);
                drop(cfg);
                ctx.notify_ui();
                write_json(stream, 200, r#"{"ok":true}"#);
            } else {
                write_json(stream, 400, r#"{"error":"invalid json"}"#);
            }
        }
        ("GET", "/api/folders") => {
            let cfg = ctx.dlna.cfg.read().unwrap();
            let json = serde_json::to_string(&cfg.folders).unwrap_or_else(|_| "[]".into());
            write_json(stream, 200, &json);
        }
        ("POST", "/api/folders") => {
            let Ok(body) = serde_json::from_slice::<FolderAddBody>(&req.body) else {
                write_json(stream, 400, r#"{"error":"invalid json"}"#);
                return;
            };
            let Some(name) = body.name.filter(|s| !s.trim().is_empty()) else {
                write_json(stream, 400, r#"{"error":"name required"}"#);
                return;
            };
            let Some(fpath) = body.folder_path.filter(|s| Path::new(s).is_dir()) else {
                write_json(stream, 400, r#"{"error":"valid folderPath required"}"#);
                return;
            };
            let folder = FolderEntry {
                id: Uuid::new_v4().to_string()[..8].to_string(),
                name,
                path: fpath,
                pin: body.pin.filter(|s| !s.trim().is_empty()),
                pin_mode: body.pin_mode.unwrap_or_else(|| "hidden".into()),
                enabled: body.enabled.unwrap_or(true),
            };
            {
                let mut cfg = ctx.dlna.cfg.write().unwrap();
                cfg.folders.push(folder.clone());
                let _ = save_config(&ctx.config_path, &cfg);
            }
            let json = serde_json::to_string(&folder).unwrap_or_else(|_| "{}".into());
            write_json(stream, 200, &json);
            let dlna = Arc::clone(&ctx.dlna);
            thread::spawn(move || {
                let c = dlna.cfg.read().unwrap().clone();
                dlna.library.scan(&c);
            });
            ctx.notify_ui();
        }
        ("PUT", p) if p.starts_with("/api/folders/") => {
            let id = p.trim_start_matches("/api/folders/");
            let Ok(body) = serde_json::from_slice::<FolderAddBody>(&req.body) else {
                write_json(stream, 400, r#"{"error":"invalid json"}"#);
                return;
            };
            let mut need_rescan = false;
            let updated = {
                let mut cfg = ctx.dlna.cfg.write().unwrap();
                if let Some(f) = cfg.folders.iter_mut().find(|f| f.id == id) {
                    if let Some(n) = body.name {
                        f.name = n;
                    }
                    if let Some(pin) = body.pin {
                        f.pin = if pin.trim().is_empty() { None } else { Some(pin) };
                    }
                    if let Some(pm) = body.pin_mode {
                        f.pin_mode = pm;
                    }
                    if let Some(en) = body.enabled {
                        if f.enabled != en {
                            need_rescan = true;
                        }
                        f.enabled = en;
                    }
                    if let Some(fp) = body.folder_path {
                        if !Path::new(&fp).is_dir() {
                            write_json(stream, 400, r#"{"error":"path not found"}"#);
                            return;
                        }
                        if f.path != fp {
                            need_rescan = true;
                        }
                        f.path = fp;
                    }
                    let copy = f.clone();
                    let _ = save_config(&ctx.config_path, &cfg);
                    Some(copy)
                } else {
                    None
                }
            };
            if let Some(f) = updated {
                let json = serde_json::to_string(&f).unwrap_or_else(|_| "{}".into());
                write_json(stream, 200, &json);
                if need_rescan {
                    let dlna = Arc::clone(&ctx.dlna);
                    thread::spawn(move || {
                        let c = dlna.cfg.read().unwrap().clone();
                        dlna.library.scan(&c);
                    });
                }
                ctx.notify_ui();
            } else {
                write_json(stream, 404, r#"{"error":"not found"}"#);
            }
        }
        ("DELETE", p) if p.starts_with("/api/folders/") => {
            let id = p.trim_start_matches("/api/folders/");
            {
                let mut cfg = ctx.dlna.cfg.write().unwrap();
                cfg.folders.retain(|f| f.id != id);
                let _ = save_config(&ctx.config_path, &cfg);
            }
            write_json(stream, 200, r#"{"ok":true}"#);
            let dlna = Arc::clone(&ctx.dlna);
            thread::spawn(move || {
                let c = dlna.cfg.read().unwrap().clone();
                dlna.library.scan(&c);
            });
            ctx.notify_ui();
        }
        ("GET", "/api/browse") => {
            let dir_path = req.query.get("path").map(|s| s.trim()).unwrap_or("");
            if dir_path.is_empty() {
                let mut items = Vec::new();
                #[cfg(windows)]
                {
                    #[link(name = "kernel32")]
                    extern "system" {
                        fn GetLogicalDrives() -> u32;
                    }
                    let mask = unsafe { GetLogicalDrives() };
                    for idx in 0..26u32 {
                        if (mask & (1 << idx)) != 0 {
                            let letter = (b'A' + idx as u8) as char;
                            let dp = format!("{letter}:\\");
                            items.push(serde_json::json!({
                                "name": format!("{letter}:"),
                                "path": dp,
                                "type": "drive"
                            }));
                        }
                    }
                }
                #[cfg(not(windows))]
                {
                    items.push(serde_json::json!({ "name": "/", "path": "/", "type": "drive" }));
                }
                let out = serde_json::json!({ "path": "", "items": items });
                write_json(stream, 200, &out.to_string());
            } else {
                let p = Path::new(dir_path);
                match fs::read_dir(p) {
                    Ok(rd) => {
                        let mut items: Vec<(String, String)> = Vec::new();
                        for e in rd.flatten() {
                            if let Ok(ft) = e.file_type() {
                                if ft.is_dir() {
                                    let name = e.file_name().to_string_lossy().into_owned();
                                    if name.starts_with('$') || name.starts_with('@') || name.starts_with('#') || name.starts_with('.') {
                                        continue;
                                    }
                                    let full = e.path().to_string_lossy().into_owned();
                                    items.push((name, full));
                                }
                            }
                        }
                        items.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
                        let json_items: Vec<_> = items
                            .into_iter()
                            .map(|(name, full)| serde_json::json!({ "name": name, "path": full, "type": "folder" }))
                            .collect();
                        let parent = p
                            .parent()
                            .map(|pp| pp.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        let out = serde_json::json!({ "path": dir_path, "parent": parent, "items": json_items });
                        write_json(stream, 200, &out.to_string());
                    }
                    Err(e) => {
                        let out = serde_json::json!({ "error": e.to_string() });
                        write_json(stream, 403, &out.to_string());
                    }
                }
            }
        }
        ("DELETE", "/api/logs") => {
            ctx.dlna.logs.lock().unwrap().clear();
            ctx.notify_ui();
            write_json(stream, 200, r#"{"ok":true}"#);
        }
        ("GET", "/api/logs") => {
            let limit = req
                .query
                .get("limit")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(100);
            let logs = ctx.dlna.logs.lock().unwrap();
            let slice = &logs[..logs.len().min(limit)];
            let json = serde_json::to_string(slice).unwrap_or_else(|_| "[]".into());
            write_json(stream, 200, &json);
        }
        ("POST", "/api/dlna/start") => {
            ctx.dlna.dlna_running.store(true, Ordering::Relaxed);
            ctx.notify_ui();
            write_json(stream, 200, r#"{"ok":true}"#);
        }
        ("POST", "/api/dlna/stop") => {
            ctx.dlna.dlna_running.store(false, Ordering::Relaxed);
            ctx.notify_ui();
            write_json(stream, 200, r#"{"ok":true}"#);
        }
        ("POST", "/api/library/rescan") => {
            let cfg = ctx.dlna.cfg.read().unwrap().clone();
            ctx.dlna.library.scan(&cfg);
            let stats = ctx.dlna.library.stats();
            ctx.notify_ui();
            let out = serde_json::json!({ "ok": true, "stats": stats });
            write_json(stream, 200, &out.to_string());
        }
        ("GET", "/api/library/stats") => {
            let stats = ctx.dlna.library.stats();
            write_json(stream, 200, &serde_json::to_string(&stats).unwrap_or_else(|_| "{}".into()));
        }
        ("GET", "/api/status") => {
            let cfg = ctx.dlna.cfg.read().unwrap().clone();
            let ips: Vec<String> = list_local_ipv4s().into_iter().map(|ip| ip.to_string()).collect();
            let stats = ctx.dlna.library.stats();
            let bins = ctx.dlna.bins.read().unwrap();
            let out = serde_json::json!({
                "edition": "DLNA+ mini-server",
                "version": env!("CARGO_PKG_VERSION"),
                "running": ctx.dlna.dlna_running.load(Ordering::Relaxed),
                "dlnaPort": cfg.server.port,
                "webPort": cfg.server.web_ui_port,
                "serverName": cfg.server.name,
                "ips": ips,
                "folderCount": cfg.folders.iter().filter(|f| f.enabled).count(),
                "ffmpegReady": bins.ffmpeg.is_some(),
                "ffprobeReady": bins.ffprobe.is_some(),
                "uptime": ctx.started_at.elapsed().as_secs_f64(),
                "library": stats,
            });
            write_json(stream, 200, &out.to_string());
        }
        _ => {
            write_response(stream, 404, "Not Found", &[], b"Not Found", head);
        }
    }
}
