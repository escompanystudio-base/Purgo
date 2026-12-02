//! egui main window.
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText, Vec2};

use crate::app::{self, Cmd, Reason};
use crate::i18n::{self, Lang};
use crate::memory::{self, Area};
use crate::service;
use crate::settings::{Hotkey, Settings, Theme};

const NORMAL_SIZE: [f32; 2] = [440.0, 660.0];
const COMPACT_SIZE: [f32; 2] = [340.0, 200.0];
const RED: Color32 = Color32::from_rgb(220, 38, 38);
const ORANGE: Color32 = Color32::from_rgb(234, 140, 0);

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Memory,
    Settings,
    Exclusions,
    History,
}

pub struct MainApp {
    tab: Tab,
    frames: u64,
    start_hidden: bool,
    applied_on_top: Option<bool>,
    applied_theme: Option<Theme>,
    applied_compact: Option<bool>,
    startup_enabled: bool,
    shortcut_enabled: bool,
    op_error: Option<String>,
    service_state: service::State,
    service_checked: Option<Instant>,
    service_job: Arc<Mutex<Option<Result<(), String>>>>,
    service_busy: bool,
    new_exclusion: String,
    processes: Vec<String>,
    confirm_reset: bool,
    elevated: bool,
}

impl MainApp {
    pub fn new(cc: &eframe::CreationContext<'_>, start_hidden: bool) -> Self {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(h) = cc.window_handle()
            && let RawWindowHandle::Win32(w) = h.as_raw()
        {
            app::shared().main_hwnd.store(w.hwnd.get(), Ordering::SeqCst);
        }
        let _ = app::shared().egui_ctx.set(cc.egui_ctx.clone());
        let mut style = (*cc.egui_ctx.global_style()).clone();
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.spacing.button_padding = Vec2::new(10.0, 4.0);
        cc.egui_ctx.set_global_style(style);
        MainApp {
            tab: Tab::Memory,
            frames: 0,
            start_hidden,
            applied_on_top: None,
            applied_theme: None,
            applied_compact: None,
            startup_enabled: crate::startup::is_enabled(),
            shortcut_enabled: crate::startup::shortcut_exists(),
            op_error: None,
            service_state: service::State::Unknown,
            service_checked: None,
            service_job: Arc::new(Mutex::new(None)),
            service_busy: false,
            new_exclusion: String::new(),
            processes: Vec::new(),
            confirm_reset: false,
            elevated: crate::win::is_elevated(),
        }
    }

    fn refresh_processes(&mut self) {
        let mut v: Vec<String> = memory::list_processes().into_iter().map(|p| p.name).collect();
        v.sort_by_key(|s| s.to_lowercase());
        v.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        self.processes = v;
    }

    fn poll_service(&mut self) {
        if let Some(res) = app::lock(&self.service_job).take() {
            self.service_busy = false;
            self.service_checked = None;
            if let Err(e) = res {
                crate::log::error(&format!("service: {e}"));
                self.op_error = Some(e);
            }
        }
        if !self.service_busy && self.service_checked.is_none_or(|t| t.elapsed() > Duration::from_secs(3)) {
            self.service_state = service::state();
            self.service_checked = Some(Instant::now());
        }
    }

    fn start_service_job(&mut self, install: bool) {
        self.service_busy = true;
        self.op_error = None;
        let slot = self.service_job.clone();
        std::thread::spawn(move || {
            let r = if install { service::install() } else { service::uninstall() };
            *app::lock(&slot) = Some(r);
            app::request_repaint();
        });
    }
}

fn level_color(pct: f32, s: &Settings) -> Color32 {
    let c = if pct >= s.tray_danger_level as f32 {
        s.tray_colors.danger
    } else if pct >= s.tray_warning_level as f32 {
        s.tray_colors.warning
    } else {
        s.tray_colors.normal
    };
    Color32::from_rgb(c[0], c[1], c[2])
}

fn memory_bar(ui: &mut egui::Ui, title: &str, used: u64, total: u64, pct: f32, s: &Settings, details: bool) {
    let lang = s.language;
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(format!("{pct:.0}%")).strong().color(level_color(pct, s)));
        });
    });
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 14.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 4.0, ui.visuals().extreme_bg_color);
    let mut fill = rect;
    fill.set_width(rect.width() * (pct / 100.0).clamp(0.0, 1.0));
    p.rect_filled(fill, 4.0, level_color(pct, s));
    if details {
        ui.label(
            RichText::new(format!(
                "{} {}  ·  {} {}  ·  {}",
                memory::format_bytes(used),
                i18n::t(lang, "Used"),
                memory::format_bytes(total.saturating_sub(used)),
                i18n::t(lang, "Free"),
                memory::format_bytes(total)
            ))
            .small()
            .weak(),
        );
    }
}

fn optimize_button(ui: &mut egui::Ui, s: &Settings, busy: bool, current: Option<Area>, height: f32) {
    let t = |k: &str| i18n::t(s.language, k);
    let label = if busy {
        match current {
            Some(a) => format!("{}: {}…", t("Optimizing"), t(a.key())),
            None => format!("{}…", t("Optimizing")),
        }
    } else {
        t("Optimize").to_string()
    };
    ui.vertical_centered_justified(|ui| {
        let btn = egui::Button::new(RichText::new(label).size(16.0).strong()).min_size(Vec2::new(0.0, height));
        if ui.add_enabled(!busy && !s.areas.is_empty(), btn).clicked() {
            app::send(Cmd::Optimize(Reason::Manual));
        }
    });
}

impl eframe::App for MainApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.frames += 1;
        // eframe always shows the window after the first painted frame; hide it right after.
        if self.start_hidden && self.frames == 2 {
            self.start_hidden = false;
            app::hide_main_window();
        } else if self.start_hidden {
            ctx.request_repaint();
        }

        let mut s = app::settings();
        let lang = s.language;
        let t = |k: &str| i18n::t(lang, k);

        if ctx.input(|i| i.viewport().close_requested()) && s.close_to_tray {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            app::hide_main_window();
        }
        if self.applied_on_top != Some(s.always_on_top) {
            self.applied_on_top = Some(s.always_on_top);
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if s.always_on_top {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }));
        }
        if self.applied_theme != Some(s.theme) {
            self.applied_theme = Some(s.theme);
            ctx.set_visuals(if s.theme == Theme::Dark { egui::Visuals::dark() } else { egui::Visuals::light() });
        }
        if self.applied_compact != Some(s.compact) {
            // first frame keeps the startup size unless compact was saved
            if self.applied_compact.is_some() || s.compact {
                let size = if s.compact { COMPACT_SIZE } else { NORMAL_SIZE };
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(if s.compact {
                    Vec2::new(300.0, 160.0)
                } else {
                    Vec2::new(380.0, 420.0)
                }));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size.into()));
            }
            self.applied_compact = Some(s.compact);
        }
        if self.tab == Tab::Settings {
            self.poll_service();
        }

        let (busy, current, last, hotkey_error, message) = {
            let st = app::lock(&app::shared().status);
            (st.busy, st.current, st.history.front().cloned(), st.hotkey_error.clone(), st.message.clone())
        };

        if s.compact {
            egui::CentralPanel::default().show(ui, |ui| {
                let st = memory::stats();
                memory_bar(ui, t("PhysicalMemory"), st.used_phys(), st.total_phys, st.used_phys_pct(), &s, false);
                if s.show_virtual_memory {
                    memory_bar(ui, t("VirtualMemory"), st.used_virtual(), st.total_virtual, st.used_virtual_pct(), &s, false);
                }
                ui.add_space(4.0);
                optimize_button(ui, &s, busy, current, 32.0);
                ui.horizontal(|ui| {
                    if let Some(h) = &last {
                        ui.label(RichText::new(format!("{} {}", memory::format_bytes(h.result.freed()), t("Freed"))).small().weak());
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(t("Expand")).clicked() {
                            s.compact = false;
                        }
                    });
                });
            });
        } else {
            egui::Panel::top("tabs").show(ui, |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    for (tab, key) in [
                        (Tab::Memory, "Memory"),
                        (Tab::Settings, "Settings"),
                        (Tab::Exclusions, "Exclusions"),
                        (Tab::History, "History"),
                    ] {
                        if ui.selectable_label(self.tab == tab, t(key)).clicked() {
                            self.tab = tab;
                            if tab == Tab::Exclusions {
                                self.refresh_processes();
                            }
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(t("Collapse")).clicked() {
                            s.compact = true;
                        }
                    });
                });
                ui.add_space(2.0);
            });

            egui::CentralPanel::default().show(ui, |ui| {
                if !self.elevated {
                    ui.colored_label(ORANGE, t("NotAdmin"));
                }
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.tab {
                    Tab::Memory => memory_tab(ui, &mut s, busy, current, last.as_ref(), message.as_deref()),
                    Tab::Settings => self.settings_tab(ui, &mut s, hotkey_error.as_deref()),
                    Tab::Exclusions => self.exclusions_tab(ui, &mut s),
                    Tab::History => history_tab(ui, lang),
                });
            });
        }

        s.sanitize();
        app::update_settings(s);
        ctx.request_repaint_after(Duration::from_secs(1));
    }
}

fn memory_tab(
    ui: &mut egui::Ui,
    s: &mut Settings,
    busy: bool,
    current: Option<Area>,
    last: Option<&app::HistoryEntry>,
    message: Option<&str>,
) {
    let lang = s.language;
    let t = |k: &str| i18n::t(lang, k);
    let st = memory::stats();
    ui.add_space(4.0);
    memory_bar(ui, t("PhysicalMemory"), st.used_phys(), st.total_phys, st.used_phys_pct(), s, true);
    if s.show_virtual_memory {
        ui.add_space(6.0);
        memory_bar(ui, t("VirtualMemory"), st.used_virtual(), st.total_virtual, st.used_virtual_pct(), s, true);
    }
    ui.separator();
    ui.label(RichText::new(t("MemoryAreas")).strong());
    for area in Area::ORDER {
        let mut on = s.areas.contains(&area);
        let resp = ui.add_enabled(!busy, egui::Checkbox::new(&mut on, t(area.key())));
        let resp = if area == Area::StandbyList { resp.on_hover_text(t("StandbyHint")) } else { resp };
        if resp.changed() {
            if on { s.areas.push(area) } else { s.areas.retain(|a| *a != area) }
        }
    }
    ui.add_space(8.0);
    optimize_button(ui, s, busy, current, 38.0);
    if busy {
        ui.vertical_centered(|ui| ui.add(egui::Spinner::new()));
    }
    if let Some(m) = message {
        ui.colored_label(ORANGE, m);
    }
    if let Some(h) = last {
        ui.add_space(6.0);
        ui.label(format!(
            "{} ({}, {}): {} {}",
            t("LastOptimization"),
            h.time,
            t(h.reason.key()),
            memory::format_bytes(h.result.freed()),
            t("Freed")
        ));
        for a in h.result.areas.iter().filter(|a| a.error.is_some()) {
            ui.colored_label(RED, format!("✖ {}: {}", t(a.area.key()), a.error.as_deref().unwrap_or("")));
        }
    }
}

impl MainApp {
    fn settings_tab(&mut self, ui: &mut egui::Ui, s: &mut Settings, hotkey_error: Option<&str>) {
        let lang = s.language;
        let t = |k: &str| i18n::t(lang, k);

        if let Some(e) = &self.op_error {
            ui.colored_label(RED, e);
        }

        ui.heading(t("AutoOptimization"));
        if app::auto_handled_by_service() {
            ui.colored_label(ORANGE, t("AutoHandledByService"));
        }
        ui.horizontal(|ui| {
            ui.label(t("Every"));
            ui.add(egui::Slider::new(&mut s.auto_interval_hours, 0..=24).suffix(" h"));
            ui.label(if s.auto_interval_hours == 0 { t("Off") } else { t("Hours") });
        });
        ui.horizontal(|ui| {
            ui.label(t("WhenFreeBelow"));
            ui.add(egui::Slider::new(&mut s.auto_low_memory_pct, 0..=90).suffix("%"));
            if s.auto_low_memory_pct == 0 {
                ui.label(t("Off"));
            }
        });
        ui.add_enabled_ui(s.auto_low_memory_pct > 0, |ui| {
            ui.horizontal(|ui| {
                ui.label(t("Cooldown"));
                ui.add(egui::DragValue::new(&mut s.low_memory_cooldown_min).range(1..=120));
            });
        });

        ui.separator();
        ui.heading(t("OptimizationHotkey"));
        ui.checkbox(&mut s.hotkey.enabled, t("Enabled"));
        ui.add_enabled_ui(s.hotkey.enabled, |ui| {
            ui.horizontal(|ui| {
                ui.checkbox(&mut s.hotkey.ctrl, "Ctrl");
                ui.checkbox(&mut s.hotkey.alt, "Alt");
                ui.checkbox(&mut s.hotkey.shift, "Shift");
                ui.checkbox(&mut s.hotkey.win, "Win");
                egui::ComboBox::from_id_salt("hk_key").selected_text(s.hotkey.key.clone()).width(60.0).show_ui(ui, |ui| {
                    for k in Hotkey::all_keys() {
                        ui.selectable_value(&mut s.hotkey.key, k.clone(), k);
                    }
                });
            });
        });
        if let Some(e) = hotkey_error {
            ui.colored_label(RED, e);
        }

        ui.separator();
        ui.heading(t("TrayIcon"));
        ui.checkbox(&mut s.tray_show_usage, t("ShowMemoryUsage"));
        ui.add_enabled_ui(s.tray_show_usage, |ui| {
            egui::Grid::new("levels").num_columns(2).show(ui, |ui| {
                ui.label(t("WarningLevel"));
                ui.add(egui::Slider::new(&mut s.tray_warning_level, 1..=100).suffix("%"));
                ui.end_row();
                ui.label(t("DangerLevel"));
                ui.add(egui::Slider::new(&mut s.tray_danger_level, 1..=100).suffix("%"));
                ui.end_row();
            });
            ui.horizontal(|ui| {
                ui.label(t("Colors"));
                for (key, c) in [
                    ("Normal", &mut s.tray_colors.normal),
                    ("Warning", &mut s.tray_colors.warning),
                    ("Danger", &mut s.tray_colors.danger),
                    ("Text", &mut s.tray_colors.text),
                ] {
                    ui.color_edit_button_srgb(c).on_hover_text(t(key));
                }
            });
        });
        ui.checkbox(&mut s.optimize_on_middle_click, t("OptimizeOnMiddleClick"));

        ui.separator();
        ui.heading(t("General"));
        let mut on = self.startup_enabled;
        if ui.checkbox(&mut on, t("RunOnStartup")).changed() {
            self.op_error = crate::startup::set_enabled(on).err();
            self.startup_enabled = crate::startup::is_enabled();
        }
        let mut on = self.shortcut_enabled;
        if ui.checkbox(&mut on, t("StartMenuShortcut")).changed() {
            self.op_error = crate::startup::set_shortcut(on).err();
            self.shortcut_enabled = crate::startup::shortcut_exists();
        }
        ui.checkbox(&mut s.start_minimized, t("StartMinimized"));
        ui.checkbox(&mut s.close_to_tray, t("CloseToTray"));
        ui.checkbox(&mut s.close_after_optimization, t("CloseAfterOptimization"));
        ui.checkbox(&mut s.always_on_top, t("AlwaysOnTop"));
        ui.checkbox(&mut s.run_on_low_priority, t("RunOnLowPriority"));
        ui.checkbox(&mut s.show_notifications, t("ShowNotifications"));
        ui.checkbox(&mut s.show_virtual_memory, t("ShowVirtualMemory"));
        ui.horizontal(|ui| {
            ui.label(t("Theme"));
            ui.selectable_value(&mut s.theme, Theme::Dark, t("Dark"));
            ui.selectable_value(&mut s.theme, Theme::Light, t("Light"));
        });
        ui.horizontal(|ui| {
            ui.label(t("Language"));
            egui::ComboBox::from_id_salt("lang").selected_text(s.language.native_name()).show_ui(ui, |ui| {
                for l in Lang::ALL {
                    ui.selectable_value(&mut s.language, l, l.native_name());
                }
            });
        });

        ui.separator();
        ui.heading(t("Service"));
        ui.label(RichText::new(t("ServiceHelp")).small());
        ui.horizontal(|ui| {
            let (txt, color) = match self.service_state {
                service::State::Running => (t("ServiceRunning"), Color32::from_rgb(13, 148, 136)),
                service::State::Stopped | service::State::Pending => (t("ServiceStopped"), ORANGE),
                _ => (t("ServiceNotInstalled"), ui.visuals().weak_text_color()),
            };
            ui.colored_label(color, txt);
            if self.service_busy {
                ui.add(egui::Spinner::new());
            } else if self.service_state == service::State::NotInstalled {
                if ui.add_enabled(self.elevated, egui::Button::new(t("InstallService"))).clicked() {
                    self.start_service_job(true);
                }
            } else if matches!(self.service_state, service::State::Running | service::State::Stopped | service::State::Pending)
                && ui.add_enabled(self.elevated, egui::Button::new(t("UninstallService"))).clicked()
            {
                self.start_service_job(false);
            }
        });

        ui.add_space(8.0);
        if self.confirm_reset {
            ui.horizontal(|ui| {
                ui.label(t("ResetConfirm"));
                if ui.button(t("Yes")).clicked() {
                    let lang = s.language;
                    *s = Settings::default();
                    s.language = lang;
                    self.confirm_reset = false;
                }
                if ui.button(t("No")).clicked() {
                    self.confirm_reset = false;
                }
            });
        } else if ui.button(t("Reset")).clicked() {
            self.confirm_reset = true;
        }

        ui.separator();
        ui.heading(t("About"));
        ui.label(format!("Purgo · {} {}", t("Version"), env!("CARGO_PKG_VERSION")));
        ui.label(RichText::new(t("AboutText")).small());
        if ui.button(t("OpenDataFolder")).clicked() {
            let _ = std::process::Command::new("explorer.exe").arg(crate::settings::data_dir()).spawn();
        }
    }

    fn exclusions_tab(&mut self, ui: &mut egui::Ui, s: &mut Settings) {
        let lang = s.language;
        let t = |k: &str| i18n::t(lang, k);
        ui.label(t("ExclusionsHelp"));
        let mut add: Option<String> = None;
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.new_exclusion).hint_text(t("ProcessName")).desired_width(200.0));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button(t("Add")).clicked() || enter {
                add = Some(std::mem::take(&mut self.new_exclusion));
            }
        });
        egui::ComboBox::from_id_salt("procs").selected_text(t("RunningProcesses")).width(260.0).height(300.0).show_ui(ui, |ui| {
            for p in &self.processes {
                if ui.selectable_label(false, p).clicked() {
                    add = Some(p.clone());
                }
            }
        });
        if let Some(name) = add {
            let name = name.trim().to_string();
            let norm = memory::normalize_process_name(&name);
            if !norm.is_empty() && !s.exclusions.iter().any(|e| memory::normalize_process_name(e) == norm) {
                s.exclusions.push(name);
            }
        }
        ui.separator();
        let mut remove = None;
        for (i, e) in s.exclusions.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("✖").on_hover_text(t("Remove")).clicked() {
                    remove = Some(i);
                }
                ui.label(e);
            });
        }
        if let Some(i) = remove {
            s.exclusions.remove(i);
        }
    }
}

fn history_tab(ui: &mut egui::Ui, lang: Lang) {
    let t = |k: &str| i18n::t(lang, k);
    if ui.button(t("OpenLog")).clicked() {
        let _ = std::process::Command::new("notepad.exe").arg(crate::log::path()).spawn();
    }
    let history: Vec<app::HistoryEntry> = app::lock(&app::shared().status).history.iter().cloned().collect();
    if history.is_empty() {
        ui.label(t("NoHistory"));
    }
    for h in history {
        ui.separator();
        ui.label(
            RichText::new(format!(
                "{}  ·  {}  ·  {} {}  ·  {} ms",
                h.time,
                t(h.reason.key()),
                memory::format_bytes(h.result.freed()),
                t("Freed"),
                h.result.duration.as_millis()
            ))
            .strong(),
        );
        for a in &h.result.areas {
            match &a.error {
                Some(e) => ui.colored_label(RED, format!("  ✖ {}: {e}", t(a.area.key()))),
                None => ui.label(format!(
                    "  ✔ {}{}",
                    t(a.area.key()),
                    a.detail.as_ref().map(|d| format!(" — {d}")).unwrap_or_default()
                )),
            };
        }
    }
}
