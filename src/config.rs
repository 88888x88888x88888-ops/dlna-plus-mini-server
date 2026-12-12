//! Configuration model 100% compatible with Node.js `config.json`.

use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ServerConfig {
    #[serde(default = "default_server_name")]
    pub name: String,
    #[serde(default = "default_dlna_port")]
    pub port: u16,
    #[serde(default = "default_web_port")]
    pub web_ui_port: u16,
    #[serde(default = "default_host")]
    pub host: String,
    #[serde(default = "default_rescan_ms")]
    pub rescan_interval_ms: u64,
}

fn default_server_name() -> String {
    "DLNA+ mini-server".to_string()
}
fn default_dlna_port() -> u16 {
    8200
}
fn default_web_port() -> u16 {
    8888
}
fn default_host() -> String {
    "0.0.0.0".to_string()
}
fn default_rescan_ms() -> u64 {
    60_000
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            name: default_server_name(),
            port: default_dlna_port(),
            web_ui_port: default_web_port(),
            host: default_host(),
            rescan_interval_ms: default_rescan_ms(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TranscodingConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_ffmpeg_path")]
    pub ffmpeg_path: String,
    #[serde(default = "default_video_codec")]
    pub target_video_codec: String,
    #[serde(default = "default_audio_codec")]
    pub target_audio_codec: String,
    #[serde(default = "default_video_profile")]
    pub video_profile: String,
    #[serde(default = "default_video_level")]
    pub video_level: String,
    #[serde(default = "default_crf")]
    pub crf: u32,
    #[serde(default = "default_max_w")]
    pub max_width: u32,
    #[serde(default = "default_max_h")]
    pub max_height: u32,
    #[serde(default = "default_preset")]
    pub preset: String,
    #[serde(default = "default_true")]
    pub copy_hevc: bool,
}

fn default_true() -> bool {
    true
}
fn default_ffmpeg_path() -> String {
    "auto".to_string()
}
fn default_video_codec() -> String {
    "h264".to_string()
}
fn default_audio_codec() -> String {
    "aac".to_string()
}
fn default_video_profile() -> String {
    "main".to_string()
}
fn default_video_level() -> String {
    "4.1".to_string()
}
fn default_crf() -> u32 {
    23
}
fn default_max_w() -> u32 {
    1920
}
fn default_max_h() -> u32 {
    1080
}
fn default_preset() -> String {
    "veryfast".to_string()
}

impl Default for TranscodingConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            ffmpeg_path: default_ffmpeg_path(),
            target_video_codec: default_video_codec(),
            target_audio_codec: default_audio_codec(),
            video_profile: default_video_profile(),
            video_level: default_video_level(),
            crf: default_crf(),
            max_width: default_max_w(),
            max_height: default_max_h(),
            preset: default_preset(),
            copy_hevc: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FolderEntry {
    pub id: String,
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub pin: Option<String>,
    #[serde(default = "default_pin_mode")]
    pub pin_mode: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_pin_mode() -> String {
    "hidden".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppConfig {
    #[serde(default)]
    pub server: ServerConfig,
    #[serde(default)]
    pub transcoding: TranscodingConfig,
    #[serde(default)]
    pub folders: Vec<FolderEntry>,
    #[serde(rename = "_uuid", default)]
    pub uuid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    #[serde(default)]
    pub last_update_check_ts: u64,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            server: ServerConfig::default(),
            transcoding: TranscodingConfig::default(),
            folders: Vec::new(),
            uuid: format!("uuid:{}", Uuid::new_v4()),
            lang: None,
            last_update_check_ts: 0,
        }
    }
}

pub fn resolve_config_path(cli_override: Option<&Path>) -> PathBuf {
    if let Some(p) = cli_override {
        return p.to_path_buf();
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let local_cfg = dir.join("config.json");
            if local_cfg.is_file() {
                return local_cfg;
            }
            let dir_str = dir.to_string_lossy().to_ascii_lowercase();
            let is_cargo_target = dir_str.contains("\\target\\debug") || dir_str.contains("\\target\\release");
            if !is_cargo_target {
                let probe = dir.join(".dlna_write_probe");
                if fs::write(&probe, b"").is_ok() {
                    let _ = fs::remove_file(&probe);
                    return local_cfg;
                }
            }
        }
    }
    if let Ok(appdata) = env::var("APPDATA") {
        return PathBuf::from(appdata)
            .join("dlna-plus-mini-server")
            .join("config.json");
    }
    PathBuf::from("config.json")
}

fn parse_config_file(path: &Path) -> Option<AppConfig> {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<AppConfig>(raw.trim_start_matches('\u{FEFF}')).ok())
}

fn backup_config_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| format!("{n}.bak"))
        .unwrap_or_else(|| "config.json.bak".to_string());
    path.with_file_name(name)
}

pub fn load_config(path: &Path) -> AppConfig {
    let bak = backup_config_path(path);
    let mut cfg = if let Some(parsed) = parse_config_file(path) {
        parsed
    } else if let Some(recovered) = parse_config_file(&bak) {
        let _ = save_config(path, &recovered);
        recovered
    } else {
        AppConfig::default()
    };

    if cfg.uuid.trim().is_empty() {
        cfg.uuid = format!("uuid:{}", Uuid::new_v4());
        let _ = save_config(path, &cfg);
    } else if !path.exists() {
        let _ = save_config(path, &cfg);
    }
    cfg
}

pub fn save_config(path: &Path, cfg: &AppConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    let bak = backup_config_path(path);
    if path.is_file() {
        if parse_config_file(path).is_some() {
            let _ = fs::copy(path, &bak);
        }
    }
    fs::write(path, &json).map_err(|e| e.to_string())?;
    let _ = fs::write(&bak, &json);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_legacy_node_config_json_cleanly() {
        let raw = r#"{
          "server": { "name": "DemoServer", "port": 8200, "webUiPort": 8888, "host": "0.0.0.0" },
          "transcoding": { "enabled": true, "ffmpegPath": "auto", "crf": 23, "maxWidth": 1920, "maxHeight": 1080 },
          "folders": [
            { "id": "2e0763e4", "name": "Movies", "path": "D:\\Media\\Movies", "pin": null, "pinMode": "hidden", "enabled": true },
            { "id": "be630dea", "name": "Private", "path": "D:\\Media\\Private", "pin": "1234", "pinMode": "prompt", "enabled": true }
          ],
          "_uuid": "uuid:00000000-0000-4000-8000-000000000001"
        }"#;
        let cfg: AppConfig = serde_json::from_str(raw).unwrap();
        assert_eq!(cfg.server.name, "DemoServer");
        assert_eq!(cfg.server.port, 8200);
        assert_eq!(cfg.server.web_ui_port, 8888);
        assert_eq!(cfg.server.rescan_interval_ms, 60_000);
        assert!(cfg.transcoding.copy_hevc);
        assert_eq!(cfg.transcoding.preset, "veryfast");
        assert_eq!(cfg.folders.len(), 2);
        assert_eq!(cfg.folders[1].pin.as_deref(), Some("1234"));
        assert_eq!(cfg.uuid, "uuid:00000000-0000-4000-8000-000000000001");
    }

    #[test]
    fn roundtrips_config_to_disk() {
        let dir = env::temp_dir().join("dlna_plus_cfg_test");
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.json");
        let cfg = load_config(&path);
        assert!(cfg.uuid.starts_with("uuid:"));
        assert!(path.is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_utf8_bom_config_json() {
        let dir = env::temp_dir().join("dlna_plus_bom_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let content = "\u{FEFF}{\"server\":{\"name\":\"BOM-Test\",\"port\":18200,\"webUiPort\":18888}}";
        fs::write(&path, content.as_bytes()).unwrap();
        let cfg = load_config(&path);
        assert_eq!(cfg.server.name, "BOM-Test");
        assert_eq!(cfg.server.port, 18200);
        assert_eq!(cfg.server.web_ui_port, 18888);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_config_recovers_from_backup_when_primary_corrupt() {
        let dir = env::temp_dir().join("dlna_plus_bak_recovery_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let mut cfg = AppConfig::default();
        cfg.server.name = "RecoveredServer".into();
        cfg.server.port = 18333;
        save_config(&path, &cfg).unwrap();
        assert!(dir.join("config.json.bak").is_file());

        // Corrupt primary config.json
        fs::write(&path, b"{corrupt json").unwrap();
        let loaded = load_config(&path);
        assert_eq!(loaded.server.name, "RecoveredServer");
        assert_eq!(loaded.server.port, 18333);
        let _ = fs::remove_dir_all(&dir);
    }
}
