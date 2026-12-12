//! Supported media extension classification and MIME type mapping.

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaType {
    Video,
    Audio,
    Image,
}

pub const VIDEO_EXTS: &[&str] = &[
    "mp4", "mkv", "avi", "mov", "wmv", "m4v", "ts", "mpg", "mpeg", "flv", "webm", "3gp", "divx",
    "xvid",
];

pub const AUDIO_EXTS: &[&str] = &[
    "mp3", "flac", "aac", "ogg", "wav", "wma", "m4a", "opus", "ape", "alac",
];

pub const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "gif", "bmp", "webp"];

pub fn ext_lower(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default()
}

pub fn get_media_type(path: &Path) -> Option<MediaType> {
    let ext = ext_lower(path);
    if VIDEO_EXTS.contains(&ext.as_str()) {
        Some(MediaType::Video)
    } else if AUDIO_EXTS.contains(&ext.as_str()) {
        Some(MediaType::Audio)
    } else if IMAGE_EXTS.contains(&ext.as_str()) {
        Some(MediaType::Image)
    } else {
        None
    }
}

pub fn get_mime_type(path: &Path) -> &'static str {
    match ext_lower(path).as_str() {
        "mp4" | "m4v" => "video/mp4",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "mov" => "video/quicktime",
        "wmv" => "video/x-ms-wmv",
        "ts" | "m2ts" | "mts" => "video/vnd.dlna.mpeg-tts",
        "mpg" | "mpeg" | "vob" => "video/mpeg",
        "flv" => "video/x-flv",
        "webm" => "video/webm",
        "3gp" => "video/3gpp",
        "divx" | "xvid" => "video/x-msvideo",
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "aac" | "m4a" => "audio/mp4",
        "ogg" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "wma" => "audio/x-ms-wma",
        "ape" | "alac" => "audio/mpeg",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_media_and_mimes() {
        assert_eq!(get_media_type(Path::new("movie.MKV")), Some(MediaType::Video));
        assert_eq!(get_media_type(Path::new("song.flac")), Some(MediaType::Audio));
        assert_eq!(get_media_type(Path::new("pic.JPG")), Some(MediaType::Image));
        assert_eq!(get_media_type(Path::new("notes.txt")), None);
        assert_eq!(get_mime_type(Path::new("movie.mkv")), "video/x-matroska");
        assert_eq!(get_mime_type(Path::new("pic.jpg")), "image/jpeg");
    }
}
