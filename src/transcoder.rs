//! FFmpeg / FFprobe resolution, media probing, DTS/B-pyramid anomaly check,
//! metadata cache, and live MPEG-TS transcode spawning (with CREATE_NO_WINDOW).

use serde::Deserialize;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::RwLock;
use std::time::UNIX_EPOCH;

use crate::config::TranscodingConfig;
use crate::scanner::ext_lower;

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const TV_VIDEO_CODECS: &[&str] = &["h264", "hevc", "mpeg4", "mpeg2video", "mjpeg"];
pub const TV_AUDIO_CODECS: &[&str] = &[
    "aac", "mp3", "ac3", "eac3", "pcm_s16le", "pcm_s16be", "flac",
];
pub const TV_CONTAINERS: &[&str] = &[
    "mp4", "m4v", "mov", "mkv", "avi", "mpg", "mpeg", "vob", "ts", "m2ts", "mts", "webm",
];

#[derive(Clone, Debug, Default)]
pub struct FfmpegBins {
    pub ffmpeg: Option<PathBuf>,
    pub ffprobe: Option<PathBuf>,
}

pub fn resolve_ffmpeg_bins(configured: &str) -> FfmpegBins {
    let mut bins = FfmpegBins::default();
    let trimmed = configured.trim();
    if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("auto") {
        let p = PathBuf::from(trimmed);
        if p.is_file() {
            if let Some(dir) = p.parent() {
                let probe = dir.join("ffprobe.exe");
                if probe.is_file() {
                    bins.ffprobe = Some(probe);
                }
            }
            bins.ffmpeg = Some(p);
        }
    }

    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate_dir in [dir.to_path_buf(), dir.join("bin")] {
                if bins.ffmpeg.is_none() {
                    let ff = candidate_dir.join("ffmpeg.exe");
                    if ff.is_file() {
                        bins.ffmpeg = Some(ff);
                    }
                }
                if bins.ffprobe.is_none() {
                    let fp = candidate_dir.join("ffprobe.exe");
                    if fp.is_file() {
                        bins.ffprobe = Some(fp);
                    }
                }
            }
        }
    }

    if bins.ffmpeg.is_none() {
        bins.ffmpeg = find_in_path("ffmpeg.exe");
    }
    if bins.ffprobe.is_none() {
        bins.ffprobe = find_in_path("ffprobe.exe");
    }
    bins
}

fn find_in_path(exe_name: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let cand = dir.join(exe_name);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProbeStream {
    #[serde(default)]
    pub codec_type: String,
    #[serde(default)]
    pub codec_name: String,
    #[serde(default)]
    pub pix_fmt: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub has_b_frames: Option<u32>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ProbeFormat {
    #[serde(default)]
    pub duration: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ProbeOutput {
    #[serde(default)]
    pub streams: Vec<ProbeStream>,
    #[serde(default)]
    pub format: Option<ProbeFormat>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct MediaMetadata {
    pub mtime_ms: u64,
    pub size: u64,
    pub duration_secs: f64,
    pub duration_str: String,
    pub video_codec: String,
    pub audio_codec: String,
    pub video_width: u32,
    pub video_height: u32,
    pub pix_fmt: String,
    pub has_video: bool,
    pub has_timestamp_anomaly: bool,
    pub is_compatible: bool,
}

impl Default for MediaMetadata {
    fn default() -> Self {
        Self {
            mtime_ms: 0,
            size: 0,
            duration_secs: 0.0,
            duration_str: String::new(),
            video_codec: String::new(),
            audio_codec: String::new(),
            video_width: 0,
            video_height: 0,
            pix_fmt: String::new(),
            has_video: false,
            has_timestamp_anomaly: false,
            is_compatible: true,
        }
    }
}

pub fn format_duration(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return String::new();
    }
    let total_sec = seconds.floor() as u64;
    let hrs = total_sec / 3600;
    let min = (total_sec / 60) % 60;
    let sec = total_sec % 60;
    let ms = ((seconds.fract()) * 1000.0).floor() as u64;
    format!("{hrs:02}:{min:02}:{sec:02}.{ms:03}")
}

pub fn parse_npt(raw: &str) -> f64 {
    let trimmed = raw.trim();
    let val = if let Some(idx) = trimmed.to_ascii_lowercase().find("npt=") {
        let after = &trimmed[idx + 4..];
        after.split(['-', '/']).next().unwrap_or("").trim()
    } else {
        trimmed.split(['-', '/']).next().unwrap_or("").trim()
    };
    if val.is_empty() {
        return 0.0;
    }
    if val.contains(':') {
        let parts: Vec<f64> = val.split(':').map(|p| p.parse::<f64>().unwrap_or(0.0)).collect();
        match parts.len() {
            3 => parts[0] * 3600.0 + parts[1] * 60.0 + parts[2],
            2 => parts[0] * 60.0 + parts[1],
            _ => 0.0,
        }
    } else {
        val.parse::<f64>().unwrap_or(0.0).max(0.0)
    }
}

#[derive(Debug, Deserialize)]
struct PacketEntry {
    dts_time: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PacketProbeOutput {
    #[serde(default)]
    packets: Vec<PacketEntry>,
}

pub fn has_non_monotonic_dts(dts_times: &[f64]) -> bool {
    let mut prev = f64::NEG_INFINITY;
    for &dts in dts_times {
        if !dts.is_finite() {
            continue;
        }
        if dts < prev - 0.001 {
            return true;
        }
        prev = dts;
    }
    false
}

pub fn is_compatible(probe: &ProbeOutput, ext: &str, has_timestamp_anomaly: bool) -> bool {
    if has_timestamp_anomaly {
        return false;
    }
    if !ext.is_empty() && !TV_CONTAINERS.contains(&ext.to_ascii_lowercase().as_str()) {
        return false;
    }
    let vs = probe.streams.iter().find(|s| s.codec_type == "video");
    let as_ = probe.streams.iter().find(|s| s.codec_type == "audio");
    if let Some(v) = vs {
        if !TV_VIDEO_CODECS.contains(&v.codec_name.as_str()) {
            return false;
        }
    }
    if let Some(a) = as_ {
        if !TV_AUDIO_CODECS.contains(&a.codec_name.as_str()) {
            return false;
        }
    }
    true
}

pub struct MetadataCache {
    entries: RwLock<HashMap<PathBuf, MediaMetadata>>,
}

impl MetadataCache {
    pub fn new() -> Self {
        Self {
            entries: RwLock::new(HashMap::new()),
        }
    }

    pub fn get_or_probe(&self, path: &Path, ffprobe_bin: Option<&Path>) -> MediaMetadata {
        let (mtime_ms, size) = fs::metadata(path)
            .map(|m| {
                let ms = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                (ms, m.len())
            })
            .unwrap_or((0, 0));

        if let Some(cached) = self.entries.read().unwrap().get(path) {
            if cached.mtime_ms == mtime_ms && cached.size == size {
                return cached.clone();
            }
        }

        let Some(ffprobe) = ffprobe_bin else {
            return MediaMetadata {
                mtime_ms,
                size,
                is_compatible: true,
                ..Default::default()
            };
        };

        let meta = run_ffprobe(path, ffprobe, mtime_ms, size).unwrap_or(MediaMetadata {
            mtime_ms,
            size,
            is_compatible: true,
            ..Default::default()
        });
        self.entries
            .write()
            .unwrap()
            .insert(path.to_path_buf(), meta.clone());
        meta
    }
}

fn new_hidden_cmd(bin: &Path) -> Command {
    let mut cmd = Command::new(bin);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

fn run_ffprobe(path: &Path, ffprobe: &Path, mtime_ms: u64, size: u64) -> Option<MediaMetadata> {
    let out = new_hidden_cmd(ffprobe)
        .args(["-v", "quiet", "-print_format", "json", "-show_format", "-show_streams"])
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let probe: ProbeOutput = serde_json::from_slice(&out.stdout).ok()?;
    let duration_secs = probe
        .format
        .as_ref()
        .and_then(|f| f.duration.as_deref())
        .and_then(|d| d.parse::<f64>().ok())
        .unwrap_or(0.0);

    let vs = probe.streams.iter().find(|s| s.codec_type == "video");
    let as_ = probe.streams.iter().find(|s| s.codec_type == "audio");

    let has_anomaly = if let Some(v) = vs {
        if v.has_b_frames.unwrap_or(0) > 0 && matches!(v.codec_name.as_str(), "h264" | "hevc") {
            detect_timestamp_anomaly(path, ffprobe, duration_secs)
        } else {
            false
        }
    } else {
        false
    };

    let ext = ext_lower(path);
    let compat = is_compatible(&probe, &ext, has_anomaly);

    Some(MediaMetadata {
        mtime_ms,
        size,
        duration_secs,
        duration_str: format_duration(duration_secs),
        video_codec: vs.map(|v| v.codec_name.clone()).unwrap_or_default(),
        audio_codec: as_.map(|a| a.codec_name.clone()).unwrap_or_default(),
        video_width: vs.and_then(|v| v.width).unwrap_or(0),
        video_height: vs.and_then(|v| v.height).unwrap_or(0),
        pix_fmt: vs.and_then(|v| v.pix_fmt.clone()).unwrap_or_default(),
        has_video: vs.is_some(),
        has_timestamp_anomaly: has_anomaly,
        is_compatible: compat,
    })
}

fn detect_timestamp_anomaly(path: &Path, ffprobe: &Path, duration: f64) -> bool {
    let offset = if duration > 15.0 {
        (duration / 2.0).floor().min(60.0) as u64
    } else {
        0
    };
    let interval = format!("{offset}%+#24");
    let Ok(out) = new_hidden_cmd(ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "packet=dts_time",
            "-read_intervals",
            &interval,
            "-of",
            "json",
        ])
        .arg(path)
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let Ok(parsed) = serde_json::from_slice::<PacketProbeOutput>(&out.stdout) else {
        return false;
    };
    let dts_vals: Vec<f64> = parsed
        .packets
        .iter()
        .filter_map(|p| p.dts_time.as_deref()?.parse::<f64>().ok())
        .collect();
    has_non_monotonic_dts(&dts_vals)
}

pub fn spawn_transcode(
    ffmpeg: &Path,
    file_path: &Path,
    tc: &TranscodingConfig,
    meta: &MediaMetadata,
    seek_seconds: u64,
) -> Result<Child, String> {
    let video_w = tc.max_width.max(320);
    let video_h = tc.max_height.max(240);
    let is_8bit = meta.pix_fmt.is_empty()
        || (!meta.pix_fmt.contains("10")
            && !meta.pix_fmt.contains("12")
            && !meta.pix_fmt.contains("16"));
    let within_limit = meta.video_width <= video_w && meta.video_height <= video_h;
    let can_copy_video = !meta.has_timestamp_anomaly
        && meta.has_video
        && ((meta.video_codec == "h264" && is_8bit && within_limit)
            || meta.video_codec == "mpeg2video"
            || (meta.video_codec == "hevc" && tc.copy_hevc));

    let mut cmd = new_hidden_cmd(ffmpeg);
    if seek_seconds > 0 {
        cmd.args(["-ss", &seek_seconds.to_string()]);
    }
    cmd.args(["-threads", "0", "-i"]);
    cmd.arg(file_path);

    if can_copy_video {
        cmd.args(["-c:v", "copy"]);
    } else {
        let scale_expr = format!(
            "scale='min({video_w},iw)':'min({video_h},ih)':force_original_aspect_ratio=decrease"
        );
        cmd.args([
            "-c:v",
            "libx264",
            "-preset",
            if tc.preset.is_empty() { "veryfast" } else { &tc.preset },
            "-crf",
            &tc.crf.to_string(),
            "-pix_fmt",
            "yuv420p",
            "-vf",
            &scale_expr,
        ]);
    }

    cmd.args(["-map", "0:v:0", "-map", "0:a:0?", "-sn"]);
    if seek_seconds > 0 {
        cmd.args(["-avoid_negative_ts", "make_zero"]);
    }
    cmd.args([
        "-c:a",
        "ac3",
        "-b:a",
        "192k",
        "-f",
        "mpegts",
        "-flush_packets",
        "1",
        "-mpegts_flags",
        "+resend_headers",
        "-max_muxing_queue_size",
        "1024",
        "pipe:1",
    ]);

    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_duration_and_parses_npt() {
        assert_eq!(format_duration(3661.25), "01:01:01.250");
        assert_eq!(format_duration(0.0), "");
        assert!((parse_npt("npt=01:02:03.5-") - 3723.5).abs() < 0.01);
        assert!((parse_npt("npt=125.0-500.0") - 125.0).abs() < 0.01);
    }

    #[test]
    fn detects_dts_backward_jump_and_codec_compatibility() {
        assert!(!has_non_monotonic_dts(&[0.0, 0.04, 0.08, 0.12]));
        assert!(has_non_monotonic_dts(&[0.0, 0.12, 0.04, 0.08]));

        let ok_probe = ProbeOutput {
            streams: vec![
                ProbeStream {
                    codec_type: "video".into(),
                    codec_name: "h264".into(),
                    pix_fmt: Some("yuv420p".into()),
                    width: Some(1920),
                    height: Some(1080),
                    has_b_frames: Some(0),
                },
                ProbeStream {
                    codec_type: "audio".into(),
                    codec_name: "aac".into(),
                    pix_fmt: None,
                    width: None,
                    height: None,
                    has_b_frames: None,
                },
            ],
            format: None,
        };
        assert!(is_compatible(&ok_probe, "mp4", false));
        assert!(!is_compatible(&ok_probe, "mp4", true));
    }
}
