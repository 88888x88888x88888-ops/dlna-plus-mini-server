'use strict';

/**
 * MediaLibrary — in-memory cache of the media file tree.
 *
 * • Scans all configured folders on startup.
 * • Uses chokidar to watch for new/removed/changed files.
 * • Browse requests in contentDirectory.js use getDir() instead of
 *   reading the disk on every TV request.
 *
 * State exported:
 *   library.stats  — { totalFiles, totalDirs, lastScan, scanning }
 *   library.getDir(absPath) → { files: [...], folders: [...] }
 *   library.scan(cfg)      — (re)scan all folders
 *   library.watch(cfg, cb) — start chokidar watcher, cb called on changes
 *   library.stopWatch()    — stop watcher
 */

const fs   = require('fs');
const path = require('path');
const EventEmitter = require('events');
const chokidar = require('chokidar');
const { getMediaType, getMimeType, VIDEO_EXTS, AUDIO_EXTS, IMAGE_EXTS } = require('./scanner');

// dir abs path → { files: [...entry], folders: [...entry], mtime }
const dirCache = new Map();

const emitter = new EventEmitter();
emitter.setMaxListeners(50);

const stats = {
  totalFiles : 0,
  totalDirs  : 0,
  videoCount : 0,
  audioCount : 0,
  imageCount : 0,
  lastScan   : null,   // Date ISO string
  scanning   : false,
  watchActive: false,
};

let _watcher = null;
let _periodicTimer = null;
const _pendingDirs = new Set();
let _flushTimer = null;

// ─── helpers ─────────────────────────────────────────────────────────────────

function recountTotals() {
  let files = 0;
  let dirs = 0;
  let videos = 0;
  let audio = 0;
  let images = 0;
  for (const [, v] of dirCache) {
    files += v.files.length;
    dirs += 1;
    for (const f of v.files) {
      if (f.mediaType === 'video') videos += 1;
      else if (f.mediaType === 'audio') audio += 1;
      else if (f.mediaType === 'image') images += 1;
    }
  }
  stats.totalFiles = files;
  stats.totalDirs = dirs;
  stats.videoCount = videos;
  stats.audioCount = audio;
  stats.imageCount = images;
}

function deleteSubtreeFromCache(targetPath) {
  const prefix = targetPath.endsWith(path.sep) ? targetPath : targetPath + path.sep;
  for (const key of dirCache.keys()) {
    if (key === targetPath || key.startsWith(prefix)) {
      dirCache.delete(key);
    }
  }
}

function makeFileEntry(filePath, statObj) {
  try {
    const mediaType = getMediaType(filePath);
    if (!mediaType) return null;
    return {
      type     : 'file',
      name     : path.basename(filePath),
      path     : filePath,
      mediaType,
      mimeType : getMimeType(filePath),
      size     : statObj ? statObj.size : 0,
      mtime    : statObj ? statObj.mtimeMs : 0,
    };
  } catch (_) { return null; }
}

async function readDir(dirPath) {
  const files   = [];
  const folders = [];
  let entries;
  try { entries = await fs.promises.readdir(dirPath, { withFileTypes: true }); }
  catch (_) { return { files, folders }; }

  // stat all files in parallel
  await Promise.all(entries.map(async (e) => {
    const full = path.join(dirPath, e.name);
    if (e.isDirectory()) {
      folders.push({ type: 'folder', name: e.name, path: full });
    } else if (e.isFile()) {
      try {
        const s = await fs.promises.stat(full);
        const entry = makeFileEntry(full, s);
        if (entry) files.push(entry);
      } catch (_) {}
    }
  }));
  return { files, folders };
}

async function walkAndCache(dirPath, depth = 0) {
  if (depth > 12) return;
  const { files, folders } = await readDir(dirPath);
  dirCache.set(dirPath, { files, folders });
  stats.totalFiles += files.length;
  stats.totalDirs  += 1;
  for (const f of files) {
    if (f.mediaType === 'video') stats.videoCount += 1;
    else if (f.mediaType === 'audio') stats.audioCount += 1;
    else if (f.mediaType === 'image') stats.imageCount += 1;
  }
  // Папки одного уровня обходим параллельно, подпапки рекурсивно
  await Promise.all(folders.map(f => walkAndCache(f.path, depth + 1)));
}

// ─── public API ──────────────────────────────────────────────────────────────

/**
 * Returns { files, folders } for a given directory from cache.
 * Falls back to live readDir if not yet cached.
 */
function getDir(dirPath) {
  if (dirCache.has(dirPath)) return dirCache.get(dirPath);
  // Cache miss — читаем синхронно как фоллбэк (redadir быстрая операция)
  const files   = [];
  const folders = [];
  try {
    const entries = fs.readdirSync(dirPath, { withFileTypes: true });
    for (const e of entries) {
      const full = path.join(dirPath, e.name);
      if (e.isDirectory()) folders.push({ type: 'folder', name: e.name, path: full });
      else if (e.isFile()) {
        const mediaType = getMediaType(full);
        if (mediaType) files.push({ type: 'file', name: e.name, path: full, mediaType, mimeType: getMimeType(full), size: 0, mtime: 0 });
      }
    }
  } catch (_) {}
  dirCache.set(dirPath, { files, folders });
  return { files, folders };
}

/**
 * Refresh a single directory in-cache (called by watcher).
 */
async function refreshDir(dirPath) {
  const { files, folders } = await readDir(dirPath);
  dirCache.set(dirPath, { files, folders });
  recountTotals();
  return { added: files.length };
}

/**
 * Refresh a directory and recursively walk any new subdirectories.
 */
async function refreshTree(dirPath, depth = 0) {
  if (depth > 12) return;
  const { files, folders } = await readDir(dirPath);
  dirCache.set(dirPath, { files, folders });
  await Promise.all(folders.map(f => {
    if (!dirCache.has(f.path)) {
      return walkAndCache(f.path, depth + 1);
    }
    return Promise.resolve();
  }));
  recountTotals();
}

/**
 * Full (re)scan of all configured root folders.
 */
async function scan(cfg) {
  if (stats.scanning) return;
  stats.scanning = true;
  dirCache.clear();
  stats.totalFiles = 0;
  stats.totalDirs  = 0;
  stats.videoCount = 0;
  stats.audioCount = 0;
  stats.imageCount = 0;

  const roots = (cfg.folders || []).filter(f => f.enabled !== false);
  await Promise.all(roots.map(async folder => {
    if (!fs.existsSync(folder.path)) return;
    try { await walkAndCache(folder.path); }
    catch (e) { console.warn('[lib] scan error in', folder.path, e.message); }
  }));

  stats.lastScan = new Date().toISOString();
  stats.scanning = false;
  console.log(`[lib] Scan complete: ${stats.totalFiles} файлов в ${stats.totalDirs} папках`);
  emitter.emit('update', { type: 'scan' });
}

/**
 * Start chokidar watcher on all configured folder roots.
 * Calls cb(changeInfo) on every detected change.
 */
function watch(cfg, cb) {
  stopWatch();
  const roots = (cfg.folders || [])
    .filter(f => f.enabled !== false && fs.existsSync(f.path))
    .map(f => f.path);

  if (!roots.length) return;

  const MEDIA_EXTS = [...VIDEO_EXTS, ...AUDIO_EXTS, ...IMAGE_EXTS];

  _watcher = chokidar.watch(roots, {
    ignored          : /(^|[/\\])\../, // hidden files/dirs
    persistent       : true,
    ignoreInitial    : true,           // initial scan done separately
    depth            : 12,
    usePolling       : false,
    awaitWriteFinish : { stabilityThreshold: 1500, pollInterval: 300 },
  });

  const scheduleRefresh = (dirPath, eventType, filePath) => {
    _pendingDirs.add(dirPath);
    if (_flushTimer) clearTimeout(_flushTimer);
    _flushTimer = setTimeout(async () => {
      _flushTimer = null;
      const dirs = [..._pendingDirs];
      _pendingDirs.clear();
      for (const d of dirs) {
        if (fs.existsSync(d)) {
          await refreshTree(d);
        } else {
          deleteSubtreeFromCache(d);
          recountTotals();
        }
      }
      emitter.emit('update', { type: eventType, path: filePath, dirs });
      if (cb) cb({ type: eventType, path: filePath, dir: dirs[0] });
    }, 250);
  };

  const handleChange = (eventType, filePath) => {
    const ext = path.extname(filePath).toLowerCase();
    // Only react to media files or directory events
    if (filePath && !MEDIA_EXTS.includes(ext) && eventType !== 'addDir' && eventType !== 'unlinkDir') return;

    const parentDir = path.dirname(filePath);
    if (eventType === 'unlinkDir') {
      deleteSubtreeFromCache(filePath);
      recountTotals();
      scheduleRefresh(parentDir, eventType, filePath);
    } else if (eventType === 'addDir') {
      // Refresh parent so the new folder appears in parent's listing,
      // AND refresh the new folder itself (plus any files/subfolders already inside)
      scheduleRefresh(parentDir, eventType, filePath);
      scheduleRefresh(filePath, eventType, filePath);
    } else {
      scheduleRefresh(parentDir, eventType, filePath);
    }

    console.log(`[lib] ${eventType}: ${path.basename(filePath)} → обновлена папка ${parentDir}`);
  };

  _watcher
    .on('add',       p => handleChange('add',       p))
    .on('unlink',    p => handleChange('unlink',    p))
    .on('addDir',    p => handleChange('addDir',    p))
    .on('unlinkDir', p => handleChange('unlinkDir', p))
    .on('error',     e => {
      if (e.code === 'EBUSY' || e.code === 'EPERM') {
        // File locked by another process — ignore silently
        console.warn('[lib] watcher: файл заблокирован, пропускаем:', e.path || e.message);
      } else {
        console.warn('[lib] watcher error:', e.message);
      }
    });

  // Periodic background safety rescan (catches changes missed by OS events, e.g. network/USB drives)
  const rescanIntervalMs = (cfg.server && cfg.server.rescanIntervalMs) || 60000;
  if (rescanIntervalMs > 0) {
    _periodicTimer = setInterval(async () => {
      if (stats.scanning) return;
      const prevFiles = stats.totalFiles;
      const prevDirs = stats.totalDirs;
      await scan(cfg);
      if ((stats.totalFiles !== prevFiles || stats.totalDirs !== prevDirs) && cb) {
        cb({ type: 'rescan' });
      }
    }, rescanIntervalMs);
    if (_periodicTimer.unref) _periodicTimer.unref();
  }

  stats.watchActive = true;
  console.log('[lib] Watcher запущен для:', roots.join(', '));
}

function stopWatch() {
  if (_flushTimer) {
    clearTimeout(_flushTimer);
    _flushTimer = null;
  }
  _pendingDirs.clear();
  if (_periodicTimer) {
    clearInterval(_periodicTimer);
    _periodicTimer = null;
  }
  if (_watcher) {
    _watcher.close();
    _watcher = null;
  }
  stats.watchActive = false;
}

module.exports = { getDir, scan, watch, stopWatch, stats, emitter };
