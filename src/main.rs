#![cfg_attr(not(test), windows_subsystem = "windows")]

mod autostart;
mod config;
mod content_directory;
mod dlna_server;
mod glass;
mod http_util;
mod i18n;
mod icon;
mod library;
mod net_utils;
mod scanner;
mod ssdp;
mod transcoder;
#[cfg(windows)]
mod tray;
mod ui;
mod updater;
mod web_server;
mod win32;

use std::env;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use config::{load_config, resolve_config_path, save_config};
use dlna_server::{spawn_dlna_server, DlnaContext};
use i18n::Lang;
use icon::render_dlna_icon_png;
use library::MediaLibrary;
use net_utils::detect_lan_ip;
use ssdp::spawn_ssdp_loop;
use transcoder::{resolve_ffmpeg_bins, MetadataCache};
use ui::UiTab;
use updater::UpdateState;
use web_server::{spawn_web_server, WebContext};

struct CliArgs {
    config_override: Option<PathBuf>,
    dlna_port: Option<u16>,
    web_port: Option<u16>,
    lan_ip_override: Option<String>,
    minimized: bool,
    no_servers: bool,
    initial_tab: UiTab,
    lang_override: Option<Lang>,
}

fn parse_args() -> CliArgs {
    let mut out = CliArgs {
        config_override: None,
        dlna_port: None,
        web_port: None,
        lan_ip_override: None,
        minimized: false,
        no_servers: false,
        initial_tab: UiTab::Status,
        lang_override: None,
    };
    let args: Vec<String> = env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--config" | "-c" if i + 1 < args.len() => {
                out.config_override = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--dlna-port" if i + 1 < args.len() => {
                out.dlna_port = args[i + 1].parse().ok();
                i += 1;
            }
            "--web-port" if i + 1 < args.len() => {
                out.web_port = args[i + 1].parse().ok();
                i += 1;
            }
            "--lan-ip" if i + 1 < args.len() => {
                out.lan_ip_override = Some(args[i + 1].clone());
                i += 1;
            }
            "--minimized" | "--tray" => {
                out.minimized = true;
            }
            "--no-servers" => {
                out.no_servers = true;
            }
            "--tab" if i + 1 < args.len() => {
                out.initial_tab = match args[i + 1].to_ascii_lowercase().as_str() {
                    "folders" => UiTab::Folders,
                    "server" => UiTab::Server,
                    "logs" => UiTab::Logs,
                    "updates" => UiTab::Updates,
                    "about" => UiTab::About,
                    _ => UiTab::Status,
                };
                i += 1;
            }
            "--lang" if i + 1 < args.len() => {
                out.lang_override = Lang::from_config(&args[i + 1]);
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    out
}

fn main() {
    let cli = parse_args();

    // Prevent duplicate instances when launched without isolated --config test override.
    #[cfg(windows)]
    let _single_instance_guard = if cli.config_override.is_none() {
        match win32::acquire_single_instance(tray::TRAY_WINDOW_CLASS, tray::WM_APP_WAKEUP) {
            Some(handle) => Some(handle),
            None => return,
        }
    } else {
        None
    };

    let config_path = resolve_config_path(cli.config_override.as_deref());
    let mut cfg = load_config(&config_path);
    if !config_path.exists() {
        let _ = save_config(&config_path, &cfg);
    }
    if let Some(p) = cli.dlna_port {
        cfg.server.port = p;
    }
    if let Some(wp) = cli.web_port {
        cfg.server.web_ui_port = wp;
    }
    if let Some(lang) = cli.lang_override {
        cfg.lang = Some(lang.as_str().to_string());
    }

    let bins = resolve_ffmpeg_bins(&cfg.transcoding.ffmpeg_path);
    let lan_ip_locked = cli.lan_ip_override.is_some();
    let initial_ip = cli.lan_ip_override.unwrap_or_else(detect_lan_ip);
    let lan_ip = Arc::new(RwLock::new(initial_ip));
    let library = Arc::new(MediaLibrary::new());
    let meta_cache = Arc::new(MetadataCache::new());
    let dlna_running = Arc::new(AtomicBool::new(!cli.no_servers));
    let shutdown = Arc::new(AtomicBool::new(false));

    let dlna_ctx = Arc::new(DlnaContext {
        cfg: RwLock::new(cfg.clone()),
        library: Arc::clone(&library),
        meta_cache,
        bins: RwLock::new(bins),
        lan_ip: Arc::clone(&lan_ip),
        dlna_running: Arc::clone(&dlna_running),
        logs: Mutex::new(Vec::new()),
        icon_png: render_dlna_icon_png(),
    });

    let web_ctx = Arc::new(WebContext {
        dlna: Arc::clone(&dlna_ctx),
        config_path: config_path.clone(),
        started_at: Instant::now(),
        ui_refresh_cb: Mutex::new(None),
    });

    // Initial asynchronous library scan
    {
        let dlna = Arc::clone(&dlna_ctx);
        let web = Arc::clone(&web_ctx);
        thread::spawn(move || {
            let c = dlna.cfg.read().unwrap().clone();
            dlna.library.scan(&c);
            web.notify_ui();
        });
    }

    if !cli.no_servers {
        let _ = spawn_dlna_server(
            cfg.server.host.clone(),
            cfg.server.port,
            Arc::clone(&dlna_ctx),
            Arc::clone(&shutdown),
        );
        let _ = spawn_web_server(
            cfg.server.host.clone(),
            cfg.server.web_ui_port,
            Arc::clone(&web_ctx),
            Arc::clone(&shutdown),
        );
        spawn_ssdp_loop(
            cfg.uuid.clone(),
            cfg.server.port,
            Arc::clone(&lan_ip),
            Arc::clone(&dlna_running),
            Arc::clone(&shutdown),
        );
    }

    // Background periodic library rescan + LAN IP refresh loop
    {
        let dlna = Arc::clone(&dlna_ctx);
        let web = Arc::clone(&web_ctx);
        let sh = Arc::clone(&shutdown);
        thread::spawn(move || {
            let mut ticks = 0u64;
            while !sh.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_secs(5));
                ticks += 1;
                if !lan_ip_locked && ticks % 3 == 0 {
                    let next_ip = detect_lan_ip();
                    let mut guard = dlna.lan_ip.write().unwrap();
                    if *guard != next_ip {
                        *guard = next_ip;
                    }
                }
                let rescan_secs = (dlna.cfg.read().unwrap().server.rescan_interval_ms / 1000).max(15);
                if ticks * 5 % rescan_secs < 5 {
                    let c = dlna.cfg.read().unwrap().clone();
                    dlna.library.scan(&c);
                    web.notify_ui();
                }
            }
        });
    }

    #[cfg(windows)]
    {
        let app_state = Arc::new(tray::AppState {
            dlna: dlna_ctx,
            web: web_ctx,
            config_path,
            shutdown,
            update_state: Mutex::new(UpdateState::Idle),
            tray_hwnd: AtomicIsize::new(0),
            settings_hwnd: AtomicIsize::new(0),
            active_tab: AtomicUsize::new(cli.initial_tab as usize),
        });
        tray::run_tray_loop(app_state, cli.minimized);
    }

    #[cfg(not(windows))]
    {
        while !shutdown.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_secs(1));
        }
    }
}
