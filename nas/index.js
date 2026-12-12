'use strict';

// ─── Глобальная защита от краша ───────────────────────────────────────────────
// Один битый файл / ошибка ffmpeg не должны убивать весь сервер
process.on('uncaughtException', (err) => {
  console.error('[HMS] Необработанное исключение (сервер продолжает работу):', err.message);
  if (err.stack) console.error(err.stack.split('\n').slice(0, 4).join('\n'));
});
process.on('unhandledRejection', (reason) => {
  const msg = reason instanceof Error ? reason.message : String(reason);
  console.error('[HMS] Необработанный Promise rejection (сервер продолжает работу):', msg);
});

const express = require('express');
const http    = require('http');
const path    = require('path');
const os      = require('os');
const { v4: uuidv4 } = require('uuid');

const configManager = require('./src/config');
const SSDPServer    = require('./src/ssdp');
const { createDlnaRouter } = require('./src/dlnaRouter');
const { createWebRouter  } = require('./src/webRouter');
const library = require('./src/mediaLibrary');
const updateChecker = require('./src/updateChecker');

// ─── In-memory request log (shared via global for webRouter) ─────────────────
const REQUEST_LOG = [];
const MAX_LOG = 500;
function addRequestLog(entry) {
  REQUEST_LOG.unshift(entry);
  if (REQUEST_LOG.length > MAX_LOG) REQUEST_LOG.length = MAX_LOG;
}
global.__dlnaRequestLog = REQUEST_LOG;
global.__dlnaAddLog     = addRequestLog;

// ─── SystemUpdateID — incremented whenever the library changes ────────────────
// UPnP clients (TVs) can detect new content via this counter.
let systemUpdateId = 1;
function bumpUpdateId() { systemUpdateId++; }
global.__getSystemUpdateId = () => systemUpdateId;

// ─── Server on/off state ──────────────────────────────────────────────────────
let _dlnaRunning = true;   // DLNA serving requests
let _ssdpInst    = null;   // active SSDP instance
global.__dlnaState = {
  get running()  { return _dlnaRunning; },
  get scanning() { return library.stats.scanning; },
  get stats()    { return library.stats; },
};

// ─── Config ───────────────────────────────────────────────────────────────────
let cfg = configManager.load();
if (!cfg._uuid) { cfg._uuid = 'uuid:' + uuidv4(); configManager.save(cfg); }

function reload() {
  cfg = configManager.load();
  console.log('[HMS] Конфиг перезагружен');
  // Re-scan & re-watch after config change
  library.scan(cfg).then(() => library.watch(cfg, onLibraryUpdate));
}
function getCfg() { return cfg; }

// ─── HTTP / Express ───────────────────────────────────────────────────────────
const app     = express();
const dlnaApp = express();

const netUtils = require('./src/netUtils');
let LOCAL_IP = '127.0.0.1';   // заполняется в main() через netUtils.detectLanIp()
const NET_CHECK_INTERVAL_MS = 30000;

// ─── Library change handler ───────────────────────────────────────────────────
function onLibraryUpdate(info) {
  bumpUpdateId();
  console.log(`[lib] Медиатека обновлена (updateId=${systemUpdateId}): ${info.type} ${info.path || ''}`);
}

// ─── DLNA on/off API (for web UI) ─────────────────────────────────────────────
global.__dlnaStart = async function() {
  if (_dlnaRunning) return { ok: true, msg: 'Already running' };
  _dlnaRunning = true;
  if (!_ssdpInst) _ssdpInst = await startSsdp();
  console.log('[HMS] DLNA включён');
  return { ok: true };
};

global.__dlnaStop = async function() {
  if (!_dlnaRunning) return { ok: true, msg: 'Already stopped' };
  _dlnaRunning = false;
  if (_ssdpInst) { try { _ssdpInst.stop(); } catch(_){} _ssdpInst = null; }
  console.log('[HMS] DLNA выключен');
  return { ok: true };
};

global.__libRescan = async function() {
  await library.scan(cfg);
  library.watch(cfg, onLibraryUpdate);
  bumpUpdateId();
  return { ok: true, stats: library.stats };
};

// ─── Mount routers ────────────────────────────────────────────────────────────
function mountRouters() {
  const dlnaPort = cfg.server.port || 8200;

  // Request logging + on/off gate middleware
  dlnaApp.use((req, res, next) => {
    // When DLNA is stopped, still serve the description.xml so the TV
    // can see the server, but return 503 for browse/stream requests.
    if (!_dlnaRunning && !req.path.endsWith('description.xml')) {
      res.status(503).send('DLNA server paused');
      return;
    }
    const start = Date.now();
    res.on('finish', () => {
      const entry = {
        ts: new Date().toISOString(),
        method: req.method,
        path: req.path,
        status: res.statusCode,
        ip: req.headers['x-forwarded-for'] || req.socket.remoteAddress || '',
        ms: Date.now() - start,
        soapAction: req.headers['soapaction'] || '',
        range: req.headers['range'] || '',
        timeSeek: req.headers['timeseekrange.dlna.org'] || '',
        ua: req.headers['user-agent'] || '',
      };
      addRequestLog(entry);
      const lvl = res.statusCode >= 500 ? 'ERROR' : res.statusCode >= 400 ? 'WARN' : 'INFO';
      console.log(`[DLNA][${lvl}] ${req.method} ${req.path} → ${res.statusCode} (${entry.ms}ms) ip=${entry.ip}${entry.soapAction ? ' soap=' + entry.soapAction : ''}`);
    });
    next();
  });

  const dlnaRouter = createDlnaRouter(cfg, dlnaPort);
  dlnaApp.use('/dlna', dlnaRouter);
  dlnaApp.use('/', dlnaRouter);
  app.use('/', createWebRouter(getCfg, reload));
}

mountRouters();

// ─── Start DLNA HTTP server ───────────────────────────────────────────────────
function startDlnaServer() {
  return new Promise((resolve, reject) => {
    const dlnaPort = cfg.server.port || 8200;
    const dlnaServer = http.createServer(dlnaApp);
    dlnaServer.listen(dlnaPort, '0.0.0.0', () => {
      console.log(`[DLNA] HTTP сервер: http://${LOCAL_IP}:${dlnaPort}`);
      resolve(dlnaServer);
    });
    dlnaServer.on('error', (err) => {
      if (err.code === 'EADDRINUSE')
        console.error(`[DLNA] Порт ${dlnaPort} занят! Измените dlnaPort в config.json.`);
      reject(err);
    });
  });
}

// ─── Start web UI server ──────────────────────────────────────────────────────
function startWebServer() {
  return new Promise((resolve, reject) => {
    const webPort = cfg.server.webUiPort || 8888;
    app.listen(webPort, '0.0.0.0', () => {
      console.log(`[WEB] Управление: http://${LOCAL_IP}:${webPort}`);
      console.log(`[WEB] Также:      http://localhost:${webPort}`);
      resolve();
    });
    app.on('error', reject);
  });
}

// ─── SSDP ─────────────────────────────────────────────────────────────────────
async function startSsdp() {
  const dlnaPort = cfg.server.port || 8200;
  const location = `http://${LOCAL_IP}:${dlnaPort}/dlna/description.xml`;
  const ssdp = new SSDPServer({
    usn: cfg._uuid, location,
    serverName: cfg.server.name || 'HomeMediaServer',
    localIp: LOCAL_IP,
  });
  try {
    await ssdp.start();
    console.log(`[SSDP] Объявление: ${location}`);
    return ssdp;
  } catch (e) {
    console.warn('[SSDP] Ошибка запуска:', e.message);
    return null;
  }
}

// ─── Слежение за сменой сети (перетыкание кабеля, Wi-Fi ↔ Ethernet) ─────────────
function watchNetwork() {
  setInterval(async () => {
    try {
      const ip = await netUtils.detectLanIp(cfg.server.advertiseIp);
      if (ip === LOCAL_IP) return;
      console.log(`[NET] IP изменился: ${LOCAL_IP} → ${ip}, перезапуск SSDP`);
      LOCAL_IP = ip;
      try { _ssdpInst?.stop(); } catch (_) {}
      _ssdpInst = _dlnaRunning ? await startSsdp() : null;
      bumpUpdateId();
    } catch (e) {
      console.warn('[NET] Ошибка проверки сети:', e.message);
    }
  }, NET_CHECK_INTERVAL_MS).unref();
}

// ─── Main ─────────────────────────────────────────────────────────────────────
(async () => {
  console.log('');
  console.log('  DLNA+ NAS mini-server — DLNA/UPnP Media Server');
  console.log('');

  try {
    LOCAL_IP = await netUtils.detectLanIp(cfg.server.advertiseIp);
    console.log(`[NET] Кандидаты: ${netUtils.listCandidates().map(c => `${c.name}=${c.ip}`).join(', ')}`);
    console.log(`[NET] Выбран IP: ${LOCAL_IP}`);

    await startDlnaServer();
    await startWebServer();
    _ssdpInst = await startSsdp();
    watchNetwork();
    updateChecker.startWeeklyChecker();

    // Scan and watch media library
    console.log('[lib] Сканирование медиатеки...');
    await library.scan(cfg);
    library.watch(cfg, onLibraryUpdate);

    const dlnaPort = cfg.server.port || 8200;
    const webPort  = cfg.server.webUiPort || 8888;

    console.log('');
    console.log('✅ Сервер запущен!');
    console.log(`   📡 DLNA:    http://${LOCAL_IP}:${dlnaPort}/dlna/description.xml`);
    console.log(`   🌐 Веб-UI:  http://${LOCAL_IP}:${webPort}`);
    console.log(`   📂 Файлов:  ${library.stats.totalFiles} в ${library.stats.totalDirs} папках`);
    console.log('');
  } catch (e) {
    console.error('❌ Ошибка запуска:', e.message);
    process.exit(1);
  }

  const shutdown = (sig) => {
    console.log(`\n[HMS] Завершение работы (${sig})...`);
    try { library.stopWatch(); } catch (_) {}
    try { _ssdpInst?.stop(); } catch (_) {}
    setTimeout(() => process.exit(0), 3000).unref();   // принудительно, если что-то держит процесс
    process.exit(0);
  };
  process.on('SIGINT',  () => shutdown('SIGINT'));
  process.on('SIGTERM', () => shutdown('SIGTERM'));
})();
