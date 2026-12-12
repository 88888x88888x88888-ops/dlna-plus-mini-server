'use strict';

const fs = require('fs');
const path = require('path');
const mime = require('mime-types');

const VIDEO_EXTS = new Set(['.mp4', '.mkv', '.avi', '.mov', '.wmv', '.m4v', '.ts', '.mpg', '.mpeg', '.flv', '.webm', '.3gp', '.divx', '.xvid']);
const AUDIO_EXTS = new Set(['.mp3', '.flac', '.aac', '.ogg', '.wav', '.wma', '.m4a', '.opus', '.ape', '.alac']);
const IMAGE_EXTS = new Set(['.jpg', '.jpeg', '.png', '.gif', '.bmp', '.webp']);

function getMediaType(filePath) {
  const ext = path.extname(filePath).toLowerCase();
  if (VIDEO_EXTS.has(ext)) return 'video';
  if (AUDIO_EXTS.has(ext)) return 'audio';
  if (IMAGE_EXTS.has(ext)) return 'image';
  return null;
}

function getMimeType(filePath) {
  return mime.lookup(filePath) || 'application/octet-stream';
}

function scanDir(dirPath, recursive = true, depth = 0) {
  const results = [];
  if (depth > 10) return results;
  let entries;
  try {
    entries = fs.readdirSync(dirPath, { withFileTypes: true });
  } catch (e) {
    return results;
  }

  for (const entry of entries) {
    const fullPath = path.join(dirPath, entry.name);
    if (entry.isDirectory()) {
      results.push({ type: 'folder', name: entry.name, path: fullPath, children: [] });
    } else if (entry.isFile()) {
      const mediaType = getMediaType(fullPath);
      if (mediaType) {
        let stat;
        try { stat = fs.statSync(fullPath); } catch (_) { continue; }
        results.push({
          type: 'file',
          name: entry.name,
          path: fullPath,
          mediaType,
          mimeType: getMimeType(fullPath),
          size: stat.size,
          mtime: stat.mtimeMs,
        });
      }
    }
  }
  return results;
}

module.exports = { getMediaType, getMimeType, scanDir, VIDEO_EXTS, AUDIO_EXTS, IMAGE_EXTS };
