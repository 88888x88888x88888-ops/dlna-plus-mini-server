//! Bilingual RU / EN localization with automatic Windows UI language detection.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Ru,
    En,
}

impl Lang {
    pub fn from_config(val: &str) -> Option<Self> {
        match val.trim().to_ascii_lowercase().as_str() {
            "ru" => Some(Self::Ru),
            "en" => Some(Self::En),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ru => "ru",
            Self::En => "en",
        }
    }
}

#[cfg(windows)]
pub fn detect_system_lang() -> Lang {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    let lang_id = unsafe { GetUserDefaultUILanguage() } & 0x03FF;
    if matches!(lang_id, 0x19 | 0x22 | 0x23 | 0x3F) {
        Lang::Ru
    } else {
        Lang::En
    }
}

#[cfg(not(windows))]
pub fn detect_system_lang() -> Lang {
    Lang::En
}

pub struct Strings {
    pub eyebrow_app: &'static str,
    pub tab_status: &'static str,
    pub tab_folders: &'static str,
    pub tab_server: &'static str,
    pub tab_logs: &'static str,
    pub tab_updates: &'static str,
    pub tab_about: &'static str,

    pub menu_open: &'static str,
    pub menu_web: &'static str,
    pub menu_rescan: &'static str,
    pub menu_pause: &'static str,
    pub menu_resume: &'static str,
    pub menu_about: &'static str,
    pub menu_exit: &'static str,

    pub sec_status: &'static str,
    pub row_dlna_title: &'static str,
    pub row_dlna_on: &'static str,
    pub row_dlna_off: &'static str,
    pub row_lang_title: &'static str,
    pub row_lang_desc: &'static str,
    pub row_autostart_title: &'static str,
    pub row_autostart_desc: &'static str,
    pub row_library_title: &'static str,
    pub btn_rescan: &'static str,
    pub btn_open_web: &'static str,
    pub stat_videos: &'static str,
    pub stat_audio: &'static str,
    pub stat_images: &'static str,
    pub stat_dirs: &'static str,

    pub sec_folders: &'static str,
    pub btn_add_folder: &'static str,
    pub folder_dialog_title: &'static str,
    pub folders_empty: &'static str,
    pub btn_edit: &'static str,
    pub btn_remove: &'static str,
    pub tag_pin: &'static str,
    pub modal_add_folder: &'static str,
    pub modal_edit_folder: &'static str,
    pub lbl_folder_name: &'static str,
    pub lbl_folder_path: &'static str,
    pub lbl_pin_code: &'static str,
    pub lbl_pin_hint: &'static str,
    pub lbl_pin_mode: &'static str,
    pub pin_mode_hidden: &'static str,
    pub pin_mode_prompt: &'static str,
    pub lbl_folder_enabled: &'static str,
    pub btn_save: &'static str,
    pub btn_cancel: &'static str,

    pub sec_server: &'static str,
    pub row_srv_name: &'static str,
    pub row_ports: &'static str,
    pub row_ffmpeg: &'static str,
    pub ffmpeg_found: &'static str,
    pub ffmpeg_missing: &'static str,
    pub row_transcode_title: &'static str,
    pub row_transcode_desc: &'static str,
    pub row_hevc_title: &'static str,
    pub row_hevc_desc: &'static str,

    pub sec_logs: &'static str,
    pub logs_empty: &'static str,
    pub btn_clear_logs: &'static str,

    pub sec_updates: &'static str,
    pub row_version_title: &'static str,
    pub upd_idle: &'static str,
    pub upd_checking: &'static str,
    pub upd_uptodate: &'static str,
    pub upd_available: &'static str,
    pub upd_error: &'static str,
    pub btn_check_updates: &'static str,
    pub btn_install_update: &'static str,

    pub sec_about: &'static str,
    pub about_desc: &'static str,
    pub row_author_title: &'static str,
    pub about_github: &'static str,
}

pub fn strings(lang: Lang) -> Strings {
    match lang {
        Lang::Ru => Strings {
            eyebrow_app: "МЕДИАСЕРВЕР",
            tab_status: "Главная",
            tab_folders: "Папки",
            tab_server: "Сервер и транскод",
            tab_logs: "Журнал",
            tab_updates: "Обновления",
            tab_about: "О программе",

            menu_open: "Открыть DLNA+ mini-server",
            menu_web: "Открыть веб-панель",
            menu_rescan: "Пересканировать медиатеку",
            menu_pause: "Приостановить DLNA",
            menu_resume: "Запустить DLNA",
            menu_about: "О программе",
            menu_exit: "Выход",

            sec_status: "СОСТОЯНИЕ И УПРАВЛЕНИЕ",
            row_dlna_title: "Вещание DLNA / UPnP",
            row_dlna_on: "Сервер виден телевизорам в локальной сети",
            row_dlna_off: "Приостановлен — новые подключения отключены",
            row_lang_title: "Язык интерфейса",
            row_lang_desc: "Применяется к окну программы и меню в трее.",
            row_autostart_title: "Загружать с Windows",
            row_autostart_desc: "Автоматически запускать сервер в системном трее при входе.",
            row_library_title: "Медиатека и веб-панель",
            btn_rescan: "Пересканировать",
            btn_open_web: "Веб-панель",
            stat_videos: "Видео",
            stat_audio: "Аудио",
            stat_images: "Фото",
            stat_dirs: "Папок",

            sec_folders: "МЕДИАПАПКИ",
            btn_add_folder: "Добавить папку",
            folder_dialog_title: "Выберите папку с фильмами, музыкой или фото",
            folders_empty: "Медиапапки ещё не добавлены. Нажмите «Добавить папку».",
            btn_edit: "Изменить",
            btn_remove: "Удалить",
            tag_pin: "PIN",
            modal_add_folder: "Добавить папку",
            modal_edit_folder: "Редактировать папку",
            lbl_folder_name: "Имя на телевизоре",
            lbl_folder_path: "Путь к папке",
            lbl_pin_code: "PIN-код (только цифры)",
            lbl_pin_hint: "Оставьте пустым — без защиты",
            lbl_pin_mode: "Режим PIN",
            pin_mode_hidden: "Скрытая",
            pin_mode_prompt: "Запрос",
            lbl_folder_enabled: "Показывать папку на ТВ",
            btn_save: "Сохранить",
            btn_cancel: "Отмена",

            sec_server: "ПАРАМЕТРЫ СЕРВЕРА И FFmpeg",
            row_srv_name: "Имя сервера на телевизоре",
            row_ports: "Порты (DLNA / Web UI)",
            row_ffmpeg: "Движок FFmpeg / FFprobe",
            ffmpeg_found: "Найден и готов к транскодированию",
            ffmpeg_missing: "Не найден — только прямой поток (Direct Play)",
            row_transcode_title: "Транскодирование звука и видео",
            row_transcode_desc: "Автоперекодирование DTS/TrueHD и несовместимых контейнеров.",
            row_hevc_title: "Прямая передача HEVC (4K)",
            row_hevc_desc: "Копировать H.265 на ТВ без перекодирования.",

            sec_logs: "ПОДКЛЮЧЕНИЯ ТЕЛЕВИЗОРОВ",
            logs_empty: "Запросов от DLNA-устройств пока нет.",
            btn_clear_logs: "Очистить",

            sec_updates: "ВЕРСИЯ И ОБНОВЛЕНИЯ",
            row_version_title: "Установленная версия",
            upd_idle: "Проверка обновлений выполняется через GitHub Releases.",
            upd_checking: "Проверяем наличие новой версии...",
            upd_uptodate: "Установлена актуальная версия.",
            upd_available: "Доступна новая версия для загрузки и установки.",
            upd_error: "Не удалось получить информацию об обновлении.",
            btn_check_updates: "Проверить обновления",
            btn_install_update: "Установить",

            sec_about: "О ПРИЛОЖЕНИИ",
            about_desc: "Нативный DLNA/UPnP медиасервер для Windows: стриминг видео 4K/MKV, перемотка, PIN-доступ к папкам, веб-панель и транскодирование FFmpeg.",
            row_author_title: "Разработчик",
            about_github: "GitHub",
        },
        Lang::En => Strings {
            eyebrow_app: "MEDIA SERVER",
            tab_status: "Status",
            tab_folders: "Folders",
            tab_server: "Server & Transcode",
            tab_logs: "Logs",
            tab_updates: "Updates",
            tab_about: "About",

            menu_open: "Open DLNA+ mini-server",
            menu_web: "Open Web Panel",
            menu_rescan: "Rescan library",
            menu_pause: "Pause DLNA",
            menu_resume: "Start DLNA",
            menu_about: "About",
            menu_exit: "Exit",

            sec_status: "STATUS & CONTROLS",
            row_dlna_title: "DLNA / UPnP Broadcasting",
            row_dlna_on: "Visible to TVs and media players on your LAN",
            row_dlna_off: "Paused — media browsing and playback disabled",
            row_lang_title: "Interface language",
            row_lang_desc: "Applies to the control window and tray menu.",
            row_autostart_title: "Start with Windows",
            row_autostart_desc: "Launch DLNA+ mini-server automatically in the tray at sign-in.",
            row_library_title: "Library & Web UI",
            btn_rescan: "Rescan",
            btn_open_web: "Web UI",
            stat_videos: "Videos",
            stat_audio: "Audio",
            stat_images: "Images",
            stat_dirs: "Folders",

            sec_folders: "MEDIA FOLDERS",
            btn_add_folder: "Add folder",
            folder_dialog_title: "Choose a folder with movies, music, or photos",
            folders_empty: "No media folders configured yet. Click Add folder.",
            btn_edit: "Edit",
            btn_remove: "Remove",
            tag_pin: "PIN",
            modal_add_folder: "Add Folder",
            modal_edit_folder: "Edit Folder",
            lbl_folder_name: "TV display name",
            lbl_folder_path: "Folder path",
            lbl_pin_code: "PIN code (digits only)",
            lbl_pin_hint: "Leave empty for public access",
            lbl_pin_mode: "PIN mode",
            pin_mode_hidden: "Hidden",
            pin_mode_prompt: "Prompt",
            lbl_folder_enabled: "Show folder on TV",
            btn_save: "Save",
            btn_cancel: "Cancel",

            sec_server: "SERVER & FFmpeg",
            row_srv_name: "TV display name",
            row_ports: "Ports (DLNA / Web UI)",
            row_ffmpeg: "FFmpeg / FFprobe engine",
            ffmpeg_found: "Detected and ready for transcoding",
            ffmpeg_missing: "Not found — Direct Play streaming only",
            row_transcode_title: "Transcoding (DTS / incompatible formats)",
            row_transcode_desc: "Convert unsupported audio/video streams to MPEG-TS/AC3.",
            row_hevc_title: "Direct HEVC pass-through (4K)",
            row_hevc_desc: "Stream H.265 directly to 4K TVs without re-encoding.",

            sec_logs: "TV CONNECTIONS",
            logs_empty: "No DLNA client requests recorded yet.",
            btn_clear_logs: "Clear",

            sec_updates: "VERSION & UPDATES",
            row_version_title: "Installed version",
            upd_idle: "Checks GitHub Releases for newer builds.",
            upd_checking: "Checking for updates...",
            upd_uptodate: "You are running the latest version.",
            upd_available: "A newer release is ready to download and install.",
            upd_error: "Could not check for updates right now.",
            btn_check_updates: "Check for updates",
            btn_install_update: "Install",

            sec_about: "ABOUT",
            about_desc: "Native Windows DLNA/UPnP media server for streaming 4K/MKV to TVs with Range seeking, PIN-protected folders, Web UI, and FFmpeg transcoding.",
            row_author_title: "Developer",
            about_github: "GitHub",
        },
    }
}
