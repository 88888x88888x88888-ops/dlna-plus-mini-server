'use strict';

const fs = require('fs');
const path = require('path');
const { probe, isCompatible, detectTimestampAnomaly } = require('./transcoder');

// In-memory cache: filePath -> { mtime, duration, durationStr, videoCodec, audioCodec, isCompatible }
const cache = new Map();

function formatDuration(seconds) {
  if (!seconds || isNaN(seconds) || seconds <= 0) return '';
  const sec = Math.floor(seconds % 60);
  const min = Math.floor((seconds / 60) % 60);
  const hrs = Math.floor(seconds / 3600);
  const ms = Math.floor((seconds % 1) * 1000);
  return `${String(hrs).padStart(2, '0')}:${String(min).padStart(2, '0')}:${String(sec).padStart(2, '0')}.${String(ms).padStart(3, '0')}`;
}

function parseNpt(nptStr) {
  if (!nptStr) return 0;
  const match = String(nptStr).match(/npt\s*=\s*([0-9:.]+)/i) || [null, String(nptStr).trim()];
  const val = match[1];
  if (!val) return 0;
  if (val.includes(':')) {
    const parts = val.split(':');
    if (parts.length === 3) {
      return (parseFloat(parts[0]) || 0) * 3600 + (parseFloat(parts[1]) || 0) * 60 + (parseFloat(parts[2]) || 0);
    } else if (parts.length === 2) {
      return (parseFloat(parts[0]) || 0) * 60 + (parseFloat(parts[1]) || 0);
    }
  }
  return parseFloat(val) || 0;
}

async function getMetadata(filePath) {
  try {
    const stat = fs.statSync(filePath);
    const cached = cache.get(filePath);
    if (cached && cached.mtime === stat.mtimeMs) {
      return cached;
    }

    const ext = path.extname(filePath).toLowerCase();
    const probeData = await probe(filePath);
    const hasTimestampAnomaly = await detectTimestampAnomaly(filePath, probeData);
    const duration = parseFloat(probeData.format?.duration) || 0;
    const vs = (probeData.streams || []).find(s => s.codec_type === 'video');
    const as = (probeData.streams || []).find(s => s.codec_type === 'audio');

    if (hasTimestampAnomaly) {
      console.log(`[meta] Обнаружена аномалия DTS/B-frames в ${path.basename(filePath)} → включено перекодирование`);
    }

    const meta = {
      mtime: stat.mtimeMs,
      size: stat.size,
      duration,
      durationStr: formatDuration(duration),
      videoCodec: vs?.codec_name || '',
      audioCodec: as?.codec_name || '',
      probeData,
      hasTimestampAnomaly,
      isCompatible: isCompatible(probeData, ext, { hasTimestampAnomaly }),
    };

    cache.set(filePath, meta);
    return meta;
  } catch (err) {
    console.warn(`[meta] ffprobe не смог прочитать ${path.basename(filePath)}: ${err.message}. Отдаём напрямую без перекодирования.`);
    return {
      mtime: 0,
      size: 0,
      duration: 0,
      durationStr: '',
      videoCodec: '',
      audioCodec: '',
      probeData: null,
      isCompatible: true,   // не перекодируем «вслепую» — на слабом NAS это даёт вечную буферизацию
    };
  }
}

function getCachedMetadataSync(filePath) {
  return cache.get(filePath) || null;
}

module.exports = {
  getMetadata,
  getCachedMetadataSync,
  formatDuration,
  parseNpt,
};
