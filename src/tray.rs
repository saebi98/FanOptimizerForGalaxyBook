//! Native Win32 System Tray with mode-coded U/Q/B/P/C color icons, right-click menu,
//! and background event listener so clicking the tray icon reliably restores a hidden window.

use std::sync::{Arc, Mutex};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SetForegroundWindow, SetWindowPos, ShowWindowAsync, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOMOVE,
    SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_RESTORE, SW_SHOW,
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

/// Hide the exact Win32 window asynchronously (safe from any thread).
pub fn hide_window_hwnd(hwnd_raw: isize) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = hwnd_raw as HWND;
    unsafe {
        ShowWindowAsync(hwnd, SW_HIDE);
    }
}

/// Restore and bring the exact Win32 window to the foreground (safe from tray background thread).
pub fn restore_window_hwnd(hwnd_raw: isize) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = hwnd_raw as HWND;
    unsafe {
        ShowWindowAsync(hwnd, SW_SHOW);
        ShowWindowAsync(hwnd, SW_RESTORE);
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        SetWindowPos(
            hwnd,
            HWND_NOTOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        SetForegroundWindow(hwnd);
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
            .with_menu_on_left_click(false)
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

/// Pure-Rust 2x supersampled 32x32 Fan-Speed icon:
/// - Circular dark fan housing
/// - Outer speed-gauge arc representing mode fan speed level (90° -> 180° -> 270° -> 360°)
/// - Mode-colored curved fan blades (Ultra Quiet=Emerald, Quiet=Cyan, Balanced=Amber, Performance=Red, Custom=Light Green)
pub fn render_mode_rgba(profile_id: &str, high_alert: bool) -> (Vec<u8>, u32, u32) {
    // (accent_color, speed_arc_degrees, blade_count)
    let (accent, arc_deg, blades): ([u8; 3], f32, f32) = match profile_id {
        "ultra_quiet" => ([0x22, 0xc5, 0x5e], 90.0, 3.0),   // Emerald green, 1/4 speed arc
        "quiet" => ([0x38, 0xbd, 0xf8], 165.0, 3.0),        // Sky cyan, 2/4 speed arc
        "balanced" => ([0xf5, 0x9e, 0x0b], 245.0, 4.0),     // Amber, 3/4 speed arc
        "performance" => ([0xef, 0x44, 0x44], 360.0, 5.0),  // Red, full 4/4 speed arc
        _ => ([0x86, 0xef, 0xac], 210.0, 4.0),              // Light green (custom), 4-blade rotor
    };

    let size = 32usize;
    let ss = 2usize;
    let sw = size * ss;
    let mut hi = vec![0u8; sw * sw * 4];
    let cx = (sw as f32 - 1.0) / 2.0;
    let cy = cx;
    let radius = sw as f32 * 0.48;

    for y in 0..sw {
        for x in 0..sw {
            let dx = (x as f32 - cx) / radius;
            let dy = (y as f32 - cy) / radius;
            let r = (dx * dx + dy * dy).sqrt();
            if r > 1.0 {
                continue;
            }
            let ang = dy.atan2(dx); // -PI..PI

            // Dark slate circular housing
            let mut col = [0x0f_u8, 0x17_u8, 0x2a_u8, 0xff_u8];

            // Outer speed-gauge arc (r in 0.78..0.97)
            if (0.78..=0.97).contains(&r) {
                let deg = (ang.to_degrees() - 135.0).rem_euclid(360.0);
                if high_alert && profile_id != "performance" && r >= 0.89 {
                    col = [0xef, 0x44, 0x44, 0xff];
                } else if deg <= arc_deg {
                    col = [accent[0], accent[1], accent[2], 0xff];
                } else {
                    col = [0x26, 0x34, 0x4a, 0xff];
                }
            } else if (0.18..=0.69).contains(&r) {
                // Curved fan blades with spiral twist
                let twist = ang - r * 1.15;
                let sector = (twist * blades / std::f32::consts::TAU).rem_euclid(1.0);
                if (0.08..=0.56).contains(&sector) {
                    col = [accent[0], accent[1], accent[2], 0xff];
                }
            }

            // Center hub
            if r <= 0.21 {
                col = [0xe2, 0xe8, 0xf0, 0xff];
            }
            if r <= 0.10 {
                col = [0x0f, 0x17, 0x2a, 0xff];
            }

            let idx = (y * sw + x) * 4;
            hi[idx..idx + 4].copy_from_slice(&col);
        }
    }

    // 2x2 box-filter downsample to 32x32 for smooth anti-aliased edges
    let mut rgba = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let mut sums = [0u32; 4];
            for sy in 0..ss {
                for sx in 0..ss {
                    let i = ((y * ss + sy) * sw + (x * ss + sx)) * 4;
                    for c in 0..4 {
                        sums[c] += hi[i + c] as u32;
                    }
                }
            }
            let oi = (y * size + x) * 4;
            for c in 0..4 {
                rgba[oi + c] = (sums[c] / 4) as u8;
            }
        }
    }

    (rgba, size as u32, size as u32)
}

/// Fixed neutral gray 32x32 Fan icon for the Windows taskbar & window titlebar
/// (high visibility on both dark and light Windows 11 taskbars).
pub fn render_taskbar_gray_rgba() -> (Vec<u8>, u32, u32) {
    let size = 32usize;
    let ss = 2usize;
    let sw = size * ss;
    let mut hi = vec![0u8; sw * sw * 4];
    let cx = (sw as f32 - 1.0) / 2.0;
    let cy = cx;
    let radius = sw as f32 * 0.48;

    for y in 0..sw {
        for x in 0..sw {
            let dx = (x as f32 - cx) / radius;
            let dy = (y as f32 - cy) / radius;
            let r = (dx * dx + dy * dy).sqrt();
            if r > 1.0 {
                continue;
            }
            let ang = dy.atan2(dx);
            let mut col = [0x47_u8, 0x55_u8, 0x69_u8, 0xff_u8]; // #475569 slate gray

            if (0.84..=0.98).contains(&r) {
                col = [0x94, 0xa3, 0xb8, 0xff]; // #94a3b8 silver ring
            } else if (0.74..0.84).contains(&r) {
                col = [0x33, 0x41, 0x55, 0xff]; // #334155 inner bezel
            } else if (0.18..=0.70).contains(&r) {
                let twist = ang - r * 1.15;
                let sector = (twist * 4.0 / std::f32::consts::TAU).rem_euclid(1.0);
                if (0.08..=0.56).contains(&sector) {
                    col = [0xcb, 0xd5, 0xe1, 0xff]; // #cbd5e1 light gray blades
                }
            }

            if r <= 0.21 {
                col = [0x94, 0xa3, 0xb8, 0xff];
            }
            if r <= 0.10 {
                col = [0x33, 0x41, 0x55, 0xff];
            }

            let idx = (y * sw + x) * 4;
            hi[idx..idx + 4].copy_from_slice(&col);
        }
    }

    let mut rgba = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let mut sums = [0u32; 4];
            for sy in 0..ss {
                for sx in 0..ss {
                    let i = ((y * ss + sy) * sw + (x * ss + sx)) * 4;
                    for c in 0..4 {
                        sums[c] += hi[i + c] as u32;
                    }
                }
            }
            let oi = (y * size + x) * 4;
            for c in 0..4 {
                rgba[oi + c] = (sums[c] / 4) as u8;
            }
        }
    }

    (rgba, size as u32, size as u32)
}

pub fn build_mode_icon(profile_id: &str, high_alert: bool) -> Result<Icon, String> {
    let (rgba, w, h) = render_mode_rgba(profile_id, high_alert);
    Icon::from_rgba(rgba, w, h).map_err(|e| e.to_string())
}
