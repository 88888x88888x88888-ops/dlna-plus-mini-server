# Установка DLNA+ NAS mini-server на Synology NAS (DSM 7.2+ / Docker)

> **Русский** | **[English ↓](#english)**

---

## Русский

### Требования
- Synology NAS с **DSM 7.2+** и пакетом **Container Manager** (для DSM 7.0/7.1 — пакет **Docker**).
- Архитектура **x86_64** или **ARM64**. Без перекодирования видео (Direct Play) подходит любая модель NAS; для транскодирования 4K нужен более производительный CPU.
- Свободные порты в домашней сети: **8200** (TCP), **8888** (TCP), **1900** (UDP).

### 1. Подготовка папок
1. Установите **Container Manager** из Центра пакетов DSM.
2. Откройте **File Station → общая папка `docker`** и создайте внутри две папки:
   - `dlna-plus-nas` — пустая, для хранения настроек (`config.json`);
   - `dlna-plus-nas-src` — для файлов проекта.
3. Распакуйте архив **[dlna-plus-nas-mini-server-v1.1.0.zip](https://github.com/88888x88888x88888-ops/dlna-plus-mini-server/releases/latest/download/dlna-plus-nas-mini-server-v1.1.0.zip)** и загрузите содержимое в `docker/dlna-plus-nas-src` (`Dockerfile`, `docker-compose.yml`, `index.js`, `package.json`, `package-lock.json`, `config.json`, папки `src` и `public`).

### 2. Настройка томов в `docker-compose.yml`
По умолчанию подключён том `/volume1`. Если у вас несколько томов (например, `/volume1` и `/volume2`), добавьте их в `MEDIA_ROOTS` и `volumes`:

```yaml
    environment:
      - TZ=UTC
      - MEDIA_ROOTS=/volume1,/volume2
    volumes:
      - /volume1/docker/dlna-plus-nas:/data
      - /volume1:/volume1:ro
      - /volume2:/volume2:ro
```

> [!IMPORTANT]
> Указывайте только существующие на вашем NAS тома — иначе контейнер не запустится с ошибкой `Bind mount failed`. Все медиатома монтируются в режиме чтения (`:ro`).

### 3. Создание и запуск проекта
1. Откройте **Container Manager → Проект → Создать**.
2. Задайте:
   - Имя проекта: `dlna-plus-nas`
   - Путь: `/docker/dlna-plus-nas-src`
   - Источник: **Использовать существующий `docker-compose.yml`**
3. Нажмите **Далее → Готово**. Сборка образа займёт 1–3 минуты.

### 4. Выбор папок и проверка на телевизоре
1. Откройте в браузере `http://IP_ВАШЕГО_NAS:8888`.
2. Перейдите на вкладку **«Папки»** → **«+ Добавить папку»**, нажмите **`...`** и выберите каталог внутри `/volume1` (системные папки `@eaDir` и `#recycle` скрываются автоматически).
3. При желании задайте имя для отображения на ТВ, PIN-код и режим (`Скрытая` / `Запрос`).
4. На телевизоре выберите источник **DLNA / Медиасервер → DLNA+ NAS mini-server**.

### Частые вопросы

| Проблема | Решение |
| --- | --- |
| Ошибка `Bind mount failed` | Проверьте, что папка `/volume1/docker/dlna-plus-nas` создана и тома в `volumes` существуют |
| ТВ не видит сервер | Убедитесь, что выбрано `network_mode: host`, отключён встроенный «Сервер мультимедиа» Synology (или не конфликтует по портам) и открыты TCP `8200`, `8888`, UDP `1900` в брандмауэре DSM |
| Тормозит перекодирование | Откройте веб-панель (`:8888`) → **Сервер и транскод** → понизьте разрешение до `1080p` или выберите пресет `ultrafast` |

---

## English

### Requirements
- Synology NAS running **DSM 7.2+** with **Container Manager** (or **Docker** on DSM 7.0/7.1).
- `x86_64` or `ARM64` CPU.
- Available LAN ports: **TCP 8200**, **TCP 8888**, **UDP 1900**.

### Setup Steps
1. Open **File Station → `docker`** shared folder and create `dlna-plus-nas` (persistent config) and `dlna-plus-nas-src` (project files).
2. Extract **`dlna-plus-nas-mini-server-v1.1.0.zip`** into `docker/dlna-plus-nas-src`.
3. Verify `MEDIA_ROOTS` and `volumes` in `docker-compose.yml` match your actual volumes (`/volume1`, `/volume2`, etc. — mounted `:ro`).
4. In **Container Manager → Project → Create**, select `/docker/dlna-plus-nas-src` with existing `docker-compose.yml` and build/start the project.
5. Open `http://YOUR_NAS_IP:8888`, add media folders (custom TV names + optional PINs), and browse **DLNA+ NAS mini-server** from your TV.
