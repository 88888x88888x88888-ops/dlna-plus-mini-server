//! Frosted Translucent Glass Control Window (`820x580`) with uniform 13px typography
//! and 6 navigation tabs (Status, Folders, Server & Transcode, Logs, Updates, About).

use std::sync::Mutex;

use crate::autostart::is_autostart_enabled;
use crate::dlna_server::DlnaContext;
use crate::glass::{
    Canvas32, Rect, RgbaCol, TextAlign, UiIcon, ACCENT_AMBER, ACCENT_CYAN, ACCENT_EMERALD,
    ACCENT_RED, BTN_DANGER_BG, BTN_DANGER_HOVER, BTN_PRIMARY_BG, BTN_PRIMARY_HOVER,
    BTN_SECONDARY_BG, BTN_SECONDARY_HOVER, CARD_BG, CARD_HOVER_BG, GLASS_BASE, GLASS_HAIRLINE,
    GLASS_RIM, PILL_ACTIVE_BG, PILL_HOVER_BG, SIDEBAR_TINT, TEXT_DARK, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY, TEXT_TITLE, TITLEBAR_TINT,
};
use crate::i18n::{strings, Lang};
use crate::icon::render_master_icon_rgba;
use crate::updater::{current_version, UpdateState};

pub const WIN_W: i32 = 820;
pub const WIN_H: i32 = 580;
pub const TITLE_H: i32 = 44;
pub const SIDEBAR_W: i32 = 228;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiTab {
    Status = 0,
    Folders = 1,
    Server = 2,
    Logs = 3,
    Updates = 4,
    About = 5,
}

impl UiTab {
    #[allow(dead_code)]
    pub const ALL: [UiTab; 6] = [
        UiTab::Status,
        UiTab::Folders,
        UiTab::Server,
        UiTab::Logs,
        UiTab::Updates,
        UiTab::About,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditField {
    Name,
    Pin,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderEditorState {
    pub folder_id: Option<String>,
    pub name: String,
    pub path: String,
    pub pin: String,
    pub pin_mode: String,
    pub enabled: bool,
    pub active_field: EditField,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HitAction {
    Close,
    SelectTab(UiTab),
    ToggleDlna,
    SetLang(Lang),
    ToggleAutostart,
    RescanLibrary,
    OpenWebUi,
    AddFolder,
    EditFolder(String),
    RemoveFolder(String),
    ToggleTranscode,
    ToggleCopyHevc,
    FocusServerName,
    SaveServerName,
    ClearLogs,
    CheckOrInstallUpdate,
    OpenGitHub,
    ModalFocus(EditField),
    ModalBrowsePath,
    ModalSetPinMode(String),
    ModalToggleEnabled,
    ModalSave,
    ModalCancel,
}

#[derive(Clone, Debug)]
pub struct HitRegion {
    pub id: usize,
    pub rect: Rect,
    pub action: HitAction,
}

pub struct UiSnapshot<'a> {
    pub dlna: &'a DlnaContext,
    pub lang: Lang,
    pub active_tab: UiTab,
    pub hover_id: Option<usize>,
    pub update_state: &'a UpdateState,
    pub folder_editor: Option<&'a FolderEditorState>,
    pub server_name_draft: Option<&'a str>,
}

pub struct UiRenderer {
    logo_20: Vec<u8>,
    logo_48: Vec<u8>,
}

impl UiRenderer {
    pub fn new() -> Self {
        Self {
            logo_20: render_master_icon_rgba(20),
            logo_48: render_master_icon_rgba(48),
        }
    }

    pub fn render(
        &self,
        canvas: &mut Canvas32,
        snap: &UiSnapshot<'_>,
        update_lock: &Mutex<UpdateState>,
    ) -> Vec<HitRegion> {
        let _ = update_lock;
        let mut hits: Vec<HitRegion> = Vec::with_capacity(24);
        let mut next_id = 1usize;
        let mut push_hit = |rect: Rect, action: HitAction| -> usize {
            let id = next_id;
            next_id += 1;
            hits.push(HitRegion { id, rect, action });
            id
        };

        let s = strings(snap.lang);
        canvas.clear(GLASS_BASE);

        // Sidebar and top header subtle frosted layers
        canvas.fill_rect(Rect::xywh(0, 0, SIDEBAR_W, WIN_H), SIDEBAR_TINT);
        canvas.fill_rect(Rect::xywh(0, 0, WIN_W, TITLE_H), TITLEBAR_TINT);

        // Hairline separators & outer glass rim
        canvas.fill_rect(Rect::xywh(0, TITLE_H, WIN_W, 1), GLASS_HAIRLINE);
        canvas.fill_rect(Rect::xywh(SIDEBAR_W, TITLE_H, 1, WIN_H - TITLE_H), GLASS_HAIRLINE);

        // Titlebar brand + version + close button
        canvas.blit_rgba_rounded(Rect::xywh(16, 12, 20, 20), &self.logo_20, 20, 20, 5.0, false);
        canvas.draw_text(
            Rect::xywh(44, 10, 145, 24),
            "DLNA+ mini-server",
            13,
            500,
            false,
            TEXT_TITLE,
            TextAlign::Left,
            false,
        );
        let ver_badge = format!("v{}", current_version());
        canvas.draw_text(
            Rect::xywh(192, 10, 72, 24),
            &ver_badge,
            13,
            400,
            true,
            TEXT_MUTED,
            TextAlign::Left,
            false,
        );

        let close_rc = Rect::xywh(WIN_W - 42, 8, 30, 28);
        let close_id = push_hit(close_rc, HitAction::Close);
        let close_bg = if snap.hover_id == Some(close_id) {
            BTN_DANGER_HOVER
        } else {
            RgbaCol::rgba(255, 255, 255, 0)
        };
        if close_bg.a > 0 {
            canvas.fill_round_rect(close_rc, 7.0, Some(close_bg), None);
        }
        canvas.draw_icon(
            UiIcon::Close,
            close_rc.left as f32 + 15.0,
            close_rc.top as f32 + 14.0,
            13.0,
            if snap.hover_id == Some(close_id) {
                TEXT_TITLE
            } else {
                TEXT_SECONDARY
            },
        );

        // Left Navigation Rail
        let nav_items: [(UiTab, UiIcon, &str); 6] = [
            (UiTab::Status, UiIcon::Broadcast, s.tab_status),
            (UiTab::Folders, UiIcon::Folder, s.tab_folders),
            (UiTab::Server, UiIcon::Server, s.tab_server),
            (UiTab::Logs, UiIcon::List, s.tab_logs),
            (UiTab::Updates, UiIcon::Refresh, s.tab_updates),
            (UiTab::About, UiIcon::Info, s.tab_about),
        ];

        for (idx, (tab, icon, label)) in nav_items.iter().enumerate() {
            let py = TITLE_H + 18 + (idx as i32) * 44;
            let pill_rc = Rect::xywh(14, py, SIDEBAR_W - 28, 38);
            let pid = push_hit(pill_rc, HitAction::SelectTab(*tab));
            let active = snap.active_tab == *tab;
            let hovered = snap.hover_id == Some(pid);

            if active {
                canvas.fill_round_rect(pill_rc, 9.0, Some(PILL_ACTIVE_BG), Some(GLASS_RIM));
            } else if hovered {
                canvas.fill_round_rect(pill_rc, 9.0, Some(PILL_HOVER_BG), None);
            }

            let icol = if active { TEXT_TITLE } else { TEXT_SECONDARY };
            canvas.draw_icon(*icon, (pill_rc.left + 20) as f32, (pill_rc.top + 19) as f32, 15.0, icol);
            canvas.draw_text(
                Rect::xywh(pill_rc.left + 38, pill_rc.top + 4, pill_rc.width() - 56, 30),
                label,
                13,
                if active { 500 } else { 400 },
                false,
                if active { TEXT_TITLE } else { TEXT_PRIMARY },
                TextAlign::Left,
                false,
            );

            if active {
                canvas.fill_circle(
                    (pill_rc.right - 14) as f32,
                    (pill_rc.top + 19) as f32,
                    3.0,
                    Some(ACCENT_EMERALD),
                    None,
                );
            }
        }

        // Subtle running dot at bottom of sidebar
        let dlna_on = snap.dlna.dlna_running.load(std::sync::atomic::Ordering::Relaxed);
        let lan_ip = snap.dlna.lan_ip.read().unwrap().clone();
        let cfg = snap.dlna.cfg.read().unwrap().clone();
        let footer_rc = Rect::xywh(16, WIN_H - 40, SIDEBAR_W - 32, 24);
        canvas.fill_circle(
            (footer_rc.left + 6) as f32,
            (footer_rc.top + 12) as f32,
            3.5,
            Some(if dlna_on { ACCENT_EMERALD } else { ACCENT_AMBER }),
            None,
        );
        let endpoint_str = format!("{lan_ip}:{}", cfg.server.port);
        canvas.draw_text(
            Rect::xywh(footer_rc.left + 16, footer_rc.top, footer_rc.width() - 16, 24),
            &endpoint_str,
            13,
            400,
            true,
            TEXT_MUTED,
            TextAlign::Left,
            false,
        );

        // Right Workspace Header
        let wx = SIDEBAR_W + 28;
        let ww = WIN_W - wx - 28;

        canvas.draw_text(
            Rect::xywh(wx, TITLE_H + 22, ww, 18),
            s.eyebrow_app,
            11,
            500,
            false,
            ACCENT_CYAN,
            TextAlign::Left,
            false,
        );

        let (page_title, subheader) = match snap.active_tab {
            UiTab::Status => (s.tab_status, s.sec_status),
            UiTab::Folders => (s.tab_folders, s.sec_folders),
            UiTab::Server => (s.tab_server, s.sec_server),
            UiTab::Logs => (s.tab_logs, s.sec_logs),
            UiTab::Updates => (s.tab_updates, s.sec_updates),
            UiTab::About => (s.tab_about, s.sec_about),
        };

        canvas.draw_text(
            Rect::xywh(wx, TITLE_H + 42, ww, 28),
            page_title,
            20,
            500,
            false,
            TEXT_TITLE,
            TextAlign::Left,
            false,
        );

        canvas.draw_text(
            Rect::xywh(wx, TITLE_H + 82, ww - 160, 18),
            subheader,
            11,
            500,
            false,
            TEXT_MUTED,
            TextAlign::Left,
            false,
        );
        canvas.fill_rect(Rect::xywh(wx, TITLE_H + 106, ww, 1), GLASS_HAIRLINE);

        let body_y = TITLE_H + 114;

        match snap.active_tab {
            UiTab::Status => {
                // Row 1: DLNA toggle
                let r1 = Rect::xywh(wx, body_y, ww, 60);
                let sw1 = Rect::xywh(wx + ww - 46, r1.top + 18, 46, 24);
                let sw1_id = push_hit(sw1, HitAction::ToggleDlna);
                Self::draw_row_text(
                    canvas,
                    wx,
                    r1.top + 8,
                    ww - 64,
                    s.row_dlna_title,
                    if dlna_on { s.row_dlna_on } else { s.row_dlna_off },
                );
                canvas.draw_toggle_switch(sw1, dlna_on, snap.hover_id == Some(sw1_id));
                canvas.fill_rect(Rect::xywh(wx, r1.bottom, ww, 1), GLASS_HAIRLINE);

                // Row 2: Language RU | EN
                let r2 = Rect::xywh(wx, r1.bottom + 1, ww, 60);
                let seg_w = 104;
                let seg_rc = Rect::xywh(wx + ww - seg_w, r2.top + 15, seg_w, 30);
                let seg_ru = Rect::xywh(seg_rc.left + 3, seg_rc.top + 3, (seg_w - 6) / 2, 24);
                let seg_en = Rect::xywh(seg_ru.right, seg_rc.top + 3, (seg_w - 6) - seg_ru.width(), 24);
                let ru_id = push_hit(seg_ru, HitAction::SetLang(Lang::Ru));
                let en_id = push_hit(seg_en, HitAction::SetLang(Lang::En));
                let hov_seg = if snap.hover_id == Some(ru_id) {
                    Some(0)
                } else if snap.hover_id == Some(en_id) {
                    Some(1)
                } else {
                    None
                };
                Self::draw_row_text(canvas, wx, r2.top + 8, ww - seg_w - 16, s.row_lang_title, s.row_lang_desc);
                canvas.draw_segmented_control(
                    seg_rc,
                    &["RU", "EN"],
                    if snap.lang == Lang::Ru { 0 } else { 1 },
                    hov_seg,
                    13,
                );
                canvas.fill_rect(Rect::xywh(wx, r2.bottom, ww, 1), GLASS_HAIRLINE);

                // Row 3: Autostart
                let r3 = Rect::xywh(wx, r2.bottom + 1, ww, 60);
                let auto_on = is_autostart_enabled();
                let sw3 = Rect::xywh(wx + ww - 46, r3.top + 18, 46, 24);
                let sw3_id = push_hit(sw3, HitAction::ToggleAutostart);
                Self::draw_row_text(canvas, wx, r3.top + 8, ww - 64, s.row_autostart_title, s.row_autostart_desc);
                canvas.draw_toggle_switch(sw3, auto_on, snap.hover_id == Some(sw3_id));
                canvas.fill_rect(Rect::xywh(wx, r3.bottom, ww, 1), GLASS_HAIRLINE);

                // Row 4: Library & Web UI
                let r4 = Rect::xywh(wx, r3.bottom + 1, ww, 66);
                let web_url = format!("http://{lan_ip}:{}", cfg.server.web_ui_port);
                let btn_web_w = 114;
                let btn_rescan_w = 172;
                let btn_web_rc = Rect::xywh(wx + ww - btn_web_w, r4.top + 16, btn_web_w, 34);
                let btn_rescan_rc = Rect::xywh(btn_web_rc.left - 10 - btn_rescan_w, r4.top + 16, btn_rescan_w, 34);
                let rescan_id = push_hit(btn_rescan_rc, HitAction::RescanLibrary);
                let web_id = push_hit(btn_web_rc, HitAction::OpenWebUi);
                Self::draw_row_text(
                    canvas,
                    wx,
                    r4.top + 10,
                    btn_rescan_rc.left - wx - 12,
                    s.row_library_title,
                    &web_url,
                );
                Self::draw_button(
                    canvas,
                    btn_rescan_rc,
                    s.btn_rescan,
                    Some(UiIcon::Refresh),
                    false,
                    snap.hover_id == Some(rescan_id),
                );
                Self::draw_button(
                    canvas,
                    btn_web_rc,
                    s.btn_open_web,
                    Some(UiIcon::ExternalLink),
                    true,
                    snap.hover_id == Some(web_id),
                );

                // Stats strip (4 flat glass cells)
                let stats = snap.dlna.library.stats();
                let strip_y = r4.bottom + 18;
                let gap = 10;
                let cell_w = (ww - gap * 3) / 4;
                let items = [
                    (s.stat_videos, stats.video_count, ACCENT_CYAN),
                    (s.stat_audio, stats.audio_count, ACCENT_EMERALD),
                    (s.stat_images, stats.image_count, ACCENT_AMBER),
                    (s.stat_dirs, cfg.folders.len(), TEXT_TITLE),
                ];
                for (i, (lbl, val, col)) in items.iter().enumerate() {
                    let cx = wx + (cell_w + gap) * i as i32;
                    let crc = Rect::xywh(cx, strip_y, cell_w, 64);
                    canvas.fill_round_rect(crc, 10.0, Some(CARD_BG), Some(GLASS_HAIRLINE));
                    let vtxt = val.to_string();
                    canvas.draw_text(
                        Rect::xywh(crc.left + 12, crc.top + 10, crc.width() - 24, 22),
                        &vtxt,
                        15,
                        500,
                        true,
                        *col,
                        TextAlign::Left,
                        false,
                    );
                    canvas.draw_text(
                        Rect::xywh(crc.left + 12, crc.top + 34, crc.width() - 24, 20),
                        lbl,
                        13,
                        400,
                        false,
                        TEXT_SECONDARY,
                        TextAlign::Left,
                        false,
                    );
                }
            }

            UiTab::Folders => {
                let add_rc = Rect::xywh(wx + ww - 168, TITLE_H + 68, 168, 32);
                let add_id = push_hit(add_rc, HitAction::AddFolder);
                Self::draw_button(
                    canvas,
                    add_rc,
                    s.btn_add_folder,
                    Some(UiIcon::Plus),
                    true,
                    snap.hover_id == Some(add_id),
                );

                if cfg.folders.is_empty() {
                    canvas.draw_text(
                        Rect::xywh(wx, body_y + 40, ww, 44),
                        s.folders_empty,
                        13,
                        400,
                        false,
                        TEXT_MUTED,
                        TextAlign::Left,
                        true,
                    );
                } else {
                    for (idx, folder) in cfg.folders.iter().take(6).enumerate() {
                        let ry = body_y + (idx as i32) * 62;
                        let rrc = Rect::xywh(wx, ry, ww, 58);
                        canvas.draw_icon(UiIcon::Folder, (wx + 12) as f32, (ry + 22) as f32, 16.0, ACCENT_CYAN);

                        let del_w = 88;
                        let edit_w = 94;
                        let del_rc = Rect::xywh(wx + ww - del_w, ry + 13, del_w, 30);
                        let edit_rc = Rect::xywh(del_rc.left - 8 - edit_w, ry + 13, edit_w, 30);
                        let edit_id = push_hit(edit_rc, HitAction::EditFolder(folder.id.clone()));
                        let del_id = push_hit(del_rc, HitAction::RemoveFolder(folder.id.clone()));

                        let pin_reserved = if folder.pin.is_some() { 70 } else { 0 };
                        let text_w = edit_rc.left - (wx + 32) - pin_reserved - 10;
                        canvas.draw_text(
                            Rect::xywh(wx + 32, ry + 8, text_w, 20),
                            &folder.name,
                            13,
                            500,
                            false,
                            TEXT_TITLE,
                            TextAlign::Left,
                            false,
                        );
                        canvas.draw_text(
                            Rect::xywh(wx + 32, ry + 29, text_w, 18),
                            &folder.path,
                            13,
                            400,
                            false,
                            TEXT_MUTED,
                            TextAlign::Left,
                            false,
                        );

                        if folder.pin.is_some() {
                            let pin_rc = Rect::xywh(edit_rc.left - 66, ry + 15, 58, 26);
                            canvas.fill_round_rect(pin_rc, 7.0, Some(CARD_BG), Some(GLASS_HAIRLINE));
                            canvas.draw_icon(
                                UiIcon::Lock,
                                (pin_rc.left + 13) as f32,
                                (pin_rc.top + 13) as f32,
                                12.0,
                                ACCENT_AMBER,
                            );
                            canvas.draw_text(
                                Rect::xywh(pin_rc.left + 23, pin_rc.top + 2, 30, 22),
                                s.tag_pin,
                                12,
                                500,
                                false,
                                ACCENT_AMBER,
                                TextAlign::Left,
                                false,
                            );
                        }

                        Self::draw_button(
                            canvas,
                            edit_rc,
                            s.btn_edit,
                            None,
                            false,
                            snap.hover_id == Some(edit_id),
                        );
                        Self::draw_danger_button(canvas, del_rc, s.btn_remove, snap.hover_id == Some(del_id));
                        canvas.fill_rect(Rect::xywh(wx, rrc.bottom + 2, ww, 1), GLASS_HAIRLINE);
                    }
                }
            }

            UiTab::Server => {
                // Row 1: Editable Server name
                let r1 = Rect::xywh(wx, body_y, ww, 56);
                let btn_w = 100;
                let box_w = 210;
                let btn_rc = Rect::xywh(wx + ww - btn_w, r1.top + 12, btn_w, 32);
                let box_rc = Rect::xywh(btn_rc.left - 8 - box_w, r1.top + 12, box_w, 32);
                let label_w = box_rc.left - wx - 12;

                canvas.draw_text(
                    Rect::xywh(wx, r1.top + 16, label_w, 24),
                    s.row_srv_name,
                    13,
                    500,
                    false,
                    TEXT_TITLE,
                    TextAlign::Left,
                    false,
                );

                let box_id = push_hit(box_rc, HitAction::FocusServerName);
                let editing_srv = snap.server_name_draft.is_some();
                canvas.fill_round_rect(
                    box_rc,
                    8.0,
                    Some(if editing_srv { RgbaCol::rgba(255, 255, 255, 22) } else { CARD_BG }),
                    Some(if editing_srv {
                        ACCENT_CYAN
                    } else if snap.hover_id == Some(box_id) {
                        GLASS_RIM
                    } else {
                        GLASS_HAIRLINE
                    }),
                );
                let srv_disp = match snap.server_name_draft {
                    Some(d) => format!("{d}|"),
                    None => cfg.server.name.clone(),
                };
                canvas.draw_text(
                    box_rc.inset(10, 4),
                    &srv_disp,
                    13,
                    if editing_srv { 500 } else { 400 },
                    false,
                    if editing_srv { TEXT_TITLE } else { TEXT_PRIMARY },
                    TextAlign::Left,
                    false,
                );

                if editing_srv {
                    let save_id = push_hit(btn_rc, HitAction::SaveServerName);
                    Self::draw_button(canvas, btn_rc, s.btn_save, None, true, snap.hover_id == Some(save_id));
                } else {
                    let edit_id = push_hit(btn_rc, HitAction::FocusServerName);
                    Self::draw_button(canvas, btn_rc, s.btn_edit, None, false, snap.hover_id == Some(edit_id));
                }
                canvas.fill_rect(Rect::xywh(wx, r1.bottom, ww, 1), GLASS_HAIRLINE);

                // Row 2: Ports
                let r2 = Rect::xywh(wx, r1.bottom + 1, ww, 52);
                let ports_val = format!("DLNA :{}   Web :{}", cfg.server.port, cfg.server.web_ui_port);
                canvas.draw_text(Rect::xywh(wx, r2.top + 14, 240, 24), s.row_ports, 13, 500, false, TEXT_TITLE, TextAlign::Left, false);
                canvas.draw_text(Rect::xywh(wx + 240, r2.top + 14, ww - 240, 24), &ports_val, 13, 400, true, TEXT_SECONDARY, TextAlign::Right, false);
                canvas.fill_rect(Rect::xywh(wx, r2.bottom, ww, 1), GLASS_HAIRLINE);

                // Row 3: FFmpeg status
                let r3 = Rect::xywh(wx, r2.bottom + 1, ww, 62);
                let bins_ok = snap.dlna.bins.read().unwrap().ffmpeg.is_some();
                Self::draw_row_text(
                    canvas,
                    wx,
                    r3.top + 8,
                    ww - 36,
                    s.row_ffmpeg,
                    if bins_ok { s.ffmpeg_found } else { s.ffmpeg_missing },
                );
                canvas.fill_circle(
                    (wx + ww - 10) as f32,
                    (r3.top + 30) as f32,
                    4.5,
                    Some(if bins_ok { ACCENT_EMERALD } else { ACCENT_AMBER }),
                    None,
                );
                canvas.fill_rect(Rect::xywh(wx, r3.bottom, ww, 1), GLASS_HAIRLINE);

                // Row 4: Transcoding switch
                let r4 = Rect::xywh(wx, r3.bottom + 1, ww, 62);
                let sw4 = Rect::xywh(wx + ww - 46, r4.top + 19, 46, 24);
                let sw4_id = push_hit(sw4, HitAction::ToggleTranscode);
                Self::draw_row_text(canvas, wx, r4.top + 8, ww - 64, s.row_transcode_title, s.row_transcode_desc);
                canvas.draw_toggle_switch(sw4, cfg.transcoding.enabled, snap.hover_id == Some(sw4_id));
                canvas.fill_rect(Rect::xywh(wx, r4.bottom, ww, 1), GLASS_HAIRLINE);

                // Row 5: Direct HEVC copy switch
                let r5 = Rect::xywh(wx, r4.bottom + 1, ww, 62);
                let sw5 = Rect::xywh(wx + ww - 46, r5.top + 19, 46, 24);
                let sw5_id = push_hit(sw5, HitAction::ToggleCopyHevc);
                Self::draw_row_text(canvas, wx, r5.top + 8, ww - 64, s.row_hevc_title, s.row_hevc_desc);
                canvas.draw_toggle_switch(sw5, cfg.transcoding.copy_hevc, snap.hover_id == Some(sw5_id));
                canvas.fill_rect(Rect::xywh(wx, r5.bottom, ww, 1), GLASS_HAIRLINE);

                // Action button to open Web UI for bitrate/CRF settings
                let web_btn = Rect::xywh(wx, r5.bottom + 18, 180, 34);
                let web_id = push_hit(web_btn, HitAction::OpenWebUi);
                Self::draw_button(
                    canvas,
                    web_btn,
                    s.btn_open_web,
                    Some(UiIcon::ExternalLink),
                    false,
                    snap.hover_id == Some(web_id),
                );
            }

            UiTab::Logs => {
                let clr_rc = Rect::xywh(wx + ww - 118, TITLE_H + 68, 118, 32);
                let clr_id = push_hit(clr_rc, HitAction::ClearLogs);
                Self::draw_button(
                    canvas,
                    clr_rc,
                    s.btn_clear_logs,
                    Some(UiIcon::Trash),
                    false,
                    snap.hover_id == Some(clr_id),
                );

                let entries = snap.dlna.logs.lock().unwrap().clone();
                if entries.is_empty() {
                    canvas.draw_text(
                        Rect::xywh(wx, body_y + 36, ww, 30),
                        s.logs_empty,
                        13,
                        400,
                        false,
                        TEXT_MUTED,
                        TextAlign::Left,
                        false,
                    );
                } else {
                    for (idx, item) in entries.iter().take(9).enumerate() {
                        let ry = body_y + (idx as i32) * 42;
                        let st_col = if item.status >= 400 {
                            ACCENT_RED
                        } else if item.status == 206 {
                            ACCENT_CYAN
                        } else {
                            ACCENT_EMERALD
                        };
                        let st_txt = item.status.to_string();
                        canvas.draw_text(Rect::xywh(wx, ry + 8, 66, 24), &item.ts, 13, 400, true, TEXT_MUTED, TextAlign::Left, false);
                        canvas.draw_text(Rect::xywh(wx + 70, ry + 8, 52, 24), &item.method, 13, 500, true, ACCENT_CYAN, TextAlign::Left, false);
                        canvas.draw_text(
                            Rect::xywh(wx + 124, ry + 8, ww - 270, 24),
                            &item.path,
                            13,
                            400,
                            false,
                            TEXT_PRIMARY,
                            TextAlign::Left,
                            false,
                        );
                        canvas.draw_text(
                            Rect::xywh(wx + ww - 142, ry + 8, 44, 24),
                            &st_txt,
                            13,
                            500,
                            true,
                            st_col,
                            TextAlign::Right,
                            false,
                        );
                        let meta_txt = format!("{}ms", item.ms);
                        canvas.draw_text(
                            Rect::xywh(wx + ww - 90, ry + 8, 90, 24),
                            &meta_txt,
                            13,
                            400,
                            true,
                            TEXT_MUTED,
                            TextAlign::Right,
                            false,
                        );
                        canvas.fill_rect(Rect::xywh(wx, ry + 40, ww, 1), GLASS_HAIRLINE);
                    }
                }
            }

            UiTab::Updates => {
                let r1 = Rect::xywh(wx, body_y, ww, 74);
                let title_line = format!("{} — v{}", s.row_version_title, current_version());
                let status_line = match snap.update_state {
                    UpdateState::Idle => s.upd_idle.to_string(),
                    UpdateState::Checking => s.upd_checking.to_string(),
                    UpdateState::UpToDate => s.upd_uptodate.to_string(),
                    UpdateState::Available { version, .. } => format!("{} ({version})", s.upd_available),
                    UpdateState::Error => s.upd_error.to_string(),
                };
                let (btn_lbl, btn_w) = match snap.update_state {
                    UpdateState::Available { version, .. } => (format!("{} {version}", s.btn_install_update), 166),
                    _ => (s.btn_check_updates.to_string(), 212),
                };
                let btn_rc = Rect::xywh(wx + ww - btn_w, r1.top + 18, btn_w, 36);
                let btn_id = push_hit(btn_rc, HitAction::CheckOrInstallUpdate);

                canvas.draw_text(
                    Rect::xywh(wx, r1.top + 10, btn_rc.left - wx - 16, 22),
                    &title_line,
                    13,
                    500,
                    false,
                    TEXT_TITLE,
                    TextAlign::Left,
                    false,
                );
                canvas.draw_text(
                    Rect::xywh(wx, r1.top + 33, btn_rc.left - wx - 16, 36),
                    &status_line,
                    13,
                    400,
                    false,
                    TEXT_SECONDARY,
                    TextAlign::Left,
                    true,
                );
                Self::draw_button(
                    canvas,
                    btn_rc,
                    &btn_lbl,
                    Some(UiIcon::Refresh),
                    true,
                    snap.hover_id == Some(btn_id),
                );
                canvas.fill_rect(Rect::xywh(wx, r1.bottom, ww, 1), GLASS_HAIRLINE);
            }

            UiTab::About => {
                // Hero card with Master icon + app title + description
                canvas.blit_rgba_rounded(Rect::xywh(wx, body_y + 10, 48, 48), &self.logo_48, 48, 48, 12.0, false);
                let name_ver = format!("DLNA+ mini-server  v{}", current_version());
                canvas.draw_text(
                    Rect::xywh(wx + 62, body_y + 10, ww - 62, 22),
                    &name_ver,
                    14,
                    500,
                    false,
                    TEXT_TITLE,
                    TextAlign::Left,
                    false,
                );
                canvas.draw_text(
                    Rect::xywh(wx + 62, body_y + 34, ww - 62, 46),
                    s.about_desc,
                    13,
                    400,
                    false,
                    TEXT_SECONDARY,
                    TextAlign::Left,
                    true,
                );
                canvas.fill_rect(Rect::xywh(wx, body_y + 92, ww, 1), GLASS_HAIRLINE);

                // Row: Developer = 88
                let r_dev = Rect::xywh(wx, body_y + 94, ww, 50);
                canvas.draw_text(Rect::xywh(wx, r_dev.top + 13, 240, 24), s.row_author_title, 13, 500, false, TEXT_TITLE, TextAlign::Left, false);
                canvas.draw_text(Rect::xywh(wx + 240, r_dev.top + 13, ww - 240, 24), "88", 13, 500, true, ACCENT_CYAN, TextAlign::Right, false);
                canvas.fill_rect(Rect::xywh(wx, r_dev.bottom, ww, 1), GLASS_HAIRLINE);

                // Buttons row: GitHub + Web Panel
                let btn_y = r_dev.bottom + 20;
                let gh_rc = Rect::xywh(wx, btn_y, 160, 36);
                let web_rc = Rect::xywh(gh_rc.right + 12, btn_y, 180, 36);

                let gh_id = push_hit(gh_rc, HitAction::OpenGitHub);
                let web_id = push_hit(web_rc, HitAction::OpenWebUi);

                Self::draw_button(canvas, gh_rc, s.about_github, Some(UiIcon::ExternalLink), true, snap.hover_id == Some(gh_id));
                Self::draw_button(canvas, web_rc, s.btn_open_web, Some(UiIcon::ExternalLink), false, snap.hover_id == Some(web_id));
            }
        }

        // Optional Frosted Glass Folder Rename / PIN Editor modal overlay
        if let Some(ed) = snap.folder_editor {
            drop(push_hit);
            hits.clear();
            let mut push_m = |rect: Rect, action: HitAction| -> usize {
                let id = next_id;
                next_id += 1;
                hits.push(HitRegion { id, rect, action });
                id
            };
            canvas.fill_rect(Rect::xywh(0, 0, WIN_W, WIN_H), RgbaCol::rgba(6, 10, 18, 178));

            let mx = 170;
            let my = 88;
            let mw = 480;
            let mh = 404;
            let mrc = Rect::xywh(mx, my, mw, mh);
            canvas.fill_round_rect(
                mrc,
                14.0,
                Some(RgbaCol::rgba(16, 22, 34, 245)),
                Some(GLASS_RIM),
            );

            let title = if ed.folder_id.is_some() {
                s.modal_edit_folder
            } else {
                s.modal_add_folder
            };
            canvas.draw_text(
                Rect::xywh(mx + 24, my + 20, mw - 84, 24),
                title,
                16,
                500,
                false,
                TEXT_TITLE,
                TextAlign::Left,
                false,
            );

            let m_close_rc = Rect::xywh(mx + mw - 44, my + 16, 28, 28);
            let m_close_id = push_m(m_close_rc, HitAction::ModalCancel);
            if snap.hover_id == Some(m_close_id) {
                canvas.fill_round_rect(m_close_rc, 7.0, Some(PILL_HOVER_BG), None);
            }
            canvas.draw_icon(
                UiIcon::Close,
                (m_close_rc.left + 14) as f32,
                (m_close_rc.top + 14) as f32,
                12.0,
                TEXT_SECONDARY,
            );
            canvas.fill_rect(Rect::xywh(mx + 24, my + 54, mw - 48, 1), GLASS_HAIRLINE);

            // Path row
            let p_y = my + 66;
            canvas.draw_text(Rect::xywh(mx + 24, p_y, mw - 48, 18), s.lbl_folder_path, 12, 500, false, TEXT_MUTED, TextAlign::Left, false);
            let brw_w = 56;
            let p_box = Rect::xywh(mx + 24, p_y + 22, mw - 48 - brw_w - 8, 32);
            let brw_rc = Rect::xywh(p_box.right + 8, p_y + 22, brw_w, 32);
            let brw_id = push_m(brw_rc, HitAction::ModalBrowsePath);
            canvas.fill_round_rect(p_box, 8.0, Some(CARD_BG), Some(GLASS_HAIRLINE));
            canvas.draw_text(p_box.inset(10, 4), &ed.path, 13, 400, false, TEXT_SECONDARY, TextAlign::Left, false);
            Self::draw_button(canvas, brw_rc, "...", None, false, snap.hover_id == Some(brw_id));

            // TV display name row
            let n_y = p_y + 68;
            canvas.draw_text(Rect::xywh(mx + 24, n_y, mw - 48, 18), s.lbl_folder_name, 12, 500, false, TEXT_MUTED, TextAlign::Left, false);
            let n_box = Rect::xywh(mx + 24, n_y + 22, mw - 48, 34);
            let n_id = push_m(n_box, HitAction::ModalFocus(EditField::Name));
            let n_focused = ed.active_field == EditField::Name;
            canvas.fill_round_rect(
                n_box,
                8.0,
                Some(if n_focused { RgbaCol::rgba(255, 255, 255, 22) } else { CARD_BG }),
                Some(if n_focused { ACCENT_CYAN } else if snap.hover_id == Some(n_id) { GLASS_RIM } else { GLASS_HAIRLINE }),
            );
            let n_disp = if n_focused { format!("{}|", ed.name) } else { ed.name.clone() };
            canvas.draw_text(n_box.inset(10, 4), &n_disp, 13, 500, false, TEXT_TITLE, TextAlign::Left, false);

            // PIN & PIN mode row
            let pin_y = n_y + 70;
            let left_w = 200;
            canvas.draw_text(Rect::xywh(mx + 24, pin_y, left_w, 18), s.lbl_pin_code, 12, 500, false, TEXT_MUTED, TextAlign::Left, false);
            let pin_box = Rect::xywh(mx + 24, pin_y + 22, left_w, 34);
            let pin_id = push_m(pin_box, HitAction::ModalFocus(EditField::Pin));
            let p_focused = ed.active_field == EditField::Pin;
            canvas.fill_round_rect(
                pin_box,
                8.0,
                Some(if p_focused { RgbaCol::rgba(255, 255, 255, 22) } else { CARD_BG }),
                Some(if p_focused { ACCENT_CYAN } else if snap.hover_id == Some(pin_id) { GLASS_RIM } else { GLASS_HAIRLINE }),
            );
            let pin_disp = if p_focused {
                format!("{}|", ed.pin)
            } else if ed.pin.is_empty() {
                "-".to_string()
            } else {
                ed.pin.clone()
            };
            canvas.draw_text(pin_box.inset(10, 4), &pin_disp, 13, 500, true, if ed.pin.is_empty() && !p_focused { TEXT_MUTED } else { ACCENT_AMBER }, TextAlign::Left, false);
            canvas.draw_text(Rect::xywh(mx + 24, pin_box.bottom + 4, left_w + 40, 18), s.lbl_pin_hint, 11, 400, false, TEXT_MUTED, TextAlign::Left, false);

            let mode_x = mx + 24 + left_w + 18;
            let mode_w = mw - 48 - left_w - 18;
            canvas.draw_text(Rect::xywh(mode_x, pin_y, mode_w, 18), s.lbl_pin_mode, 12, 500, false, TEXT_MUTED, TextAlign::Left, false);
            let seg_rc = Rect::xywh(mode_x, pin_y + 22, mode_w, 34);
            let seg_h = Rect::xywh(seg_rc.left + 3, seg_rc.top + 3, (mode_w - 6) / 2, 28);
            let seg_p = Rect::xywh(seg_h.right, seg_rc.top + 3, (mode_w - 6) - seg_h.width(), 28);
            let h_id = push_m(seg_h, HitAction::ModalSetPinMode("hidden".to_string()));
            let p_id = push_m(seg_p, HitAction::ModalSetPinMode("prompt".to_string()));
            let seg_hov = if snap.hover_id == Some(h_id) {
                Some(0)
            } else if snap.hover_id == Some(p_id) {
                Some(1)
            } else {
                None
            };
            canvas.draw_segmented_control(
                seg_rc,
                &[s.pin_mode_hidden, s.pin_mode_prompt],
                if ed.pin_mode == "prompt" { 1 } else { 0 },
                seg_hov,
                13,
            );

            // Enabled row
            let en_y = pin_y + 84;
            canvas.fill_rect(Rect::xywh(mx + 24, en_y - 6, mw - 48, 1), GLASS_HAIRLINE);
            canvas.draw_text(Rect::xywh(mx + 24, en_y + 8, mw - 120, 24), s.lbl_folder_enabled, 13, 500, false, TEXT_TITLE, TextAlign::Left, false);
            let sw_en = Rect::xywh(mx + mw - 24 - 46, en_y + 8, 46, 24);
            let sw_en_id = push_m(sw_en, HitAction::ModalToggleEnabled);
            canvas.draw_toggle_switch(sw_en, ed.enabled, snap.hover_id == Some(sw_en_id));

            // Footer buttons
            let btn_y = my + mh - 54;
            let save_w = 132;
            let cancel_w = 110;
            let save_rc = Rect::xywh(mx + mw - 24 - save_w, btn_y, save_w, 34);
            let cancel_rc = Rect::xywh(save_rc.left - 10 - cancel_w, btn_y, cancel_w, 34);
            let cancel_id = push_m(cancel_rc, HitAction::ModalCancel);
            let save_id = push_m(save_rc, HitAction::ModalSave);
            Self::draw_button(canvas, cancel_rc, s.btn_cancel, None, false, snap.hover_id == Some(cancel_id));
            Self::draw_button(canvas, save_rc, s.btn_save, None, true, snap.hover_id == Some(save_id));
        }

        // Subtle outer border stroke (1px rounded border)
        canvas.fill_round_rect(
            Rect::xywh(0, 0, WIN_W, WIN_H),
            12.0,
            None,
            Some(GLASS_RIM),
        );

        hits
    }

    fn draw_row_text(canvas: &mut Canvas32, x: i32, y: i32, w: i32, title: &str, desc: &str) {
        canvas.draw_text(
            Rect::xywh(x, y, w, 22),
            title,
            13,
            500,
            false,
            TEXT_TITLE,
            TextAlign::Left,
            false,
        );
        canvas.draw_text(
            Rect::xywh(x, y + 22, w, 22),
            desc,
            13,
            400,
            false,
            TEXT_SECONDARY,
            TextAlign::Left,
            false,
        );
    }

    fn draw_button(
        canvas: &mut Canvas32,
        rc: Rect,
        label: &str,
        icon: Option<UiIcon>,
        primary: bool,
        hover: bool,
    ) {
        let (bg, border, fg) = if primary {
            (
                if hover { BTN_PRIMARY_HOVER } else { BTN_PRIMARY_BG },
                None,
                TEXT_DARK,
            )
        } else {
            (
                if hover { BTN_SECONDARY_HOVER } else { BTN_SECONDARY_BG },
                Some(if hover { GLASS_RIM } else { GLASS_HAIRLINE }),
                TEXT_TITLE,
            )
        };
        canvas.fill_round_rect(rc, rc.height() as f32 * 0.5, Some(bg), border);

        if let Some(ic) = icon {
            let text_w = canvas.measure_text_width(label, 13, 500, false);
            let total_w = 18 + text_w;
            let start_x = rc.left + ((rc.width() - total_w) / 2).max(10);
            canvas.draw_icon(ic, (start_x + 6) as f32, (rc.top + rc.height() / 2) as f32, 13.0, fg);
            canvas.draw_text(
                Rect::xywh(start_x + 18, rc.top + 2, (rc.right - (start_x + 24)).max(20), rc.height() - 4),
                label,
                13,
                500,
                false,
                fg,
                TextAlign::Left,
                false,
            );
        } else {
            canvas.draw_text(
                rc.inset(8, 2),
                label,
                13,
                500,
                false,
                fg,
                TextAlign::Center,
                false,
            );
        }
    }

    fn draw_danger_button(canvas: &mut Canvas32, rc: Rect, label: &str, hover: bool) {
        let bg = if hover { BTN_DANGER_HOVER } else { BTN_DANGER_BG };
        canvas.fill_round_rect(rc, rc.height() as f32 * 0.5, Some(bg), Some(GLASS_HAIRLINE));
        canvas.draw_text(rc.inset(6, 2), label, 13, 500, false, ACCENT_RED, TextAlign::Center, false);
    }
}

pub fn hit_test(hits: &[HitRegion], x: i32, y: i32) -> Option<&HitRegion> {
    hits.iter().rev().find(|h| h.rect.contains(x, y))
}

#[allow(dead_code)]
fn _unused_hover_marker() -> RgbaCol {
    CARD_HOVER_BG
}


