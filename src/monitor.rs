//! Native low-overhead hardware & thermal monitor (PDH + sysinfo + winreg + GetSystemPowerStatus).

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};
use windows_sys::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue,
    PdhOpenQueryW, PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE,
};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
use winreg::RegKey;

use crate::i18n::{samsung_mode_label, t, Lang};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub struct PdhThermalReader {
    query: isize,
    counters: Vec<(String, isize, bool)>,
}

unsafe impl Send for PdhThermalReader {}

impl PdhThermalReader {
    pub fn new() -> Self {
        let mut query: isize = 0;
        let mut counters = Vec::new();

        unsafe {
            if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
                return Self {
                    query: 0,
                    counters,
                };
            }

            let candidates = [
                r"\_TZ.TZ00",
                r"\_TZ.TZ01",
                r"\_TZ.TZ02",
                r"\_TZ.TZ03",
                r"\_TZ.THRM",
            ];

            for inst in candidates {
                let short = inst.rsplit('.').next().unwrap_or(inst).to_string();
                let hp_path = to_wide_null(&format!(
                    r"\Thermal Zone Information({inst})\High Precision Temperature"
                ));
                let mut h: isize = 0;
                if PdhAddEnglishCounterW(query, hp_path.as_ptr(), 0, &mut h) == 0 {
                    counters.push((short, h, true));
                    continue;
                }
                let t_path = to_wide_null(&format!(
                    r"\Thermal Zone Information({inst})\Temperature"
                ));
                if PdhAddEnglishCounterW(query, t_path.as_ptr(), 0, &mut h) == 0 {
                    counters.push((short, h, false));
                }
            }

            if !counters.is_empty() {
                PdhCollectQueryData(query);
            }
        }

        Self { query, counters }
    }

    pub fn read_celsius(&self) -> BTreeMap<String, f32> {
        let mut out = BTreeMap::new();
        if self.query == 0 || self.counters.is_empty() {
            return out;
        }
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return out;
            }
            for (name, h, is_hp) in &self.counters {
                let mut val: PDH_FMT_COUNTERVALUE = std::mem::zeroed();
                let rc = PdhGetFormattedCounterValue(*h, PDH_FMT_DOUBLE, std::ptr::null_mut(), &mut val);
                if rc == 0 {
                    let raw = val.Anonymous.doubleValue;
                    if raw > 0.0 {
                        let c = if *is_hp {
                            raw / 10.0 - 273.15
                        } else {
                            raw - 273.15
                        };
                        if c > -10.0 && c < 130.0 {
                            out.insert(name.clone(), (c as f32 * 10.0).round() / 10.0);
                        }
                    }
                }
            }
        }
        out
    }
}

impl Drop for PdhThermalReader {
    fn drop(&mut self) {
        if self.query != 0 {
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct HardwareHeader {
    pub manufacturer: String,
    pub model: String,
    pub cpu_name: String,
    pub logical_cores: usize,
    pub ram_total_gb: f32,
    pub has_samsung: bool,
}

pub fn read_hardware_header(sys: &System) -> HardwareHeader {
    let mut hw = HardwareHeader {
        logical_cores: sys.cpus().len(),
        ram_total_gb: (sys.total_memory() as f64 / (1024.0 * 1024.0 * 1024.0)) as f32,
        ..Default::default()
    };

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    if let Ok(k) = hklm.open_subkey_with_flags(r"HARDWARE\DESCRIPTION\System\BIOS", KEY_READ) {
        hw.manufacturer = k.get_value::<String, _>("SystemManufacturer").unwrap_or_default().trim().to_string();
        hw.model = k.get_value::<String, _>("SystemProductName").unwrap_or_default().trim().to_string();
    }
    if let Ok(k) = hklm.open_subkey_with_flags(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", KEY_READ) {
        hw.cpu_name = k.get_value::<String, _>("ProcessorNameString").unwrap_or_default().trim().to_string();
    }
    hw.has_samsung = hklm
        .open_subkey_with_flags(r"SOFTWARE\Samsung\SamsungSettings\ModulePerformance", KEY_READ)
        .is_ok();
    hw
}

#[derive(Clone, Debug, Default)]
pub struct SamsungModeStatus {
    pub supported: bool,
    pub raw_value: String,
    pub label: String,
}

pub fn read_samsung_mode(lang: Lang) -> SamsungModeStatus {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    if let Ok(k) = hklm.open_subkey_with_flags(
        r"SOFTWARE\Samsung\SamsungSettings\ModulePerformance",
        KEY_READ,
    ) {
        if let Ok(val) = k.get_value::<String, _>("Value") {
            let raw = val.trim().to_string();
            return SamsungModeStatus {
                supported: true,
                label: samsung_mode_label(&raw, lang),
                raw_value: raw,
            };
        }
        if let Ok(val) = k.get_value::<u32, _>("Value") {
            let raw = val.to_string();
            return SamsungModeStatus {
                supported: true,
                label: samsung_mode_label(&raw, lang),
                raw_value: raw,
            };
        }
    }
    SamsungModeStatus::default()
}

#[derive(Clone, Debug, Default)]
pub struct GpuSnapshot {
    pub available: bool,
    pub name: String,
    pub temp_c: Option<f32>,
    pub power_w: Option<f32>,
    pub util_pct: Option<u32>,
    pub pstate: String,
    pub paused_for_quiet: bool,
}

pub fn query_nvidia_gpu() -> GpuSnapshot {
    let mut snap = GpuSnapshot::default();
    let Ok(out) = Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,temperature.gpu,power.draw,utilization.gpu,pstate",
            "--format=csv,noheader,nounits",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return snap;
    };
    if !out.status.success() {
        return snap;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    if let Some(first) = text.lines().next() {
        let parts: Vec<&str> = first.split(',').map(|s| s.trim()).collect();
        if parts.len() >= 5 {
            snap.available = true;
            snap.name = parts[0].to_string();
            snap.temp_c = parts[1].parse::<f32>().ok();
            snap.power_w = parts[2].parse::<f32>().ok();
            snap.util_pct = parts[3].parse::<f32>().ok().map(|v| v as u32);
            snap.pstate = parts[4].to_string();
        }
    }
    snap
}

#[derive(Clone, Debug)]
pub struct ProcessEntry {
    pub pid: u32,
    pub name: String,
    pub cpu_pct: f32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RiskLevel {
    Quiet,
    Moderate,
    High,
}

impl RiskLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            RiskLevel::Quiet => "quiet",
            RiskLevel::Moderate => "moderate",
            RiskLevel::High => "high",
        }
    }
}

#[derive(Clone, Debug)]
pub struct NoiseAssessment {
    pub level: RiskLevel,
    pub score: u32,
    pub headline: String,
    pub reasons: Vec<String>,
    pub recommendations: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoreKind {
    P,
    E,
    LpE,
    Standard,
}

impl CoreKind {
    pub fn badge(self) -> &'static str {
        match self {
            CoreKind::P => "P",
            CoreKind::E => "E",
            CoreKind::LpE => "LP",
            CoreKind::Standard => "C",
        }
    }
}

pub struct PdhCpuPerfReader {
    query: isize,
    counters: Vec<(usize, isize)>,
}

unsafe impl Send for PdhCpuPerfReader {}

impl PdhCpuPerfReader {
    pub fn new(logical_count: usize) -> Self {
        let mut query: isize = 0;
        let mut counters = Vec::with_capacity(logical_count);
        unsafe {
            if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
                return Self { query: 0, counters };
            }
            for i in 0..logical_count {
                let path = to_wide_null(&format!(
                    r"\Processor Information(0,{i})\% Processor Performance"
                ));
                let mut h: isize = 0;
                if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut h) == 0 {
                    counters.push((i, h));
                }
            }
            if !counters.is_empty() {
                PdhCollectQueryData(query);
            }
        }
        Self { query, counters }
    }

    /// Returns per-core % Processor Performance (e.g. 176.9 means 1.769x base clock).
    pub fn read_perf_pct(&self, logical_count: usize) -> Vec<Option<f64>> {
        let mut out = vec![None; logical_count];
        if self.query == 0 || self.counters.is_empty() {
            return out;
        }
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return out;
            }
            for &(idx, h) in &self.counters {
                let mut val: PDH_FMT_COUNTERVALUE = std::mem::zeroed();
                let rc = PdhGetFormattedCounterValue(h, PDH_FMT_DOUBLE, std::ptr::null_mut(), &mut val);
                if rc == 0 {
                    let v = val.Anonymous.doubleValue;
                    if v > 1.0 && v < 600.0 {
                        out[idx] = Some(v);
                    }
                }
            }
        }
        out
    }
}

impl Drop for PdhCpuPerfReader {
    fn drop(&mut self) {
        if self.query != 0 {
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct CoreTelemetry {
    pub id: usize,
    pub kind: CoreKind,
    pub usage_pct: f32,
    pub current_mhz: u32,
    pub base_mhz: u32,
    pub max_mhz: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ProcessorPowerInfo {
    number: u32,
    max_mhz: u32,
    current_mhz: u32,
    mhz_limit: u32,
    max_idle_state: u32,
    current_idle_state: u32,
}

#[link(name = "powrprof")]
extern "system" {
    fn CallNtPowerInformation(
        information_level: i32,
        input_buffer: *const core::ffi::c_void,
        input_buffer_length: u32,
        output_buffer: *mut core::ffi::c_void,
        output_buffer_length: u32,
    ) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLogicalProcessorInformationEx(
        relationship_type: u32,
        buffer: *mut u8,
        returned_length: *mut u32,
    ) -> i32;
    fn GetSystemFirmwareTable(
        firmware_table_provider_signature: u32,
        firmware_table_id: u32,
        p_firmware_table_buffer: *mut u8,
        buffer_size: u32,
    ) -> u32;
}

/// Read the PC's hardware maximum supported CPU clock (MHz) from SMBIOS Type 4 (Processor Information).
/// Independent of active Windows power mode / throttling settings.
pub fn read_hardware_max_clock_mhz(fallback_base_mhz: u32) -> u32 {
    const RSMB_SIG: u32 = 0x5253_4D42; // 'RSMB'
    let sz = unsafe { GetSystemFirmwareTable(RSMB_SIG, 0, std::ptr::null_mut(), 0) };
    if sz > 12 {
        let mut buf = vec![0u8; sz as usize];
        let written = unsafe { GetSystemFirmwareTable(RSMB_SIG, 0, buf.as_mut_ptr(), sz) };
        if written > 12 {
            let mut best_max: u32 = 0;
            let mut i = 8usize;
            while i + 4 < buf.len() {
                let rec_type = buf[i];
                let rec_len = buf[i + 1] as usize;
                if rec_len < 4 || i + rec_len > buf.len() {
                    break;
                }
                if rec_type == 4 && rec_len >= 24 {
                    let max_speed = u16::from_le_bytes([buf[i + 20], buf[i + 21]]) as u32;
                    if (1000..=9000).contains(&max_speed) {
                        best_max = best_max.max(max_speed);
                    }
                }
                i += rec_len;
                while i + 1 < buf.len() && !(buf[i] == 0 && buf[i + 1] == 0) {
                    i += 1;
                }
                i += 2;
            }
            if best_max > 0 {
                return best_max;
            }
        }
    }
    // Safe fallback if BIOS SMBIOS table doesn't report MaxSpeed
    fallback_base_mhz.saturating_mul(2).clamp(3000, 6000)
}

/// Detect per-core P / E / LP-E classification using Win32 GetLogicalProcessorInformationEx.
pub fn detect_core_kinds(logical_count: usize) -> Vec<CoreKind> {
    let mut raw_classes: Vec<Option<u8>> = vec![None; logical_count];
    let mut size: u32 = 0;
    unsafe {
        GetLogicalProcessorInformationEx(0, std::ptr::null_mut(), &mut size);
    }
    if size > 0 {
        let mut buf = vec![0u8; size as usize];
        let ok = unsafe { GetLogicalProcessorInformationEx(0, buf.as_mut_ptr(), &mut size) };
        if ok != 0 {
            let mut off = 0usize;
            while off + 40 <= size as usize {
                let rel = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
                let rec_size = u32::from_le_bytes(buf[off + 4..off + 8].try_into().unwrap()) as usize;
                if rec_size == 0 || off + rec_size > size as usize {
                    break;
                }
                if rel == 0 && off + 40 <= off + rec_size {
                    let eff_class = buf[off + 9];
                    let mask = u64::from_le_bytes(buf[off + 32..off + 40].try_into().unwrap());
                    for bit in 0..64 {
                        if ((mask >> bit) & 1) != 0 && bit < logical_count {
                            raw_classes[bit] = Some(eff_class);
                        }
                    }
                }
                off += rec_size;
            }
        }
    }

    let mut distinct: Vec<u8> = raw_classes.iter().flatten().copied().collect();
    distinct.sort_unstable();
    distinct.dedup();

    raw_classes
        .into_iter()
        .map(|cls| match (distinct.len(), cls) {
            (0 | 1, _) => CoreKind::Standard,
            (2, Some(c)) => {
                if c == distinct[1] {
                    CoreKind::P
                } else {
                    CoreKind::E
                }
            }
            (_, Some(c)) => {
                if c == *distinct.last().unwrap() {
                    CoreKind::P
                } else if c == distinct[0] {
                    CoreKind::LpE
                } else {
                    CoreKind::E
                }
            }
            (_, None) => CoreKind::Standard,
        })
        .collect()
}

/// Read exact per-core CurrentMhz, MaxMhz, and MhzLimit via CallNtPowerInformation(ProcessorInformation=11).
fn read_per_core_power_clocks(logical_count: usize) -> Vec<ProcessorPowerInfo> {
    if logical_count == 0 {
        return Vec::new();
    }
    let mut infos = vec![ProcessorPowerInfo::default(); logical_count];
    let bytes_len = (logical_count * std::mem::size_of::<ProcessorPowerInfo>()) as u32;
    let rc = unsafe {
        CallNtPowerInformation(
            11, // ProcessorInformation
            std::ptr::null(),
            0,
            infos.as_mut_ptr() as *mut core::ffi::c_void,
            bytes_len,
        )
    };
    if rc == 0 {
        infos
    } else {
        Vec::new()
    }
}

#[derive(Clone, Debug)]
pub struct TelemetrySnapshot {
    pub timestamp_sec: f64,
    pub cpu_pct: f32,
    pub cores: Vec<CoreTelemetry>,
    pub global_clock_scale_mhz: u32,
    pub cpu_freq_mhz: u64,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub ram_pct: f32,
    pub battery_pct: Option<u8>,
    pub ac_plugged: Option<bool>,
    pub thermal_zones: BTreeMap<String, f32>,
    pub primary_temp_c: Option<f32>,
    pub samsung_mode: SamsungModeStatus,
    pub gpu: GpuSnapshot,
    pub top_processes: Vec<ProcessEntry>,
    pub assessment: NoiseAssessment,
}

pub struct SystemMonitor {
    sys: System,
    pdh: PdhThermalReader,
    pdh_perf: PdhCpuPerfReader,
    core_kinds: Vec<CoreKind>,
    core_peak_mhz: Vec<u32>,
    hardware_max_clock_mhz: u32,
    last_gpu: GpuSnapshot,
    last_gpu_poll: f64,
    pub header: HardwareHeader,
}

impl SystemMonitor {
    pub fn new() -> Self {
        let mut sys = System::new_with_specifics(
            RefreshKind::new()
                .with_cpu(CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything())
                .with_processes(ProcessRefreshKind::new().with_cpu()),
        );
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        let n = sys.cpus().len();
        let header = read_hardware_header(&sys);
        let core_kinds = detect_core_kinds(n);
        let base_fallback = sys.cpus().iter().map(|c| c.frequency() as u32).max().unwrap_or(2100);
        let hardware_max_clock_mhz = read_hardware_max_clock_mhz(base_fallback);
        Self {
            sys,
            pdh: PdhThermalReader::new(),
            pdh_perf: PdhCpuPerfReader::new(n),
            core_kinds,
            core_peak_mhz: vec![0; n],
            hardware_max_clock_mhz,
            last_gpu: GpuSnapshot::default(),
            last_gpu_poll: 0.0,
            header,
        }
    }

    pub fn collect(
        &mut self,
        poll_gpu: bool,
        gpu_interval_sec: f64,
        gpu_paused_for_quiet: bool,
        boost_mode: u32,
        cooling_policy: u32,
        lang: Lang,
    ) -> TelemetrySnapshot {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);

        self.sys.refresh_cpu_all();
        self.sys.refresh_memory();
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::new().with_cpu(),
        );

        let cpu_pct = (self.sys.global_cpu_usage() * 10.0).round() / 10.0;
        let n_cpus = self.sys.cpus().len();
        let power_clocks = read_per_core_power_clocks(n_cpus);
        let perf_pcts = self.pdh_perf.read_perf_pct(n_cpus);

        let mut cores = Vec::with_capacity(n_cpus);
        let mut max_live_mhz: u64 = 0;

        for (idx, cpu) in self.sys.cpus().iter().enumerate() {
            let kind = self.core_kinds.get(idx).copied().unwrap_or(CoreKind::Standard);
            let base_mhz = power_clocks
                .get(idx)
                .map(|pi| pi.max_mhz)
                .filter(|&m| m > 0)
                .unwrap_or_else(|| (cpu.frequency() as u32).max(1600));

            // Real live Turbo Boost frequency = Base MHz * (% Processor Performance / 100)
            let cur_mhz = if let Some(Some(perf)) = perf_pcts.get(idx) {
                ((base_mhz as f64) * (*perf / 100.0)).round() as u32
            } else if let Some(pi) = power_clocks.get(idx) {
                if pi.current_mhz > 0 {
                    pi.current_mhz
                } else {
                    cpu.frequency() as u32
                }
            } else {
                cpu.frequency() as u32
            };

            // Track observed peak/max Turbo clock per core (at least base_mhz)
            if idx < self.core_peak_mhz.len() {
                let updated = self.core_peak_mhz[idx].max(base_mhz).max(cur_mhz);
                self.core_peak_mhz[idx] = updated;
            }
            let max_mhz = self.core_peak_mhz.get(idx).copied().unwrap_or(base_mhz).max(cur_mhz);

            max_live_mhz = max_live_mhz.max(cur_mhz as u64);
            cores.push(CoreTelemetry {
                id: idx,
                kind,
                usage_pct: cpu.cpu_usage(),
                current_mhz: cur_mhz,
                base_mhz,
                max_mhz,
            });
        }
        // Fixed unified scale based on this PC's hardware maximum supported CPU clock (SMBIOS Type 4)
        let global_clock_scale_mhz = self.hardware_max_clock_mhz;
        let cpu_freq_mhz = max_live_mhz;

        let total_mem = self.sys.total_memory() as f64;
        let used_mem = self.sys.used_memory() as f64;
        let ram_total_gb = (total_mem / (1024.0 * 1024.0 * 1024.0)) as f32;
        let ram_used_gb = (used_mem / (1024.0 * 1024.0 * 1024.0)) as f32;
        let ram_pct = if total_mem > 0.0 {
            ((used_mem / total_mem) * 100.0) as f32
        } else {
            0.0
        };

        let (battery_pct, ac_plugged) = read_battery_status();
        let thermal_zones = self.pdh.read_celsius();
        let primary_temp_c = thermal_zones.values().copied().reduce(f32::max);
        let samsung_mode = read_samsung_mode(lang);

        let gpu = if gpu_paused_for_quiet {
            GpuSnapshot {
                available: self.last_gpu.available,
                name: self.last_gpu.name.clone(),
                paused_for_quiet: true,
                ..Default::default()
            }
        } else if poll_gpu && (now - self.last_gpu_poll >= gpu_interval_sec) {
            self.last_gpu = query_nvidia_gpu();
            self.last_gpu_poll = now;
            self.last_gpu.clone()
        } else {
            self.last_gpu.clone()
        };

        let n_cores = self.sys.cpus().len().max(1) as f32;
        let mut procs: Vec<ProcessEntry> = self
            .sys
            .processes()
            .values()
            .filter_map(|p| {
                let pid = p.pid().as_u32();
                if pid == 0 {
                    return None;
                }
                let cpu = p.cpu_usage() / n_cores;
                if cpu < 0.3 {
                    return None;
                }
                Some(ProcessEntry {
                    pid,
                    name: p.name().to_string_lossy().to_string(),
                    cpu_pct: (cpu * 10.0).round() / 10.0,
                })
            })
            .collect();
        procs.sort_by(|a, b| b.cpu_pct.partial_cmp(&a.cpu_pct).unwrap_or(std::cmp::Ordering::Equal));
        procs.truncate(5);

        let assessment = assess_noise(
            cpu_pct,
            primary_temp_c,
            &samsung_mode,
            &gpu,
            boost_mode,
            cooling_policy,
            &procs,
            lang,
        );

        TelemetrySnapshot {
            timestamp_sec: now,
            cpu_pct,
            cores,
            global_clock_scale_mhz,
            cpu_freq_mhz,
            ram_used_gb,
            ram_total_gb,
            ram_pct,
            battery_pct,
            ac_plugged,
            thermal_zones,
            primary_temp_c,
            samsung_mode,
            gpu,
            top_processes: procs,
            assessment,
        }
    }
}

fn read_battery_status() -> (Option<u8>, Option<bool>) {
    let mut sps: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    let ok = unsafe { GetSystemPowerStatus(&mut sps) };
    if ok == 0 {
        return (None, None);
    }
    let pct = if sps.BatteryLifePercent <= 100 {
        Some(sps.BatteryLifePercent)
    } else {
        None
    };
    let ac = match sps.ACLineStatus {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    (pct, ac)
}

fn assess_noise(
    cpu_pct: f32,
    primary_temp: Option<f32>,
    sam_mode: &SamsungModeStatus,
    gpu: &GpuSnapshot,
    boost_mode: u32,
    cooling_policy: u32,
    top_procs: &[ProcessEntry],
    lang: Lang,
) -> NoiseAssessment {
    let mut score: u32 = 0;
    let mut reasons = Vec::new();
    let mut recs = Vec::new();

    if let Some(temp) = primary_temp {
        if temp >= 68.0 {
            score += 45;
            reasons.push(match lang {
                Lang::Ko => format!("시스템 온도가 {temp:.1}°C로 높아 팬이 고속 회전할 수 있습니다."),
                Lang::En => format!("System temperature is high ({temp:.1}°C); fans may ramp up."),
            });
        } else if temp >= 55.0 {
            score += 25;
            reasons.push(match lang {
                Lang::Ko => format!("시스템 온도가 {temp:.1}°C로 다소 따뜻합니다."),
                Lang::En => format!("System temperature is warm ({temp:.1}°C)."),
            });
        } else if temp >= 45.0 {
            score += 10;
        }
    }

    if cpu_pct >= 50.0 {
        score += 25;
        reasons.push(match lang {
            Lang::Ko => format!("CPU 사용률이 {cpu_pct:.0}%로 높습니다."),
            Lang::En => format!("CPU utilization is high ({cpu_pct:.0}%)."),
        });
    } else if cpu_pct >= 25.0 {
        score += 12;
    }

    if boost_mode == 2 {
        score += 15;
        reasons.push(
            t(
                lang,
                "CPU 터보 부스트가 '적극적' 상태라 순간 팬 급가속이 발생합니다.",
                "CPU Turbo Boost is 'Aggressive', causing sudden fan spin-ups.",
            )
            .to_string(),
        );
        recs.push(
            t(
                lang,
                "'초저소음' 또는 '저소음' 모드로 전환하여 터보 부스트를 끄세요.",
                "Switch to 'Ultra Quiet' or 'Quiet' mode to disable Turbo Boost.",
            )
            .to_string(),
        );
    } else if matches!(boost_mode, 1 | 4 | 5 | 6) {
        score += 8;
    }

    if cooling_policy == 1 {
        score += 8;
        recs.push(
            t(
                lang,
                "냉각 정책을 '수동(Passive)'으로 바꾸면 팬 가속 전에 클럭을 먼저 조절합니다.",
                "Use 'Passive' cooling policy to throttle clocks before spinning up fans.",
            )
            .to_string(),
        );
    }

    if sam_mode.supported && (sam_mode.raw_value == "2" || sam_mode.raw_value == "6") {
        score += 10;
        recs.push(match lang {
            Lang::Ko => format!(
                "Samsung Settings가 현재 '{}'입니다. Fn+F11로 '조용함/무소음'을 병행하면 효과가 극대화됩니다.",
                sam_mode.label
            ),
            Lang::En => format!(
                "Samsung Settings is currently '{}'. Press Fn+F11 to set Quiet/Silent for maximum noise reduction.",
                sam_mode.label
            ),
        });
    }

    if gpu.available && !gpu.paused_for_quiet {
        if let Some(w) = gpu.power_w {
            if w >= 8.0 {
                score += 12;
                reasons.push(match lang {
                    Lang::Ko => format!("외장 GPU({})가 {w:.1}W 전력을 소비 중입니다.", gpu.name),
                    Lang::En => format!("Discrete GPU ({}) is drawing {w:.1}W.", gpu.name),
                });
            }
        }
    }

    if let Some(p) = top_procs.first() {
        if p.cpu_pct >= 15.0 {
            reasons.push(match lang {
                Lang::Ko => format!("'{}' 프로세스가 CPU {:.1}%를 사용 중입니다.", p.name, p.cpu_pct),
                Lang::En => format!("Process '{}' is using {:.1}% CPU.", p.name, p.cpu_pct),
            });
        }
    }

    score = score.min(100);
    let (level, headline) = if score >= 55 {
        (RiskLevel::High, t(lang, "팬 소음 위험 높음", "High Fan Noise Risk"))
    } else if score >= 28 {
        (RiskLevel::Moderate, t(lang, "팬 작동 가능 구간", "Moderate Thermal Load"))
    } else {
        (RiskLevel::Quiet, t(lang, "저소음 최적 상태", "Optimal Quiet State"))
    };

    if reasons.is_empty() {
        reasons.push(
            t(
                lang,
                "온도와 CPU 부하가 안정적이며 팬 소음이 최소화되는 구간입니다.",
                "Temperatures and CPU load are stable in the quiet operating zone.",
            )
            .to_string(),
        );
    }
    if recs.is_empty() {
        recs.push(
            t(
                lang,
                "현재 설정이 경량 작업 저소음 환경에 잘 맞습니다.",
                "Current settings are well-tuned for quiet lightweight work.",
            )
            .to_string(),
        );
    }

    NoiseAssessment {
        level,
        score,
        headline: headline.to_string(),
        reasons,
        recommendations: recs,
    }
}
