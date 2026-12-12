'use strict';

const https = require('https');
const fs    = require('fs');
const os    = require('os');
const path  = require('path');

const APP_VERSION          = '1.1.1';
const GITHUB_REPO          = '88888x88888x88888-ops/dlna-plus-mini-server';
const WEEKLY_INTERVAL_SECS = 7 * 86400;
const LOOP_POLL_MS         = 6 * 3600 * 1000;
const STARTUP_DELAY_MS     = 20 * 1000;

function parseSemver(raw) {
  const clean = String(raw || '').trim().replace(/^v/i, '').split(/[-+]/)[0];
  if (!clean) return [0, 0, 0];
  const parts = clean.split('.').map((p) => Number.parseInt(p, 10));
  return [
    Number.isFinite(parts[0]) ? parts[0] : 0,
    Number.isFinite(parts[1]) ? parts[1] : 0,
    Number.isFinite(parts[2]) ? parts[2] : 0,
  ];
}

function isNewerVersion(candidate, current = APP_VERSION) {
  const c = parseSemver(candidate);
  const cur = parseSemver(current);
  for (let i = 0; i < 3; i++) {
    if (c[i] > cur[i]) return true;
    if (c[i] < cur[i]) return false;
  }
  return false;
}

function unixNowSecs() {
  return Math.floor(Date.now() / 1000);
}

function shouldRunWeeklyCheck(lastTs, nowTs = unixNowSecs()) {
  if (!lastTs || lastTs <= 0) return true;
  if (nowTs < lastTs) return true;
  return (nowTs - lastTs) >= WEEKLY_INTERVAL_SECS;
}

function hasWiredOrLanLink(ifaces = os.networkInterfaces()) {
  const names = Object.keys(ifaces || {});
  let anyExternal = false;
  let anyNonWifi = false;
  for (const name of names) {
    const entries = ifaces[name] || [];
    for (const addr of entries) {
      if (addr.family === 'IPv4' && !addr.internal) {
        anyExternal = true;
        if (!/^(wlan|wl|wi-?fi)/i.test(name) && !/wi-?fi|wireless/i.test(name)) {
          anyNonWifi = true;
        }
      }
    }
  }
  return anyExternal && anyNonWifi;
}

function resolveStatePath() {
  if (process.env.UPDATE_STATE_PATH) return process.env.UPDATE_STATE_PATH;
  const dataDir = process.env.DATA_DIR || (fs.existsSync('/data') ? '/data' : os.tmpdir());
  return path.join(dataDir, 'dlna-plus-update-state.json');
}

function loadState() {
  try {
    const p = resolveStatePath();
    if (!fs.existsSync(p)) return { lastCheckTs: 0, cached: null };
    const raw = JSON.parse(fs.readFileSync(p, 'utf8'));
    return {
      lastCheckTs: Number(raw.lastCheckTs) || 0,
      cached: raw.cached && typeof raw.cached === 'object' ? raw.cached : null,
    };
  } catch {
    return { lastCheckTs: 0, cached: null };
  }
}

function saveState(state) {
  try {
    const p = resolveStatePath();
    fs.mkdirSync(path.dirname(p), { recursive: true });
    fs.writeFileSync(p, JSON.stringify(state, null, 2), 'utf8');
  } catch {
    // Non-fatal on read-only containers
  }
}

let _memState = loadState();

function fetchLatestReleaseJson() {
  return new Promise((resolve, reject) => {
    const req = https.get(
      `https://api.github.com/repos/${GITHUB_REPO}/releases/latest`,
      {
        headers: {
          'User-Agent': `dlna-plus-nas-mini-server/${APP_VERSION}`,
          'Accept': 'application/vnd.github+json',
        },
        timeout: 10000,
      },
      (res) => {
        let body = '';
        res.setEncoding('utf8');
        res.on('data', (chunk) => { body += chunk; });
        res.on('end', () => {
          if (res.statusCode !== 200) {
            return reject(new Error(`GitHub HTTP ${res.statusCode}`));
          }
          try {
            resolve(JSON.parse(body));
          } catch (e) {
            reject(e);
          }
        });
      }
    );
    req.on('timeout', () => { req.destroy(new Error('GitHub request timed out')); });
    req.on('error', reject);
  });
}

async function checkNow() {
  const now = unixNowSecs();
  try {
    const rel = await fetchLatestReleaseJson();
    const tag = String(rel.tag_name || '').trim();
    const latestVersion = tag.replace(/^v/i, '');
    const available = isNewerVersion(latestVersion, APP_VERSION);
    const nasAsset = (rel.assets || []).find((a) => /nas.*\.zip$/i.test(String(a.name || '')));
    const result = {
      ok: true,
      currentVersion: APP_VERSION,
      latestVersion,
      available,
      releaseUrl: rel.html_url || `https://github.com/${GITHUB_REPO}/releases/latest`,
      downloadUrl: (nasAsset && nasAsset.browser_download_url) || rel.html_url || '',
      checkedAtTs: now,
    };
    _memState = { lastCheckTs: now, cached: result };
    saveState(_memState);
    if (available) {
      console.log(`[UPDATER] Доступна новая версия NAS v${latestVersion} (текущая v${APP_VERSION}): ${result.releaseUrl}`);
    }
    return result;
  } catch (e) {
    return {
      ok: false,
      currentVersion: APP_VERSION,
      latestVersion: _memState.cached?.latestVersion || APP_VERSION,
      available: Boolean(_memState.cached?.available),
      releaseUrl: _memState.cached?.releaseUrl || `https://github.com/${GITHUB_REPO}/releases`,
      downloadUrl: _memState.cached?.downloadUrl || '',
      checkedAtTs: _memState.lastCheckTs || 0,
      error: e.message || String(e),
    };
  }
}

function getCachedStatus() {
  if (_memState.cached) return { ..._memState.cached, lastCheckTs: _memState.lastCheckTs };
  return {
    ok: true,
    currentVersion: APP_VERSION,
    latestVersion: APP_VERSION,
    available: false,
    releaseUrl: `https://github.com/${GITHUB_REPO}/releases`,
    downloadUrl: '',
    lastCheckTs: _memState.lastCheckTs || 0,
  };
}

function startWeeklyChecker() {
  const runIfDue = () => {
    const now = unixNowSecs();
    if (shouldRunWeeklyCheck(_memState.lastCheckTs, now) && hasWiredOrLanLink()) {
      checkNow().catch(() => {});
    }
  };
  setTimeout(runIfDue, STARTUP_DELAY_MS).unref();
  setInterval(runIfDue, LOOP_POLL_MS).unref();
}

module.exports = {
  APP_VERSION,
  WEEKLY_INTERVAL_SECS,
  parseSemver,
  isNewerVersion,
  shouldRunWeeklyCheck,
  hasWiredOrLanLink,
  checkNow,
  getCachedStatus,
  startWeeklyChecker,
};
