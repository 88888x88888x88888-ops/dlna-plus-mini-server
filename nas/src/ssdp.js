'use strict';

const { Server: SSDPLib } = require('node-ssdp');

class SSDPServer {
  constructor(opts = {}) {
    this.uuid       = opts.usn || ('uuid:' + require('uuid').v4());
    this.location   = opts.location;   // full URL string
    this.serverName = opts.serverName || 'HomeMediaServer';
    this.localIp    = opts.localIp || undefined;
    this._server    = null;
  }

  start() {
    return new Promise((resolve) => {
      try {
        this._server = new SSDPLib({
          // Pass location as full URL string — node-ssdp uses it verbatim in LOCATION header
          location:       this.location,
          udn:            this.uuid,
          // Advertise on the LAN interface
          sourceIp:       this.localIp,
          adInterval:     30000,  // раз в 30 с — достаточно, ТВ также ищут сервер через M-SEARCH
          allowWildcards: true,
        });

        this._server.addUSN('upnp:rootdevice');
        this._server.addUSN('urn:schemas-upnp-org:device:MediaServer:1');
        this._server.addUSN('urn:schemas-upnp-org:service:ContentDirectory:1');
        this._server.addUSN('urn:schemas-upnp-org:service:ConnectionManager:1');

        // NOTIFY alive не логируем: на NAS с несколькими интерфейсами это тысячи строк
        this._server.on('advertise-bye', () => {});

        this._server.on('error', (e) => {
          console.warn('[SSDP] error:', e.message);
        });

        this._server.start();


        console.log(`[SSDP] Started. Interface: ${this.localIp || 'auto'}`);
        console.log(`[SSDP] LOCATION: ${this.location}`);
        resolve();

      } catch (e) {
        console.warn('[SSDP] failed to start:', e.message);
        resolve();
      }
    });
  }

  stop() {
    try { this._server?.stop(); } catch (_) {}
  }
}

module.exports = SSDPServer;
