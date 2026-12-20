#![windows_subsystem = "windows"]

mod i18n;
mod logger;
mod monitor;
mod power;
mod tray;

use eframe::egui::{
    self, Align, Color32, FontData, FontDefinitions, FontFamily, Frame, Layout,
    Pos2, Rect, RichText, Rounding, Sense, Shape, Stroke, Vec2, ViewportCommand,
};
use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use i18n::{
    boost_label, boost_short, cooling_label, cooling_short, overlay_label, profile_texts,
    sched_label, t, Lang,
};
use logger::ThermalLogger;
use monitor::{CoreKind, CoreTelemetry, HardwareHeader, RiskLevel, SystemMonitor, TelemetrySnapshot};
use power::{
    apply_profile_by_id, find_builtin, load_config, open_folder_in_explorer, open_samsung_settings,
    read_current_power_state, restore_original_snapshot, save_config, set_windows_autostart,
    AppConfig, CustomPreset, PowerSettingsState, OVERLAY_BALANCED, OVERLAY_EFFICIENCY,
    OVERLAY_PERFORMANCE,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tray::{hide_window_hwnd, poll_tray_events, restore_window_hwnd, TrayCommand, TrayController};

fn app_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

struct SharedPollSettings {
    poll_interval_ms: u64,
    enable_gpu_polling: bool,
    gpu_interval_sec: f64,
    gpu_paused_for_quiet: bool,
    boost_mode: u32,
    cooling_policy: u32,
    lang: Lang,
}

enum BgEvent {
    HardwareHeader(HardwareHeader),
    InitialPowerState(PowerSettingsState),
    Telemetry(TelemetrySnapshot),
    PowerApplied {
        ok: bool,
        msg: String,
        new_state: PowerSettingsState,
    },
    Tray(TrayCommand),
}

struct FanMonitorApp {
    config_path: PathBuf,
    log_dir: PathBuf,
    config: AppConfig,
    lang: Lang,
    power_state: PowerSettingsState,
    hw: Option<HardwareHeader>,
    last_snap: Option<TelemetrySnapshot>,
    temp_history: VecDeque<Option<f32>>,
    cpu_history: VecDeque<f32>,
    status_msg: String,

    logger: ThermalLogger,
    tray: Option<TrayController>,
    rx: Receiver<BgEvent>,
    tx: Sender<BgEvent>,
    poll_shared: Arc<Mutex<SharedPollSettings>>,

    // Auto-quiet state
    low_cpu_since: Option<Instant>,
    last_auto_switch: Option<Instant>,

    // Custom Preset dialog state
    show_custom_dialog: bool,
    custom_draft: CustomPreset,

    // Window visibility / tray state
    hwnd: isize,
    start_minimized_pending: bool,
    force_quit: bool,
    applying_power: bool,
}

impl FanMonitorApp {
    fn new(cc: &eframe::CreationContext<'_>, start_minimized: bool) -> Self {
        install_korean_font(&cc.egui_ctx);
        apply_dark_theme(&cc.egui_ctx);

        let base = app_dir();
        let config_path = base.join("config.json");
        let log_dir = base.join("logs");

        let config = load_config(&config_path);
        let lang = Lang::from_str_code(&config.language);

        // Sync Windows auto-start registry with config (default ON)
        let _ = set_windows_autostart(config.start_with_windows);

        let mut logger = ThermalLogger::new(log_dir.clone(), config.enable_logging);
        logger.log_event(
            "APP",
            &format!(
                "FanOptimizerForGalaxyBook started | profile={}",
                config.active_profile_id
            ),
        );

        // Capture exact Win32 HWND directly from CreationContext (100% reliable!)
        let hwnd: isize = cc
            .window_handle()
            .ok()
            .and_then(|wh| match wh.as_raw() {
                RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
                _ => None,
            })
            .unwrap_or(0);

        let tray = TrayController::new(&config.active_profile_id, lang).ok();

        let (tx, rx) = mpsc::channel::<BgEvent>();

        // Background thread 0: dedicated tray event listener (always active even when window is hidden!)
        if let Some(ref tr_ctrl) = tray {
            let shared_ids = tr_ctrl.shared_ids();
            let tx_tr = tx.clone();
            let ctx_tr = cc.egui_ctx.clone();
            let log_dir_tr = log_dir.clone();
            thread::spawn(move || loop {
                for cmd in poll_tray_events(&shared_ids) {
                    match cmd {
                        TrayCommand::OpenWindow => {
                            restore_window_hwnd(hwnd);
                            ctx_tr.send_viewport_cmd(ViewportCommand::Visible(true));
                            ctx_tr.send_viewport_cmd(ViewportCommand::Minimized(false));
                            ctx_tr.send_viewport_cmd(ViewportCommand::Focus);
                            ctx_tr.request_repaint();
                        }
                        TrayCommand::OpenLogs => {
                            open_folder_in_explorer(&log_dir_tr);
                        }
                        TrayCommand::Quit => {
                            let _ = tx_tr.send(BgEvent::Tray(TrayCommand::Quit));
                            restore_window_hwnd(hwnd);
                            ctx_tr.send_viewport_cmd(ViewportCommand::Close);
                            ctx_tr.request_repaint();
                            thread::sleep(Duration::from_millis(200));
                            std::process::exit(0);
                        }
                        other => {
                            let _ = tx_tr.send(BgEvent::Tray(other));
                            ctx_tr.request_repaint();
                        }
                    }
                }
                thread::sleep(Duration::from_millis(60));
            });
        }

        let gpu_paused = compute_gpu_paused(&config);
        let poll_shared = Arc::new(Mutex::new(SharedPollSettings {
            poll_interval_ms: (config.poll_interval_sec * 1000.0).max(1000.0) as u64,
            enable_gpu_polling: config.enable_gpu_polling,
            gpu_interval_sec: config.gpu_poll_interval_sec as f64,
            gpu_paused_for_quiet: gpu_paused,
            boost_mode: 2,
            cooling_policy: 1,
            lang,
        }));

        // Background thread 1: initial powercfg read (non-blocking startup!)
        {
            let tx_p = tx.clone();
            let ctx = cc.egui_ctx.clone();
            thread::spawn(move || {
                let st = read_current_power_state();
                let _ = tx_p.send(BgEvent::InitialPowerState(st));
                ctx.request_repaint();
            });
        }

        // Background thread 2: continuous lightweight telemetry monitor
        {
            let tx_m = tx.clone();
            let shared = Arc::clone(&poll_shared);
            let ctx = cc.egui_ctx.clone();
            thread::spawn(move || {
                let mut mon = SystemMonitor::new();
                let _ = tx_m.send(BgEvent::HardwareHeader(mon.header.clone()));
                ctx.request_repaint();
                thread::sleep(Duration::from_millis(250));

                loop {
                    let (interval, poll_gpu, gpu_iv, gpu_paused, boost, cool, cur_lang) = {
                        let g = shared.lock().unwrap();
                        (
                            g.poll_interval_ms,
                            g.enable_gpu_polling,
                            g.gpu_interval_sec,
                            g.gpu_paused_for_quiet,
                            g.boost_mode,
                            g.cooling_policy,
                            g.lang,
                        )
                    };
                    let snap = mon.collect(poll_gpu, gpu_iv, gpu_paused, boost, cool, cur_lang);
                    if tx_m.send(BgEvent::Telemetry(snap)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                    thread::sleep(Duration::from_millis(interval));
                }
            });
        }

        let custom_draft = config.custom_preset.clone();
        let status_msg = t(
            lang,
            "준비 완료 — 경량 작업 시 '초저소음' 또는 '저소음' 모드를 선택하세요.",
            "Ready — Select 'Ultra Quiet' or 'Quiet' mode for lightweight tasks.",
        )
        .to_string();

        Self {
            config_path,
            log_dir,
            config,
            lang,
            power_state: PowerSettingsState::default(),
            hw: None,
            last_snap: None,
            temp_history: VecDeque::with_capacity(96),
            cpu_history: VecDeque::with_capacity(96),
            status_msg,
            logger,
            tray,
            rx,
            tx,
            poll_shared,
            low_cpu_since: None,
            last_auto_switch: None,
            show_custom_dialog: false,
            custom_draft,
            hwnd,
            start_minimized_pending: start_minimized,
            force_quit: false,
            applying_power: false,
        }
    }

    fn sync_poll_shared(&self) {
        if let Ok(mut g) = self.poll_shared.lock() {
            g.enable_gpu_polling = self.config.enable_gpu_polling;
            g.gpu_paused_for_quiet = compute_gpu_paused(&self.config);
            g.boost_mode = self.power_state.boost_mode;
            g.cooling_policy = self.power_state.cooling_policy;
            g.lang = self.lang;
        }
    }

    fn select_profile(&mut self, profile_id: String, ctx: &egui::Context) {
        if self.applying_power {
            return;
        }
        self.applying_power = true;
        self.config.active_profile_id = profile_id.clone();
        save_config(&self.config_path, &self.config);
        self.sync_poll_shared();

        let (name, _, _) = profile_texts(&profile_id, self.lang);
        self.status_msg = match self.lang {
            Lang::Ko => format!("'{name}' 모드 적용 중..."),
            Lang::En => format!("Applying '{name}' mode..."),
        };
        self.logger.log_event("MODE", &format!("Switch requested -> {profile_id}"));

        let tip = self.build_tray_tooltip();
        let alert = self
            .last_snap
            .as_ref()
            .map(|s| s.assessment.level == RiskLevel::High)
            .unwrap_or(false);
        if let Some(ref mut tr) = self.tray {
            tr.rebuild_menu(&profile_id, self.lang);
            tr.update_visual(&profile_id, alert, &tip);
        }

        let tx = self.tx.clone();
        let custom = self.config.custom_preset.clone();
        let lang = self.lang;
        let ctx_c = ctx.clone();
        thread::spawn(move || {
            let (ok, msg, new_state) = apply_profile_by_id(&profile_id, &custom, lang);
            let _ = tx.send(BgEvent::PowerApplied { ok, msg, new_state });
            ctx_c.request_repaint();
        });
    }

    fn restore_original(&mut self, ctx: &egui::Context) {
        if self.applying_power {
            return;
        }
        let Some(orig) = self.config.original_snapshot.clone() else {
            self.status_msg = t(
                self.lang,
                "저장된 원본 설정 백업이 없습니다.",
                "No original settings backup found.",
            )
            .to_string();
            return;
        };
        self.applying_power = true;
        self.config.active_profile_id = "balanced".to_string();
        save_config(&self.config_path, &self.config);
        self.logger.log_event("MODE", "Restore original Windows power backup requested");
        self.status_msg = t(
            self.lang,
            "원래 Windows 전원 설정으로 복원 중...",
            "Restoring original Windows power settings...",
        )
        .to_string();

        let tx = self.tx.clone();
        let lang = self.lang;
        let ctx_c = ctx.clone();
        thread::spawn(move || {
            let (ok, msg, new_state) = restore_original_snapshot(&orig, lang);
            let _ = tx.send(BgEvent::PowerApplied { ok, msg, new_state });
            ctx_c.request_repaint();
        });
    }

    fn set_language(&mut self, new_lang: Lang) {
        if new_lang == self.lang {
            return;
        }
        self.lang = new_lang;
        self.config.language = new_lang.as_code().to_string();
        save_config(&self.config_path, &self.config);
        self.sync_poll_shared();
        let tip = self.build_tray_tooltip();
        let alert = self
            .last_snap
            .as_ref()
            .map(|s| s.assessment.level == RiskLevel::High)
            .unwrap_or(false);
        if let Some(ref mut tr) = self.tray {
            tr.rebuild_menu(&self.config.active_profile_id, self.lang);
            tr.update_visual(&self.config.active_profile_id, alert, &tip);
        }
        self.status_msg = t(
            self.lang,
            "언어가 한국어로 변경되었습니다.",
            "Language switched to English.",
        )
        .to_string();
    }

    fn build_tray_tooltip(&self) -> String {
        let (pname, _, _) = profile_texts(&self.config.active_profile_id, self.lang);
        if let Some(ref s) = self.last_snap {
            let temp = s
                .primary_temp_c
                .map(|v| format!("{v:.1}°C"))
                .unwrap_or_else(|| "--".to_string());
            format!(
                "[{pname}] {temp} | CPU {:.0}% — Fan Optimizer For Galaxy Book",
                s.cpu_pct
            )
        } else {
            format!("[{pname}] — Fan Optimizer For Galaxy Book")
        }
    }

    fn custom_summary(&self) -> String {
        let p = &self.config.custom_preset;
        let boost = boost_short(p.boost_mode, self.lang);
        let cool = cooling_short(p.cooling_policy, self.lang);
        let freq = if p.max_freq_mhz == 0 {
            t(self.lang, "무제한", "Unlimited").to_string()
        } else {
            format!("{}MHz", p.max_freq_mhz)
        };
        match self.lang {
            Lang::Ko => format!("부스트 {boost} · {cool} · {}% · {freq} · EPP {}", p.max_cpu_pct, p.epp),
            Lang::En => format!("Boost {boost} · {cool} · {}% · {freq} · EPP {}", p.max_cpu_pct, p.epp),
        }
    }

    fn evaluate_auto_quiet(&mut self, snap: &TelemetrySnapshot, ctx: &egui::Context) {
        if !self.config.auto_quiet_enabled {
            self.low_cpu_since = None;
            return;
        }
        let cur = self.config.active_profile_id.as_str();
        if cur == "ultra_quiet" || cur == "quiet" || cur == self.config.auto_quiet_target_profile {
            self.low_cpu_since = None;
            return;
        }
        if let Some(last) = self.last_auto_switch {
            if last.elapsed() < Duration::from_secs(45) {
                return;
            }
        }
        if snap.cpu_pct <= self.config.auto_quiet_cpu_threshold as f32 {
            let since = *self.low_cpu_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= Duration::from_secs(self.config.auto_quiet_hold_sec as u64) {
                self.low_cpu_since = None;
                self.last_auto_switch = Some(Instant::now());
                let target = self.config.auto_quiet_target_profile.clone();
                self.logger.log_event(
                    "AUTO_QUIET",
                    &format!(
                        "CPU <= {}% for {}s -> {}",
                        self.config.auto_quiet_cpu_threshold,
                        self.config.auto_quiet_hold_sec,
                        target
                    ),
                );
                self.select_profile(target, ctx);
            }
        } else {
            self.low_cpu_since = None;
        }
    }

    fn process_events(&mut self, ctx: &egui::Context) {
        // 1. Background telemetry / power events
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                BgEvent::HardwareHeader(hw) => {
                    self.logger.log_hardware(&hw);
                    self.hw = Some(hw);
                }
                BgEvent::InitialPowerState(st) => {
                    if self.config.original_snapshot.is_none() {
                        self.config.original_snapshot = Some(st.clone());
                        save_config(&self.config_path, &self.config);
                    }
                    self.power_state = st;
                    self.sync_poll_shared();
                }
                BgEvent::Telemetry(snap) => {
                    self.logger
                        .record_snapshot(&snap, &self.power_state, &self.config.active_profile_id);
                    if self.temp_history.len() >= 90 {
                        self.temp_history.pop_front();
                    }
                    if self.cpu_history.len() >= 90 {
                        self.cpu_history.pop_front();
                    }
                    self.temp_history.push_back(snap.primary_temp_c);
                    self.cpu_history.push_back(snap.cpu_pct);

                    let high_alert = snap.assessment.level == RiskLevel::High;
                    self.evaluate_auto_quiet(&snap, ctx);
                    self.last_snap = Some(snap);

                    let tip = self.build_tray_tooltip();
                    if let Some(ref mut tr) = self.tray {
                        tr.update_visual(&self.config.active_profile_id, high_alert, &tip);
                    }
                }
                BgEvent::PowerApplied { ok, msg, new_state } => {
                    self.applying_power = false;
                    self.power_state = new_state;
                    self.sync_poll_shared();
                    self.logger.log_event(
                        "MODE_APPLIED",
                        &format!(
                            "ok={ok} | profile={} | boost={} | cool={} | max_cpu={}% | epp={}",
                            self.config.active_profile_id,
                            self.power_state.boost_mode,
                            self.power_state.cooling_policy,
                            self.power_state.max_cpu_pct,
                            self.power_state.epp
                        ),
                    );
                    self.status_msg = msg;
                    if let Some(ref mut tr) = self.tray {
                        tr.rebuild_menu(&self.config.active_profile_id, self.lang);
                    }
                }
                BgEvent::Tray(cmd) => match cmd {
                    TrayCommand::OpenWindow => {
                        restore_window_hwnd(self.hwnd);
                        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                        ctx.send_viewport_cmd(ViewportCommand::Focus);
                    }
                    TrayCommand::SelectMode(pid) => {
                        self.select_profile(pid, ctx);
                    }
                    TrayCommand::OpenLogs => {
                        open_folder_in_explorer(&self.log_dir);
                    }
                    TrayCommand::ToggleLang => {
                        self.set_language(self.lang.toggle());
                    }
                    TrayCommand::Quit => {
                        self.force_quit = true;
                        self.logger
                            .log_event("APP", "FanOptimizerForGalaxyBook exited from tray");
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                },
            }
        }
    }
}

impl eframe::App for FanMonitorApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.start_minimized_pending {
            self.start_minimized_pending = false;
            hide_window_hwnd(self.hwnd);
        }

        // Intercept window close -> minimize to tray using Win32 SW_HIDE
        if ctx.input(|i| i.viewport().close_requested()) && !self.force_quit && self.config.minimize_to_tray {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            hide_window_hwnd(self.hwnd);
        }

        self.process_events(ctx);
        // Keep tray events responsive even when window is hidden
        ctx.request_repaint_after(Duration::from_millis(350));

        // Bottom Status Bar
        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                Frame::none()
                    .fill(Color32::from_rgb(11, 18, 32))
                    .inner_margin(egui::Margin::symmetric(14.0, 5.0)),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(&self.status_msg)
                        .size(11.5)
                        .color(Color32::from_rgb(148, 163, 184)),
                );
            });

        // Bottom Fixed Panel: Diagnostics + Auto-Quiet & Options (ALWAYS visible, never clipped!)
        let mut save_clicked = false;
        let mut restore_clicked = false;
        let mut logs_clicked = false;

        egui::TopBottomPanel::bottom("bottom_controls")
            .frame(
                Frame::none()
                    .fill(Color32::from_rgb(15, 23, 42))
                    .inner_margin(egui::Margin {
                        left: 14.0,
                        right: 14.0,
                        top: 4.0,
                        bottom: 8.0,
                    }),
            )
            .show(ctx, |ui| {
                // 4. Real-Time Diagnostics & Samsung EC Sync Strip
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(t(
                                self.lang,
                                "실시간 발열 · 팬소음 진단 및 권장 조치",
                                "Live Thermal & Fan Noise Diagnostics",
                            ))
                            .strong()
                            .size(12.5)
                            .color(Color32::from_rgb(248, 250, 252)),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if let Some(ref s) = self.last_snap {
                                if s.samsung_mode.supported {
                                    let txt = match self.lang {
                                        Lang::Ko => {
                                            format!("Samsung Settings EC 모드: {}", s.samsung_mode.label)
                                        }
                                        Lang::En => {
                                            format!("Samsung Settings EC Mode: {}", s.samsung_mode.label)
                                        }
                                    };
                                    ui.label(
                                        RichText::new(txt)
                                            .size(12.0)
                                            .strong()
                                            .color(Color32::from_rgb(56, 189, 248)),
                                    );
                                }
                            }
                        });
                    });
                    if let Some(ref s) = self.last_snap {
                        let a = &s.assessment;
                        let line1 = format!(
                            "{}{}",
                            t(self.lang, "• 원인: ", "• Cause: "),
                            a.reasons.join(" / ")
                        );
                        let line2 = format!(
                            "{}{}",
                            t(self.lang, "• 권장: ", "• Action: "),
                            a.recommendations.join(" / ")
                        );
                        ui.label(
                            RichText::new(line1)
                                .size(11.5)
                                .color(Color32::from_rgb(203, 213, 225)),
                        );
                        ui.label(
                            RichText::new(line2)
                                .size(11.5)
                                .color(Color32::from_rgb(203, 213, 225)),
                        );
                    } else {
                        ui.label(
                            RichText::new(t(
                                self.lang,
                                "센서 데이터를 분석하고 있습니다...",
                                "Analyzing live sensor data...",
                            ))
                            .size(11.5)
                            .color(Color32::from_rgb(148, 163, 184)),
                        );
                    }
                });

                ui.add_space(6.0);

                // 5. Compact 2-Row Automation, Logging & Options Bar
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());

                    // Row 1: Auto-Quiet Rule + Save Options button on right
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(
                            RichText::new(t(
                                self.lang,
                                "자동 저소음 & 옵션",
                                "Auto-Quiet & Options",
                            ))
                            .strong()
                            .size(12.5)
                            .color(Color32::from_rgb(248, 250, 252)),
                        );
                        green_checkbox(
                            ui,
                            &mut self.config.auto_quiet_enabled,
                            t(self.lang, "경량 작업 자동 저소음", "Auto-Quiet"),
                        );
                        ui.add(
                            egui::DragValue::new(&mut self.config.auto_quiet_cpu_threshold)
                                .range(5..=60)
                                .suffix(t(self.lang, "% 이하", "% max")),
                        );
                        ui.add(
                            egui::DragValue::new(&mut self.config.auto_quiet_hold_sec)
                                .range(10..=300)
                                .suffix(t(self.lang, "초 유지", "s hold")),
                        );

                        let target_label =
                            profile_texts(&self.config.auto_quiet_target_profile, self.lang).0;
                        egui::ComboBox::from_id_salt("auto_target_combo")
                            .width(136.0)
                            .selected_text(target_label)
                            .show_ui(ui, |ui| {
                                for pid in ["ultra_quiet", "quiet", "custom"] {
                                    let lbl = profile_texts(pid, self.lang).0;
                                    ui.selectable_value(
                                        &mut self.config.auto_quiet_target_profile,
                                        pid.to_string(),
                                        lbl,
                                    );
                                }
                            });

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let save_btn = egui::Button::new(
                                RichText::new(t(self.lang, "옵션 저장", "Save Options"))
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgb(37, 99, 235))
                            .rounding(Rounding::same(6.0));
                            if ui.add(save_btn).clicked() {
                                save_clicked = true;
                            }
                        });
                    });

                    ui.add_space(5.0);

                    // Row 2: Compact Logging, Alerts, dGPU, Tray, Auto-Start + Logs & Restore buttons on right
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        green_checkbox(
                            ui,
                            &mut self.config.enable_logging,
                            t(self.lang, "로깅", "Logging"),
                        )
                        .on_hover_text(t(
                            self.lang,
                            "logs 폴더에 일별 온도·CPU·상위 프로세스 CSV와 비정상 이벤트를 자동 기록합니다 (14일 보관).",
                            "Records daily CSV telemetry and abnormal fan/thermal events in logs/ (14-day retention).",
                        ));

                        let cnt = self.logger.anomaly_count_today;
                        let cnt_col = if cnt > 0 {
                            Color32::from_rgb(239, 68, 68)
                        } else {
                            Color32::from_rgb(100, 116, 139)
                        };
                        let cnt_txt = match self.lang {
                            Lang::Ko => format!("이상: {cnt}건"),
                            Lang::En => format!("Alerts: {cnt}"),
                        };
                        ui.label(RichText::new(cnt_txt).size(12.0).strong().color(cnt_col));

                        green_checkbox(
                            ui,
                            &mut self.config.enable_gpu_polling,
                            t(self.lang, "dGPU 조회", "dGPU Poll"),
                        )
                        .on_hover_text(t(
                            self.lang,
                            "끄기 권장: 꺼두면 외장 GPU(RTX 5070) 절전(RTD3)을 방해하지 않아 팬이 더 조용합니다.",
                            "OFF recommended: avoids waking the discrete GPU from RTD3 sleep.",
                        ));

                        green_checkbox(
                            ui,
                            &mut self.config.minimize_to_tray,
                            t(self.lang, "트레이 최소화", "Tray on Close"),
                        );

                        green_checkbox(
                            ui,
                            &mut self.config.start_with_windows,
                            t(self.lang, "시작 시 자동 실행", "Auto-Start"),
                        )
                        .on_hover_text(t(
                            self.lang,
                            "Windows 로그인 시 Fan Optimizer For Galaxy Book을 시스템 트레이로 자동 실행합니다.",
                            "Automatically launches Fan Optimizer For Galaxy Book minimized to the system tray on Windows login.",
                        ));

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let restore_btn = egui::Button::new(
                                RichText::new(t(self.lang, "원래 설정 복원", "Restore Backup"))
                                    .strong()
                                    .color(Color32::from_rgb(254, 202, 202)),
                            )
                            .fill(Color32::from_rgb(127, 29, 29))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(153, 27, 27)))
                            .rounding(Rounding::same(6.0));
                            if ui.add(restore_btn).clicked() {
                                restore_clicked = true;
                            }

                            if ui.button(t(self.lang, "로그 폴더", "Logs")).clicked() {
                                logs_clicked = true;
                            }
                        });
                    });
                });
            });

        if save_clicked {
            save_config(&self.config_path, &self.config);
            self.logger.enabled = self.config.enable_logging;
            let ok_auto = set_windows_autostart(self.config.start_with_windows);
            self.sync_poll_shared();
            self.logger.log_event(
                "OPTIONS",
                &format!(
                    "auto_quiet={} | logging={} | dgpu_poll={} | tray={} | autostart={}",
                    self.config.auto_quiet_enabled,
                    self.config.enable_logging,
                    self.config.enable_gpu_polling,
                    self.config.minimize_to_tray,
                    self.config.start_with_windows
                ),
            );
            self.status_msg = if ok_auto {
                t(
                    self.lang,
                    "자동화 및 모니터링 옵션을 저장했습니다.",
                    "Saved automation and monitoring options.",
                )
                .to_string()
            } else {
                t(
                    self.lang,
                    "옵션 저장됨 (자동 실행 레지스트리 갱신 실패).",
                    "Options saved (failed to update startup registry).",
                )
                .to_string()
            };
        }
        if logs_clicked {
            open_folder_in_explorer(&self.log_dir);
            self.status_msg = match self.lang {
                Lang::Ko => format!("로그 폴더를 열었습니다: {}", self.log_dir.display()),
                Lang::En => format!("Opened log folder: {}", self.log_dir.display()),
            };
        }
        if restore_clicked {
            self.restore_original(ctx);
        }

        // Main Central Panel: Header + 5 Mode Cards + 4 KPI Cards + Auto-Sized Chart & Core Grid
        egui::CentralPanel::default()
            .frame(
                Frame::none()
                    .fill(Color32::from_rgb(15, 23, 42))
                    .inner_margin(egui::Margin {
                        left: 14.0,
                        right: 14.0,
                        top: 12.0,
                        bottom: 4.0,
                    }),
            )
            .show(ctx, |ui| {
                // ----------------------------------------------------------
                // Header Bar
                // ----------------------------------------------------------
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(t(
                                self.lang,
                                "Fan Optimizer For Galaxy Book — 저소음 · 발열 제어 대시보드",
                                "Fan Optimizer For Galaxy Book — Quiet & Thermal Control Dashboard",
                            ))
                            .size(18.0)
                            .strong()
                            .color(Color32::from_rgb(248, 250, 252)),
                        );
                        let hw_line = if let Some(ref hw) = self.hw {
                            format!(
                                "{} {}  |  {} ({}T)  |  RAM {:.0} GB",
                                hw.manufacturer, hw.model, hw.cpu_name, hw.logical_cores, hw.ram_total_gb
                            )
                        } else {
                            t(self.lang, "하드웨어 스펙 분석 중...", "Analyzing hardware specs...").to_string()
                        };
                        ui.label(RichText::new(hw_line).size(11.5).color(Color32::from_rgb(148, 163, 184)));
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // Language dropdown
                        let mut selected_lang = self.lang;
                        egui::ComboBox::from_id_salt("lang_combo")
                            .width(86.0)
                            .selected_text(selected_lang.label())
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut selected_lang, Lang::Ko, "한국어");
                                ui.selectable_value(&mut selected_lang, Lang::En, "English");
                            });
                        if selected_lang != self.lang {
                            self.set_language(selected_lang);
                        }

                        // Samsung Settings button
                        if self.hw.as_ref().map(|h| h.has_samsung).unwrap_or(true) {
                            if ui
                                .button(t(
                                    self.lang,
                                    "Samsung Settings 열기 (Fn+F11)",
                                    "Open Samsung Settings (Fn+F11)",
                                ))
                                .clicked()
                            {
                                self.status_msg = open_samsung_settings(self.lang);
                            }
                        }

                        // Risk Pill
                        let (pill_text, fg, bg, bd) = if let Some(ref s) = self.last_snap {
                            let a = &s.assessment;
                            let txt = match self.lang {
                                Lang::Ko => format!("● {} ({}점)", a.headline, a.score),
                                Lang::En => format!("● {} ({}/100)", a.headline, a.score),
                            };
                            match a.level {
                                RiskLevel::Quiet => (
                                    txt,
                                    Color32::from_rgb(34, 197, 94),
                                    Color32::from_rgb(5, 46, 22),
                                    Color32::from_rgb(22, 101, 52),
                                ),
                                RiskLevel::Moderate => (
                                    txt,
                                    Color32::from_rgb(245, 158, 11),
                                    Color32::from_rgb(69, 26, 3),
                                    Color32::from_rgb(146, 64, 14),
                                ),
                                RiskLevel::High => (
                                    txt,
                                    Color32::from_rgb(239, 68, 68),
                                    Color32::from_rgb(69, 10, 10),
                                    Color32::from_rgb(153, 27, 27),
                                ),
                            }
                        } else {
                            (
                                t(self.lang, "● 상태 분석 중", "● Analyzing...").to_string(),
                                Color32::from_rgb(203, 213, 225),
                                Color32::from_rgb(30, 41, 59),
                                Color32::from_rgb(51, 65, 85),
                            )
                        };
                        Frame::none()
                            .fill(bg)
                            .stroke(Stroke::new(1.0_f32, bd))
                            .rounding(Rounding::same(14.0))
                            .inner_margin(egui::Margin::symmetric(12.0, 5.0))
                            .show(ui, |ui| {
                                ui.label(RichText::new(pill_text).strong().size(12.0).color(fg));
                            });
                    });
                });

                ui.add_space(10.0);

                // ----------------------------------------------------------
                // 1. 5 Mode Cards Row (4 Presets + Custom Mode with ⚙ Edit)
                // ----------------------------------------------------------
                let mut clicked_profile: Option<String> = None;
                let mut open_custom_edit = false;

                let mode_defs: [(&str, Color32); 5] = [
                    ("ultra_quiet", Color32::from_rgb(34, 197, 94)),
                    ("quiet", Color32::from_rgb(56, 189, 248)),
                    ("balanced", Color32::from_rgb(245, 158, 11)),
                    ("performance", Color32::from_rgb(239, 68, 68)),
                    ("custom", Color32::from_rgb(134, 239, 172)),
                ];

                ui.columns(5, |cols| {
                    for (idx, (pid, accent)) in mode_defs.iter().enumerate() {
                        let active = self.config.active_profile_id == *pid;
                        let (title, sub, base_desc) = profile_texts(pid, self.lang);
                        let desc = if *pid == "custom" {
                            self.custom_summary()
                        } else {
                            base_desc.to_string()
                        };

                        let bg = if active {
                            Color32::from_rgb(30, 41, 59)
                        } else {
                            Color32::from_rgb(22, 32, 51)
                        };
                        let stroke = if active {
                            Stroke::new(2.0_f32, *accent)
                        } else {
                            Stroke::new(1.0_f32, Color32::from_rgb(51, 65, 85))
                        };

                        let mut edit_btn_hovered = false;
                        let card_resp = Frame::none()
                            .fill(bg)
                            .stroke(stroke)
                            .rounding(Rounding::same(10.0))
                            .inner_margin(10.0)
                            .show(&mut cols[idx], |ui| {
                                ui.set_min_height(92.0);
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("●").color(*accent).size(12.0));
                                    ui.label(
                                        RichText::new(title)
                                            .strong()
                                            .size(12.5)
                                            .color(Color32::from_rgb(248, 250, 252)),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if *pid == "custom" {
                                            let edit_btn = egui::Button::new(
                                                RichText::new(t(self.lang, "⚙ 설정", "⚙ Edit"))
                                                    .size(11.0)
                                                    .strong()
                                                    .color(*accent),
                                            )
                                            .fill(Color32::from_rgb(15, 23, 42))
                                            .stroke(Stroke::new(1.0_f32, *accent))
                                            .rounding(Rounding::same(5.0));
                                            let er = ui.add(edit_btn);
                                            if er.hovered() {
                                                edit_btn_hovered = true;
                                            }
                                            if er.clicked() {
                                                open_custom_edit = true;
                                            }
                                        }
                                        if active {
                                            ui.label(
                                                RichText::new(t(self.lang, "적용 중", "Active"))
                                                    .size(10.5)
                                                    .strong()
                                                    .color(*accent),
                                            );
                                        }
                                    });
                                });
                                ui.label(
                                    RichText::new(sub)
                                        .size(11.0)
                                        .color(Color32::from_rgb(148, 163, 184)),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(desc)
                                        .size(11.0)
                                        .color(Color32::from_rgb(203, 213, 225)),
                                );
                            })
                            .response;

                        if !open_custom_edit
                            && !edit_btn_hovered
                            && !self.show_custom_dialog
                            && cols[idx].rect_contains_pointer(card_resp.rect)
                            && cols[idx].input(|i| i.pointer.primary_clicked())
                        {
                            clicked_profile = Some((*pid).to_string());
                        }
                    }
                });

                if open_custom_edit {
                    self.custom_draft = self.config.custom_preset.clone();
                    self.show_custom_dialog = true;
                } else if let Some(pid) = clicked_profile {
                    self.select_profile(pid, ctx);
                }

                ui.add_space(10.0);

                // ----------------------------------------------------------
                // 2. 4 KPI Metric Cards Row
                // ----------------------------------------------------------
                ui.columns(4, |cols| {
                    // Card 1: Temperature
                    let (t_val, t_sub, t_col) = if let Some(ref s) = self.last_snap {
                        if let Some(temp) = s.primary_temp_c {
                            let c = if temp >= 68.0 {
                                Color32::from_rgb(239, 68, 68)
                            } else if temp >= 54.0 {
                                Color32::from_rgb(245, 158, 11)
                            } else {
                                Color32::from_rgb(34, 197, 94)
                            };
                            let zs = s
                                .thermal_zones
                                .iter()
                                .map(|(k, v)| format!("{k}: {v:.1}°C"))
                                .collect::<Vec<_>>()
                                .join("  |  ");
                            (format!("{temp:.1} °C"), zs, c)
                        } else {
                            (
                                "--".into(),
                                t(self.lang, "ACPI 온도 센서 응답 없음", "No ACPI thermal sensor").into(),
                                Color32::from_rgb(148, 163, 184),
                            )
                        }
                    } else {
                        ("--".into(), "...".into(), Color32::from_rgb(249, 115, 22))
                    };
                    draw_kpi_card(
                        &mut cols[0],
                        t(self.lang, "시스템 온도 (ACPI)", "System Temp (ACPI)"),
                        &t_val,
                        &t_sub,
                        t_col,
                    );

                    // Card 2: CPU & RAM
                    let (c_val, c_sub, c_col) = if let Some(ref s) = self.last_snap {
                        let c = if s.cpu_pct >= 60.0 {
                            Color32::from_rgb(239, 68, 68)
                        } else if s.cpu_pct >= 30.0 {
                            Color32::from_rgb(245, 158, 11)
                        } else {
                            Color32::from_rgb(56, 189, 248)
                        };
                        let ghz = s.cpu_freq_mhz as f32 / 1000.0;
                        let sub = match self.lang {
                            Lang::Ko => format!(
                                "현재 클럭: {ghz:.2} GHz  |  RAM: {:.1}/{:.0} GB ({:.0}%)",
                                s.ram_used_gb, s.ram_total_gb, s.ram_pct
                            ),
                            Lang::En => format!(
                                "Clock: {ghz:.2} GHz  |  RAM: {:.1}/{:.0} GB ({:.0}%)",
                                s.ram_used_gb, s.ram_total_gb, s.ram_pct
                            ),
                        };
                        (format!("{:.1}%", s.cpu_pct), sub, c)
                    } else {
                        ("--".into(), "...".into(), Color32::from_rgb(56, 189, 248))
                    };
                    draw_kpi_card(
                        &mut cols[1],
                        t(self.lang, "CPU 부하 / 클럭", "CPU Load / Clock"),
                        &c_val,
                        &c_sub,
                        c_col,
                    );

                    // Card 3: Power / Boost / Cooling
                    let b_txt = boost_short(self.power_state.boost_mode, self.lang);
                    let cool_txt = cooling_short(self.power_state.cooling_policy, self.lang);
                    let freq_lim = if self.power_state.max_freq_mhz == 0 {
                        t(self.lang, "무제한", "Unlimited").to_string()
                    } else {
                        format!("{}MHz", self.power_state.max_freq_mhz)
                    };
                    let p_col = if self.power_state.boost_mode == 0 && self.power_state.cooling_policy == 0 {
                        Color32::from_rgb(34, 197, 94)
                    } else {
                        Color32::from_rgb(245, 158, 11)
                    };
                    let p_val = match self.lang {
                        Lang::Ko => format!("부스트: {b_txt}"),
                        Lang::En => format!("Boost: {b_txt}"),
                    };
                    let p_sub = match self.lang {
                        Lang::Ko => format!(
                            "냉각: {cool_txt}  |  상한: {}% / {freq_lim}  |  EPP: {}",
                            self.power_state.max_cpu_pct, self.power_state.epp
                        ),
                        Lang::En => format!(
                            "Cooling: {cool_txt}  |  Cap: {}% / {freq_lim}  |  EPP: {}",
                            self.power_state.max_cpu_pct, self.power_state.epp
                        ),
                    };
                    draw_kpi_card(
                        &mut cols[2],
                        t(self.lang, "전원 · 터보 · 냉각", "Power · Boost · Cooling"),
                        &p_val,
                        &p_sub,
                        p_col,
                    );

                    // Card 4: dGPU / Battery
                    let (g_val, g_sub, g_col) = if let Some(ref s) = self.last_snap {
                        let bat = match (s.battery_pct, s.ac_plugged) {
                            (Some(pct), Some(ac)) => {
                                let pwr = if ac {
                                    t(self.lang, "AC 전원 연결", "AC Plugged")
                                } else {
                                    t(self.lang, "배터리 사용", "On Battery")
                                };
                                match self.lang {
                                    Lang::Ko => format!("배터리 {pct}% ({pwr})"),
                                    Lang::En => format!("Battery {pct}% ({pwr})"),
                                }
                            }
                            _ => t(self.lang, "전원 정보 없음", "No battery info").to_string(),
                        };

                        if s.gpu.paused_for_quiet {
                            (
                                t(self.lang, "절전 보호 중", "Sleep Protected").to_string(),
                                format!(
                                    "{}\n{bat}",
                                    t(
                                        self.lang,
                                        "dGPU 폴링 일시정지됨 (RTD3 유지)",
                                        "dGPU polling paused (RTD3 preserved)"
                                    )
                                ),
                                Color32::from_rgb(34, 197, 94),
                            )
                        } else if s.gpu.available {
                            let tc = s.gpu.temp_c.map(|v| format!("{v:.0}°C")).unwrap_or_else(|| "-".into());
                            let pw = s.gpu.power_w.map(|v| format!("{v:.1}W")).unwrap_or_else(|| "-".into());
                            (
                                format!("{tc} / {pw}"),
                                format!("{} ({}%)  |  {bat}", s.gpu.pstate, s.gpu.util_pct.unwrap_or(0)),
                                Color32::from_rgb(167, 139, 250),
                            )
                        } else {
                            (
                                t(self.lang, "절전 대기", "Standby").to_string(),
                                format!(
                                    "{}\n{bat}",
                                    t(self.lang, "dGPU 수동 조회 모드", "Manual dGPU query mode")
                                ),
                                Color32::from_rgb(148, 163, 184),
                            )
                        }
                    } else {
                        ("--".into(), "...".into(), Color32::from_rgb(167, 139, 250))
                    };
                    draw_kpi_card(
                        &mut cols[3],
                        t(self.lang, "외장 GPU / 배터리", "dGPU / Battery"),
                        &g_val,
                        &g_sub,
                        g_col,
                    );
                });

                ui.add_space(10.0);

                // ----------------------------------------------------------
                // 3. Live Sparkline Chart (~43%) + Expanded Per-Core Load & Clock Panel (~57%)
                // ----------------------------------------------------------
                let total_w = ui.available_width();
                let mid_h = ui.available_height().max(210.0);
                let gap = 10.0_f32;
                let core_outer_w = (total_w * 0.57).clamp(540.0, 780.0).min((total_w - 280.0).max(400.0));
                let chart_outer_w = (total_w - core_outer_w - gap).max(260.0);

                ui.allocate_ui_with_layout(
                    Vec2::new(total_w, mid_h),
                    Layout::left_to_right(Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = gap;

                        // Left: Live Sparkline Chart Card (vertical layout inside!)
                        ui.allocate_ui_with_layout(
                            Vec2::new(chart_outer_w, mid_h),
                            Layout::top_down(Align::Min),
                            |ui| {
                                card_frame().show(ui, |ui| {
                                    ui.set_width((chart_outer_w - 22.0).max(100.0));
                                    ui.set_height((mid_h - 22.0).max(120.0));
                                    ui.vertical(|ui| {
                                        draw_sparkline_chart(
                                            ui,
                                            &self.temp_history,
                                            &self.cpu_history,
                                            self.lang,
                                        );
                                    });
                                });
                            },
                        );

                        // Right: Expanded Per-Core Live Load & Unified-Scale Clock Card
                        ui.allocate_ui_with_layout(
                            Vec2::new(core_outer_w, mid_h),
                            Layout::top_down(Align::Min),
                            |ui| {
                                card_frame().show(ui, |ui| {
                                    ui.set_width((core_outer_w - 22.0).max(200.0));
                                    ui.set_height((mid_h - 22.0).max(120.0));
                                    ui.vertical(|ui| {
                                        let (cores, scale_mhz): (&[CoreTelemetry], u32) =
                                            if let Some(ref s) = self.last_snap {
                                                (s.cores.as_slice(), s.global_clock_scale_mhz)
                                            } else {
                                                (&[], 2200)
                                            };
                                        draw_core_detail_panel(ui, cores, scale_mhz, self.lang);
                                    });
                                });
                            },
                        );
                    },
                );
            });

        // ----------------------------------------------------------
        // Custom Mode Preset Modal Window
        // ----------------------------------------------------------
        if self.show_custom_dialog {
            let mut open = self.show_custom_dialog;
            let mut action_save_apply = false;
            let mut action_save_only = false;
            let mut action_cancel = false;

            egui::Window::new(t(
                self.lang,
                "사용자 지정 프리셋 (Custom Mode) 설정",
                "Configure Custom Mode Preset",
            ))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .min_width(440.0)
            .show(ctx, |ui| {
                egui::Grid::new("custom_preset_grid")
                    .num_columns(2)
                    .spacing([12.0, 10.0])
                    .show(ui, |ui| {
                        ui.label(t(self.lang, "Windows 11 전원 모드:", "Windows 11 Power Mode:"));
                        egui::ComboBox::from_id_salt("c_overlay")
                            .width(230.0)
                            .selected_text(overlay_label(&self.custom_draft.overlay_guid, self.lang))
                            .show_ui(ui, |ui| {
                                for g in [OVERLAY_EFFICIENCY, OVERLAY_BALANCED, OVERLAY_PERFORMANCE] {
                                    ui.selectable_value(
                                        &mut self.custom_draft.overlay_guid,
                                        g.to_string(),
                                        overlay_label(g, self.lang),
                                    );
                                }
                            });
                        ui.end_row();

                        ui.label(t(self.lang, "CPU 터보 부스트:", "CPU Turbo Boost:"));
                        egui::ComboBox::from_id_salt("c_boost")
                            .width(230.0)
                            .selected_text(boost_label(self.custom_draft.boost_mode, self.lang))
                            .show_ui(ui, |ui| {
                                for c in 0..=6 {
                                    ui.selectable_value(
                                        &mut self.custom_draft.boost_mode,
                                        c,
                                        boost_label(c, self.lang),
                                    );
                                }
                            });
                        ui.end_row();

                        ui.label(t(self.lang, "시스템 냉각 정책:", "System Cooling Policy:"));
                        egui::ComboBox::from_id_salt("c_cool")
                            .width(230.0)
                            .selected_text(cooling_label(self.custom_draft.cooling_policy, self.lang))
                            .show_ui(ui, |ui| {
                                for c in [0, 1] {
                                    ui.selectable_value(
                                        &mut self.custom_draft.cooling_policy,
                                        c,
                                        cooling_label(c, self.lang),
                                    );
                                }
                            });
                        ui.end_row();

                        ui.label(t(self.lang, "하이브리드 코어 정책:", "Hybrid Core Policy:"));
                        egui::ComboBox::from_id_salt("c_sched")
                            .width(230.0)
                            .selected_text(sched_label(self.custom_draft.sched_policy, self.lang))
                            .show_ui(ui, |ui| {
                                for c in 0..=5 {
                                    ui.selectable_value(
                                        &mut self.custom_draft.sched_policy,
                                        c,
                                        sched_label(c, self.lang),
                                    );
                                }
                            });
                        ui.end_row();

                        ui.label(t(self.lang, "최대 프로세서 상태 (%):", "Max Processor State (%):"));
                        ui.add(egui::Slider::new(&mut self.custom_draft.max_cpu_pct, 35..=100).suffix("%"));
                        ui.end_row();

                        ui.label(t(self.lang, "최대 클럭 제한 (0=무제한):", "Max Freq Cap (0=Unlimited):"));
                        ui.add(
                            egui::Slider::new(&mut self.custom_draft.max_freq_mhz, 0..=4000)
                                .step_by(100.0)
                                .suffix(" MHz"),
                        );
                        ui.end_row();

                        ui.label(t(self.lang, "Intel HWP EPP (높을수록 저발열):", "Intel HWP EPP (Higher=Cooler):"));
                        ui.add(egui::Slider::new(&mut self.custom_draft.epp, 0..=100));
                        ui.end_row();
                    });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    green_checkbox(
                        ui,
                        &mut self.custom_draft.pause_gpu_polling,
                        t(
                            self.lang,
                            "이 모드에서 외장 GPU(dGPU) 주기 조회 일시정지 (절전 보호)",
                            "Pause periodic dGPU polling in this mode (RTD3 sleep guard)",
                        ),
                    );
                });

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let b1 = egui::Button::new(
                        RichText::new(t(self.lang, "저장 및 즉시 적용", "Save & Apply Now"))
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(37, 99, 235));
                    if ui.add(b1).clicked() {
                        action_save_apply = true;
                    }
                    if ui.button(t(self.lang, "프리셋만 저장", "Save Preset Only")).clicked() {
                        action_save_only = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(t(self.lang, "취소", "Cancel")).clicked() {
                            action_cancel = true;
                        }
                    });
                });
            });

            if action_save_apply || action_save_only {
                if self.custom_draft.max_freq_mhz < 800 {
                    self.custom_draft.max_freq_mhz = 0;
                }
                self.custom_draft.epp_pcore = self.custom_draft.epp.saturating_sub(5);
                self.config.custom_preset = self.custom_draft.clone();
                save_config(&self.config_path, &self.config);
                self.logger.log_event("CUSTOM_PRESET", &format!("{:?}", self.config.custom_preset));
                self.show_custom_dialog = false;
                if action_save_apply {
                    self.select_profile("custom".to_string(), ctx);
                } else {
                    self.status_msg = t(
                        self.lang,
                        "사용자 지정 프리셋이 저장되었습니다.",
                        "Custom Mode preset saved.",
                    )
                    .to_string();
                }
            } else if action_cancel || !open {
                self.show_custom_dialog = false;
            }
        }
    }
}

fn compute_gpu_paused(cfg: &AppConfig) -> bool {
    let pause_pref = if cfg.active_profile_id == "custom" {
        cfg.custom_preset.pause_gpu_polling
    } else {
        find_builtin(&cfg.active_profile_id)
            .map(|p| p.pause_gpu_polling)
            .unwrap_or(false)
    };
    pause_pref && !cfg.enable_gpu_polling
}

fn card_frame() -> Frame {
    Frame::none()
        .fill(Color32::from_rgb(30, 41, 59))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(51, 65, 85)))
        .rounding(Rounding::same(10.0))
        .inner_margin(10.0)
}

fn draw_kpi_card(ui: &mut egui::Ui, title: &str, value: &str, subtitle: &str, accent: Color32) {
    card_frame().show(ui, |ui| {
        ui.set_min_height(78.0);
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).size(11.5).strong().color(Color32::from_rgb(148, 163, 184)));
        ui.label(RichText::new(value).size(20.0).strong().color(accent));
        ui.label(RichText::new(subtitle).size(11.0).color(Color32::from_rgb(203, 213, 225)));
    });
}

/// Inline green rounded checkbox with crisp white checkmark (does NOT steal row width!).
fn green_checkbox(ui: &mut egui::Ui, checked: &mut bool, label: &str) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
    let lbl_resp = ui.add(
        egui::Label::new(
            RichText::new(label)
                .size(12.0)
                .color(Color32::from_rgb(226, 232, 240)),
        )
        .sense(Sense::click()),
    );
    if resp.clicked() || lbl_resp.clicked() {
        *checked = !*checked;
        resp.mark_changed();
    }
    let painter = ui.painter();
    if *checked {
        painter.rect_filled(rect, Rounding::same(4.0), Color32::from_rgb(34, 197, 94));
        let p1 = Pos2::new(rect.left() + rect.width() * 0.22, rect.top() + rect.height() * 0.52);
        let p2 = Pos2::new(rect.left() + rect.width() * 0.43, rect.top() + rect.height() * 0.74);
        let p3 = Pos2::new(rect.left() + rect.width() * 0.79, rect.top() + rect.height() * 0.28);
        let stroke = Stroke::new(2.2_f32, Color32::WHITE);
        painter.line_segment([p1, p2], stroke);
        painter.line_segment([p2, p3], stroke);
    } else {
        let border = if resp.hovered() || lbl_resp.hovered() {
            Color32::from_rgb(100, 116, 139)
        } else {
            Color32::from_rgb(71, 85, 105)
        };
        painter.rect(
            rect,
            Rounding::same(4.0),
            Color32::from_rgb(15, 23, 42),
            Stroke::new(1.2_f32, border),
        );
    }
    resp.union(lbl_resp)
}

fn draw_sparkline_chart(
    ui: &mut egui::Ui,
    temps: &VecDeque<Option<f32>>,
    cpus: &VecDeque<f32>,
    lang: Lang,
) {
    let last_t = temps.back().and_then(|v| *v);
    let last_c = cpus.back().copied().unwrap_or(0.0);
    let t_str = last_t.map(|v| format!("{v:.1}°C")).unwrap_or_else(|| "--".into());

    ui.horizontal(|ui| {
        let l1 = match lang {
            Lang::Ko => format!("● 시스템 온도: {t_str}"),
            Lang::En => format!("● System Temp: {t_str}"),
        };
        let l2 = match lang {
            Lang::Ko => format!("● CPU 사용률: {last_c:.1}%"),
            Lang::En => format!("● CPU Usage: {last_c:.1}%"),
        };
        ui.label(RichText::new(l1).strong().size(12.0).color(Color32::from_rgb(249, 115, 22)));
        ui.add_space(12.0);
        ui.label(RichText::new(l2).strong().size(12.0).color(Color32::from_rgb(56, 189, 248)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(t(lang, "최근 3분 추이 (0~100)", "Last 3 min trend (0~100)"))
                    .size(11.0)
                    .color(Color32::from_rgb(100, 116, 139)),
            );
        });
    });

    ui.add_space(4.0);
    let avail = ui.available_size();
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(avail.x.max(100.0), (avail.y - 2.0).max(90.0)),
        Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, Rounding::same(6.0), Color32::from_rgb(11, 18, 32));

    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + 34.0, rect.top() + 8.0),
        Pos2::new(rect.right() - 10.0, rect.bottom() - 10.0),
    );

    // Horizontal grid lines
    for v in [0, 25, 50, 75, 100] {
        let y = plot.bottom() - (v as f32 / 100.0) * plot.height();
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0_f32, Color32::from_rgb(30, 41, 59)),
        );
        painter.text(
            Pos2::new(plot.left() - 6.0, y),
            egui::Align2::RIGHT_CENTER,
            format!("{v}"),
            egui::FontId::proportional(10.0),
            Color32::from_rgb(100, 116, 139),
        );
    }

    if cpus.len() < 2 {
        painter.text(
            plot.center(),
            egui::Align2::CENTER_CENTER,
            t(lang, "센서 데이터 수집 중...", "Collecting sensor telemetry..."),
            egui::FontId::proportional(12.0),
            Color32::from_rgb(100, 116, 139),
        );
        return;
    }

    let max_pts = 90usize;
    let step = plot.width() / (max_pts - 1) as f32;

    // CPU line
    let cpu_pts: Vec<Pos2> = cpus
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let x = plot.right() - step * (cpus.len() - 1 - i) as f32;
            let y = plot.bottom() - (v.clamp(0.0, 100.0) / 100.0) * plot.height();
            Pos2::new(x, y)
        })
        .collect();
    painter.add(Shape::line(
        cpu_pts,
        Stroke::new(2.0_f32, Color32::from_rgb(56, 189, 248)),
    ));

    // Temp line
    if temps.iter().any(|t| t.is_some()) {
        let temp_pts: Vec<Pos2> = temps
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let val = v.unwrap_or(0.0).clamp(0.0, 100.0);
                let x = plot.right() - step * (temps.len() - 1 - i) as f32;
                let y = plot.bottom() - (val / 100.0) * plot.height();
                Pos2::new(x, y)
            })
            .collect();
        painter.add(Shape::line(
            temp_pts,
            Stroke::new(2.2_f32, Color32::from_rgb(249, 115, 22)),
        ));
    }
}

fn draw_core_detail_panel(
    ui: &mut egui::Ui,
    cores: &[CoreTelemetry],
    scale_mhz: u32,
    lang: Lang,
) {
    let count = cores.len();
    let p_cnt = cores.iter().filter(|c| c.kind == CoreKind::P).count();
    let e_cnt = cores.iter().filter(|c| c.kind == CoreKind::E).count();
    let lp_cnt = cores.iter().filter(|c| c.kind == CoreKind::LpE).count();

    // Header row: title + core type breakdown + unified clock scale label
    ui.horizontal(|ui| {
        let summary = if lp_cnt > 0 {
            format!("P:{p_cnt} / E:{e_cnt} / LP:{lp_cnt}")
        } else if p_cnt > 0 || e_cnt > 0 {
            format!("P:{p_cnt} / E:{e_cnt}")
        } else {
            format!("{count}T")
        };
        let hdr = match lang {
            Lang::Ko => format!("코어별 부하 & 클럭 ({count}T · {summary})"),
            Lang::En => format!("Per-Core Load & Clocks ({count}T · {summary})"),
        };
        ui.label(
            RichText::new(hdr)
                .size(12.0)
                .strong()
                .color(Color32::from_rgb(248, 250, 252)),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let scale_ghz = scale_mhz as f32 / 1000.0;
            let scale_txt = match lang {
                Lang::Ko => format!("공통 스케일: 0 ~ {scale_ghz:.1} GHz"),
                Lang::En => format!("Unified Scale: 0 ~ {scale_ghz:.1} GHz"),
            };
            ui.label(
                RichText::new(scale_txt)
                    .size(11.0)
                    .strong()
                    .color(Color32::from_rgb(56, 189, 248)),
            );
        });
    });

    // Mini legend row
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.label(
            RichText::new(t(lang, "[P] 성능 코어", "[P] P-Core"))
                .size(10.5)
                .color(Color32::from_rgb(245, 158, 11)),
        );
        ui.label(
            RichText::new(t(lang, "[E] 효율 코어", "[E] E-Core"))
                .size(10.5)
                .color(Color32::from_rgb(56, 189, 248)),
        );
        ui.label(
            RichText::new(t(
                lang,
                "■ 현재 클럭   │ MAX 클럭 (실제 터보 포함 · 동일 축)",
                "■ Current Clock   │ MAX Clock (real Turbo · same scale)",
            ))
            .size(10.5)
            .color(Color32::from_rgb(148, 163, 184)),
        );
    });

    ui.add_space(4.0);

    if cores.is_empty() {
        ui.label(
            RichText::new(t(lang, "코어 데이터 수집 중...", "Collecting per-core telemetry..."))
                .size(11.5)
                .color(Color32::from_rgb(100, 116, 139)),
        );
        return;
    }

    // 2 columns x N/2 rows for generous readability per core
    let cols = 2usize;
    let rows = (count + cols - 1) / cols;
    let avail_w = ui.available_width();
    let avail_h = ui.available_height();
    let col_gap = 12.0_f32;
    let col_w = ((avail_w - col_gap) / 2.0).max(240.0);
    let row_h = ((avail_h - 4.0) / rows.max(1) as f32).clamp(18.0, 28.0);
    let scale = scale_mhz.max(1000) as f32;

    egui::Grid::new("core_detail_grid")
        .num_columns(cols)
        .spacing([col_gap, 3.0])
        .show(ui, |ui| {
            for r in 0..rows {
                for c in 0..cols {
                    // Column-major order (C00..C07 left, C08..C15 right) so P-cores group cleanly at top-left
                    let idx = c * rows + r;
                    if let Some(core) = cores.get(idx) {
                        draw_single_core_row(ui, core, scale, col_w, row_h);
                    } else {
                        ui.allocate_exact_size(Vec2::new(col_w, row_h), Sense::hover());
                    }
                }
                ui.end_row();
            }
        });
}

fn draw_single_core_row(
    ui: &mut egui::Ui,
    core: &CoreTelemetry,
    scale_mhz: f32,
    row_w: f32,
    row_h: f32,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(row_w, row_h), Sense::hover());
    let p = ui.painter();
    let cy = rect.center().y;

    let (badge_bg, badge_fg, clk_col) = match core.kind {
        CoreKind::P => (
            Color32::from_rgb(69, 26, 3),
            Color32::from_rgb(245, 158, 11),
            Color32::from_rgb(245, 158, 11),
        ),
        CoreKind::E => (
            Color32::from_rgb(8, 47, 73),
            Color32::from_rgb(56, 189, 248),
            Color32::from_rgb(56, 189, 248),
        ),
        CoreKind::LpE => (
            Color32::from_rgb(5, 46, 22),
            Color32::from_rgb(34, 197, 94),
            Color32::from_rgb(34, 197, 94),
        ),
        CoreKind::Standard => (
            Color32::from_rgb(30, 41, 59),
            Color32::from_rgb(148, 163, 184),
            Color32::from_rgb(56, 189, 248),
        ),
    };

    let mut x = rect.left();

    // 1. Core ID ("C00")
    p.text(
        Pos2::new(x, cy),
        egui::Align2::LEFT_CENTER,
        format!("C{:02}", core.id),
        egui::FontId::monospace(10.5),
        Color32::from_rgb(203, 213, 225),
    );
    x += 25.0;

    // 2. P / E / LP badge pill
    let badge_rect = Rect::from_min_size(Pos2::new(x, cy - 7.0), Vec2::new(20.0, 14.0));
    p.rect(
        badge_rect,
        Rounding::same(3.0),
        badge_bg,
        Stroke::new(1.0_f32, badge_fg),
    );
    p.text(
        badge_rect.center(),
        egui::Align2::CENTER_CENTER,
        core.kind.badge(),
        egui::FontId::monospace(9.5),
        badge_fg,
    );
    x += 24.0;

    // 3. CPU Usage % text (" 24%")
    let pct = core.usage_pct.clamp(0.0, 100.0);
    let load_col = if pct >= 75.0 {
        Color32::from_rgb(239, 68, 68)
    } else if pct >= 40.0 {
        Color32::from_rgb(245, 158, 11)
    } else {
        Color32::from_rgb(34, 197, 94)
    };
    p.text(
        Pos2::new(x + 26.0, cy),
        egui::Align2::RIGHT_CENTER,
        format!("{pct:>3.0}%"),
        egui::FontId::monospace(10.0),
        load_col,
    );
    x += 30.0;

    // 4. Mini Load bar (32px)
    let load_bar = Rect::from_min_size(Pos2::new(x, cy - 4.0), Vec2::new(32.0, 8.0));
    p.rect_filled(load_bar, Rounding::same(3.0), Color32::from_rgb(15, 23, 42));
    let lw = (load_bar.width() * (pct / 100.0)).max(if pct > 0.5 { 2.0 } else { 0.0 });
    p.rect_filled(
        Rect::from_min_size(load_bar.min, Vec2::new(lw, load_bar.height())),
        Rounding::same(3.0),
        load_col,
    );
    x += 38.0;

    // 5. Right-aligned Clock text ("3.72/4.10G") — reserve 76px on right
    let clk_text_w = 76.0_f32;
    let clk_bar_w = (rect.right() - x - clk_text_w - 6.0).max(40.0);
    let clk_bar = Rect::from_min_size(Pos2::new(x, cy - 5.0), Vec2::new(clk_bar_w, 10.0));

    // Unified-scale background track (0 .. scale_mhz)
    p.rect_filled(clk_bar, Rounding::same(3.0), Color32::from_rgb(11, 18, 32));

    // Core's Peak/MAX MHz capacity band on the unified scale
    let max_ratio = (core.max_mhz as f32 / scale_mhz).clamp(0.0, 1.0);
    let max_x = clk_bar.left() + clk_bar.width() * max_ratio;
    p.rect_filled(
        Rect::from_min_max(clk_bar.min, Pos2::new(max_x, clk_bar.bottom())),
        Rounding::same(3.0),
        Color32::from_rgb(38, 52, 74),
    );

    // Core's live Current Turbo MHz fill on the unified scale
    let cur_ratio = (core.current_mhz as f32 / scale_mhz).clamp(0.0, 1.0);
    let cur_w = (clk_bar.width() * cur_ratio).max(if core.current_mhz > 0 { 2.0 } else { 0.0 });
    p.rect_filled(
        Rect::from_min_size(clk_bar.min, Vec2::new(cur_w, clk_bar.height())),
        Rounding::same(3.0),
        clk_col,
    );

    // Subtle Base clock reference tick
    let base_ratio = (core.base_mhz as f32 / scale_mhz).clamp(0.0, 1.0);
    let base_x = clk_bar.left() + clk_bar.width() * base_ratio;
    p.line_segment(
        [Pos2::new(base_x, clk_bar.top()), Pos2::new(base_x, clk_bar.bottom())],
        Stroke::new(1.0_f32, Color32::from_rgb(100, 116, 139)),
    );

    // Crisp vertical MAX tick marker
    p.line_segment(
        [Pos2::new(max_x, clk_bar.top() - 1.0), Pos2::new(max_x, clk_bar.bottom() + 1.0)],
        Stroke::new(1.5_f32, Color32::from_rgb(226, 232, 240)),
    );

    // Exact Current / MAX GHz readout (decimal GHz)
    let cur_ghz = core.current_mhz as f32 / 1000.0;
    let max_ghz = core.max_mhz as f32 / 1000.0;
    p.text(
        Pos2::new(rect.right(), cy),
        egui::Align2::RIGHT_CENTER,
        format!("{cur_ghz:.2}/{max_ghz:.2}G"),
        egui::FontId::monospace(10.0),
        Color32::from_rgb(203, 213, 225),
    );
}

fn install_korean_font(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidates = [
        r"C:\Windows\Fonts\malgun.ttf",
        r"C:\Windows\Fonts\malgunbd.ttf",
        r"C:\Windows\Fonts\gulim.ttc",
    ];
    for path in candidates {
        if let Ok(bytes) = fs::read(path) {
            fonts
                .font_data
                .insert("korean".to_owned(), FontData::from_owned(bytes));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "korean".to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push("korean".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

fn apply_dark_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = Color32::from_rgb(15, 23, 42);
    style.visuals.window_fill = Color32::from_rgb(22, 32, 51);
    style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(51, 65, 85);
    style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(51, 65, 85);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(71, 85, 105);
    style.visuals.widgets.active.bg_fill = Color32::from_rgb(30, 41, 59);
    style.visuals.widgets.inactive.rounding = Rounding::same(6.0);
    style.visuals.widgets.hovered.rounding = Rounding::same(6.0);
    style.visuals.widgets.active.rounding = Rounding::same(6.0);
    style.visuals.window_rounding = Rounding::same(10.0);
    ctx.set_style(style);
}

fn main() -> eframe::Result<()> {
    let start_minimized = std::env::args().any(|a| a == "--minimized");
    let cfg = load_config(&app_dir().join("config.json"));
    let (rgba, width, height) = tray::render_mode_rgba(&cfg.active_profile_id, false);
    let win_icon = egui::IconData {
        rgba,
        width,
        height,
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Fan Optimizer For Galaxy Book — 갤럭시북 저소음·발열 최적화")
            .with_icon(win_icon)
            .with_inner_size([1260.0, 790.0])
            .with_min_inner_size([1060.0, 680.0])
            .with_visible(!start_minimized),
        ..Default::default()
    };

    eframe::run_native(
        "Fan Optimizer For Galaxy Book",
        options,
        Box::new(move |cc| Ok(Box::new(FanMonitorApp::new(cc, start_minimized)))),
    )
}
