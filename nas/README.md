# DLNA+ NAS mini-server (v1.1.1)

Серверная редакция **DLNA+ mini-server** на Node.js + Docker (`node:20-alpine` с системным `ffmpeg`) для **Synology NAS (DSM 7.2+ Container Manager)** и любого **Docker** (`x86_64` / `ARM64`). Интерфейс веб-панели полностью унифицирован с десктопной версией Windows (**Frosted Translucent Glass**, `RU | EN`).

> **Русский** | **[English ↓](#english)**

---

## Русский

![DLNA+ NAS mini-server — Папки и PIN-доступ](assets/screenshot-nas-folders.png)

### Возможности

- **Единый интерфейс с Windows-версией**: полупрозрачная тёмная панель **Frosted Glass**, переключение `RU | EN`, идентичная навигация (Главная, Папки, Сервер и транскод, Журнал).
- **Работает на x86_64 и ARM64**: используется системный `ffmpeg` и `ffprobe` внутри контейнера.
- **Прямой запуск через Docker Compose (`network_mode: host`)**: автоматическое обнаружение телевизорами по SSDP multicast (`UDP 1900`).
- **Переименование папок и PIN-защита прямо в веб-панели (`:8888`)**: выбор каталога в смонтированных томах (`/volume1` …), настройка имени на ТВ и режима PIN (`hidden` / `prompt`).
- **Перемотка 4K / MKV / HEVC**: побайтовая отдача (`HTTP 206`) + транскодирование несовместимых аудио/видеодорожек.

![DLNA+ NAS mini-server — Сервер и транскод](assets/screenshot-nas-settings.png)

### Быстрый старт (Docker Compose)

1. Скачайте готовый архив **[dlna-plus-nas-mini-server-v1.1.1.zip](https://github.com/88888x88888x88888-ops/dlna-plus-mini-server/releases/latest/download/dlna-plus-nas-mini-server-v1.1.1.zip)** и распакуйте его на NAS (или используйте папку `nas/` из репозитория).
2. Проверьте пути томов в `docker-compose.yml` (`volumes` и `MEDIA_ROOTS`). Тома с медиа монтируются только для чтения (`:ro`).
3. Соберите и запустите контейнер:
   ```bash
   docker compose up -d --build
   ```
4. Откройте в браузере `http://IP_СЕРВЕРА:8888` и добавьте медиапапки.

> **Пошаговая инструкция для Synology DSM 7.2+ (Container Manager):** **[INSTALL-SYNOLOGY.md](INSTALL-SYNOLOGY.md)**

![DLNA+ NAS mini-server — Журнал событий](assets/screenshot-nas-log.png)

### Параметры `config.json`

Конфигурация сохраняется в `/data/config.json` (на Synology по умолчанию `/volume1/docker/dlna-plus-nas/config.json`) и переживает обновление контейнера:

| Параметр | По умолчанию | Описание |
| --- | --- | --- |
| `server.name` | `DLNA+ NAS mini-server` | Имя сервера на телевизоре |
| `server.port` | `8200` | Порт DLNA HTTP |
| `server.webUiPort` | `8888` | Порт веб-панели |
| `transcoding.enabled` | `true` | Перекодирование несовместимых форматов |
| `transcoding.copyHevc` | `true` | Отдавать HEVC напрямую без перекодирования |
| `transcoding.preset` | `veryfast` | Пресет скорости x264 (`ultrafast` для слабых CPU) |

> **Безопасность:** не пробрасывайте порты `8200` и `8888` в интернет — используйте сервер только внутри домашней локальной сети.

### Обратная связь и витрина приложений

- **Поставьте звезду (`★ Star`)** репозиторию — это помогает другим пользователям найти проект.
- **Все наши приложения (витрина):** [88888x88888x88888-ops/apps-catalog](https://github.com/88888x88888x88888-ops/apps-catalog) · [Веб-витрина](https://88888x88888x88888-ops.github.io/apps-catalog/)

---

## English

Server edition of **DLNA+ mini-server** built on Node.js + Docker (`node:20-alpine` with system `ffmpeg`) for **Synology NAS (`x86_64` / `ARM64`)** and Linux Docker hosts, featuring the exact same **Frosted Translucent Glass (`RU | EN`)** web interface as the Windows Desktop version.

### Key Features

- **Unified Frosted Glass UI**: identical layout, `RU | EN` language switcher, live telemetry, folder rename + remote-control PIN editor, transcoding controls, and request logs.
- **Cross-architecture Docker image (`x86_64` & `ARM64`)**: uses native Alpine `ffmpeg` + `ffprobe`.
- **Instant TV discovery**: uses `network_mode: host` for SSDP multicast (`UDP 1900`).
- **Read-only media mounts**: storage volumes mount `:ro`; configuration persists in `/data/config.json`.

### Quick Start (Docker Compose)

1. Download **[dlna-plus-nas-mini-server-v1.1.1.zip](https://github.com/88888x88888x88888-ops/dlna-plus-mini-server/releases/latest/download/dlna-plus-nas-mini-server-v1.1.1.zip)** and extract it onto your NAS.
2. Adjust `volumes` and `MEDIA_ROOTS` in `docker-compose.yml` to match your volumes.
3. Run:
   ```bash
   docker compose up -d --build
   ```
4. Open `http://NAS_IP:8888` and add your media folders.

> **Step-by-step Synology DSM 7.2+ guide:** **[INSTALL-SYNOLOGY.md](INSTALL-SYNOLOGY.md)**

---

- Author / Разработчик: **88**
- GitHub: [88888x88888x88888-ops/dlna-plus-mini-server](https://github.com/88888x88888x88888-ops/dlna-plus-mini-server)
- Windows Edition: **[../README.md](../README.md)**
- All apps / Витрина: [88888x88888x88888-ops/apps-catalog](https://github.com/88888x88888x88888-ops/apps-catalog) · [Web Storefront](https://88888x88888x88888-ops.github.io/apps-catalog/)
