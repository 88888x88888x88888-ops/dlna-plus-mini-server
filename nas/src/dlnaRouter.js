'use strict';

const express = require('express');
const bodyParser = require('body-parser');
const fs = require('fs');
const path = require('path');
const { PassThrough } = require('stream');
const { browse } = require('./contentDirectory');
const { probe, isCompatible, createTranscodeStream } = require('./transcoder');
const { getMimeType, getMediaType } = require('./scanner');
const { getMetadata, parseNpt, formatDuration } = require('./metadataCache');

const xml2js = require('xml2js');

// ─── Буфер опережающего чтения ────────────────────────────────────────────────
// Читаем с диска кусками по READ_CHUNK байт, держим до BUFFER_SIZE в памяти.
// Когда диск занят другими программами — TV получает данные из буфера без пауз.
const READ_CHUNK   = 4  * 1024 * 1024;   // 4 МБ — читаем большими кусками
const BUFFER_SIZE  = 32 * 1024 * 1024;   // 32 МБ — держим в памяти

function pipeWithBuffer(fileStream, res, req) {
  const buf = new PassThrough({ highWaterMark: BUFFER_SIZE });
  const cleanup = () => {
    try { fileStream.destroy(); } catch (_) {}
    try { buf.destroy(); } catch (_) {}
  };
  fileStream.on('error', (err) => {
    console.warn('[stream] file read error:', err.message);
    cleanup();
    if (!res.headersSent) res.status(500).end();
    else res.end();
  });
  buf.on('error', () => cleanup());
  fileStream.pipe(buf);
  buf.pipe(res);
  // Закрываем всё при дисконнекте TV
  res.on('close', () => {
    if (!res.writableEnded) cleanup();
  });
}

function createDlnaRouter(cfg, port) {
  const router = express.Router();

  // Device description XML
  router.get('/description.xml', (req, res) => {
    const uuid = cfg._uuid || 'uuid:12345678-0000-0000-0000-000000000001';
    const name = cfg.server.name || 'HomeMediaServer';
    const xml = `<?xml version="1.0" encoding="UTF-8"?>
<root xmlns="urn:schemas-upnp-org:device-1-0"
      xmlns:dlna="urn:schemas-dlna-org:device-1-0"
      xmlns:sec="http://www.sec.co.kr/dlna">
  <specVersion><major>1</major><minor>0</minor></specVersion>
  <device>
    <deviceType>urn:schemas-upnp-org:device:MediaServer:1</deviceType>
    <friendlyName>${name}</friendlyName>
    <manufacturer>HomeMediaServer</manufacturer>
    <manufacturerURL>http://localhost</manufacturerURL>
    <modelDescription>Home DLNA Media Server</modelDescription>
    <modelName>HomeMediaServer</modelName>
    <modelNumber>1.0</modelNumber>
    <modelURL>http://localhost</modelURL>
    <serialNumber>00000001</serialNumber>
    <UDN>${uuid}</UDN>
    <dlna:X_DLNADOC>DMS-1.50</dlna:X_DLNADOC>
    <dlna:X_DLNACAP></dlna:X_DLNACAP>
    <presentationURL>/</presentationURL>
    <iconList>
      <icon>
        <mimetype>image/jpeg</mimetype>
        <width>48</width><height>48</height><depth>24</depth>
        <url>/dlna/icon.jpg</url>
      </icon>
      <icon>
        <mimetype>image/png</mimetype>
        <width>48</width><height>48</height><depth>24</depth>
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
</root>`;

    res.set('Content-Type', 'text/xml; charset=utf-8');
    res.send(xml);
  });

  // ContentDirectory SCPD
  router.get('/content-directory.xml', (req, res) => {
    res.set('Content-Type', 'text/xml');
    res.send(contentDirectorySCPD());
  });

  // ConnectionManager SCPD
  router.get('/connection-manager.xml', (req, res) => {
    res.set('Content-Type', 'text/xml');
    res.send(connectionManagerSCPD());
  });

  // ContentDirectory Control
  router.post('/control/ContentDirectory', bodyParser.text({ type: '*/*', limit: '2mb' }), async (req, res) => {
    const soapAction = req.headers['soapaction'] || '';
    let body;
    try {
      body = await xml2js.parseStringPromise(req.body, { explicitArray: false, ignoreAttrs: false });
    } catch (e) {
      res.status(400).send('Bad XML');
      return;
    }
    const bodyEl = body?.Envelope?.Body || body?.['s:Envelope']?.['s:Body'] || {};
    if (soapAction.includes('GetSystemUpdateID') || bodyEl.GetSystemUpdateID || bodyEl['u:GetSystemUpdateID']) {
      const uid = typeof global.__getSystemUpdateId === 'function' ? global.__getSystemUpdateId() : 1;
      res.set('Content-Type', 'text/xml; charset=utf-8');
      res.send(`<?xml version="1.0" encoding="UTF-8"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/"><s:Body><u:GetSystemUpdateIDResponse xmlns:u="urn:schemas-upnp-org:service:ContentDirectory:1"><Id>${uid}</Id></u:GetSystemUpdateIDResponse></s:Body></s:Envelope>`);
      return;
    }
    const browseReq = bodyEl.Browse || bodyEl['u:Browse'];
    if (!browseReq) {
      res.set('Content-Type', 'text/xml');
      res.send(emptyActionResponse());
      return;
    }

    const objectId = browseReq.ObjectID || browseReq['ObjectID'] || '0';
    const browseFlag = browseReq.BrowseFlag || 'BrowseDirectChildren';
    const startIndex = browseReq.StartingIndex || '0';
    const requestedCount = browseReq.RequestedCount || '0';

    const result = await browse({ objectId, browseFlag, startIndex, requestedCount, port, cfg });
    res.set('Content-Type', 'text/xml; charset=utf-8');
    res.send(result);
  });

  // ConnectionManager Control (minimal)
  router.post('/control/ConnectionManager', bodyParser.text({ type: '*/*', limit: '1mb' }), (req, res) => {
    res.set('Content-Type', 'text/xml');
    res.send(`<?xml version="1.0"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><u:GetProtocolInfoResponse xmlns:u="urn:schemas-upnp-org:service:ConnectionManager:1"><Source>http-get:*:video/mp4:*,http-get:*:video/x-msvideo:*,http-get:*:audio/mpeg:*,http-get:*:audio/aac:*,http-get:*:image/jpeg:*</Source><Sink></Sink></u:GetProtocolInfoResponse></s:Body></s:Envelope>`);
  });

  // Event subscription stubs (SUBSCRIBE/UNSUBSCRIBE from UPnP clients)
  router.all(['/events/ContentDirectory', '/events/ConnectionManager'], (req, res) => res.status(200).end());

  // Media streaming (GET and HEAD supported for DLNA clients)
  router.all('/media/:encoded', async (req, res) => {
    if (req.method !== 'GET' && req.method !== 'HEAD') {
      return res.status(405).end();
    }

    const encoded = req.params.encoded;
    let filePath;
    try {
      filePath = Buffer.from(encoded, 'base64url').toString('utf8');
    } catch {
      return res.status(400).send('Bad path');
    }

    if (!fs.existsSync(filePath)) return res.status(404).send('File not found');

    const mediaType = getMediaType(filePath);
    const ext = path.extname(filePath).toLowerCase();
    const stat = fs.statSync(filePath);
    const fileSize = stat.size;

    // Images
    if (mediaType === 'image') {
      res.set({
        'Content-Type': getMimeType(filePath),
        'Content-Length': fileSize,
        'transferMode.dlna.org': 'Interactive',
        'contentFeatures.dlna.org': 'DLNA.ORG_PN=JPEG_MED;DLNA.ORG_FLAGS=00f00000000000000000000000000000',
      });
      if (req.method === 'HEAD') return res.end();
      return fs.createReadStream(filePath).pipe(res);
    }

    // 1. Get cached/probed metadata (duration, probe data, size, compatibility)
    const meta = await getMetadata(filePath);
    const totalDuration = meta.duration || 0;
    const probeData = meta.probeData;

    // 2. Transcoding decision
    const forceTranscode = req.query.t === 'ts' || req.query.t === '1';
    let needTranscode = forceTranscode;
    if (!needTranscode && cfg.transcoding?.enabled && mediaType === 'video') {
      needTranscode = !meta.isCompatible;
    }

    // 3. Time Seeking support (TimeSeekRange.dlna.org and Range: npt= / bytes=)
    const timeSeekHdr = req.headers['timeseekrange.dlna.org'] || req.headers['timeseekrange'];
    const rangeHdr = req.headers['range'];

    let seekSeconds = 0;
    if (timeSeekHdr) {
      seekSeconds = parseNpt(timeSeekHdr);
    } else if (rangeHdr && rangeHdr.includes('npt=')) {
      seekSeconds = parseNpt(rangeHdr);
    }

    // Transcoded streaming (MPEG-TS container — universal on Panasonic Viera and other TVs)
    if (needTranscode && cfg.transcoding?.enabled !== false) {
      // If client sent Range: bytes=XXXX- for transcoded stream, map to time offset
      let byteRangeStart = 0;
      if (!seekSeconds && rangeHdr && rangeHdr.startsWith('bytes=')) {
        const bMatch = rangeHdr.match(/bytes=(\d+)-/);
        if (bMatch && fileSize > 0 && totalDuration > 0) {
          byteRangeStart = parseInt(bMatch[1], 10);
          seekSeconds = Math.floor((byteRangeStart / fileSize) * totalDuration);
        }
      }

      if (seekSeconds < 0) seekSeconds = 0;
      if (totalDuration > 0 && seekSeconds >= totalDuration) seekSeconds = Math.max(0, totalDuration - 2);

      console.log(`[stream] transcoding to MPEG-TS: ${path.basename(filePath)} (seek=${seekSeconds}s / ${totalDuration}s)`);

      // Профиль AVC заявляем только для H.264; для HEVC ТВ сам определит кодек по потоку
      const outIsHevc = (meta.videoCodec === 'hevc') && cfg.transcoding?.copyHevc !== false;
      const pnPart = outIsHevc ? '' : 'DLNA.ORG_PN=AVC_TS_HD_50_AC3_T;';
      const transcodeHeaders = {
        'Content-Type': 'video/vnd.dlna.mpeg-tts',
        'transferMode.dlna.org': 'Streaming',
        'contentFeatures.dlna.org': `${pnPart}DLNA.ORG_OP=10;DLNA.ORG_CI=1;DLNA.ORG_FLAGS=41100000000000000000000000000000`,
        'RealTimeInfo.dlna.org': 'DLNA.ORG_TLR=0',
        'Connection': 'keep-alive',
      };

      // Only send TimeSeekRange header if the client actually requested time seek or non-zero seek
      if (timeSeekHdr || seekSeconds > 0) {
        const nptStart = formatDuration(seekSeconds);
        const nptTotal = formatDuration(totalDuration);
        transcodeHeaders['TimeSeekRange.dlna.org'] = `npt=${nptStart}-${nptTotal}/${nptTotal}`;
        transcodeHeaders['X-Seek-Range'] = `npt=${nptStart}-${nptTotal}/${nptTotal}`;
      }

      res.set(transcodeHeaders);
      if (req.method === 'HEAD') return res.end();

      const cmd = createTranscodeStream(filePath, cfg, res, probeData, seekSeconds, {
        forceReencodeVideo: !!meta.hasTimestampAnomaly,
      });
      req.on('close', () => {
        try { cmd.kill('SIGKILL'); } catch (_) {}
      });
      return;
    }

    // Direct streaming for native formats (MP4, AVI, MPEG, TS, MKV, MP3, etc.)
    let mimeType = getMimeType(filePath);
    let dlnaPn = '*';
    if (ext === '.mp4' || ext === '.m4v' || ext === '.mov') {
      mimeType = 'video/mp4';
      dlnaPn = 'AVC_MP4_HP_HD_AAC';
    } else if (ext === '.avi') {
      mimeType = 'video/x-msvideo';
      dlnaPn = 'AVI';
    } else if (ext === '.mpg' || ext === '.mpeg' || ext === '.vob') {
      mimeType = 'video/mpeg';
      dlnaPn = 'MPEG_PS_PAL';
    } else if (ext === '.ts' || ext === '.m2ts' || ext === '.mts') {
      mimeType = 'video/vnd.dlna.mpeg-tts';
      dlnaPn = 'AVC_TS_MP_HD_AC3_ISO';
    } else if (ext === '.mkv') {
      mimeType = 'video/x-matroska';
      dlnaPn = 'MATROSKA';
    } else if (ext === '.mp3') {
      mimeType = 'audio/mpeg';
      dlnaPn = 'MP3';
    }

    const dlnaPnPart = dlnaPn !== '*' ? `DLNA.ORG_PN=${dlnaPn};` : '';
    const dlnaHeaders = {
      'transferMode.dlna.org': 'Streaming',
      // 0x21900000 = BYTE_BASED_SEEK | TM_S | TM_I | DLNA_V15
      'contentFeatures.dlna.org': `${dlnaPnPart}DLNA.ORG_OP=01;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=21900000000000000000000000000000`,
      'RealTimeInfo.dlna.org': 'DLNA.ORG_TLR=0',
      'Accept-Ranges': 'bytes',
      'Connection': 'keep-alive',
    };

    const range = req.headers.range;
    if (range) {
      const m = range.match(/bytes=(\d*)-(\d*)/);
      if (!m || (!m[1] && !m[2])) {
        return res.status(416).set('Content-Range', `bytes */${fileSize}`).end();
      }
      let start = m[1] ? parseInt(m[1], 10) : Math.max(0, fileSize - parseInt(m[2], 10));
      let end = m[1] && m[2] ? parseInt(m[2], 10) : fileSize - 1;
      if (end >= fileSize) end = fileSize - 1;
      if (Number.isNaN(start) || Number.isNaN(end) || start < 0 || start > end || start >= fileSize) {
        return res.status(416).set('Content-Range', `bytes */${fileSize}`).end();
      }
      const chunkSize = end - start + 1;

      res.status(206);
      res.set({
        ...dlnaHeaders,
        'Content-Range': `bytes ${start}-${end}/${fileSize}`,
        'Content-Length': chunkSize,
        'Content-Type': mimeType,
      });
      if (req.method === 'HEAD') return res.end();
      pipeWithBuffer(fs.createReadStream(filePath, { start, end, highWaterMark: READ_CHUNK }), res, req);
    } else {
      res.set({
        ...dlnaHeaders,
        'Content-Length': fileSize,
        'Content-Type': mimeType,
      });
      if (req.method === 'HEAD') return res.end();
      pipeWithBuffer(fs.createReadStream(filePath, { highWaterMark: READ_CHUNK }), res, req);
    }
  });

  return router;
}

function emptyActionResponse() {
  return `<?xml version="1.0"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body></s:Body></s:Envelope>`;
}

function contentDirectorySCPD() {
  return `<?xml version="1.0" encoding="UTF-8"?>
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
    <action><name>GetSearchCapabilities</name>
      <argumentList><argument><name>SearchCaps</name><direction>out</direction><relatedStateVariable>SearchCapabilities</relatedStateVariable></argument></argumentList>
    </action>
    <action><name>GetSortCapabilities</name>
      <argumentList><argument><name>SortCaps</name><direction>out</direction><relatedStateVariable>SortCapabilities</relatedStateVariable></argument></argumentList>
    </action>
    <action><name>GetSystemUpdateID</name>
      <argumentList><argument><name>Id</name><direction>out</direction><relatedStateVariable>SystemUpdateID</relatedStateVariable></argument></argumentList>
    </action>
  </actionList>
  <serviceStateTable>
    <stateVariable sendEvents="no"><name>A_ARG_TYPE_ObjectID</name><dataType>string</dataType></stateVariable>
    <stateVariable sendEvents="no"><name>A_ARG_TYPE_Result</name><dataType>string</dataType></stateVariable>
    <stateVariable sendEvents="no"><name>A_ARG_TYPE_BrowseFlag</name><dataType>string</dataType><allowedValueList><allowedValue>BrowseMetadata</allowedValue><allowedValue>BrowseDirectChildren</allowedValue></allowedValueList></stateVariable>
    <stateVariable sendEvents="no"><name>A_ARG_TYPE_Filter</name><dataType>string</dataType></stateVariable>
    <stateVariable sendEvents="no"><name>A_ARG_TYPE_SortCriteria</name><dataType>string</dataType></stateVariable>
    <stateVariable sendEvents="no"><name>A_ARG_TYPE_Index</name><dataType>ui4</dataType></stateVariable>
    <stateVariable sendEvents="no"><name>A_ARG_TYPE_Count</name><dataType>ui4</dataType></stateVariable>
    <stateVariable sendEvents="no"><name>A_ARG_TYPE_UpdateID</name><dataType>ui4</dataType></stateVariable>
    <stateVariable sendEvents="yes"><name>SystemUpdateID</name><dataType>ui4</dataType></stateVariable>
    <stateVariable sendEvents="no"><name>SearchCapabilities</name><dataType>string</dataType></stateVariable>
    <stateVariable sendEvents="no"><name>SortCapabilities</name><dataType>string</dataType></stateVariable>
  </serviceStateTable>
</scpd>`;
}

function connectionManagerSCPD() {
  return `<?xml version="1.0" encoding="UTF-8"?>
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
    <stateVariable sendEvents="no"><name>A_ARG_TYPE_ConnectionID</name><dataType>i4</dataType></stateVariable>
    <stateVariable sendEvents="no"><name>CurrentConnectionIDs</name><dataType>string</dataType></stateVariable>
  </serviceStateTable>
</scpd>`;
}

module.exports = { createDlnaRouter };
