//! Native Win32 System Tray with mode-coded U/Q/B/P/C color icons, right-click menu,
//! and background event listener so clicking the tray icon reliably restores a hidden window.

use std::sync::{Arc, Mutex};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindow, GetWindowThreadProcessId, SetForegroundWindow, ShowWindow, GW_OWNER,
    SW_RESTORE, SW_SHOW,
};

use crate::i18n::{profile_texts, t, Lang};

#[derive(Clone, Debug)]
pub enum TrayCommand {
    OpenWindow,
    SelectMode(String),
    OpenLogs,
    ToggleLang,
    Quit,
}

#[derive(Clone)]
pub struct MenuIds {
    pub id_open: MenuId,
    pub id_ultra: MenuId,
    pub id_quiet: MenuId,
    pub id_bal: MenuId,
    pub id_perf: MenuId,
    pub id_custom: MenuId,
    pub id_logs: MenuId,
    pub id_lang: MenuId,
    pub id_quit: MenuId,
}

/// Find this process's main top-level Win32 window (even if currently hidden!) and restore/focus it.
pub fn restore_main_window_win32() {
    struct SearchData {
        pid: u32,
        hwnd: HWND,
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let data = &mut *(lparam as *mut SearchData);
        let mut win_pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut win_pid);
        if win_pid == data.pid && GetWindow(hwnd, GW_OWNER).is_null() {
            // Pick our top-level application window (exclude tiny message-only/tray helper windows)
            let mut rect: windows_sys::Win32::Foundation::RECT = std::mem::zeroed();
            if windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rect) != 0 {
                let w = rect.right - rect.left;
                let h = rect.bottom - rect.top;
                if w >= 400 && h >= 300 {
                    data.hwnd = hwnd;
                    return 0; // stop enumeration
                }
            }
        }
        1 // continue
    }

    let mut data = SearchData {
        pid: unsafe { GetCurrentProcessId() },
        hwnd: std::ptr::null_mut(),
    };
    unsafe {
        EnumWindows(Some(enum_cb), (&mut data as *mut SearchData) as LPARAM);
        if !data.hwnd.is_null() {
            ShowWindow(data.hwnd, SW_SHOW);
            ShowWindow(data.hwnd, SW_RESTORE);
            SetForegroundWindow(data.hwnd);
        }
    }
}

pub struct TrayController {
    tray: TrayIcon,
    ids: Arc<Mutex<MenuIds>>,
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
            ids: Arc::new(Mutex::new(ids)),
        })
    }

    pub fn shared_ids(&self) -> Arc<Mutex<MenuIds>> {
        Arc::clone(&self.ids)
    }

    pub fn update_visual(&mut self, active_profile: &str, high_alert: bool, tooltip: &str) {
        if let Ok(icon) = build_mode_icon(active_profile, high_alert) {
            let _ = self.tray.set_icon(Some(icon));
        }
        let _ = self.tray.set_tooltip(Some(tooltip));
    }

    pub fn rebuild_menu(&mut self, active_profile: &str, lang: Lang) {
        let (menu, new_ids) = build_menu(active_profile, lang);
        if let Ok(mut guard) = self.ids.lock() {
            *guard = new_ids;
        }
        self.tray.set_menu(Some(Box::new(menu)));
    }
}

/// Poll both tray icon clicks and menu events (designed to be called from a dedicated background thread).
pub fn poll_tray_events(shared_ids: &Arc<Mutex<MenuIds>>) -> Vec<TrayCommand> {
    let mut cmds = Vec::new();
    while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
        match ev {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
            | TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => {
                cmds.push(TrayCommand::OpenWindow);
            }
            _ => {}
        }
    }

    while let Ok(ev) = MenuEvent::receiver().try_recv() {
        let Ok(ids) = shared_ids.lock() else {
            continue;
        };
        if ev.id == ids.id_open {
            cmds.push(TrayCommand::OpenWindow);
        } else if ev.id == ids.id_ultra {
            cmds.push(TrayCommand::SelectMode("ultra_quiet".into()));
        } else if ev.id == ids.id_quiet {
            cmds.push(TrayCommand::SelectMode("quiet".into()));
        } else if ev.id == ids.id_bal {
            cmds.push(TrayCommand::SelectMode("balanced".into()));
        } else if ev.id == ids.id_perf {
            cmds.push(TrayCommand::SelectMode("performance".into()));
        } else if ev.id == ids.id_custom {
            cmds.push(TrayCommand::SelectMode("custom".into()));
        } else if ev.id == ids.id_logs {
            cmds.push(TrayCommand::OpenLogs);
        } else if ev.id == ids.id_lang {
            cmds.push(TrayCommand::ToggleLang);
        } else if ev.id == ids.id_quit {
            cmds.push(TrayCommand::Quit);
        }
    }
    cmds
}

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

    let ids = MenuIds {
        id_open: item_open.id().clone(),
        id_ultra: i_ultra.id().clone(),
        id_quiet: i_quiet.id().clone(),
        id_bal: i_bal.id().clone(),
        id_perf: i_perf.id().clone(),
        id_custom: i_custom.id().clone(),
        id_logs: i_logs.id().clone(),
        id_lang: i_lang.id().clone(),
        id_quit: i_quit.id().clone(),
    };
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
