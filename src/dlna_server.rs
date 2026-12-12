//! Multi-threaded HTTP/DLNA server on port 8200: description.xml, SOAP Control,
//! Range byte-seeking with read-ahead buffering, and live FFmpeg MPEG-TS transcoding.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::config::AppConfig;
use crate::content_directory::{decode_path, extract_soap_tag, handle_browse, xml_escape};
use crate::http_util::{is_path_allowed, parse_byte_range, read_http_request, write_response, ByteRange, HttpRequest};
use crate::icon::render_dlna_icon_png;
use crate::library::MediaLibrary;
use crate::scanner::{get_media_type, get_mime_type, MediaType};
use crate::transcoder::{format_duration, parse_npt, spawn_transcode, FfmpegBins, MetadataCache};

const READ_CHUNK: usize = 512 * 1024;

#[derive(Clone, Debug, Serialize)]
pub struct RequestLogEntry {
    pub ts: String,
    pub method: String,
    pub path: String,
    pub status: u16,
    pub ip: String,
    pub ms: u64,
}

pub struct DlnaContext {
    pub cfg: RwLock<AppConfig>,
    pub library: Arc<MediaLibrary>,
    pub meta_cache: Arc<MetadataCache>,
    pub bins: RwLock<FfmpegBins>,
    pub lan_ip: Arc<RwLock<String>>,
    pub dlna_running: Arc<AtomicBool>,
    pub logs: Mutex<Vec<RequestLogEntry>>,
    pub icon_png: Vec<u8>,
}

impl DlnaContext {
    pub fn push_log(&self, entry: RequestLogEntry) {
        let mut g = self.logs.lock().unwrap();
        g.insert(0, entry);
        if g.len() > 300 {
            g.truncate(300);
        }
    }
}

fn now_hms() -> String {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SysTime {
            y: u16,
            m: u16,
            dow: u16,
            d: u16,
            hh: u16,
            mm: u16,
            ss: u16,
            ms: u16,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetLocalTime(lp: *mut SysTime);
        }
        let mut st = SysTime {
            y: 0,
            m: 0,
            dow: 0,
            d: 0,
            hh: 0,
            mm: 0,
            ss: 0,
            ms: 0,
        };
        unsafe { GetLocalTime(&mut st) };
        format!("{:02}:{:02}:{:02}", st.hh, st.mm, st.ss)
    }
    #[cfg(not(windows))]
    {
        "00:00:00".to_string()
    }
}

pub fn spawn_dlna_server(
    host: String,
    port: u16,
    ctx: Arc<DlnaContext>,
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
    let listener = bound.ok_or_else(|| format!("DLNA bind {bind_addr}: {last_err}"))?;
    let _ = listener.set_nonblocking(true);

    thread::spawn(move || {
        while !shutdown.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, addr)) => {
                    let c = Arc::clone(&ctx);
                    let peer_ip = addr.ip().to_string();
                    thread::spawn(move || handle_connection(stream, peer_ip, port, c));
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

fn handle_connection(mut stream: TcpStream, peer_ip: String, port: u16, ctx: Arc<DlnaContext>) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let started = Instant::now();

    let Some(req) = read_http_request(&mut stream) else {
        return;
    };

    let running = ctx.dlna_running.load(Ordering::Relaxed);
    if !running && !req.path.ends_with("description.xml") {
        write_response(&mut stream, 503, "Service Unavailable", &[], b"DLNA server paused", false);
        ctx.push_log(RequestLogEntry {
            ts: now_hms(),
            method: req.method,
            path: req.path,
            status: 503,
            ip: peer_ip,
            ms: started.elapsed().as_millis() as u64,
        });
        return;
    }

    let status = dispatch_dlna(&mut stream, &req, port, &ctx);
    ctx.push_log(RequestLogEntry {
        ts: now_hms(),
        method: req.method,
        path: req.path,
        status,
        ip: peer_ip,
        ms: started.elapsed().as_millis() as u64,
    });
}

fn dispatch_dlna(stream: &mut TcpStream, req: &HttpRequest, port: u16, ctx: &DlnaContext) -> u16 {
    let head = req.method == "HEAD";
    match req.path.as_str() {
        "/dlna/description.xml" => {
            let cfg = ctx.cfg.read().unwrap();
            let xml = build_description_xml(&cfg.uuid, &cfg.server.name);
            write_response(
                stream,
                200,
                "OK",
                &[("Content-Type", "text/xml; charset=utf-8")],
                xml.as_bytes(),
                head,
            );
            200
        }
        "/dlna/icon.png" | "/dlna/icon.jpg" => {
            write_response(
                stream,
                200,
                "OK",
                &[("Content-Type", "image/png")],
                &ctx.icon_png,
                head,
            );
            200
        }
        "/dlna/content-directory.xml" => {
            write_response(
                stream,
                200,
                "OK",
                &[("Content-Type", "text/xml; charset=utf-8")],
                CONTENT_DIRECTORY_SCPD.as_bytes(),
                head,
            );
            200
        }
        "/dlna/connection-manager.xml" => {
            write_response(
                stream,
                200,
                "OK",
                &[("Content-Type", "text/xml; charset=utf-8")],
                CONNECTION_MANAGER_SCPD.as_bytes(),
                head,
            );
            200
        }
        "/dlna/control/ContentDirectory" if req.method == "POST" => {
            let body_str = String::from_utf8_lossy(&req.body);
            let soap_action = req.header("soapaction").unwrap_or("");
            if soap_action.contains("GetSystemUpdateID") || body_str.contains("GetSystemUpdateID") {
                let uid = ctx.library.update_id();
                let resp = format!(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:GetSystemUpdateIDResponse xmlns:u=\"urn:schemas-upnp-org:service:ContentDirectory:1\"><Id>{uid}</Id></u:GetSystemUpdateIDResponse></s:Body></s:Envelope>"
                );
                write_response(
                    stream,
                    200,
                    "OK",
                    &[("Content-Type", "text/xml; charset=utf-8")],
                    resp.as_bytes(),
                    false,
                );
                return 200;
            }
            if body_str.contains("Browse") {
                let object_id = extract_soap_tag(&body_str, "ObjectID").unwrap_or_else(|| "0".into());
                let start_idx = extract_soap_tag(&body_str, "StartingIndex")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(0);
                let req_count = extract_soap_tag(&body_str, "RequestedCount")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(0);
                let cfg = ctx.cfg.read().unwrap().clone();
                let bins = ctx.bins.read().unwrap().clone();
                let lan_ip = ctx.lan_ip.read().unwrap().clone();
                let resp = handle_browse(
                    &object_id,
                    start_idx,
                    req_count,
                    port,
                    &lan_ip,
                    &cfg,
                    &ctx.library,
                    &ctx.meta_cache,
                    &bins,
                );
                write_response(
                    stream,
                    200,
                    "OK",
                    &[("Content-Type", "text/xml; charset=utf-8")],
                    resp.as_bytes(),
                    false,
                );
                return 200;
            }
            write_response(
                stream,
                200,
                "OK",
                &[("Content-Type", "text/xml; charset=utf-8")],
                EMPTY_ACTION_RESP.as_bytes(),
                false,
            );
            200
        }
        "/dlna/control/ConnectionManager" if req.method == "POST" => {
            write_response(
                stream,
                200,
                "OK",
                &[("Content-Type", "text/xml; charset=utf-8")],
                PROTOCOL_INFO_RESP.as_bytes(),
                false,
            );
            200
        }
        "/dlna/events/ContentDirectory" | "/dlna/events/ConnectionManager" => {
            write_response(stream, 200, "OK", &[], b"", false);
            200
        }
        p if p.starts_with("/dlna/media/") => handle_media(stream, req, ctx),
        _ => {
            write_response(stream, 404, "Not Found", &[], b"Not Found", head);
            404
        }
    }
}

fn handle_media(stream: &mut TcpStream, req: &HttpRequest, ctx: &DlnaContext) -> u16 {
    if req.method != "GET" && req.method != "HEAD" {
        write_response(stream, 405, "Method Not Allowed", &[], b"", false);
        return 405;
    }
    let head = req.method == "HEAD";
    let encoded = req.path.trim_start_matches("/dlna/media/");
    let Some(decoded_str) = decode_path(encoded) else {
        write_response(stream, 400, "Bad Request", &[], b"Bad path", head);
        return 400;
    };
    let file_path = Path::new(&decoded_str);
    let cfg = ctx.cfg.read().unwrap().clone();
    if !file_path.is_file() || !is_path_allowed(file_path, &cfg.folders) {
        write_response(stream, 404, "Not Found", &[], b"File not found", head);
        return 404;
    }

    let Some(media_type) = get_media_type(file_path) else {
        write_response(stream, 404, "Not Found", &[], b"Unsupported media", head);
        return 404;
    };
    let Ok(f_meta) = std::fs::metadata(file_path) else {
        write_response(stream, 404, "Not Found", &[], b"Not found", head);
        return 404;
    };
    let file_size = f_meta.len();

    if media_type == MediaType::Image {
        let mime = get_mime_type(file_path);
        let len_s = file_size.to_string();
        let hdr = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {len_s}\r\ntransferMode.dlna.org: Interactive\r\ncontentFeatures.dlna.org: DLNA.ORG_PN=JPEG_MED;DLNA.ORG_FLAGS=00f00000000000000000000000000000\r\nConnection: close\r\n\r\n"
        );
        let _ = stream.write_all(hdr.as_bytes());
        if !head {
            if let Ok(mut f) = File::open(file_path) {
                stream_file_range(&mut f, stream, 0, file_size);
            }
        }
        return 200;
    }

    let bins = ctx.bins.read().unwrap().clone();
    let meta = ctx.meta_cache.get_or_probe(file_path, bins.ffprobe.as_deref());
    let force_ts = matches!(req.query.get("t").map(|s| s.as_str()), Some("ts" | "1"));
    let mut need_transcode = force_ts;
    if !need_transcode && cfg.transcoding.enabled && media_type == MediaType::Video {
        need_transcode = !meta.is_compatible;
    }

    if need_transcode && cfg.transcoding.enabled {
        if let Some(ref ffmpeg) = bins.ffmpeg {
            let time_seek = req
                .header("timeseekrange.dlna.org")
                .or_else(|| req.header("timeseekrange"));
            let range_hdr = req.header("range");
            let mut seek_secs = if let Some(ts) = time_seek {
                parse_npt(ts)
            } else if let Some(rh) = range_hdr.filter(|r| r.contains("npt=")) {
                parse_npt(rh)
            } else {
                0.0
            };

            if seek_secs <= 0.0 && file_size > 0 && meta.duration_secs > 0.0 {
                if let Some(rh) = range_hdr.filter(|r| r.starts_with("bytes=")) {
                    if let Some(ByteRange::Ok(start, _)) = parse_byte_range(rh, file_size) {
                        seek_secs = (start as f64 / file_size as f64) * meta.duration_secs;
                    }
                }
            }
            if meta.duration_secs > 0.0 && seek_secs >= meta.duration_secs {
                seek_secs = (meta.duration_secs - 2.0).max(0.0);
            }
            let seek_u64 = seek_secs.max(0.0).floor() as u64;

            let out_is_hevc = meta.video_codec == "hevc" && cfg.transcoding.copy_hevc;
            let pn_part = if out_is_hevc {
                ""
            } else {
                "DLNA.ORG_PN=AVC_TS_HD_50_AC3_T;"
            };
            let mut hdr = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: video/vnd.dlna.mpeg-tts\r\ntransferMode.dlna.org: Streaming\r\ncontentFeatures.dlna.org: {pn_part}DLNA.ORG_OP=10;DLNA.ORG_CI=1;DLNA.ORG_FLAGS=41100000000000000000000000000000\r\nRealTimeInfo.dlna.org: DLNA.ORG_TLR=0\r\nConnection: close\r\n"
            );
            if (time_seek.is_some() || seek_u64 > 0) && meta.duration_secs > 0.0 {
                let npt_s = format_duration(seek_u64 as f64);
                let npt_t = format_duration(meta.duration_secs);
                hdr.push_str(&format!("TimeSeekRange.dlna.org: npt={npt_s}-{npt_t}/{npt_t}\r\n"));
                hdr.push_str(&format!("X-Seek-Range: npt={npt_s}-{npt_t}/{npt_t}\r\n"));
            }
            hdr.push_str("\r\n");
            let _ = stream.write_all(hdr.as_bytes());
            if head {
                return 200;
            }

            if let Ok(mut child) = spawn_transcode(ffmpeg, file_path, &cfg.transcoding, &meta, seek_u64) {
                if let Some(mut stdout) = child.stdout.take() {
                    let mut buf = vec![0u8; 64 * 1024];
                    loop {
                        match stdout.read(&mut buf) {
                            Ok(0) => break,
                            Ok(n) => {
                                if stream.write_all(&buf[..n]).is_err() {
                                    break;
                                }
                            }
                            Err(_) => break,
                        }
                    }
                }
                let _ = child.kill();
                let _ = child.wait();
            }
            return 200;
        }
    }

    // Direct streaming with HTTP 206 byte range support
    let ext = crate::scanner::ext_lower(file_path);
    let (mime_type, dlna_pn) = match ext.as_str() {
        "mp4" | "m4v" | "mov" => ("video/mp4", Some("AVC_MP4_HP_HD_AAC")),
        "avi" => ("video/x-msvideo", Some("AVI")),
        "mpg" | "mpeg" | "vob" => ("video/mpeg", Some("MPEG_PS_PAL")),
        "ts" | "m2ts" | "mts" => ("video/vnd.dlna.mpeg-tts", Some("AVC_TS_MP_HD_AC3_ISO")),
        "mkv" => ("video/x-matroska", Some("MATROSKA")),
        "mp3" => ("audio/mpeg", Some("MP3")),
        _ => (get_mime_type(file_path), None),
    };
    let pn_part = dlna_pn.map(|p| format!("DLNA.ORG_PN={p};")).unwrap_or_default();
    let features = format!(
        "{pn_part}DLNA.ORG_OP=01;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=21900000000000000000000000000000"
    );

    if let Some(range_val) = req.header("range") {
        match parse_byte_range(range_val, file_size) {
            Some(ByteRange::Ok(start, end)) => {
                let chunk_len = end - start + 1;
                let hdr = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Type: {mime_type}\r\nContent-Length: {chunk_len}\r\nContent-Range: bytes {start}-{end}/{file_size}\r\nAccept-Ranges: bytes\r\ntransferMode.dlna.org: Streaming\r\ncontentFeatures.dlna.org: {features}\r\nRealTimeInfo.dlna.org: DLNA.ORG_TLR=0\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(hdr.as_bytes());
                if !head {
                    if let Ok(mut f) = File::open(file_path) {
                        stream_file_range(&mut f, stream, start, chunk_len);
                    }
                }
                206
            }
            _ => {
                let cr = format!("bytes */{file_size}");
                write_response(stream, 416, "Range Not Satisfiable", &[("Content-Range", &cr)], b"", head);
                416
            }
        }
    } else {
        let hdr = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {mime_type}\r\nContent-Length: {file_size}\r\nAccept-Ranges: bytes\r\ntransferMode.dlna.org: Streaming\r\ncontentFeatures.dlna.org: {features}\r\nRealTimeInfo.dlna.org: DLNA.ORG_TLR=0\r\nConnection: close\r\n\r\n"
        );
        let _ = stream.write_all(hdr.as_bytes());
        if !head {
            if let Ok(mut f) = File::open(file_path) {
                stream_file_range(&mut f, stream, 0, file_size);
            }
        }
        200
    }
}

fn stream_file_range(file: &mut File, stream: &mut TcpStream, start: u64, mut remaining: u64) {
    if file.seek(SeekFrom::Start(start)).is_err() {
        return;
    }
    let mut buf = vec![0u8; READ_CHUNK];
    while remaining > 0 {
        let to_read = (remaining as usize).min(buf.len());
        match file.read(&mut buf[..to_read]) {
            Ok(0) => break,
            Ok(n) => {
                if stream.write_all(&buf[..n]).is_err() {
                    break;
                }
                remaining -= n as u64;
            }
            Err(_) => break,
        }
    }
}

pub fn build_description_xml(uuid: &str, name: &str) -> String {
    let safe_name = xml_escape(name);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<root xmlns=\"urn:schemas-upnp-org:device-1-0\"
      xmlns:dlna=\"urn:schemas-dlna-org:device-1-0\"
      xmlns:sec=\"http://www.sec.co.kr/dlna\">
  <specVersion><major>1</major><minor>0</minor></specVersion>
  <device>
    <deviceType>urn:schemas-upnp-org:device:MediaServer:1</deviceType>
    <friendlyName>{safe_name}</friendlyName>
    <manufacturer>88</manufacturer>
    <manufacturerURL>https://github.com/88888x88888x88888-ops/dlna-plus-mini-server</manufacturerURL>
    <modelDescription>DLNA+ mini-server</modelDescription>
    <modelName>DLNAPlusMiniServer</modelName>
    <modelNumber>1.0</modelNumber>
    <modelURL>https://github.com/88888x88888x88888-ops/dlna-plus-mini-server</modelURL>
    <serialNumber>00000001</serialNumber>
    <UDN>{uuid}</UDN>
    <dlna:X_DLNADOC>DMS-1.50</dlna:X_DLNADOC>
    <dlna:X_DLNACAP></dlna:X_DLNACAP>
    <presentationURL>/</presentationURL>
    <iconList>
      <icon>
        <mimetype>image/png</mimetype>
        <width>48</width><height>48</height><depth>32</depth>
        <url>/dlna/icon.png</url>
      </icon>
    </iconList>
    <serviceList>
      <service>
        <serviceType>urn:schemas-upnp-org:service:ContentDirectory:1</serviceType>
        <serviceId>urn:upnp-org:serviceId:ContentDirectory</serviceId>
        <SCPDURL>/dlna/content-directory.xml</SCPDURL>
        <controlURL>/dlna/control/ContentDirectory</controlURL>
        <eventSubURL>/dlna/events/ContentDirectory</eventSubURL>
      </service>
      <service>
        <serviceType>urn:schemas-upnp-org:service:ConnectionManager:1</serviceType>
        <serviceId>urn:upnp-org:serviceId:ConnectionManager</serviceId>
        <SCPDURL>/dlna/connection-manager.xml</SCPDURL>
        <controlURL>/dlna/control/ConnectionManager</controlURL>
        <eventSubURL>/dlna/events/ConnectionManager</eventSubURL>
      </service>
    </serviceList>
  </device>
</root>"
    )
}

const EMPTY_ACTION_RESP: &str = "<?xml version=\"1.0\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\"><s:Body></s:Body></s:Envelope>";
const PROTOCOL_INFO_RESP: &str = "<?xml version=\"1.0\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\"><s:Body><u:GetProtocolInfoResponse xmlns:u=\"urn:schemas-upnp-org:service:ConnectionManager:1\"><Source>http-get:*:video/mp4:*,http-get:*:video/x-matroska:*,http-get:*:video/x-msvideo:*,http-get:*:audio/mpeg:*,http-get:*:audio/aac:*,http-get:*:image/jpeg:*</Source><Sink></Sink></u:GetProtocolInfoResponse></s:Body></s:Envelope>";

const CONTENT_DIRECTORY_SCPD: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<scpd xmlns="urn:schemas-upnp-org:service-1-0">
  <specVersion><major>1</major><minor>0</minor></specVersion>
  <actionList>
    <action><name>Browse</name>
      <argumentList>
        <argument><name>ObjectID</name><direction>in</direction><relatedStateVariable>A_ARG_TYPE_ObjectID</relatedStateVariable></argument>
        <argument><name>BrowseFlag</name><direction>in</direction><relatedStateVariable>A_ARG_TYPE_BrowseFlag</relatedStateVariable></argument>
        <argument><name>Filter</name><direction>in</direction><relatedStateVariable>A_ARG_TYPE_Filter</relatedStateVariable></argument>
        <argument><name>StartingIndex</name><direction>in</direction><relatedStateVariable>A_ARG_TYPE_Index</relatedStateVariable></argument>
        <argument><name>RequestedCount</name><direction>in</direction><relatedStateVariable>A_ARG_TYPE_Count</relatedStateVariable></argument>
        <argument><name>SortCriteria</name><direction>in</direction><relatedStateVariable>A_ARG_TYPE_SortCriteria</relatedStateVariable></argument>
        <argument><name>Result</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_Result</relatedStateVariable></argument>
        <argument><name>NumberReturned</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_Count</relatedStateVariable></argument>
        <argument><name>TotalMatches</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_Count</relatedStateVariable></argument>
        <argument><name>UpdateID</name><direction>out</direction><relatedStateVariable>A_ARG_TYPE_UpdateID</relatedStateVariable></argument>
      </argumentList>
    </action>
    <action><name>GetSystemUpdateID</name>
      <argumentList><argument><name>Id</name><direction>out</direction><relatedStateVariable>SystemUpdateID</relatedStateVariable></argument></argumentList>
    </action>
  </actionList>
  <serviceStateTable>
    <stateVariable sendEvents="no"><name>A_ARG_TYPE_ObjectID</name><dataType>string</dataType></stateVariable>
    <stateVariable sendEvents="no"><name>A_ARG_TYPE_Result</name><dataType>string</dataType></stateVariable>
    <stateVariable sendEvents="no"><name>A_ARG_TYPE_BrowseFlag</name><dataType>string</dataType></stateVariable>
    <stateVariable sendEvents="no"><name>A_ARG_TYPE_Filter</name><dataType>string</dataType></stateVariable>
    <stateVariable sendEvents="no"><name>A_ARG_TYPE_SortCriteria</name><dataType>string</dataType></stateVariable>
    <stateVariable sendEvents="no"><name>A_ARG_TYPE_Index</name><dataType>ui4</dataType></stateVariable>
    <stateVariable sendEvents="no"><name>A_ARG_TYPE_Count</name><dataType>ui4</dataType></stateVariable>
    <stateVariable sendEvents="no"><name>A_ARG_TYPE_UpdateID</name><dataType>ui4</dataType></stateVariable>
    <stateVariable sendEvents="yes"><name>SystemUpdateID</name><dataType>ui4</dataType></stateVariable>
  </serviceStateTable>
</scpd>"#;

const CONNECTION_MANAGER_SCPD: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<scpd xmlns="urn:schemas-upnp-org:service-1-0">
  <specVersion><major>1</major><minor>0</minor></specVersion>
  <actionList>
    <action><name>GetProtocolInfo</name>
      <argumentList>
        <argument><name>Source</name><direction>out</direction><relatedStateVariable>SourceProtocolInfo</relatedStateVariable></argument>
        <argument><name>Sink</name><direction>out</direction><relatedStateVariable>SinkProtocolInfo</relatedStateVariable></argument>
      </argumentList>
    </action>
  </actionList>
  <serviceStateTable>
    <stateVariable sendEvents="yes"><name>SourceProtocolInfo</name><dataType>string</dataType></stateVariable>
    <stateVariable sendEvents="yes"><name>SinkProtocolInfo</name><dataType>string</dataType></stateVariable>
  </serviceStateTable>
</scpd>"#;

#[allow(dead_code)]
pub fn default_dlna_icon_png() -> Vec<u8> {
    render_dlna_icon_png()
}
