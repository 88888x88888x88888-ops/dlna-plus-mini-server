//! UPnP ContentDirectory:1 Browse SOAP builder, DIDL-Lite XML formatting, and PIN navigation.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use std::path::Path;

use crate::config::AppConfig;
use crate::library::MediaLibrary;
use crate::scanner::{ext_lower, get_mime_type, MediaType};
use crate::transcoder::{FfmpegBins, MediaMetadata, MetadataCache};

const DLNA_FLAGS: &str =
    "DLNA.ORG_OP=01;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=21900000000000000000000000000000";
const DLNA_TRANSCODE_FLAGS: &str =
    "DLNA.ORG_OP=10;DLNA.ORG_CI=1;DLNA.ORG_FLAGS=41100000000000000000000000000000";

pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn encode_path(path: &Path) -> String {
    URL_SAFE_NO_PAD.encode(path.to_string_lossy().as_bytes())
}

pub fn decode_path(encoded: &str) -> Option<String> {
    let bytes = URL_SAFE_NO_PAD.decode(encoded.as_bytes()).ok()?;
    String::from_utf8(bytes).ok()
}

fn build_file_url(lan_ip: &str, port: u16, path: &Path) -> String {
    format!("http://{lan_ip}:{port}/dlna/media/{}", encode_path(path))
}

fn container_xml(id: &str, parent_id: &str, title: &str, child_count: usize) -> String {
    format!(
        "<container id=\"{}\" parentID=\"{}\" restricted=\"1\" searchable=\"1\" childCount=\"{}\">\n  <dc:title>{}</dc:title>\n  <upnp:class>object.container.storageFolder</upnp:class>\n</container>",
        xml_escape(id),
        xml_escape(parent_id),
        child_count,
        xml_escape(title)
    )
}

fn item_xml(
    id: &str,
    parent_id: &str,
    title: &str,
    url: &str,
    media_type: MediaType,
    size: u64,
    file_path: &Path,
    meta: Option<&MediaMetadata>,
) -> String {
    let ext = ext_lower(file_path);
    let upnp_class = match media_type {
        MediaType::Video => "object.item.videoItem",
        MediaType::Audio => "object.item.audioItem.musicTrack",
        MediaType::Image => "object.item.imageItem.photo",
    };

    let duration_attr = meta
        .filter(|m| !m.duration_str.is_empty())
        .map(|m| format!(" duration=\"{}\"", m.duration_str))
        .unwrap_or_default();

    let mut res_tags = Vec::new();
    match media_type {
        MediaType::Video => {
            let need_ts = meta.map(|m| !m.is_compatible).unwrap_or(false);
            if need_ts {
                let is_hevc = meta.map(|m| m.video_codec == "hevc").unwrap_or(false);
                let pn = if is_hevc {
                    ""
                } else {
                    "DLNA.ORG_PN=AVC_TS_HD_50_AC3_T;"
                };
                res_tags.push(format!(
                    "<res protocolInfo=\"http-get:*:video/vnd.dlna.mpeg-tts:{pn}{DLNA_TRANSCODE_FLAGS}\"{duration_attr}>{}</res>",
                    xml_escape(&format!("{url}?t=ts"))
                ));
            } else if matches!(ext.as_str(), "mp4" | "m4v" | "mov") {
                res_tags.push(format!(
                    "<res protocolInfo=\"http-get:*:video/mp4:*\"{duration_attr} size=\"{size}\">{}</res>",
                    xml_escape(url)
                ));
                res_tags.push(format!(
                    "<res protocolInfo=\"http-get:*:video/mp4:DLNA.ORG_PN=AVC_MP4_HP_HD_AAC;{DLNA_FLAGS}\"{duration_attr} size=\"{size}\">{}</res>",
                    xml_escape(url)
                ));
                res_tags.push(format!(
                    "<res protocolInfo=\"http-get:*:video/vnd.dlna.mpeg-tts:DLNA.ORG_PN=AVC_TS_HD_50_AC3_T;{DLNA_TRANSCODE_FLAGS}\"{duration_attr}>{}</res>",
                    xml_escape(&format!("{url}?t=ts"))
                ));
            } else if ext == "mkv" {
                res_tags.push(format!(
                    "<res protocolInfo=\"http-get:*:video/x-matroska:*\"{duration_attr} size=\"{size}\">{}</res>",
                    xml_escape(url)
                ));
                res_tags.push(format!(
                    "<res protocolInfo=\"http-get:*:video/x-matroska:DLNA.ORG_PN=MATROSKA;{DLNA_FLAGS}\"{duration_attr} size=\"{size}\">{}</res>",
                    xml_escape(url)
                ));
                res_tags.push(format!(
                    "<res protocolInfo=\"http-get:*:video/vnd.dlna.mpeg-tts:DLNA.ORG_PN=AVC_TS_HD_50_AC3_T;{DLNA_TRANSCODE_FLAGS}\"{duration_attr}>{}</res>",
                    xml_escape(&format!("{url}?t=ts"))
                ));
            } else if ext == "avi" {
                res_tags.push(format!(
                    "<res protocolInfo=\"http-get:*:video/vnd.dlna.mpeg-tts:DLNA.ORG_PN=AVC_TS_HD_50_AC3_T;{DLNA_TRANSCODE_FLAGS}\"{duration_attr}>{}</res>",
                    xml_escape(&format!("{url}?t=ts"))
                ));
                res_tags.push(format!(
                    "<res protocolInfo=\"http-get:*:video/x-msvideo:*\"{duration_attr} size=\"{size}\">{}</res>",
                    xml_escape(url)
                ));
                res_tags.push(format!(
                    "<res protocolInfo=\"http-get:*:video/avi:*\"{duration_attr} size=\"{size}\">{}</res>",
                    xml_escape(url)
                ));
            } else if matches!(ext.as_str(), "mpg" | "mpeg" | "vob") {
                res_tags.push(format!(
                    "<res protocolInfo=\"http-get:*:video/vnd.dlna.mpeg-tts:DLNA.ORG_PN=AVC_TS_HD_50_AC3_T;{DLNA_TRANSCODE_FLAGS}\"{duration_attr}>{}</res>",
                    xml_escape(&format!("{url}?t=ts"))
                ));
                res_tags.push(format!(
                    "<res protocolInfo=\"http-get:*:video/mpeg:DLNA.ORG_PN=MPEG_PS_PAL;{DLNA_FLAGS}\"{duration_attr} size=\"{size}\">{}</res>",
                    xml_escape(url)
                ));
                res_tags.push(format!(
                    "<res protocolInfo=\"http-get:*:video/mpeg:*\"{duration_attr} size=\"{size}\">{}</res>",
                    xml_escape(url)
                ));
            } else if matches!(ext.as_str(), "ts" | "m2ts" | "mts") {
                res_tags.push(format!(
                    "<res protocolInfo=\"http-get:*:video/vnd.dlna.mpeg-tts:*\"{duration_attr} size=\"{size}\">{}</res>",
                    xml_escape(url)
                ));
                res_tags.push(format!(
                    "<res protocolInfo=\"http-get:*:video/vnd.dlna.mpeg-tts:DLNA.ORG_PN=AVC_TS_HD_50_AC3_T;{DLNA_FLAGS}\"{duration_attr} size=\"{size}\">{}</res>",
                    xml_escape(url)
                ));
            } else {
                res_tags.push(format!(
                    "<res protocolInfo=\"http-get:*:video/vnd.dlna.mpeg-tts:DLNA.ORG_PN=AVC_TS_HD_50_AC3_T;{DLNA_TRANSCODE_FLAGS}\"{duration_attr}>{}</res>",
                    xml_escape(&format!("{url}?t=ts"))
                ));
            }
        }
        MediaType::Audio => {
            if ext == "mp3" {
                res_tags.push(format!(
                    "<res protocolInfo=\"http-get:*:audio/mpeg:DLNA.ORG_PN=MP3;{DLNA_FLAGS}\"{duration_attr} size=\"{size}\">{}</res>",
                    xml_escape(url)
                ));
                res_tags.push(format!(
                    "<res protocolInfo=\"http-get:*:audio/mpeg:*\"{duration_attr} size=\"{size}\">{}</res>",
                    xml_escape(url)
                ));
            } else if ext == "wav" {
                res_tags.push(format!(
                    "<res protocolInfo=\"http-get:*:audio/L16:DLNA.ORG_PN=LPCM;{DLNA_FLAGS}\"{duration_attr} size=\"{size}\">{}</res>",
                    xml_escape(url)
                ));
            } else {
                res_tags.push(format!(
                    "<res protocolInfo=\"http-get:*:audio/mpeg:*\"{duration_attr} size=\"{size}\">{}</res>",
                    xml_escape(url)
                ));
            }
        }
        MediaType::Image => {
            let mime = get_mime_type(file_path);
            res_tags.push(format!(
                "<res protocolInfo=\"http-get:*:{mime}:DLNA.ORG_PN=JPEG_MED;DLNA.ORG_FLAGS=00f00000000000000000000000000000\" size=\"{size}\">{}</res>",
                xml_escape(url)
            ));
        }
    }

    format!(
        "<item id=\"{}\" parentID=\"{}\" restricted=\"1\">\n  <dc:title>{}</dc:title>\n  <upnp:class>{upnp_class}</upnp:class>\n  {}\n</item>",
        xml_escape(id),
        xml_escape(parent_id),
        xml_escape(title),
        res_tags.join("\n  ")
    )
}

fn wrap_didl(inner: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\"\n           xmlns:dc=\"http://purl.org/dc/elements/1.1/\"\n           xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\"\n           xmlns:dlna=\"urn:schemas-dlna-org:metadata-1-0/\">\n{inner}\n</DIDL-Lite>"
    )
}

fn soap_response(didl: &str, returned: usize, total: usize, update_id: u64) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\"\n            s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\">\n<s:Body>\n<u:BrowseResponse xmlns:u=\"urn:schemas-upnp-org:service:ContentDirectory:1\">\n  <Result>{}</Result>\n  <NumberReturned>{returned}</NumberReturned>\n  <TotalMatches>{total}</TotalMatches>\n  <UpdateID>{update_id}</UpdateID>\n</u:BrowseResponse>\n</s:Body>\n</s:Envelope>",
        xml_escape(didl)
    )
}

fn slice_vec<T>(mut items: Vec<T>, start_index: usize, requested_count: usize) -> (Vec<T>, usize) {
    let total = items.len();
    if start_index >= total {
        return (Vec::new(), total);
    }
    let end = if requested_count > 0 {
        (start_index + requested_count).min(total)
    } else {
        total
    };
    let sliced = items.drain(start_index..end).collect();
    (sliced, total)
}

pub fn handle_browse(
    object_id: &str,
    start_index: usize,
    requested_count: usize,
    port: u16,
    lan_ip: &str,
    cfg: &AppConfig,
    lib: &MediaLibrary,
    meta_cache: &MetadataCache,
    bins: &FfmpegBins,
) -> String {
    let uid = lib.update_id();
    let folders: Vec<_> = cfg.folders.iter().filter(|f| f.enabled).collect();

    if object_id == "0" {
        let mut items = Vec::new();
        let mut pin_items = Vec::new();
        for f in &folders {
            let has_pin = f.pin.as_deref().map(|p| !p.is_empty()).unwrap_or(false);
            if has_pin && f.pin_mode == "hidden" {
                pin_items.push(container_xml(&format!("pin_entry:{}:", f.id), "0", &f.name, 10));
            } else {
                items.push(container_xml(&format!("folder:{}", f.id), "0", &f.name, 1));
            }
        }
        items.extend(pin_items);
        let (sliced, total) = slice_vec(items, start_index, requested_count);
        let ret = sliced.len();
        return soap_response(&wrap_didl(&sliced.join("\n")), ret, total, uid);
    }

    if let Some(rest) = object_id.strip_prefix("pin_entry:") {
        let mut parts = rest.splitn(2, ':');
        let folder_id = parts.next().unwrap_or("");
        let digits = parts.next().unwrap_or("");
        let Some(folder) = folders.iter().find(|f| f.id == folder_id) else {
            return soap_response(&wrap_didl(""), 0, 0, uid);
        };
        let pin = folder.pin.as_deref().unwrap_or("");
        if !pin.is_empty() && digits == pin {
            return browse_path(
                Path::new(&folder.path),
                object_id,
                start_index,
                requested_count,
                port,
                lan_ip,
                lib,
                meta_cache,
                bins,
            );
        }

        let mut items = Vec::new();
        if digits.len() < pin.len() {
            for d in 0..=9 {
                let next_id = format!("pin_entry:{folder_id}:{digits}{d}");
                items.push(container_xml(&next_id, object_id, &d.to_string(), 0));
            }
            if !digits.is_empty() {
                let back_digits = &digits[..digits.len() - 1];
                let back_id = format!("pin_entry:{folder_id}:{back_digits}");
                items.push(container_xml(&back_id, object_id, "<- Delete last digit", 0));
            }
        } else {
            let retry_id = format!("pin_entry:{folder_id}:");
            items.push(container_xml(&retry_id, object_id, "Wrong PIN — Retry", 0));
        }

        let (sliced, total) = slice_vec(items, start_index, requested_count);
        let ret = sliced.len();
        return soap_response(&wrap_didl(&sliced.join("\n")), ret, total, uid);
    }

    if let Some(folder_id) = object_id.strip_prefix("folder:") {
        let Some(folder) = folders.iter().find(|f| f.id == folder_id) else {
            return soap_response(&wrap_didl(""), 0, 0, uid);
        };
        let has_pin = folder.pin.as_deref().map(|p| !p.is_empty()).unwrap_or(false);
        if has_pin && folder.pin_mode == "prompt" {
            let pin_entry_id = format!("pin_entry:{}:", folder.id);
            let xml = container_xml(&pin_entry_id, object_id, "Enter PIN to unlock", 10);
            return soap_response(&wrap_didl(&xml), 1, 1, uid);
        }
        return browse_path(
            Path::new(&folder.path),
            object_id,
            start_index,
            requested_count,
            port,
            lan_ip,
            lib,
            meta_cache,
            bins,
        );
    }

    if let Some(encoded) = object_id.strip_prefix("path:") {
        if let Some(fs_path) = decode_path(encoded) {
            return browse_path(
                Path::new(&fs_path),
                object_id,
                start_index,
                requested_count,
                port,
                lan_ip,
                lib,
                meta_cache,
                bins,
            );
        }
    }

    soap_response(&wrap_didl(""), 0, 0, uid)
}

fn browse_path(
    dir_path: &Path,
    parent_id: &str,
    start_index: usize,
    requested_count: usize,
    port: u16,
    lan_ip: &str,
    lib: &MediaLibrary,
    meta_cache: &MetadataCache,
    bins: &FfmpegBins,
) -> String {
    let uid = lib.update_id();
    let listing = lib.get_dir(dir_path);

    enum Entry {
        Folder { name: String, path: std::path::PathBuf },
        File { name: String, path: std::path::PathBuf, media_type: MediaType, size: u64 },
    }

    let mut entries = Vec::new();
    for f in listing.folders {
        if lib.has_media_recursive(&f.path, 0) {
            entries.push(Entry::Folder { name: f.name, path: f.path });
        }
    }
    let child_count_hint = entries.len() + listing.files.len();
    for f in listing.files {
        entries.push(Entry::File {
            name: f.name,
            path: f.path,
            media_type: f.media_type,
            size: f.size,
        });
    }

    let (sliced, total) = slice_vec(entries, start_index, requested_count);
    let mut items = Vec::with_capacity(sliced.len());
    for entry in sliced {
        match entry {
            Entry::Folder { name, path } => {
                let cid = format!("path:{}", encode_path(&path));
                items.push(container_xml(&cid, parent_id, &name, child_count_hint));
            }
            Entry::File { name, path, media_type, size } => {
                let fid = format!("file:{}", encode_path(&path));
                let url = build_file_url(lan_ip, port, &path);
                let meta = if media_type == MediaType::Video {
                    Some(meta_cache.get_or_probe(&path, bins.ffprobe.as_deref()))
                } else {
                    None
                };
                items.push(item_xml(
                    &fid,
                    parent_id,
                    &name,
                    &url,
                    media_type,
                    size,
                    &path,
                    meta.as_ref(),
                ));
            }
        }
    }
    let ret = items.len();
    soap_response(&wrap_didl(&items.join("\n")), ret, total, uid)
}

pub fn extract_soap_tag(xml: &str, tag_name: &str) -> Option<String> {
    for prefix in ["", "u:", "s:"] {
        let open_exact = format!("<{prefix}{tag_name}>");
        let close = format!("</{prefix}{tag_name}>");
        if let Some(s) = xml.find(&open_exact) {
            let after = &xml[s + open_exact.len()..];
            if let Some(e) = after.find(&close) {
                return Some(after[..e].trim().to_string());
            }
        }
        let open_attr = format!("<{prefix}{tag_name} ");
        if let Some(s) = xml.find(&open_attr) {
            let after_open = &xml[s..];
            if let Some(gt) = after_open.find('>') {
                let inner = &after_open[gt + 1..];
                if let Some(e) = inner.find(&close) {
                    return Some(inner[..e].trim().to_string());
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::FolderEntry;

    #[test]
    fn generates_root_and_pin_browse_didl() {
        let mut cfg = AppConfig::default();
        cfg.folders.push(FolderEntry {
            id: "pub".into(),
            name: "Movies".into(),
            path: "C:\\nonexistent".into(),
            pin: None,
            pin_mode: "hidden".into(),
            enabled: true,
        });
        cfg.folders.push(FolderEntry {
            id: "sec".into(),
            name: "Private".into(),
            path: "C:\\nonexistent2".into(),
            pin: Some("12".into()),
            pin_mode: "hidden".into(),
            enabled: true,
        });

        let lib = MediaLibrary::new();
        let cache = MetadataCache::new();
        let bins = FfmpegBins::default();

        let root = handle_browse("0", 0, 0, 8200, "192.168.1.10", &cfg, &lib, &cache, &bins);
        assert!(root.contains("folder:pub"));
        assert!(root.contains("pin_entry:sec:"));
        assert!(root.contains("<NumberReturned>2</NumberReturned>"));

        let pin_step = handle_browse("pin_entry:sec:1", 0, 0, 8200, "192.168.1.10", &cfg, &lib, &cache, &bins);
        assert!(pin_step.contains("pin_entry:sec:12"));
        assert!(pin_step.contains("pin_entry:sec:"));
    }

    #[test]
    fn extracts_soap_fields() {
        let soap = r#"<s:Envelope><s:Body><u:Browse><ObjectID>0</ObjectID><StartingIndex>5</StartingIndex><RequestedCount>20</RequestedCount></u:Browse></s:Body></s:Envelope>"#;
        assert_eq!(extract_soap_tag(soap, "ObjectID").as_deref(), Some("0"));
        assert_eq!(extract_soap_tag(soap, "StartingIndex").as_deref(), Some("5"));
        assert_eq!(extract_soap_tag(soap, "RequestedCount").as_deref(), Some("20"));
    }
}
