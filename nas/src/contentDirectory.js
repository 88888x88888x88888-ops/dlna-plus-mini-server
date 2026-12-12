'use strict';

/**
 * ContentDirectory service — generates UPnP SOAP responses.
 * PIN-protected folders use a special subfolder named after the PIN
 * to allow navigation-based input on TV remotes.
 */

const path = require('path');
const { getMimeType, getMediaType } = require('./scanner');
const { v4: uuidv4 } = require('uuid');
const library = require('./mediaLibrary');
// LAN IP определяется в netUtils (по активному маршруту) и может меняться в рантайме
const { getCurrentIp } = require('./netUtils');

// Stable ID generation (deterministic)
const idMap = new Map(); // path -> id
const reverseMap = new Map(); // id -> {path, folderId, pinState}
let idCounter = 100;

function getOrCreateId(key) {
  if (idMap.has(key)) return idMap.get(key);
  const id = String(idCounter++);
  idMap.set(key, id);
  reverseMap.set(id, key);
  return id;
}

/**
 * Build DIDL-Lite XML for a Browse response.
 * 
 * PIN logic:
 * - mode "hidden": the folder is not shown at all until PIN is entered.
 *   We expose it only as a numbered sub-folder (e.g. "Enter PIN: 1 2 3 ...").
 * - mode "prompt": folder shows up, but its contents require PIN navigation.
 *   Under the folder we create virtual subfolders 0-9 to let user type the PIN.
 * 
 * Since TV remotes cannot open popups, we simulate PIN entry via folder navigation:
 * A PIN-protected folder shows virtual sub-folders named "0","1",...,"9".
 * The user navigates into each digit folder. After entering all digits they
 * land in a "✓ Confirm" folder which then shows actual content.
 */

const PIN_SESSIONS = new Map(); // sessionId(browsed folder id chain) -> entered digits

function xmlEscape(str) {
  return String(str)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&apos;');
}

// Native formats most TVs (including Panasonic TX-43FX600R) can play directly
const NATIVE_VIDEO = new Set(['.mp4', '.m4v', '.mov', '.mkv', '.avi', '.mpg', '.mpeg', '.vob', '.ts', '.m2ts', '.mts', '.webm']);
const NATIVE_AUDIO = new Set(['.mp3', '.aac', '.m4a', '.wav', '.wma', '.flac']);

const { getMetadata } = require('./metadataCache');

// DLNA flags:
// ORG_FLAGS bit 29 (0x20000000) = BYTE_BASED_SEEK — позволяет промотку через Range: bytes=
// ORG_FLAGS bit 30 (0x40000000) = TIME_BASED_SEEK — промотка через TimeSeekRange.dlna.org
// ORG_FLAGS bit 24 (0x01000000) = TM_S (Streaming transfer)
// ORG_FLAGS bit 23 (0x00800000) = TM_I (Interactive transfer)
// ORG_FLAGS bit 20 (0x00100000) = DLNA_V15

// Прямой стрим: byte-range seeking (HTTP 206)
const DLNA_FLAGS = 'DLNA.ORG_OP=01;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=21900000000000000000000000000000';
// Транскодирование: time-based seeking через TimeSeekRange.dlna.org (нет размера — живой поток)
const DLNA_TRANSCODE_FLAGS = 'DLNA.ORG_OP=10;DLNA.ORG_CI=1;DLNA.ORG_FLAGS=41100000000000000000000000000000';

function itemXml(id, parentId, title, url, mimeType, mediaType, size, filePath, meta) {
  const ext = require('path').extname(filePath || '').toLowerCase();
  const upnpClass = mediaType === 'video'
    ? 'object.item.videoItem'
    : mediaType === 'audio'
      ? 'object.item.audioItem.musicTrack'
      : 'object.item.imageItem.photo';

  const durationAttr = meta?.durationStr ? ` duration="${meta.durationStr}"` : '';
  const resTags = [];

  if (mediaType === 'video') {
    // Файл пойдёт через перекодирование → объявляем ТОЛЬКО MPEG-TS с перемоткой по времени.
    // Иначе ТВ выберет «нативный» ресурс с побайтовой перемоткой, получит TS и не сможет перемотать.
    const needTs = meta && meta.isCompatible === false;
    if (needTs) {
      const pn = meta.videoCodec === 'hevc' ? '' : 'DLNA.ORG_PN=AVC_TS_HD_50_AC3_T;';
      resTags.push(`<res protocolInfo="http-get:*:video/vnd.dlna.mpeg-tts:${pn}${DLNA_TRANSCODE_FLAGS}"${durationAttr}>${xmlEscape(url + '?t=ts')}</res>`);
    } else if (ext === '.mp4' || ext === '.m4v' || ext === '.mov') {
      // Wildcard first — максимальная совместимость
      resTags.push(`<res protocolInfo="http-get:*:video/mp4:*"${durationAttr} size="${size}">${xmlEscape(url)}</res>`);
      resTags.push(`<res protocolInfo="http-get:*:video/mp4:DLNA.ORG_PN=AVC_MP4_HP_HD_AAC;${DLNA_FLAGS}"${durationAttr} size="${size}">${xmlEscape(url)}</res>`);
      // MPEG-TS fallback для ТВ которые не могут промотать MP4 (moov в конце)
      resTags.push(`<res protocolInfo="http-get:*:video/vnd.dlna.mpeg-tts:DLNA.ORG_PN=AVC_TS_HD_50_AC3_T;${DLNA_TRANSCODE_FLAGS}"${durationAttr}>${xmlEscape(url + '?t=ts')}</res>`);
    } else if (ext === '.mkv') {
      // Panasonic TX-43FX600R поддерживает MKV нативно
      resTags.push(`<res protocolInfo="http-get:*:video/x-matroska:*"${durationAttr} size="${size}">${xmlEscape(url)}</res>`);
      resTags.push(`<res protocolInfo="http-get:*:video/x-matroska:DLNA.ORG_PN=MATROSKA;${DLNA_FLAGS}"${durationAttr} size="${size}">${xmlEscape(url)}</res>`);
      // MPEG-TS fallback (без size — живой поток)
      resTags.push(`<res protocolInfo="http-get:*:video/vnd.dlna.mpeg-tts:DLNA.ORG_PN=AVC_TS_HD_50_AC3_T;${DLNA_TRANSCODE_FLAGS}"${durationAttr}>${xmlEscape(url + '?t=ts')}</res>`);
    } else if (ext === '.avi') {
      // AVI: byte-range seek ненадёжен → ставим MPEG-TS первым
      resTags.push(`<res protocolInfo="http-get:*:video/vnd.dlna.mpeg-tts:DLNA.ORG_PN=AVC_TS_HD_50_AC3_T;${DLNA_TRANSCODE_FLAGS}"${durationAttr}>${xmlEscape(url + '?t=ts')}</res>`);
      resTags.push(`<res protocolInfo="http-get:*:video/x-msvideo:*"${durationAttr} size="${size}">${xmlEscape(url)}</res>`);
      resTags.push(`<res protocolInfo="http-get:*:video/avi:*"${durationAttr} size="${size}">${xmlEscape(url)}</res>`);
    } else if (ext === '.mpg' || ext === '.mpeg' || ext === '.vob') {
      // MPG: тоже ставим MPEG-TS первым для надёжной промотки
      resTags.push(`<res protocolInfo="http-get:*:video/vnd.dlna.mpeg-tts:DLNA.ORG_PN=AVC_TS_HD_50_AC3_T;${DLNA_TRANSCODE_FLAGS}"${durationAttr}>${xmlEscape(url + '?t=ts')}</res>`);
      resTags.push(`<res protocolInfo="http-get:*:video/mpeg:DLNA.ORG_PN=MPEG_PS_PAL;${DLNA_FLAGS}"${durationAttr} size="${size}">${xmlEscape(url)}</res>`);
      resTags.push(`<res protocolInfo="http-get:*:video/mpeg:*"${durationAttr} size="${size}">${xmlEscape(url)}</res>`);
    } else if (ext === '.ts' || ext === '.m2ts' || ext === '.mts') {
      resTags.push(`<res protocolInfo="http-get:*:video/vnd.dlna.mpeg-tts:*"${durationAttr} size="${size}">${xmlEscape(url)}</res>`);
      resTags.push(`<res protocolInfo="http-get:*:video/vnd.dlna.mpeg-tts:DLNA.ORG_PN=AVC_TS_HD_50_AC3_T;${DLNA_FLAGS}"${durationAttr} size="${size}">${xmlEscape(url)}</res>`);
    } else {
      // Прочие форматы — только транскодирование
      resTags.push(`<res protocolInfo="http-get:*:video/vnd.dlna.mpeg-tts:DLNA.ORG_PN=AVC_TS_HD_50_AC3_T;${DLNA_TRANSCODE_FLAGS}"${durationAttr}>${xmlEscape(url + '?t=ts')}</res>`);
    }
  } else if (mediaType === 'audio') {
    if (ext === '.mp3') {
      resTags.push(`<res protocolInfo="http-get:*:audio/mpeg:DLNA.ORG_PN=MP3;${DLNA_FLAGS}"${durationAttr} size="${size}">${xmlEscape(url)}</res>`);
      resTags.push(`<res protocolInfo="http-get:*:audio/mpeg:*"${durationAttr} size="${size}">${xmlEscape(url)}</res>`);
    } else if (ext === '.wav') {
      resTags.push(`<res protocolInfo="http-get:*:audio/L16:DLNA.ORG_PN=LPCM;${DLNA_FLAGS}"${durationAttr} size="${size}">${xmlEscape(url)}</res>`);
    } else {
      resTags.push(`<res protocolInfo="http-get:*:audio/mpeg:*"${durationAttr} size="${size}">${xmlEscape(url)}</res>`);
    }
  } else if (mediaType === 'image') {
    const mime = require('./scanner').getMimeType(filePath || '');
    resTags.push(`<res protocolInfo="http-get:*:${mime}:DLNA.ORG_PN=JPEG_MED;DLNA.ORG_FLAGS=00f00000000000000000000000000000" size="${size}">${xmlEscape(url)}</res>`);
  } else {
    resTags.push(`<res protocolInfo="http-get:*:application/octet-stream:*" size="${size}">${xmlEscape(url)}</res>`);
  }

  return `<item id="${id}" parentID="${parentId}" restricted="1">
  <dc:title>${xmlEscape(title)}</dc:title>
  <upnp:class>${upnpClass}</upnp:class>
  ${resTags.join('\n  ')}
</item>`;
}

function containerXml(id, parentId, title, childCount) {
  return `<container id="${id}" parentID="${parentId}" restricted="1" searchable="1" childCount="${childCount}">
  <dc:title>${xmlEscape(title)}</dc:title>
  <upnp:class>object.container.storageFolder</upnp:class>
</container>`;
}

function wrapDIDL(inner, count, total) {
  return `<?xml version="1.0" encoding="UTF-8"?>
<DIDL-Lite xmlns="urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/"
           xmlns:dc="http://purl.org/dc/elements/1.1/"
           xmlns:upnp="urn:schemas-upnp-org:metadata-1-0/upnp/"
           xmlns:dlna="urn:schemas-dlna-org:metadata-1-0/">
${inner}
</DIDL-Lite>`.trim();
}

function soapResponse(result, numberReturned, totalMatches, updateID) {
  const uid = updateID !== undefined
    ? updateID
    : (typeof global.__getSystemUpdateId === 'function' ? global.__getSystemUpdateId() : 1);
  return `<?xml version="1.0" encoding="UTF-8"?>
<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"
            s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/">
<s:Body>
<u:BrowseResponse xmlns:u="urn:schemas-upnp-org:service:ContentDirectory:1">
  <Result>${xmlEscape(result)}</Result>
  <NumberReturned>${numberReturned}</NumberReturned>
  <TotalMatches>${totalMatches}</TotalMatches>
  <UpdateID>${uid}</UpdateID>
</u:BrowseResponse>
</s:Body>
</s:Envelope>`;
}

function buildFileUrl(port, filePath) {
  return `http://${getCurrentIp()}:${port}/dlna/media/${Buffer.from(filePath).toString('base64url')}`;
}

/**
 * Handle UPnP Browse request.
 * objectId=0 → root
 * objectId=folder:<folderId> → top-level configured folder
 * objectId=pin_entry:<folderId>:<digits> → PIN digit navigation
 * objectId=path:<base64url encoded fs path> → directory
 */
async function browse({ objectId, browseFlag, startIndex, requestedCount, port, cfg, pinSessions }) {
  startIndex = parseInt(startIndex) || 0;
  requestedCount = parseInt(requestedCount) || 0;

  const folders = (cfg.folders || []).filter(f => f.enabled !== false);

  // ROOT
  if (objectId === '0') {
    const items = [];
    const pinItems = [];
    for (const folder of folders) {
      if (folder.pin && folder.pinMode === 'hidden') {
        // Папка с PIN: обычное имя без префикса, показывается в конце списка
        const fid = 'pin_entry:' + folder.id + ':';
        pinItems.push(containerXml(fid, '0', folder.name, 10));
      } else {
        const fid = 'folder:' + folder.id;
        items.push(containerXml(fid, '0', folder.name, 1));
      }
    }
    items.push(...pinItems);
    const slice = items.slice(startIndex, requestedCount ? startIndex + requestedCount : undefined);
    return soapResponse(wrapDIDL(slice.join('\n'), slice.length, items.length), slice.length, items.length);
  }

  // PIN ENTRY navigation: pin_entry:<folderId>:<digits_entered>
  if (objectId.startsWith('pin_entry:')) {
    const parts = objectId.split(':');
    const folderId = parts[1];
    const digits = parts[2] || '';
    const folder = folders.find(f => f.id === folderId);
    if (!folder) return emptyBrowse();

    if (folder.pin && digits === String(folder.pin)) {
      // PIN correct — show folder contents
      return await browsePath(folder.path, objectId, port, cfg, startIndex, requestedCount);
    }

    // Show digit buttons 0-9 + backspace, then confirm if length matches PIN
    const pinLen = folder.pin ? String(folder.pin).length : 0;
    const items = [];

    if (digits.length < pinLen) {
      // Show digits 0-9
      for (let d = 0; d <= 9; d++) {
        const nextId = 'pin_entry:' + folderId + ':' + digits + d;
        const label = digits.length > 0
          ? `[${digits}${d}] — введите цифру ${digits.length + 1} из ${pinLen}`
          : `Введите PIN: цифра ${d}`;
        items.push(containerXml(nextId, objectId, String(d), 0));
      }
      // Backspace
      if (digits.length > 0) {
        const backId = 'pin_entry:' + folderId + ':' + digits.slice(0, -1);
        items.push(containerXml(backId, objectId, '⌫ Удалить последнюю цифру', 0));
      }
    } else if (digits.length === pinLen) {
      // Wrong PIN — start over
      const retryId = 'pin_entry:' + folderId + ':';
      items.push(containerXml(retryId, objectId, '❌ Неверный PIN. Попробовать снова', 0));
    }

    const slice = items.slice(startIndex, requestedCount ? startIndex + requestedCount : undefined);
    const title = `🔒 ${folder.name} — введено: ${'*'.repeat(digits.length)}`;
    // Return as-is (we already built items)
    return soapResponse(wrapDIDL(slice.join('\n'), slice.length, items.length), slice.length, items.length);
  }

  // CONFIGURED FOLDER (prompt mode or no PIN)
  if (objectId.startsWith('folder:')) {
    const folderId = objectId.slice(7);
    const folder = folders.find(f => f.id === folderId);
    if (!folder) return emptyBrowse();

    if (folder.pin && folder.pinMode === 'prompt') {
      // Show PIN entry sub-navigation
      const pinEntryId = 'pin_entry:' + folder.id + ':';
      const xml = containerXml(pinEntryId, objectId, '🔒 Введите PIN для доступа', 10);
      return soapResponse(wrapDIDL(xml, 1, 1), 1, 1);
    }

    return await browsePath(folder.path, objectId, port, cfg, startIndex, requestedCount);
  }

  // FILESYSTEM PATH
  if (objectId.startsWith('path:')) {
    const encoded = objectId.slice(5);
    const fsPath = Buffer.from(encoded, 'base64url').toString('utf8');
    return await browsePath(fsPath, objectId, port, cfg, startIndex, requestedCount);
  }

  return emptyBrowse();
}

// Проверяет (через кэш) есть ли медиафайлы в папке или её подпапках
function hasMediaRecursive(dirPath, depth = 0) {
  if (depth > 12) return false;
  const cached = library.getDir(dirPath);
  if (!cached) return false;
  if (cached.files.length > 0) return true;
  for (const sub of cached.folders) {
    if (hasMediaRecursive(sub.path, depth + 1)) return true;
  }
  return false;
}

async function browsePath(dirPath, parentId, port, cfg, startIndex, requestedCount) {
  // Use in-memory library cache for instant response
  const { files, folders } = library.getDir(dirPath);

  // Скрываем пустые папки (без медиафайлов внутри)
  const nonEmptyFolders = folders.filter(f => hasMediaRecursive(f.path));

  const entries = [
    ...nonEmptyFolders.map(f => ({ type: 'folder', ...f })),
    ...files,
  ];
  const total = entries.length;
  const sliceEntries = entries.slice(startIndex, requestedCount ? startIndex + requestedCount : undefined);

  // Probe metadata in parallel for video files in current slice
  const metaPromises = sliceEntries.map(entry => {
    if (entry.type === 'file' && entry.mediaType === 'video') {
      return getMetadata(entry.path);
    }
    return Promise.resolve(null);
  });
  const metas = await Promise.all(metaPromises);

  const items = [];
  for (let i = 0; i < sliceEntries.length; i++) {
    const entry = sliceEntries[i];
    const meta = metas[i];
    if (entry.type === 'folder') {
      const childId = 'path:' + Buffer.from(entry.path).toString('base64url');
      items.push(containerXml(childId, parentId, entry.name, nonEmptyFolders.length + files.length));
    } else {
      const fileId = 'file:' + Buffer.from(entry.path).toString('base64url');
      const url = buildFileUrl(port, entry.path);
      items.push(itemXml(fileId, parentId, entry.name, url, entry.mimeType, entry.mediaType, entry.size, entry.path, meta));
    }
  }

  return soapResponse(wrapDIDL(items.join('\n'), items.length, total), items.length, total);
}

function emptyBrowse() {
  return soapResponse(wrapDIDL('', 0, 0), 0, 0);
}

module.exports = { browse };
