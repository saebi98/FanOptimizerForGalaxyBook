//! Native Win32 System Tray with mode-coded U/Q/B/P/C color icons and right-click menu.

use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::i18n::{profile_texts, t, Lang};

pub enum TrayCommand {
    OpenWindow,
    SelectMode(String),
    OpenLogs,
    ToggleLang,
    Quit,
}

pub struct TrayController {
    tray: TrayIcon,
    id_open: MenuId,
    id_ultra: MenuId,
    id_quiet: MenuId,
    id_bal: MenuId,
    id_perf: MenuId,
    id_custom: MenuId,
    id_logs: MenuId,
    id_lang: MenuId,
    id_quit: MenuId,
}

impl TrayController {
    pub fn new(active_profile: &str, lang: Lang) -> Result<Self, String> {
        let icon = build_mode_icon(active_profile, false)?;
        let (menu, ids) = build_menu(active_profile, lang);
        let tray = TrayIconBuilder::new()
            .with_icon(icon)
            .with_tooltip("Fan Optimizer For Galaxy Book")
            .with_menu(Box::new(menu))
            .build()
            .map_err(|e| e.to_string())?;

        Ok(Self {
            tray,
            id_open: ids.0,
            id_ultra: ids.1,
            id_quiet: ids.2,
            id_bal: ids.3,
            id_perf: ids.4,
            id_custom: ids.5,
            id_logs: ids.6,
            id_lang: ids.7,
            id_quit: ids.8,
        })
    }

    pub fn update_visual(&mut self, active_profile: &str, high_alert: bool, tooltip: &str) {
        if let Ok(icon) = build_mode_icon(active_profile, high_alert) {
            let _ = self.tray.set_icon(Some(icon));
        }
        let _ = self.tray.set_tooltip(Some(tooltip));
    }

    pub fn rebuild_menu(&mut self, active_profile: &str, lang: Lang) {
        let (menu, ids) = build_menu(active_profile, lang);
        self.id_open = ids.0;
        self.id_ultra = ids.1;
        self.id_quiet = ids.2;
        self.id_bal = ids.3;
        self.id_perf = ids.4;
        self.id_custom = ids.5;
        self.id_logs = ids.6;
        self.id_lang = ids.7;
        self.id_quit = ids.8;
        self.tray.set_menu(Some(Box::new(menu)));
    }

    pub fn poll_commands(&self) -> Vec<TrayCommand> {
        let mut cmds = Vec::new();
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                ..
            }
            | TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } = ev
            {
                cmds.push(TrayCommand::OpenWindow);
            }
        }
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == self.id_open {
                cmds.push(TrayCommand::OpenWindow);
            } else if ev.id == self.id_ultra {
                cmds.push(TrayCommand::SelectMode("ultra_quiet".into()));
            } else if ev.id == self.id_quiet {
                cmds.push(TrayCommand::SelectMode("quiet".into()));
            } else if ev.id == self.id_bal {
                cmds.push(TrayCommand::SelectMode("balanced".into()));
            } else if ev.id == self.id_perf {
                cmds.push(TrayCommand::SelectMode("performance".into()));
            } else if ev.id == self.id_custom {
                cmds.push(TrayCommand::SelectMode("custom".into()));
            } else if ev.id == self.id_logs {
                cmds.push(TrayCommand::OpenLogs);
            } else if ev.id == self.id_lang {
                cmds.push(TrayCommand::ToggleLang);
            } else if ev.id == self.id_quit {
                cmds.push(TrayCommand::Quit);
            }
        }
        cmds
    }
}

type MenuIds = (
    MenuId,
    MenuId,
    MenuId,
    MenuId,
    MenuId,
    MenuId,
    MenuId,
    MenuId,
    MenuId,
);

fn build_menu(active_profile: &str, lang: Lang) -> (Menu, MenuIds) {
    let menu = Menu::new();
    let item_open = MenuItem::new(
        t(
            lang,
            "Fan Optimizer For Galaxy Book 열기",
            "Open Fan Optimizer For Galaxy Book",
        ),
        true,
        None,
    );
    let _ = menu.append(&item_open);
    let _ = menu.append(&PredefinedMenuItem::separator());

    let mk_mode = |pid: &str| {
        let (name, _, _) = profile_texts(pid, lang);
        let mark = if pid == active_profile { "✓ " } else { "    " };
        let label = match lang {
            Lang::Ko => format!("{mark}모드: {name}"),
            Lang::En => format!("{mark}Mode: {name}"),
        };
        MenuItem::new(label, true, None)
    };

    let i_ultra = mk_mode("ultra_quiet");
    let i_quiet = mk_mode("quiet");
    let i_bal = mk_mode("balanced");
    let i_perf = mk_mode("performance");
    let i_custom = mk_mode("custom");

    let _ = menu.append(&i_ultra);
    let _ = menu.append(&i_quiet);
    let _ = menu.append(&i_bal);
    let _ = menu.append(&i_perf);
    let _ = menu.append(&i_custom);
    let _ = menu.append(&PredefinedMenuItem::separator());

    let i_logs = MenuItem::new(t(lang, "로그 폴더", "Logs"), true, None);
    let i_lang = MenuItem::new(
        t(lang, "언어 전환 (English)", "Switch Language (한국어)"),
        true,
        None,
    );
    let i_quit = MenuItem::new(t(lang, "완전 종료", "Quit"), true, None);
    let _ = menu.append(&i_logs);
    let _ = menu.append(&i_lang);
    let _ = menu.append(&i_quit);

    let ids = (
        item_open.id().clone(),
        i_ultra.id().clone(),
        i_quiet.id().clone(),
        i_bal.id().clone(),
        i_perf.id().clone(),
        i_custom.id().clone(),
        i_logs.id().clone(),
        i_lang.id().clone(),
        i_quit.id().clone(),
    );
    (menu, ids)
}

/// Pure-Rust 32x32 RGBA rounded-square icon with crisp bold 5x7 letter (U/Q/B/P/C).
pub fn render_mode_rgba(profile_id: &str, high_alert: bool) -> (Vec<u8>, u32, u32) {
    let (bg, fg, glyph): ([u8; 4], [u8; 4], &[&str; 7]) = match profile_id {
        "ultra_quiet" => ([0x22, 0xc5, 0x5e, 0xff], [0x0f, 0x17, 0x2a, 0xff], &GLYPH_U),
        "quiet" => ([0x38, 0xbd, 0xf8, 0xff], [0x0f, 0x17, 0x2a, 0xff], &GLYPH_Q),
        "balanced" => ([0xf5, 0x9e, 0x0b, 0xff], [0x0f, 0x17, 0x2a, 0xff], &GLYPH_B),
        "performance" => ([0xef, 0x44, 0x44, 0xff], [0xff, 0xff, 0xff, 0xff], &GLYPH_P),
        _ => ([0xa8, 0x55, 0xf7, 0xff], [0xff, 0xff, 0xff, 0xff], &GLYPH_C),
    };

    let border = if high_alert && profile_id != "performance" {
        [0xef, 0x44, 0x44, 0xff]
    } else {
        [0x0f, 0x17, 0x2a, 0xff]
    };

    let size = 32usize;
    let mut rgba = vec![0u8; size * size * 4];

    for y in 0..size {
        for x in 0..size {
            let dx = if x < 6 { 6 - x } else if x >= size - 6 { x - (size - 7) } else { 0 };
            let dy = if y < 6 { 6 - y } else if y >= size - 6 { y - (size - 7) } else { 0 };
            let dist2 = dx * dx + dy * dy;
            if dist2 > 36 {
                continue;
            }
            let is_border = x < 2 || x >= size - 2 || y < 2 || y >= size - 2 || dist2 > 22;
            let col = if is_border { border } else { bg };
            let idx = (y * size + x) * 4;
            rgba[idx..idx + 4].copy_from_slice(&col);
        }
    }

    let ox = 8usize;
    let oy = 5usize;
    for (gy, row) in glyph.iter().enumerate() {
        for (gx, ch) in row.bytes().enumerate() {
            if ch == b'#' {
                for sy in 0..3 {
                    for sx in 0..3 {
                        let px = ox + gx * 3 + sx;
                        let py = oy + gy * 3 + sy;
                        if px < size && py < size {
                            let idx = (py * size + px) * 4;
                            rgba[idx..idx + 4].copy_from_slice(&fg);
                        }
                    }
                }
            }
        }
    }

    (rgba, size as u32, size as u32)
}

pub fn build_mode_icon(profile_id: &str, high_alert: bool) -> Result<Icon, String> {
    let (rgba, w, h) = render_mode_rgba(profile_id, high_alert);
    Icon::from_rgba(rgba, w, h).map_err(|e| e.to_string())
}

const GLYPH_U: [&str; 7] = [
    "#...#",
    "#...#",
    "#...#",
    "#...#",
    "#...#",
    "#...#",
    ".###.",
];

const GLYPH_Q: [&str; 7] = [
    ".###.",
    "#...#",
    "#...#",
    "#...#",
    "#.#.#",
    "#..##",
    ".##.#",
];

const GLYPH_B: [&str; 7] = [
    "####.",
    "#...#",
    "#...#",
    "####.",
    "#...#",
    "#...#",
    "####.",
];

const GLYPH_P: [&str; 7] = [
    "####.",
    "#...#",
    "#...#",
    "####.",
    "#....",
    "#....",
    "#....",
];

const GLYPH_C: [&str; 7] = [
    ".####",
    "#....",
    "#....",
    "#....",
    "#....",
    "#....",
    ".####",
];
