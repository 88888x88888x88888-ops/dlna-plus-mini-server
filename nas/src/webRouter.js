'use strict';

const express = require('express');
const path    = require('path');
const fs      = require('fs');
const os      = require('os');

const PUBLIC_DIR    = path.join(__dirname, '..', 'public');
const configManager = require('./config');
const { v4: uuidv4 } = require('uuid');

// SVG фавикон — антенна с градиентом в стиле приложения
const FAVICON_SVG = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">
  <rect width="32" height="32" rx="8" fill="#080c14"/>
  <defs>
    <linearGradient id="g" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#4f8ef7"/>
      <stop offset="100%" stop-color="#8b5cf6"/>
    </linearGradient>
  </defs>
  <!-- Антенна -->
  <line x1="16" y1="6" x2="16" y2="22" stroke="url(#g)" stroke-width="2" stroke-linecap="round"/>
  <!-- Дуги сигнала -->
  <path d="M9 10 Q9 6 13 6" stroke="url(#g)" stroke-width="1.8" fill="none" stroke-linecap="round"/>
  <path d="M23 10 Q23 6 19 6" stroke="url(#g)" stroke-width="1.8" fill="none" stroke-linecap="round"/>
  <path d="M6 13 Q6 4 16 4" stroke="url(#g)" stroke-width="1.4" fill="none" stroke-linecap="round" opacity="0.6"/>
  <path d="M26 13 Q26 4 16 4" stroke="url(#g)" stroke-width="1.4" fill="none" stroke-linecap="round" opacity="0.6"/>
  <!-- Основание антенны -->
  <rect x="10" y="22" width="12" height="3" rx="1.5" fill="url(#g)"/>
  <rect x="13" y="25" width="6" height="2" rx="1" fill="url(#g)" opacity="0.7"/>
</svg>`;

function createWebRouter(getCfg, reload) {
  const router = express.Router();

  // Favicon (SVG)
  router.get('/favicon.ico', (req, res) => {
    res.set('Content-Type', 'image/svg+xml');
    res.set('Cache-Control', 'public, max-age=86400');
    res.send(FAVICON_SVG);
  });
  router.get('/favicon.svg', (req, res) => {
    res.set('Content-Type', 'image/svg+xml');
    res.set('Cache-Control', 'public, max-age=86400');
    res.send(FAVICON_SVG);
  });

  // Serve all static files from public/ (including index.html)
  router.use(express.static(PUBLIC_DIR));

  // Fallback: serve index.html for any non-API GET request
  router.get('/', (req, res) => {
    res.sendFile('index.html', { root: PUBLIC_DIR });
  });

  // API: get config
  router.get('/api/config', (req, res) => {
    const cfg = getCfg();
    // Sanitize: don't send actual file paths if needed (here we do for UI)
    res.json(cfg);
  });

  // API: update server settings
  router.post('/api/server', express.json(), (req, res) => {
    const cfg = getCfg();
    Object.assign(cfg.server, req.body);
    configManager.save(cfg);
    reload();
    res.json({ ok: true });
  });

  // API: update transcoding settings
  router.post('/api/transcoding', express.json(), (req, res) => {
    const cfg = getCfg();
    Object.assign(cfg.transcoding, req.body);
    configManager.save(cfg);
    reload();
    res.json({ ok: true });
  });

  // API: list folders
  router.get('/api/folders', (req, res) => {
    res.json(getCfg().folders || []);
  });

  // API: add folder
  router.post('/api/folders', express.json(), (req, res) => {
    const cfg = getCfg();
    const { name, folderPath, pin, pinMode, enabled } = req.body;
    if (!name || !folderPath) return res.status(400).json({ error: 'name and folderPath required' });
    if (!fs.existsSync(folderPath)) return res.status(400).json({ error: 'Path does not exist: ' + folderPath });
    const folder = {
      id: uuidv4().slice(0, 8),
      name,
      path: folderPath,
      pin: pin || null,
      pinMode: pinMode || 'hidden',
      enabled: enabled !== false,
    };
    cfg.folders = cfg.folders || [];
    cfg.folders.push(folder);
    configManager.save(cfg);
    res.json(folder);                    // сначала отвечаем — модалка закрывается
    setImmediate(() => reload());        // потом перезагружаем в фоне
  });

  // API: update folder
  router.put('/api/folders/:id', express.json(), (req, res) => {
    const cfg = getCfg();
    const folder = (cfg.folders || []).find(f => f.id === req.params.id);
    if (!folder) return res.status(404).json({ error: 'Not found' });
    const { name, folderPath, pin, pinMode, enabled } = req.body;

    // Определяем нужно ли полное пересканирование
    const pathChanged    = folderPath !== undefined && folderPath !== folder.path;
    const enabledChanged = enabled   !== undefined && enabled   !== folder.enabled;
    const needRescan     = pathChanged || enabledChanged;

    if (name      !== undefined) folder.name     = name;
    if (pin       !== undefined) folder.pin      = pin || null;
    if (pinMode   !== undefined) folder.pinMode  = pinMode;
    if (enabled   !== undefined) folder.enabled  = enabled;
    if (folderPath !== undefined) {
      if (!fs.existsSync(folderPath)) return res.status(400).json({ error: 'Path does not exist: ' + folderPath });
      folder.path = folderPath;
    }

    configManager.save(cfg);
    res.json(folder);  // отвечаем сразу — модалка закрывается

    if (needRescan) {
      // Путь или enabled изменились — нужно пересканировать (в фоне)
      setImmediate(() => reload());
    } else {
      // Только PIN/имя/режим — просто перечитываем конфиг в память, без сканирования
      setImmediate(() => { getCfg(); });
    }
  });

  // API: delete folder
  router.delete('/api/folders/:id', (req, res) => {
    const cfg = getCfg();
    cfg.folders = (cfg.folders || []).filter(f => f.id !== req.params.id);
    configManager.save(cfg);
    res.json({ ok: true });              // сначала отвечаем
    setImmediate(() => reload());        // потом перезагружаем в фоне
  });


  // API: browse filesystem (for folder picker)
  // На Linux/NAS корни = MEDIA_ROOTS + все /volume* (volume1, volume2, volumeUSB1 ...), найденные в контейнере
  const linuxRoots = () => {
    const set = new Set(
      (process.env.MEDIA_ROOTS || process.env.MEDIA_DIR || '')
        .split(',').map(s => s.trim()).filter(Boolean).map(s => path.resolve(s))
    );
    try {
      for (const e of fs.readdirSync('/', { withFileTypes: true })) {
        if (e.isDirectory() && /^volume/i.test(e.name)) set.add('/' + e.name);
      }
    } catch (_) {}
    return [...set].sort((a, b) => a.localeCompare(b, undefined, { numeric: true }));
  };
  const underRoot = (p, roots) => roots.some(r => {
    const rel = path.relative(r, path.resolve(p));
    return rel === '' || (!rel.startsWith('..') && !path.isAbsolute(rel));
  });

  router.get('/api/browse', (req, res) => {
    let dirPath = req.query.path || '';

    if (process.platform !== 'win32') {
      const roots = linuxRoots();
      if (roots.length === 0) return res.status(404).json({ error: 'Медиа-папки не смонтированы' });
      if (!dirPath) {
        return res.json({ path: '', items: roots.map(r => ({ name: r, path: r, type: 'drive' })) });
      }
      if (!underRoot(dirPath, roots)) return res.status(403).json({ error: 'Доступ запрещён' });
      try {
        const items = fs.readdirSync(dirPath, { withFileTypes: true })
          .filter(e => e.isDirectory() && !/^[@#$.]/.test(e.name) && e.name !== 'lost+found')
          .sort((a, b) => a.name.localeCompare(b.name))
          .map(e => ({ name: e.name, path: path.join(dirPath, e.name), type: 'folder' }));
        const isRoot = roots.includes(path.resolve(dirPath));
        const parent = isRoot ? '' : path.dirname(dirPath);
        return res.json({ path: dirPath, parent, items });
      } catch (e) {
        return res.status(403).json({ error: e.message });
      }
    }

    if (!dirPath) {
      // Return drive list on Windows
      const drives = [];
      for (const letter of 'ABCDEFGHIJKLMNOPQRSTUVWXYZ') {
        const drivePath = letter + ':\\';
        if (fs.existsSync(drivePath)) drives.push({ name: letter + ':', path: drivePath, type: 'drive' });
      }
      return res.json({ path: '', items: drives });
    }
    try {
      const entries = fs.readdirSync(dirPath, { withFileTypes: true });
      const items = entries
        .filter(e => e.isDirectory())
        .map(e => ({ name: e.name, path: path.join(dirPath, e.name), type: 'folder' }));
      const parent = path.dirname(dirPath) !== dirPath ? path.dirname(dirPath) : null;
      res.json({ path: dirPath, parent, items });
    } catch (e) {
      res.status(403).json({ error: e.message });
    }
  });

  // API: DLNA request log (for web UI live log panel)
  router.get('/api/logs', (req, res) => {
    const limit = parseInt(req.query.limit) || 100;
    const log = global.__dlnaRequestLog || [];
    res.json(log.slice(0, limit));
  });

  router.delete('/api/logs', (req, res) => {
    if (Array.isArray(global.__dlnaRequestLog)) global.__dlnaRequestLog.length = 0;
    res.json({ ok: true });
  });

  // API: create Windows desktop shortcut
  router.post('/api/shortcut', express.json(), (req, res) => {
    try {
      const cfg = getCfg();
      const port = cfg.server?.webUiPort || 8888;
      const name = (cfg.server?.name || 'DLNA+ NAS mini-server').replace(/[\\/:*?"<>|]/g, '_');
      // Try Desktop → если не найден, то домашнюю папку
      const desktopCandidates = [
        path.join(os.homedir(), 'Desktop'),
        path.join(os.homedir(), 'Рабочий стол'),
        path.join(os.homedir(), 'OneDrive', 'Desktop'),
        path.join(os.homedir(), 'OneDrive', 'Рабочий стол'),
      ];
      const desktop = desktopCandidates.find(p => fs.existsSync(p)) || os.homedir();
      const filePath = path.join(desktop, `${name}.url`);

      const content = [
        '[InternetShortcut]',
        `URL=http://localhost:${port}`,
        'IconIndex=0',
        // Если есть mshta или chrome, можно добавить HotKey
      ].join('\r\n') + '\r\n';

      fs.writeFileSync(filePath, content, 'utf8');
      console.log(`[Ярлык] Создан: ${filePath}`);
      res.json({ ok: true, path: filePath, desktop });
    } catch (e) {
      console.error('[Ярлык] Ошибка:', e.message);
      res.status(500).json({ ok: false, error: e.message });
    }
  });

  // API: DLNA on/off
  router.post('/api/dlna/start', async (req, res) => {
    const result = await (global.__dlnaStart?.() || Promise.resolve({ ok: false }));
    res.json(result);
  });

  router.post('/api/dlna/stop', async (req, res) => {
    const result = await (global.__dlnaStop?.() || Promise.resolve({ ok: false }));
    res.json(result);
  });

  // API: media library
  router.post('/api/library/rescan', async (req, res) => {
    const result = await (global.__libRescan?.() || Promise.resolve({ ok: false }));
    res.json(result);
  });

  router.get('/api/library/stats', (req, res) => {
    const lib = require('./mediaLibrary');
    res.json(lib.stats);
  });

  // API: update check (cached weekly + manual trigger)
  router.get('/api/update', (req, res) => {
    const updater = require('./updateChecker');
    res.json(updater.getCachedStatus());
  });

  router.post('/api/update/check', async (req, res) => {
    const updater = require('./updateChecker');
    const result = await updater.checkNow();
    res.json(result);
  });

  // API: server status
  router.get('/api/status', (req, res) => {
    const cfg = getCfg();
    const os = require('os');
    const ifaces = os.networkInterfaces();
    const ips = [];
    for (const name of Object.keys(ifaces)) {
      for (const iface of ifaces[name]) {
        if (iface.family === 'IPv4' && !iface.internal) ips.push(iface.address);
      }
    }
    const lib = require('./mediaLibrary');
    res.json({
      edition: 'DLNA+ NAS mini-server',
      version: '1.1.1',
      running: global.__dlnaState?.running !== false,
      dlnaPort: cfg.server.port,
      webPort: cfg.server.webUiPort,
      serverName: cfg.server.name,
      ips,
      folderCount: (cfg.folders || []).filter(f => f.enabled !== false).length,
      ffmpegReady: true,
      ffprobeReady: true,
      uptime: process.uptime(),
      library: lib.stats,
    });
  });

  return router;
}

module.exports = { createWebRouter };
