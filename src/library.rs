//! Thread-safe in-memory media tree cache with empty-folder filtering and SystemUpdateID.

use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::RwLock;
use std::time::UNIX_EPOCH;

use crate::config::AppConfig;
use crate::scanner::{get_media_type, get_mime_type, MediaType};

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct MediaFileEntry {
    pub name: String,
    pub path: PathBuf,
    pub media_type: MediaType,
    pub mime_type: &'static str,
    pub size: u64,
    pub mtime_ms: u64,
}

#[derive(Clone, Debug)]
pub struct MediaFolderEntry {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, Default)]
pub struct DirListing {
    pub files: Vec<MediaFileEntry>,
    pub folders: Vec<MediaFolderEntry>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryStats {
    pub total_files: usize,
    pub total_dirs: usize,
    pub video_count: usize,
    pub audio_count: usize,
    pub image_count: usize,
    pub scanning: bool,
    pub last_scan_unix: u64,
}

pub struct MediaLibrary {
    dirs: RwLock<HashMap<PathBuf, DirListing>>,
    stats: RwLock<LibraryStats>,
    scanning: AtomicBool,
    pub system_update_id: AtomicU64,
}

impl MediaLibrary {
    pub fn new() -> Self {
        Self {
            dirs: RwLock::new(HashMap::new()),
            stats: RwLock::new(LibraryStats::default()),
            scanning: AtomicBool::new(false),
            system_update_id: AtomicU64::new(1),
        }
    }

    pub fn stats(&self) -> LibraryStats {
        let mut s = self.stats.read().unwrap().clone();
        s.scanning = self.scanning.load(Ordering::Relaxed);
        s
    }

    pub fn update_id(&self) -> u64 {
        self.system_update_id.load(Ordering::Relaxed)
    }

    pub fn bump_update_id(&self) {
        self.system_update_id.fetch_add(1, Ordering::Relaxed);
    }

    pub fn get_dir(&self, dir_path: &Path) -> DirListing {
        if let Some(found) = self.dirs.read().unwrap().get(dir_path).cloned() {
            return found;
        }
        let listing = read_dir_sync(dir_path);
        self.dirs
            .write()
            .unwrap()
            .insert(dir_path.to_path_buf(), listing.clone());
        listing
    }

    pub fn has_media_recursive(&self, dir_path: &Path, depth: usize) -> bool {
        if depth > 12 {
            return false;
        }
        let listing = self.get_dir(dir_path);
        if !listing.files.is_empty() {
            return true;
        }
        for sub in listing.folders {
            if self.has_media_recursive(&sub.path, depth + 1) {
                return true;
            }
        }
        false
    }

    /// Scans all enabled configured folders and updates totals. Returns `true` if counts changed.
    pub fn scan(&self, cfg: &AppConfig) -> bool {
        if self.scanning.swap(true, Ordering::SeqCst) {
            return false;
        }

        let prev = self.stats.read().unwrap().total_files;
        let prev_dirs = self.stats.read().unwrap().total_dirs;

        let mut map = HashMap::new();
        let mut total_files = 0usize;
        let mut video_count = 0usize;
        let mut audio_count = 0usize;
        let mut image_count = 0usize;

        for folder in cfg.folders.iter().filter(|f| f.enabled) {
            let root = PathBuf::from(&folder.path);
            if root.is_dir() {
                walk_dir(
                    &root,
                    0,
                    &mut map,
                    &mut total_files,
                    &mut video_count,
                    &mut audio_count,
                    &mut image_count,
                );
            }
        }

        let total_dirs = map.len();
        *self.dirs.write().unwrap() = map;

        let now = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        {
            let mut st = self.stats.write().unwrap();
            st.total_files = total_files;
            st.total_dirs = total_dirs;
            st.video_count = video_count;
            st.audio_count = audio_count;
            st.image_count = image_count;
            st.last_scan_unix = now;
        }
        self.scanning.store(false, Ordering::SeqCst);

        let changed = total_files != prev || total_dirs != prev_dirs;
        if changed {
            self.bump_update_id();
        }
        changed
    }
}

fn read_dir_sync(dir_path: &Path) -> DirListing {
    let mut files = Vec::new();
    let mut folders = Vec::new();
    let Ok(entries) = fs::read_dir(dir_path) else {
        return DirListing::default();
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if let Ok(ft) = entry.file_type() {
            if ft.is_dir() {
                folders.push(MediaFolderEntry { name, path });
            } else if ft.is_file() {
                if let Some(media_type) = get_media_type(&path) {
                    let (size, mtime_ms) = entry
                        .metadata()
                        .map(|m| {
                            let ms = m
                                .modified()
                                .ok()
                                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                                .map(|d| d.as_millis() as u64)
                                .unwrap_or(0);
                            (m.len(), ms)
                        })
                        .unwrap_or((0, 0));
                    files.push(MediaFileEntry {
                        name,
                        mime_type: get_mime_type(&path),
                        path,
                        media_type,
                        size,
                        mtime_ms,
                    });
                }
            }
        }
    }
    folders.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    DirListing { files, folders }
}

fn walk_dir(
    dir_path: &Path,
    depth: usize,
    map: &mut HashMap<PathBuf, DirListing>,
    total_files: &mut usize,
    video_count: &mut usize,
    audio_count: &mut usize,
    image_count: &mut usize,
) {
    if depth > 12 {
        return;
    }
    let listing = read_dir_sync(dir_path);
    *total_files += listing.files.len();
    for f in &listing.files {
        match f.media_type {
            MediaType::Video => *video_count += 1,
            MediaType::Audio => *audio_count += 1,
            MediaType::Image => *image_count += 1,
        }
    }
    let subfolders = listing.folders.clone();
    map.insert(dir_path.to_path_buf(), listing);
    for sub in subfolders {
        walk_dir(
            &sub.path,
            depth + 1,
            map,
            total_files,
            video_count,
            audio_count,
            image_count,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::FolderEntry;

    #[test]
    fn scans_media_and_hides_empty_subfolders() {
        let base = std::env::temp_dir().join("dlna_plus_lib_test");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("Movies")).unwrap();
        fs::create_dir_all(base.join("EmptyDir")).unwrap();
        fs::write(base.join("Movies").join("clip.mp4"), b"1234").unwrap();
        fs::write(base.join("Movies").join("readme.txt"), b"txt").unwrap();

        let mut cfg = AppConfig::default();
        cfg.folders.push(FolderEntry {
            id: "f1".into(),
            name: "Media".into(),
            path: base.to_string_lossy().into_owned(),
            pin: None,
            pin_mode: "hidden".into(),
            enabled: true,
        });

        let lib = MediaLibrary::new();
        lib.scan(&cfg);
        let st = lib.stats();
        assert_eq!(st.total_files, 1);
        assert_eq!(st.video_count, 1);
        assert!(lib.has_media_recursive(&base.join("Movies"), 0));
        assert!(!lib.has_media_recursive(&base.join("EmptyDir"), 0));
        let _ = fs::remove_dir_all(&base);
    }
}
