'use strict';
const fs = require('fs');
const path = require('path');

// DATA_DIR — папка для config.json (в Docker/NAS это смонтированный том, чтобы настройки переживали обновление)
const DATA_DIR = process.env.DATA_DIR || path.join(__dirname, '..');
const CONFIG_PATH = path.join(DATA_DIR, 'config.json');

function defaultConfig() {
  const def = JSON.parse(JSON.stringify(require('../config.json')));
  if (process.env.DATA_DIR) {
    // Первый запуск в Docker: Windows-пути и PIN из шаблона не нужны,
    // папки пользователь выбирает в веб-интерфейсе
    def.folders = [];
    delete def._uuid;
  }
  return def;
}

function load() {
  if (!fs.existsSync(CONFIG_PATH)) {
    const def = defaultConfig();
    save(def);
    return def;
  }
  return JSON.parse(fs.readFileSync(CONFIG_PATH, 'utf8'));
}

function save(cfg) {
  fs.mkdirSync(path.dirname(CONFIG_PATH), { recursive: true });
  fs.writeFileSync(CONFIG_PATH, JSON.stringify(cfg, null, 2), 'utf8');
}

module.exports = { load, save, CONFIG_PATH };
