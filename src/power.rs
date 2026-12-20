//! Windows 11 Power Overlay, powercfg processor controls, Custom Preset, and Windows Auto-Start.

use serde::{Deserialize, Serialize};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE};
use winreg::RegKey;

use crate::i18n::{profile_texts, t, Lang};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const SUB_PROCESSOR: &str = "54533251-82be-4824-96c1-47b60b740d00";
pub const GUID_BOOST_MODE: &str = "be337238-0d82-4146-a960-4f3749d470c7";
pub const GUID_COOLING_POLICY: &str = "94d3a615-a899-4ac5-ae2b-e4d8f634367f";
pub const GUID_MAX_STATE: &str = "bc5038f7-23e0-4960-96da-33abaf5935ec";
pub const GUID_MAX_STATE_1: &str = "bc5038f7-23e0-4960-96da-33abaf5935ed";
pub const GUID_MAX_FREQ: &str = "75b0ae3f-bce0-45a7-8c89-c9611c25e100";
pub const GUID_MAX_FREQ_1: &str = "75b0ae3f-bce0-45a7-8c89-c9611c25e101";
pub const GUID_EPP: &str = "36687f9e-e3a5-4dbf-b1dc-15eb381c6863";
pub const GUID_EPP_1: &str = "36687f9e-e3a5-4dbf-b1dc-15eb381c6864";
pub const GUID_EPP_2: &str = "36687f9e-e3a5-4dbf-b1dc-15eb381c6865";
pub const GUID_SCHED_POLICY: &str = "93b8b6dc-0698-4d1c-9ee4-0644e900c85d";

pub const OVERLAY_EFFICIENCY: &str = "961cc777-2547-4f9d-8174-7d86181b8a7a";
pub const OVERLAY_BALANCED: &str = "00000000-0000-0000-0000-000000000000";
pub const OVERLAY_PERFORMANCE: &str = "ded574b5-45a0-4f42-8737-46345c09c238";

const RUN_REG_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE_NAME: &str = "FanOptimizerForGalaxyBook";
const LEGACY_RUN_VALUE_NAME: &str = "FanMonitor";

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct WinGuid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

impl WinGuid {
    fn from_str(s: &str) -> Option<Self> {
        let hex: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        if hex.len() != 32 {
            return None;
        }
        let d1 = u32::from_str_radix(&hex[0..8], 16).ok()?;
        let d2 = u16::from_str_radix(&hex[8..12], 16).ok()?;
        let d3 = u16::from_str_radix(&hex[12..16], 16).ok()?;
        let mut d4 = [0u8; 8];
        for i in 0..8 {
            d4[i] = u8::from_str_radix(&hex[16 + i * 2..18 + i * 2], 16).ok()?;
        }
        Some(Self {
            data1: d1,
            data2: d2,
            data3: d3,
            data4: d4,
        })
    }

    fn to_string_lower(self) -> String {
        format!(
            "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            self.data1,
            self.data2,
            self.data3,
            self.data4[0],
            self.data4[1],
            self.data4[2],
            self.data4[3],
            self.data4[4],
            self.data4[5],
            self.data4[6],
            self.data4[7]
        )
    }
}

#[link(name = "powrprof")]
extern "system" {
    fn PowerGetEffectiveOverlayScheme(effective_overlay_guid: *mut WinGuid) -> u32;
    fn PowerSetActiveOverlayScheme(overlay_scheme_guid: *const WinGuid) -> u32;
}

pub fn get_effective_overlay() -> String {
    let mut g = WinGuid::default();
    let rc = unsafe { PowerGetEffectiveOverlayScheme(&mut g) };
    if rc == 0 {
        let s = g.to_string_lower();
        if s == OVERLAY_EFFICIENCY || s == OVERLAY_BALANCED || s == OVERLAY_PERFORMANCE {
            return s;
        }
    }
    OVERLAY_BALANCED.to_string()
}

pub fn set_active_overlay(guid_str: &str) -> bool {
    if let Some(g) = WinGuid::from_str(guid_str) {
        let rc = unsafe { PowerSetActiveOverlayScheme(&g) };
        rc == 0
    } else {
        false
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PowerSettingsState {
    pub scheme_guid: String,
    pub scheme_name: String,
    pub overlay_guid: String,
    pub boost_mode: u32,
    pub cooling_policy: u32,
    pub max_cpu_pct: u32,
    pub max_freq_mhz: u32,
    pub epp: u32,
    pub epp_pcore: u32,
    pub sched_policy: u32,
}

impl Default for PowerSettingsState {
    fn default() -> Self {
        Self {
            scheme_guid: String::new(),
            scheme_name: String::new(),
            overlay_guid: OVERLAY_BALANCED.to_string(),
            boost_mode: 2,
            cooling_policy: 1,
            max_cpu_pct: 100,
            max_freq_mhz: 0,
            epp: 50,
            epp_pcore: 33,
            sched_policy: 5,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CustomPreset {
    pub overlay_guid: String,
    pub boost_mode: u32,
    pub cooling_policy: u32,
    pub max_cpu_pct: u32,
    pub max_freq_mhz: u32,
    pub epp: u32,
    pub epp_pcore: u32,
    pub sched_policy: u32,
    pub pause_gpu_polling: bool,
}

impl Default for CustomPreset {
    fn default() -> Self {
        Self {
            overlay_guid: OVERLAY_EFFICIENCY.to_string(),
            boost_mode: 0,
            cooling_policy: 0,
            max_cpu_pct: 75,
            max_freq_mhz: 2000,
            epp: 80,
            epp_pcore: 75,
            sched_policy: 4,
            pause_gpu_polling: true,
        }
    }
}

#[derive(Clone, Copy)]
pub struct BuiltinProfile {
    pub id: &'static str,
    pub overlay_guid: &'static str,
    pub boost_mode: u32,
    pub cooling_policy: u32,
    pub max_cpu_pct: u32,
    pub max_freq_mhz: u32,
    pub epp: u32,
    pub epp_pcore: u32,
    pub sched_policy: u32,
    pub pause_gpu_polling: bool,
}

pub const BUILTIN_PROFILES: &[BuiltinProfile] = &[
    BuiltinProfile {
        id: "ultra_quiet",
        overlay_guid: OVERLAY_EFFICIENCY,
        boost_mode: 0,
        cooling_policy: 0,
        max_cpu_pct: 65,
        max_freq_mhz: 1800,
        epp: 90,
        epp_pcore: 85,
        sched_policy: 3,
        pause_gpu_polling: true,
    },
    BuiltinProfile {
        id: "quiet",
        overlay_guid: OVERLAY_EFFICIENCY,
        boost_mode: 0,
        cooling_policy: 0,
        max_cpu_pct: 85,
        max_freq_mhz: 2200,
        epp: 75,
        epp_pcore: 70,
        sched_policy: 4,
        pause_gpu_polling: true,
    },
    BuiltinProfile {
        id: "balanced",
        overlay_guid: OVERLAY_BALANCED,
        boost_mode: 3,
        cooling_policy: 1,
        max_cpu_pct: 100,
        max_freq_mhz: 0,
        epp: 50,
        epp_pcore: 33,
        sched_policy: 5,
        pause_gpu_polling: false,
    },
    BuiltinProfile {
        id: "performance",
        overlay_guid: OVERLAY_PERFORMANCE,
        boost_mode: 2,
        cooling_policy: 1,
        max_cpu_pct: 100,
        max_freq_mhz: 0,
        epp: 15,
        epp_pcore: 10,
        sched_policy: 2,
        pause_gpu_polling: false,
    },
];

pub fn find_builtin(id: &str) -> Option<&'static BuiltinProfile> {
    BUILTIN_PROFILES.iter().find(|p| p.id == id)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub language: String,
    pub active_profile_id: String,
    pub poll_interval_sec: f32,
    pub enable_gpu_polling: bool,
    pub gpu_poll_interval_sec: f32,
    pub minimize_to_tray: bool,
    pub start_with_windows: bool,
    pub enable_logging: bool,
    pub auto_quiet_enabled: bool,
    pub auto_quiet_cpu_threshold: u32,
    pub auto_quiet_hold_sec: u32,
    pub auto_quiet_target_profile: String,
    pub original_snapshot: Option<PowerSettingsState>,
    pub custom_preset: CustomPreset,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            language: "ko".to_string(),
            active_profile_id: "balanced".to_string(),
            poll_interval_sec: 2.0,
            enable_gpu_polling: false,
            gpu_poll_interval_sec: 15.0,
            minimize_to_tray: true,
            start_with_windows: true,
            enable_logging: true,
            auto_quiet_enabled: false,
            auto_quiet_cpu_threshold: 20,
            auto_quiet_hold_sec: 30,
            auto_quiet_target_profile: "ultra_quiet".to_string(),
            original_snapshot: None,
            custom_preset: CustomPreset::default(),
        }
    }
}

pub fn load_config(path: &Path) -> AppConfig {
    if let Ok(text) = fs::read_to_string(path) {
        if let Ok(cfg) = serde_json::from_str::<AppConfig>(&text) {
            return cfg;
        }
    }
    AppConfig::default()
}

pub fn save_config(path: &Path, cfg: &AppConfig) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(path, text);
    }
}

/// Read current processor power state using ASCII-safe GUID & hex parsing (works on any Windows locale).
pub fn read_current_power_state() -> PowerSettingsState {
    let mut state = PowerSettingsState::default();
    state.overlay_guid = get_effective_overlay();

    let output = Command::new("powercfg")
        .args(["/qh", "SCHEME_CURRENT", SUB_PROCESSOR])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    let Ok(out) = output else {
        return state;
    };
    if !out.status.success() {
        return state;
    }

    // GUIDs and hex values ("0x00000002") are pure ASCII even in CP949 Korean output!
    let text = String::from_utf8_lossy(&out.stdout);
    let mut current_guid: Option<String> = None;

    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(guid) = extract_guid(&lower) {
            if state.scheme_guid.is_empty() {
                state.scheme_guid = guid;
                if let (Some(l), Some(r)) = (line.find('('), line.rfind(')')) {
                    if r > l + 1 {
                        state.scheme_name = line[l + 1..r].trim().to_string();
                    }
                }
            } else if guid != SUB_PROCESSOR {
                current_guid = Some(guid);
            }
            continue;
        }

        if let Some(ref g) = current_guid {
            if lower.contains("ac") && lower.contains("0x") {
                if let Some(val) = extract_hex_u32(&lower) {
                    match g.as_str() {
                        GUID_BOOST_MODE => state.boost_mode = val,
                        GUID_COOLING_POLICY => state.cooling_policy = val,
                        GUID_MAX_STATE => state.max_cpu_pct = val,
                        GUID_MAX_FREQ => state.max_freq_mhz = val,
                        GUID_EPP => state.epp = val,
                        GUID_EPP_2 => state.epp_pcore = val,
                        GUID_SCHED_POLICY => state.sched_policy = val,
                        _ => {}
                    }
                }
            }
        }
    }

    state
}

fn extract_guid(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    if bytes.len() < 36 {
        return None;
    }
    for i in 0..=bytes.len() - 36 {
        let slice = &bytes[i..i + 36];
        if slice[8] == b'-'
            && slice[13] == b'-'
            && slice[18] == b'-'
            && slice[23] == b'-'
            && slice
                .iter()
                .enumerate()
                .all(|(idx, &b)| matches!(idx, 8 | 13 | 18 | 23) || b.is_ascii_hexdigit())
        {
            return Some(String::from_utf8_lossy(slice).to_string());
        }
    }
    None
}

fn extract_hex_u32(s: &str) -> Option<u32> {
    let pos = s.find("0x")?;
    let rest = &s[pos + 2..];
    let hex: String = rest.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
    if hex.is_empty() {
        return None;
    }
    u32::from_str_radix(&hex, 16).ok()
}

pub fn apply_power_values(
    overlay_guid: &str,
    boost_mode: u32,
    cooling_policy: u32,
    max_cpu_pct: u32,
    max_freq_mhz: u32,
    epp: u32,
    epp_pcore: u32,
    sched_policy: u32,
) -> bool {
    let pairs = [
        (GUID_BOOST_MODE, boost_mode),
        (GUID_COOLING_POLICY, cooling_policy),
        (GUID_MAX_STATE, max_cpu_pct),
        (GUID_MAX_STATE_1, max_cpu_pct),
        (GUID_MAX_FREQ, max_freq_mhz),
        (GUID_MAX_FREQ_1, max_freq_mhz),
        (GUID_EPP, epp),
        (GUID_EPP_1, epp),
        (GUID_EPP_2, epp_pcore),
        (GUID_SCHED_POLICY, sched_policy),
    ];

    let mut cmds = Vec::with_capacity(pairs.len() * 2 + 1);
    for (guid, val) in pairs {
        cmds.push(format!(
            "powercfg /setacvalueindex SCHEME_CURRENT {SUB_PROCESSOR} {guid} {val}"
        ));
        cmds.push(format!(
            "powercfg /setdcvalueindex SCHEME_CURRENT {SUB_PROCESSOR} {guid} {val}"
        ));
    }
    cmds.push("powercfg /setactive SCHEME_CURRENT".to_string());
    let joined = cmds.join(" & ");

    let ok = Command::new("cmd")
        .args(["/c", &joined])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    let _ = set_active_overlay(overlay_guid);
    ok
}

pub fn apply_profile_by_id(
    profile_id: &str,
    custom: &CustomPreset,
    lang: Lang,
) -> (bool, String, PowerSettingsState) {
    let ok = if profile_id == "custom" {
        apply_power_values(
            &custom.overlay_guid,
            custom.boost_mode,
            custom.cooling_policy,
            custom.max_cpu_pct,
            custom.max_freq_mhz,
            custom.epp,
            custom.epp_pcore,
            custom.sched_policy,
        )
    } else if let Some(p) = find_builtin(profile_id) {
        apply_power_values(
            p.overlay_guid,
            p.boost_mode,
            p.cooling_policy,
            p.max_cpu_pct,
            p.max_freq_mhz,
            p.epp,
            p.epp_pcore,
            p.sched_policy,
        )
    } else {
        false
    };

    let new_state = read_current_power_state();
    let (name, _, _) = profile_texts(profile_id, lang);
    let msg = if ok {
        match lang {
            Lang::Ko => format!("'{name}' 모드가 적용되었습니다."),
            Lang::En => format!("'{name}' mode applied."),
        }
    } else {
        t(lang, "전원 설정 적용 중 일부 오류가 발생했습니다.", "Error applying power settings.").to_string()
    };
    (ok, msg, new_state)
}

pub fn restore_original_snapshot(
    snap: &PowerSettingsState,
    lang: Lang,
) -> (bool, String, PowerSettingsState) {
    let ok = apply_power_values(
        &snap.overlay_guid,
        snap.boost_mode,
        snap.cooling_policy,
        snap.max_cpu_pct,
        snap.max_freq_mhz,
        snap.epp,
        snap.epp_pcore,
        snap.sched_policy,
    );
    let new_state = read_current_power_state();
    let msg = if ok {
        t(lang, "원래 Windows 전원 설정으로 복원되었습니다.", "Restored original Windows power settings.").to_string()
    } else {
        t(lang, "원본 설정 복원 중 오류가 발생했습니다.", "Error restoring original settings.").to_string()
    };
    (ok, msg, new_state)
}

pub fn set_windows_autostart(enabled: bool) -> bool {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(key) = hkcu.open_subkey_with_flags(RUN_REG_PATH, KEY_SET_VALUE | KEY_READ) else {
        return false;
    };
    // Remove legacy FanMonitor auto-start entry if present
    let _ = key.delete_value(LEGACY_RUN_VALUE_NAME);
    if enabled {
        let exe: PathBuf =
            std::env::current_exe().unwrap_or_else(|_| PathBuf::from("FanOptimizerForGalaxyBook.exe"));
        let cmd = format!("\"{}\" --minimized", exe.display());
        key.set_value(RUN_VALUE_NAME, &cmd).is_ok()
    } else {
        let _ = key.delete_value(RUN_VALUE_NAME);
        true
    }
}

pub fn open_samsung_settings(lang: Lang) -> String {
    let family = "SAMSUNGELECTRONICSCO.LTD.SamsungSettings1.5_3c1yjt4zspk6g";
    let res = Command::new("explorer.exe")
        .arg(format!("shell:AppsFolder\\{family}!App"))
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    match res {
        Ok(_) => t(
            lang,
            "Samsung Settings를 열었습니다. '성능' 메뉴 또는 Fn+F11로 '조용함/무소음'을 선택하세요.",
            "Opened Samsung Settings. Select Quiet/Silent in Performance or press Fn+F11.",
        )
        .to_string(),
        Err(e) => format!("Samsung Settings error: {e}"),
    }
}

pub fn open_folder_in_explorer(dir: &Path) {
    let _ = fs::create_dir_all(dir);
    let _ = Command::new("explorer.exe")
        .arg(dir)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}
