//! Lightweight HTTP/1.1 parser, response builders, Range parser, and path safety checks.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};

use crate::config::FolderEntry;

#[derive(Debug, Clone)]
pub struct HttpRequest {
    pub method: String,
    pub path: String,
    pub query: HashMap<String, String>,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl HttpRequest {
    pub fn header(&self, key: &str) -> Option<&str> {
        self.headers
            .get(&key.to_ascii_lowercase())
            .map(|s| s.as_str())
    }
}

pub fn read_http_request(stream: &mut TcpStream) -> Option<HttpRequest> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut first_line = String::new();
    if reader.read_line(&mut first_line).ok()? == 0 {
        return None;
    }
    let parts: Vec<&str> = first_line.trim_end().split_whitespace().collect();
    if parts.len() < 2 {
        return None;
    }
    let method = parts[0].to_ascii_uppercase();
    let raw_target = parts[1];
    let (path_raw, query_raw) = match raw_target.split_once('?') {
        Some((p, q)) => (p, q),
        None => (raw_target, ""),
    };
    let path = percent_decode(path_raw);
    let query = parse_query(query_raw);

    let mut headers = HashMap::new();
    let mut content_len = 0usize;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).ok()?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_string();
            if key == "content-length" {
                content_len = val.parse::<usize>().unwrap_or(0).min(2 * 1024 * 1024);
            }
            headers.insert(key, val);
        }
    }

    let mut body = vec![0u8; content_len];
    if content_len > 0 {
        reader.read_exact(&mut body).ok()?;
    }

    Some(HttpRequest {
        method,
        path,
        query,
        headers,
        body,
    })
}

fn parse_query(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in raw.split('&') {
        if pair.is_empty() {
            continue;
        }
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(percent_decode(k), percent_decode(v));
        } else {
            map.insert(percent_decode(pair), String::new());
        }
    }
    map
}

pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn write_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    headers: &[(&str, &str)],
    body: &[u8],
    head_only: bool,
) {
    let mut hdr = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in headers {
        hdr.push_str(k);
        hdr.push_str(": ");
        hdr.push_str(v);
        hdr.push_str("\r\n");
    }
    hdr.push_str("\r\n");
    let _ = stream.write_all(hdr.as_bytes());
    if !head_only && !body.is_empty() {
        let _ = stream.write_all(body);
    }
    let _ = stream.flush();
}

pub fn write_json(stream: &mut TcpStream, status: u16, json: &str) {
    write_response(
        stream,
        status,
        if status == 200 { "OK" } else { "Error" },
        &[
            ("Content-Type", "application/json; charset=utf-8"),
            ("Cache-Control", "no-store"),
        ],
        json.as_bytes(),
        false,
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteRange {
    Ok(u64, u64),
    Unsatisfiable,
}

pub fn parse_byte_range(header_val: &str, file_size: u64) -> Option<ByteRange> {
    let trimmed = header_val.trim();
    let spec = trimmed.strip_prefix("bytes=")?;
    let (start_s, end_s) = spec.split_once('-')?;
    if start_s.is_empty() && end_s.is_empty() {
        return Some(ByteRange::Unsatisfiable);
    }
    if file_size == 0 {
        return Some(ByteRange::Unsatisfiable);
    }

    let (start, mut end) = if start_s.is_empty() {
        let suffix = end_s.trim().parse::<u64>().ok()?;
        if suffix == 0 {
            return Some(ByteRange::Unsatisfiable);
        }
        (file_size.saturating_sub(suffix), file_size - 1)
    } else if end_s.is_empty() {
        let s = start_s.trim().parse::<u64>().ok()?;
        (s, file_size - 1)
    } else {
        let s = start_s.trim().parse::<u64>().ok()?;
        let e = end_s.trim().parse::<u64>().ok()?;
        (s, e)
    };

    if end >= file_size {
        end = file_size - 1;
    }
    if start > end || start >= file_size {
        return Some(ByteRange::Unsatisfiable);
    }
    Some(ByteRange::Ok(start, end))
}

/// Ensures `target` resolves inside at least one enabled configured root folder (prevents arbitrary FS read).
pub fn is_path_allowed(target: &Path, folders: &[FolderEntry]) -> bool {
    let Ok(canon_target) = std::fs::canonicalize(target) else {
        return false;
    };
    for f in folders.iter().filter(|f| f.enabled) {
        if let Ok(canon_root) = std::fs::canonicalize(PathBuf::from(&f.path)) {
            if canon_target.starts_with(&canon_root) {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_http_byte_ranges_accurately() {
        assert_eq!(parse_byte_range("bytes=0-99", 1000), Some(ByteRange::Ok(0, 99)));
        assert_eq!(parse_byte_range("bytes=500-", 1000), Some(ByteRange::Ok(500, 999)));
        assert_eq!(parse_byte_range("bytes=-200", 1000), Some(ByteRange::Ok(800, 999)));
        assert_eq!(parse_byte_range("bytes=1000-1200", 1000), Some(ByteRange::Unsatisfiable));
    }

    #[test]
    fn enforces_folder_containment() {
        let base = std::env::temp_dir().join("dlna_plus_path_sec_test");
        let inside = base.join("allowed");
        let outside = base.join("secret");
        let _ = std::fs::create_dir_all(&inside);
        let _ = std::fs::create_dir_all(&outside);
        let ok_file = inside.join("a.mp4");
        let bad_file = outside.join("b.mp4");
        std::fs::write(&ok_file, b"1").unwrap();
        std::fs::write(&bad_file, b"2").unwrap();

        let folders = vec![FolderEntry {
            id: "1".into(),
            name: "A".into(),
            path: inside.to_string_lossy().into_owned(),
            pin: None,
            pin_mode: "hidden".into(),
            enabled: true,
        }];
        assert!(is_path_allowed(&ok_file, &folders));
        assert!(!is_path_allowed(&bad_file, &folders));
        let _ = std::fs::remove_dir_all(&base);
    }
}
