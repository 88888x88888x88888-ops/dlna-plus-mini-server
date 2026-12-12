# DLNA+ mini-server v1.1.4

Универсальный домашний **DLNA/UPnP медиасервер** с единым интерфейсом **Frosted Translucent Glass (`RU | EN`)** для двух платформ:
- **DLNA+ mini-server** — нативное приложение для **Windows 10/11** на Rust (~1.08 МБ).
- **DLNA+ NAS mini-server** (`nas/`) — серверная редакция для **Synology NAS / Docker** (`x86_64` / `ARM64`).

> **Русский** | **[English ↓](#english)**

---

## Русский

![DLNA+ mini-server — Главная (RU)](assets/screenshot-main-ru.png)

### Что нового в v1.1.4

- **Самовосстановление запуска (`Self-Healing Single Instance`)**: при повторном клике проверка живого отклика окна через `SendMessageTimeoutW`, автоматическое снятие зависшей или скрытой копии процесса, ретраи захвата портов DLNA/Web и восстановление `config.json` из `config.json.bak` при повреждении.

- **Еженедельная автопроверка обновлений GitHub Releases**: фоновая проверка раз в 7 дней при подключении по проводному Ethernet (Windows) или LAN (NAS), плюс ручная проверка по кнопке и уведомление о новой версии в трее / шапке Web UI.
- **Редактирование имени сервера на ТВ в приложении Windows**: во вкладке «Сервер и транскод» можно менять отображаемое имя сервера без открытия веб-панели.
- **Нативное переименование папок и настройка PIN в окне Windows**: кнопка **«Изменить»** прямо напротив каждой папки (имя для ТВ, PIN-код, режим `Скрытая` / `Запрос`, включение/отключение).
- **Умный выбор физического LAN IP**: фильтрация виртуальных и VPN-туннелей (показывает реальный локальный IP вроде `192.168.1.x`).
- **Быстрый браузер папок `...` в веб-панели**: мгновенный список дисков Windows через `GetLogicalDrives()` и наглядный возврат на верхний уровень (`..`).
- **Единый Frosted Glass интерфейс для Windows и NAS**: веб-панель на Windows и в `DLNA+ NAS mini-server` полностью одинаковы.

![DLNA+ mini-server — Папки и редактирование PIN](assets/screenshot-folder-edit-ru.png)

### Какую сборку скачать

| Редакция | Платформа | Состав | Скачать |
| --- | --- | --- | --- |
| **DLNA+ mini-server (Lite)** | Windows 10/11 | `dlna-plus-mini-server.exe` + `README.md` (Direct Play или системный FFmpeg из `PATH`) | [GitHub Releases](https://github.com/88888x88888x88888-ops/dlna-plus-mini-server/releases) |
| **DLNA+ NAS mini-server** | Synology NAS / Docker | `Dockerfile`, `docker-compose.yml`, Node.js сервер, веб-панель и инструкция | `nas/` (см. [nas/README.md](nas/README.md)) |

- **Витрина всех наших утилит и приложений:** [88 / Apps Catalog](https://github.com/88888x88888x88888-ops/apps-catalog) · [Веб-витрина](https://88888x88888x88888-ops.github.io/apps-catalog/)

### Быстрый старт (Windows)

1. Распакуйте выбранный `.zip` в любую папку (`config.json` создаётся автоматически рядом с `.exe` либо в `%APPDATA%\dlna-plus-mini-server\`).
2. Запустите `dlna-plus-mini-server.exe`.
3. В разделе **Папки** добавьте каталоги, задайте отображаемое имя для ТВ и (при желании) PIN-код.
4. Выберите **DLNA+ mini-server** в источниках вашего Smart TV.

**Параметры CLI (Windows):** `--minimized` / `--tray`, `--config <путь>`, `--dlna-port <порт>`, `--web-port <порт>`, `--lan-ip <ip>`, `--lang <ru|en>`.

### DLNA+ NAS mini-server (Synology NAS / Docker)

![DLNA+ NAS mini-server — Веб-панель](nas/assets/screenshot-nas-folders.png)

Подробная документация и инструкции:
- **[nas/README.md](nas/README.md)** — Docker Compose и описание NAS-версии
- **[nas/INSTALL-SYNOLOGY.md](nas/INSTALL-SYNOLOGY.md)** — пошаговая настройка в Synology DSM 7.2+ (Container Manager)

### Обратная связь и другие проекты

Утилита бесплатна и с открытым исходным кодом:

- Поставьте звезду (`★ Star`) этому репозиторию — это помогает другим пользователям найти утилиту.
- Загляните в наш общий каталог релизов: [88888x88888x88888-ops/apps-catalog](https://github.com/88888x88888x88888-ops/apps-catalog) ([Веб-витрина](https://88888x88888x88888-ops.github.io/apps-catalog/))
- Нашли баг или есть идея для новой функции? Создайте [Issue](https://github.com/88888x88888x88888-ops/dlna-plus-mini-server/issues).

---

## English

![DLNA+ mini-server — Status (EN)](assets/screenshot-main-en.png)

### Editions

1. **DLNA+ mini-server (Windows Native, ~1.08 MB `.exe`)**: pure Rust + Win32 Frosted Translucent Glass UI, inline TV server name editor, folder rename & remote-control PIN editor modal, VPN-aware physical LAN IP detection, `RU | EN` switcher, Windows autostart toggle, and 1-click GitHub Releases updater.
2. **DLNA+ NAS mini-server ([nas/](nas/README.md))**: Node.js + Docker (`node:20-alpine` with system `ffmpeg`) for Synology NAS / Linux (`x86_64` & `ARM64`), sharing the exact same Frosted Glass Web UI.

### Downloads

- **Windows (`.zip` / `.exe`)**: [GitHub Releases](https://github.com/88888x88888x88888-ops/dlna-plus-mini-server/releases)
- **Synology NAS / Docker (`DLNA+ NAS mini-server`)**: `nas/` — see **[nas/README.md](nas/README.md)** & **[nas/INSTALL-SYNOLOGY.md](nas/INSTALL-SYNOLOGY.md)**
- **All utilities catalog**: [88888x88888x88888-ops/apps-catalog](https://github.com/88888x88888x88888-ops/apps-catalog) · [Web Storefront](https://88888x88888x88888-ops.github.io/apps-catalog/)

### Feedback & Other Projects

- Give this repository a `★ Star` to help others discover the utility.
- Explore our catalog of other free releases: [88888x88888x88888-ops/apps-catalog](https://github.com/88888x88888x88888-ops/apps-catalog)
- Found a bug or have a feature idea? Open an [Issue](https://github.com/88888x88888x88888-ops/dlna-plus-mini-server/issues).
