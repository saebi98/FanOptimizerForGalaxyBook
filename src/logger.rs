//! Daily UTF-8-BOM CSV telemetry & abnormal fan/thermal event logger.

use chrono::Local;
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::monitor::{HardwareHeader, TelemetrySnapshot};
use crate::power::PowerSettingsState;

const CSV_HEADER: &str = "timestamp,profile_id,samsung_ec_mode,temp_max_c,tz00_c,tz01_c,cpu_pct,cpu_freq_mhz,ram_pct,ac_plugged,battery_pct,boost_mode,cooling_policy,max_cpu_pct,max_freq_mhz,epp,noise_score,noise_level,top_process_1,top_process_2,anomaly_flags\r\n";

pub struct ThermalLogger {
    pub log_dir: PathBuf,
    pub enabled: bool,
    pub anomaly_count_today: u32,
    retention_days: u64,
    current_day: String,
    last_temp: Option<f32>,
    last_csv_ts: f64,
    last_anomaly_ts: HashMap<String, f64>,
}

impl ThermalLogger {
    pub fn new(log_dir: PathBuf, enabled: bool) -> Self {
        let current_day = Local::now().format("%Y-%m-%d").to_string();
        let logger = Self {
            log_dir,
            enabled,
            anomaly_count_today: 0,
            retention_days: 14,
            current_day,
            last_temp: None,
            last_csv_ts: 0.0,
            last_anomaly_ts: HashMap::new(),
        };
        logger.cleanup_old_logs();
        logger
    }

    fn today_str(&mut self) -> String {
        let today = Local::now().format("%Y-%m-%d").to_string();
        if today != self.current_day {
            self.current_day = today.clone();
            self.anomaly_count_today = 0;
        }
        today
    }

    fn cleanup_old_logs(&self) {
        let Ok(entries) = fs::read_dir(&self.log_dir) else {
            return;
        };
        let cutoff = SystemTime::now()
            .checked_sub(Duration::from_secs(self.retention_days * 86_400))
            .unwrap_or(SystemTime::UNIX_EPOCH);
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
                if ext == "csv" || ext == "log" {
                    if let Ok(meta) = entry.metadata() {
                        if let Ok(modified) = meta.modified() {
                            if modified < cutoff {
                                let _ = fs::remove_file(p);
                            }
                        }
                    }
                }
            }
        }
    }

    pub fn log_event(&mut self, category: &str, message: &str) {
        if !self.enabled {
            return;
        }
        let _ = fs::create_dir_all(&self.log_dir);
        let day = self.today_str();
        let path = self.log_dir.join(format!("events_{day}.log"));
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S");
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "[{ts}] [{category}] {message}");
        }
    }

    pub fn log_hardware(&mut self, hw: &HardwareHeader) {
        self.log_event(
            "STARTUP",
            &format!(
                "Model={} {} | CPU={} ({}T) | RAM={:.1}GB | SamsungEC={}",
                hw.manufacturer, hw.model, hw.cpu_name, hw.logical_cores, hw.ram_total_gb, hw.has_samsung
            ),
        );
    }

    pub fn record_snapshot(
        &mut self,
        snap: &TelemetrySnapshot,
        power: &PowerSettingsState,
        profile_id: &str,
    ) -> Vec<String> {
        if !self.enabled {
            return Vec::new();
        }
        let flags = self.detect_anomalies(snap, power, profile_id);
        let now = snap.timestamp_sec;
        if flags.is_empty() && (now - self.last_csv_ts) < 4.0 {
            return flags;
        }
        self.last_csv_ts = now;

        let _ = fs::create_dir_all(&self.log_dir);
        let day = self.today_str();
        let csv_path = self.log_dir.join(format!("telemetry_{day}.csv"));
        let write_header = !Path::new(&csv_path).exists();

        let top1 = snap
            .top_processes
            .first()
            .map(|p| format!("{} ({:.1}%)", p.name, p.cpu_pct))
            .unwrap_or_default();
        let top2 = snap
            .top_processes
            .get(1)
            .map(|p| format!("{} ({:.1}%)", p.name, p.cpu_pct))
            .unwrap_or_default();

        let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let temp_max = snap.primary_temp_c.map(|v| format!("{v:.1}")).unwrap_or_default();
        let tz00 = snap.thermal_zones.get("TZ00").map(|v| format!("{v:.1}")).unwrap_or_default();
        let tz01 = snap.thermal_zones.get("TZ01").map(|v| format!("{v:.1}")).unwrap_or_default();
        let ac = snap.ac_plugged.map(|b| if b { "1" } else { "0" }).unwrap_or("");
        let bat = snap.battery_pct.map(|b| b.to_string()).unwrap_or_default();
        let sam = if snap.samsung_mode.supported {
            snap.samsung_mode.label.as_str()
        } else {
            ""
        };

        let fields = [
            ts,
            profile_id.to_string(),
            sam.to_string(),
            temp_max,
            tz00,
            tz01,
            format!("{:.1}", snap.cpu_pct),
            snap.cpu_freq_mhz.to_string(),
            format!("{:.1}", snap.ram_pct),
            ac.to_string(),
            bat,
            power.boost_mode.to_string(),
            power.cooling_policy.to_string(),
            power.max_cpu_pct.to_string(),
            power.max_freq_mhz.to_string(),
            power.epp.to_string(),
            snap.assessment.score.to_string(),
            snap.assessment.level.as_str().to_string(),
            top1,
            top2,
            flags.join("; "),
        ];

        let line = fields
            .iter()
            .map(|s| csv_escape(s))
            .collect::<Vec<_>>()
            .join(",");

        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(csv_path) {
            if write_header {
                let _ = f.write_all(&[0xEF, 0xBB, 0xBF]); // UTF-8 BOM for Excel
                let _ = f.write_all(CSV_HEADER.as_bytes());
            }
            let _ = write!(f, "{line}\r\n");
        }

        flags
    }

    fn detect_anomalies(
        &mut self,
        snap: &TelemetrySnapshot,
        power: &PowerSettingsState,
        profile_id: &str,
    ) -> Vec<String> {
        let mut flags = Vec::new();
        let is_quiet = profile_id == "ultra_quiet" || profile_id == "quiet";

        if let Some(temp) = snap.primary_temp_c {
            if is_quiet && temp >= 65.0 {
                flags.push(format!("HIGH_TEMP_IN_QUIET({temp:.1}C)"));
            } else if temp >= 75.0 {
                flags.push(format!("HIGH_TEMP({temp:.1}C)"));
            }
            if let Some(prev) = self.last_temp {
                if temp - prev >= 6.0 {
                    flags.push(format!("TEMP_SPIKE(+{:.1}C->{temp:.1}C)", temp - prev));
                }
            }
            self.last_temp = Some(temp);
        }

        if is_quiet {
            if power.boost_mode != 0 {
                flags.push(format!("BOOST_DRIFT(mode={})", power.boost_mode));
            }
            if snap.cpu_freq_mhz >= 2800 {
                flags.push(format!("HIGH_CLOCK_IN_QUIET({}MHz)", snap.cpu_freq_mhz));
            }
            if snap.cpu_pct >= 45.0 {
                flags.push(format!("HIGH_CPU_IN_QUIET({:.1}%)", snap.cpu_pct));
            }
        }

        if snap.gpu.available && !snap.gpu.paused_for_quiet {
            if let Some(w) = snap.gpu.power_w {
                if w >= 12.0 {
                    flags.push(format!("DGPU_POWER_HIGH({w:.1}W)"));
                }
            }
        }

        if !flags.is_empty() {
            let now = snap.timestamp_sec;
            let mut new_flags = Vec::new();
            for fl in &flags {
                let key = fl.split('(').next().unwrap_or(fl).to_string();
                let last = self.last_anomaly_ts.get(&key).copied().unwrap_or(0.0);
                if now - last >= 30.0 {
                    self.last_anomaly_ts.insert(key, now);
                    new_flags.push(fl.clone());
                }
            }
            if !new_flags.is_empty() {
                let _ = self.today_str();
                self.anomaly_count_today += 1;
                let procs = snap
                    .top_processes
                    .iter()
                    .take(3)
                    .map(|p| format!("{}(PID {}, {:.1}%)", p.name, p.pid, p.cpu_pct))
                    .collect::<Vec<_>>()
                    .join(", ");
                let t_str = snap
                    .primary_temp_c
                    .map(|v| format!("{v:.1}C"))
                    .unwrap_or_else(|| "N/A".to_string());
                self.log_event(
                    "ANOMALY",
                    &format!(
                        "flags={} | mode={} | sam_ec={} | temp={} | cpu={:.1}% @ {}MHz | top_procs=[{}]",
                        new_flags.join("; "),
                        profile_id,
                        snap.samsung_mode.label,
                        t_str,
                        snap.cpu_pct,
                        snap.cpu_freq_mhz,
                        procs
                    ),
                );
            }
        }

        flags
    }
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}
