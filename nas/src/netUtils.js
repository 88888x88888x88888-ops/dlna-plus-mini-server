'use strict';

/**
 * Определение LAN-IP, по которому сервер объявляет себя телевизору.
 *
 * Проблема: os.networkInterfaces() на Windows возвращает и ОТКЛЮЧЁННЫЕ адаптеры
 * со статическим IP. Если первым попадается мёртвый адаптер, SSDP объявляет
 * недоступный адрес, и ТВ сервер не видит.
 *
 * Решение: спрашиваем у ОС, с какого IP реально уйдёт пакет (UDP connect
 * не отправляет данных, только выбирает маршрут). Отключённые адаптеры
 * в маршрутизации не участвуют.
 */

const os = require('os');
const dgram = require('dgram');
const net = require('net');

const PROBE_TARGET = '8.8.8.8';
const PROBE_TIMEOUT_MS = 1500;

let currentIp = '127.0.0.1';

function isPrivateLan(ip) {
  return ip.startsWith('192.168.') || ip.startsWith('10.') ||
    /^172\.(1[6-9]|2\d|3[01])\./.test(ip);
}

function listCandidates(ifaces = os.networkInterfaces()) {
  const out = [];
  for (const name of Object.keys(ifaces)) {
    for (const iface of ifaces[name] || []) {
      if (iface.family !== 'IPv4' && iface.family !== 4) continue;
      if (iface.internal) continue;
      const ip = iface.address;
      if (ip.startsWith('169.254.') || ip.startsWith('198.18.') || ip.startsWith('198.19.')) continue;
      out.push({ ip, name });
    }
  }
  return out;
}

function chooseIp({ candidates, routedIp, override }) {
  if (override && net.isIPv4(override)) return override;
  const known = new Set(candidates.map(c => c.ip));
  if (routedIp && isPrivateLan(routedIp) && known.has(routedIp)) return routedIp;
  const preferred = candidates.find(c => isPrivateLan(c.ip));
  return (preferred || candidates[0])?.ip || '127.0.0.1';
}

/** IP, с которого ОС отправит пакет в сторону target (или null). */
function probeRoutedIp(target = PROBE_TARGET) {
  return new Promise((resolve) => {
    const sock = dgram.createSocket('udp4');
    let done = false;
    const finish = (ip) => {
      if (done) return;
      done = true;
      try { sock.close(); } catch (_) {}
      resolve(ip);
    };
    const timer = setTimeout(() => finish(null), PROBE_TIMEOUT_MS);
    timer.unref();
    sock.on('error', () => finish(null));
    try {
      sock.connect(53, target, () => {
        try { finish(sock.address().address); } catch (_) { finish(null); }
      });
    } catch (_) {
      finish(null);
    }
  });
}

async function detectLanIp(override) {
  const routedIp = await probeRoutedIp();
  const ip = chooseIp({ candidates: listCandidates(), routedIp, override });
  currentIp = ip;
  return ip;
}

function getCurrentIp() { return currentIp; }

module.exports = { isPrivateLan, listCandidates, chooseIp, probeRoutedIp, detectLanIp, getCurrentIp };
