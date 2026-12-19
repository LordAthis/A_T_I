use crate::base::report::*;
use crate::base::sensors::*;
use crate::base::settings::*;
use crate::base::state::*;
use crate::base::sys_exec::*;
use crate::base::APP_VERSION;
use crate::boot::*;
use crate::cards::*;
use crate::cpu_ram::*;
use crate::lan::*;
use crate::optical::*;
use crate::storage::*;
use crate::sysinfo::*;
use eframe::egui;
use egui::{Color32, RichText, Stroke};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum ActiveTab {
    Optical,
    StorageUsb,
    BootCreator,
    CpuRamStress,
    SystemSensors,
    ExpansionCards,
    LanNetwork,
}

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum ThemeMode {
    Dark,
    Light,
    Custom,
}

type SensorData = Option<(Vec<SensorReading>, Vec<BatteryInfo>)>;

pub struct AllTestsApp {
    pub active_tab: ActiveTab,
    pub theme: ThemeMode,
    applied_theme: Option<ThemeMode>,
    pub state: Arc<Mutex<SharedState>>,
    pub stop_flag: Arc<AtomicBool>,

    // naplónézet
    show_all_logs: bool,
    open_format: usize,
    saved_settings: Settings,

    // gépadatok és szenzorok (háttérszálon töltődnek)
    summary: Arc<Mutex<Option<SystemSummary>>>,
    sensors: Arc<Mutex<SensorData>>,
    auto_sensors: bool,
    last_sensor_refresh: Option<Instant>,

    pub optical_drive: String,
    pub expected_md5: String,
    pub iso_to_burn: String,
    pub selected_disc_type: usize,

    pub storage_target: String,
    pub boot_target: String,

    pub ram_test_mb: usize,
    pub cpu_test_seconds: u64,

    pub lan_target_ip: String,
    pub port_scan_host: String,
}

impl Default for AllTestsApp {
    fn default() -> Self {
        let default_optical = if cfg!(target_os = "windows") {
            "D".to_string()
        } else if cfg!(target_os = "macos") {
            "/dev/disk2".to_string()
        } else {
            "/dev/sr0".to_string()
        };

        let default_storage = if cfg!(target_os = "windows") {
            "C:\\".to_string()
        } else {
            "/tmp".to_string()
        };

        let default_boot = if cfg!(target_os = "windows") {
            "E:\\".to_string()
        } else {
            "/mnt/usb".to_string()
        };

        // Fejlesztői segéd (pl. képernyőképekhez): A_T_I_THEME=dark|light|custom, A_T_I_TAB=1..7
        let (settings, settings_errors) = load_and_sync(&system_path(), &local_path(), APP_VERSION);
        let skin = std::env::var("A_T_I_THEME").unwrap_or_else(|_| settings.skin.clone());
        let theme = match skin.as_str() {
            "light" => ThemeMode::Light,
            "custom" => ThemeMode::Custom,
            _ => ThemeMode::Dark,
        };
        let tab = match std::env::var("A_T_I_TAB")
            .ok()
            .and_then(|v| v.parse::<u8>().ok())
        {
            Some(2) => ActiveTab::StorageUsb,
            Some(3) => ActiveTab::BootCreator,
            Some(4) => ActiveTab::CpuRamStress,
            Some(5) => ActiveTab::SystemSensors,
            Some(6) => ActiveTab::ExpansionCards,
            Some(7) => ActiveTab::LanNetwork,
            _ => ActiveTab::Optical,
        };
        let app = Self {
            active_tab: tab,
            theme,
            applied_theme: None,
            state: Arc::new(Mutex::new(SharedState::default())),
            stop_flag: Arc::new(AtomicBool::new(false)),
            show_all_logs: settings.all_logs,
            open_format: settings.log_format,
            saved_settings: settings,
            summary: Arc::new(Mutex::new(None)),
            sensors: Arc::new(Mutex::new(None)),
            auto_sensors: false,
            last_sensor_refresh: None,
            optical_drive: default_optical,
            expected_md5: String::new(),
            iso_to_burn: "CD_Overburn_Test.iso".to_string(),
            selected_disc_type: 0,
            storage_target: default_storage,
            boot_target: default_boot,
            ram_test_mb: 512,
            cpu_test_seconds: 15,
            lan_target_ip: String::new(),
            port_scan_host: "192.168.1.1".to_string(),
        };
        for e in &settings_errors {
            log_msg(&app.state, e);
        }
        app.refresh_summary();
        app
    }
}

// ---------------------------------------------------------------------------
// Témák
// ---------------------------------------------------------------------------

/// Vonal f32 szélességgel (elkerüli a lebegőpontos típus-visszaesés figyelmeztetést).
fn stroke(width: f32, color: Color32) -> Stroke {
    Stroke::new(width, color)
}

/// Határoló vonalak erősítése
fn strengthen(v: &mut egui::Visuals, border: Color32) {
    v.widgets.noninteractive.bg_stroke = stroke(1.5, border);
    v.widgets.inactive.bg_stroke = stroke(1.2, border);
    v.window_stroke = stroke(1.5, border);
}

fn visuals_for(mode: ThemeMode) -> egui::Visuals {
    match mode {
        ThemeMode::Dark => {
            let mut v = egui::Visuals::dark();
            strengthen(&mut v, Color32::from_gray(120));
            v
        }
        ThemeMode::Light => {
            let mut v = egui::Visuals::light();
            strengthen(&mut v, Color32::from_gray(110));
            v
        }
        ThemeMode::Custom => {
            // Sötét háttér, zöld árnyalatok (világosabb és sötétebb zöldek)
            let mut v = egui::Visuals::dark();
            let c = Color32::from_rgb;
            v.panel_fill = c(12, 22, 14);
            v.window_fill = c(16, 30, 19);
            v.extreme_bg_color = c(7, 15, 9);
            v.faint_bg_color = c(20, 38, 24);
            v.code_bg_color = c(10, 20, 12);
            v.hyperlink_color = c(120, 230, 150);
            v.selection.bg_fill = c(40, 110, 62);
            v.selection.stroke = stroke(1.5, c(150, 240, 170));
            v.widgets.noninteractive.bg_fill = c(16, 30, 19);
            v.widgets.noninteractive.weak_bg_fill = c(16, 30, 19);
            v.widgets.noninteractive.fg_stroke = stroke(1.0, c(170, 220, 182));
            v.widgets.inactive.bg_fill = c(28, 56, 36);
            v.widgets.inactive.weak_bg_fill = c(28, 56, 36);
            v.widgets.inactive.fg_stroke = stroke(1.0, c(196, 238, 206));
            v.widgets.hovered.bg_fill = c(42, 88, 55);
            v.widgets.hovered.weak_bg_fill = c(42, 88, 55);
            v.widgets.hovered.bg_stroke = stroke(1.5, c(120, 210, 140));
            v.widgets.hovered.fg_stroke = stroke(1.5, c(228, 255, 234));
            v.widgets.active.bg_fill = c(58, 118, 74);
            v.widgets.active.weak_bg_fill = c(58, 118, 74);
            v.widgets.active.bg_stroke = stroke(1.5, c(150, 235, 170));
            v.widgets.active.fg_stroke = stroke(2.0, Color32::WHITE);
            v.widgets.open.bg_fill = c(36, 74, 47);
            strengthen(&mut v, c(72, 156, 98));
            v
        }
    }
}

fn border_color(ctx: &egui::Context) -> Color32 {
    ctx.style().visuals.widgets.noninteractive.bg_stroke.color
}

/// Címkézett, jól látható kontúrú doboz.
fn boxed<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let border = ui.visuals().widgets.noninteractive.bg_stroke.color;
    let accent = ui.visuals().selection.stroke.color;
    let r = egui::Frame::none()
        .stroke(stroke(1.5, border))
        .rounding(6.0)
        .inner_margin(egui::Margin::same(10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).strong().color(accent));
            ui.separator();
            add(ui)
        })
        .inner;
    ui.add_space(8.0);
    r
}

fn kv_grid(ui: &mut egui::Ui, id: &str, rows: &[(&str, String)]) {
    let rows: Vec<&(&str, String)> = rows.iter().filter(|(_, v)| !v.trim().is_empty()).collect();
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([14.0, 4.0])
        .striped(true)
        .show(ui, |ui| {
            for (k, v) in rows {
                ui.label(RichText::new(*k).strong());
                ui.add(egui::Label::new(v.as_str()).wrap());
                ui.end_row();
            }
        });
}

fn summary_rows(s: &SystemSummary) -> Vec<(&'static str, String)> {
    let mut rows = vec![
        ("Gépnév", s.hostname.clone()),
        (
            "Operációs rendszer",
            format!("{} ({} {})", s.os, s.kernel, s.arch)
                .trim()
                .to_string(),
        ),
        ("Processzor", s.cpu_line()),
        ("Memória", s.ram_line()),
        ("Alaplap", s.board.clone()),
        ("BIOS", s.bios.clone()),
    ];
    if !s.gpus.is_empty() {
        rows.push(("Videókártya", s.gpus.join("\n")));
    }
    if !s.optical.is_empty() {
        rows.push(("Optikai meghajtó", s.optical.join("\n")));
    }
    rows
}

fn disks_table(ui: &mut egui::Ui, id: &str, disks: &[DiskInfo]) {
    if disks.is_empty() {
        ui.label("Nem található háttértár (vagy a lekérdezés nem támogatott ezen a rendszeren).");
        return;
    }
    egui::Grid::new(id)
        .num_columns(4)
        .spacing([16.0, 4.0])
        .striped(true)
        .show(ui, |ui| {
            for h in ["Eszköz", "Modell", "Méret", "Típus"] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for d in disks {
                ui.label(&d.name);
                ui.label(&d.model);
                ui.label(format!("{:.0} GB", d.size_gb));
                ui.label(&d.kind);
                ui.end_row();
            }
        });
}

fn nics_table(ui: &mut egui::Ui, id: &str, nics: &[NicInfo]) {
    if nics.is_empty() {
        ui.label("Nem található fizikai hálózati kártya.");
        return;
    }
    egui::Grid::new(id)
        .num_columns(3)
        .spacing([16.0, 4.0])
        .striped(true)
        .show(ui, |ui| {
            for h in ["Interfész", "Állapot", "Sebesség"] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for n in nics {
                ui.label(&n.name);
                ui.label(&n.state);
                ui.label(
                    n.speed_mbps
                        .map(|s| format!("{} Mb/s", s))
                        .unwrap_or_else(|| "n/a".to_string()),
                );
                ui.end_row();
            }
        });
}

impl eframe::App for AllTestsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.applied_theme != Some(self.theme) {
            ctx.set_visuals(visuals_for(self.theme));
            self.applied_theme = Some(self.theme);
        }
        let current = Settings {
            skin: match self.theme {
                ThemeMode::Dark => "dark",
                ThemeMode::Light => "light",
                ThemeMode::Custom => "custom",
            }
            .to_string(),
            all_logs: self.show_all_logs,
            log_format: self.open_format,
        };
        if current != self.saved_settings {
            for e in save(&system_path(), &local_path(), &current, APP_VERSION) {
                log_msg(&self.state, &e);
            }
            self.saved_settings = current;
        }
        let border = border_color(ctx);
        let panel_stroke = stroke(1.5, border);
        let is_running = self.state.lock().map(|s| s.is_running).unwrap_or(false);
        if is_running {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        let summary = self.summary_snapshot();
        if summary.is_none() {
            ctx.request_repaint_after(Duration::from_millis(300));
        }

        // szenzorok automatikus frissítése a rendszer fülön
        if self.active_tab == ActiveTab::SystemSensors {
            let due = match self.last_sensor_refresh {
                None => true,
                Some(t) => self.auto_sensors && t.elapsed() > Duration::from_secs(2),
            };
            if due {
                self.refresh_sensors();
            }
            if self.auto_sensors {
                ctx.request_repaint_after(Duration::from_millis(1000));
            }
        }

        // ---- felső sáv
        egui::TopBottomPanel::top("top_panel")
            .frame(egui::Frame::side_top_panel(&ctx.style()).stroke(panel_stroke))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading(format!(
                        "All Tests Informatical Pieces (a_t_i) v{}",
                        APP_VERSION
                    ));
                    ui.separator();
                    for (label, fmt) in [
                        ("Mentés: .MD", "md"),
                        ("Mentés: .JSON", "json"),
                        ("Mentés: .TXT", "txt"),
                    ] {
                        if ui.button(label).clicked() {
                            let logs = self.state.lock().unwrap().all_log_text();
                            let sys = self.system_lines();
                            match export_report(&logs, fmt, &sys) {
                                Ok(f) => {
                                    log_msg(&self.state, format!("[EXPORT] Riport elmentve: {}", f))
                                }
                                Err(e) => {
                                    log_msg(&self.state, format!("[HIBA] Mentés sikertelen: {}", e))
                                }
                            }
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        for (mode, icon, tip) in [
                            (
                                ThemeMode::Custom,
                                "🌿",
                                "Egyedi nézet (sötét, zöld árnyalatok)",
                            ),
                            (ThemeMode::Light, "☀", "Világos mód"),
                            (ThemeMode::Dark, "🌙", "Sötét mód"),
                        ] {
                            ui.selectable_value(
                                &mut self.theme,
                                mode,
                                RichText::new(icon).size(18.0),
                            )
                            .on_hover_text(tip);
                        }
                        ui.separator();
                        if is_running && ui.button("LEÁLLÍTÁS").clicked() {
                            self.stop_flag.store(true, Ordering::SeqCst);
                        }
                    });
                });
            });

        // ---- oldalsáv: modulok + gépadatok
        egui::SidePanel::left("side_panel")
            .frame(egui::Frame::side_top_panel(&ctx.style()).stroke(panel_stroke))
            .resizable(true)
            .default_width(270.0)
            .width_range(200.0..=520.0)
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.label(RichText::new("DIAGNOSZTIKAI MODULOK").strong());
                ui.separator();
                for (tab, label) in [
                    (ActiveTab::Optical, "1. Optikai Meghajtó (CD/DVD/BD)"),
                    (ActiveTab::StorageUsb, "2. HDD / SSD / Flash & USB"),
                    (ActiveTab::BootCreator, "3. Boot Pendrive (Memtest86+)"),
                    (ActiveTab::CpuRamStress, "4. CPU & RAM Stabilitási Teszt"),
                    (ActiveTab::SystemSensors, "5. Alaplap, BIOS & Szenzorok"),
                    (ActiveTab::ExpansionCards, "6. Bővítőkártyák & Portok"),
                    (ActiveTab::LanNetwork, "7. LAN Sebesség & Tűzfal Teszt"),
                ] {
                    ui.selectable_value(&mut self.active_tab, tab, label);
                }
                ui.add_space(8.0);
                if ui.button("Napló törlése").clicked() {
                    if let Ok(mut s) = self.state.lock() {
                        s.logs.clear();
                        s.runs.clear();
                        s.speed_history.clear();
                        s.progress = 0.0;
                        s.status_text = "Napló törölve.".to_string();
                    }
                }
                ui.add_space(10.0);
                boxed(ui, "Ez a gép", |ui| match &summary {
                    None => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Gépadatok lekérdezése…");
                        });
                    }
                    Some(s) => {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, true])
                            .max_height(ui.available_height().max(120.0) - 40.0)
                            .show(ui, |ui| {
                                kv_grid(ui, "side_summary", &side_rows(s));
                            });
                        if ui.small_button("↻ Frissítés").clicked() {
                            self.refresh_summary();
                        }
                    }
                });
            });

        // ---- alsó sáv: állapot + napló (átméretezhető)
        let screen_h = ctx.screen_rect().height();
        egui::TopBottomPanel::bottom("bottom_panel")
            .frame(egui::Frame::side_top_panel(&ctx.style()).stroke(panel_stroke))
            .resizable(true)
            .default_height((screen_h * 0.42).max(200.0))
            .height_range(120.0..=(screen_h * 0.85).max(240.0))
            .show(ctx, |ui| {
                let (status_text, progress, speed_history, lines) = {
                    let s = self.state.lock().unwrap();
                    (
                        s.status_text.clone(),
                        s.progress,
                        s.speed_history.clone(),
                        s.visible_logs(self.show_all_logs, self.active_tab as usize),
                    )
                };
                ui.horizontal(|ui| {
                    ui.label(format!("Állapot: {}", status_text));
                    let controls_w = 360.0;
                    let bar_w = (ui.available_width() - controls_w).max(80.0);
                    ui.add(
                        egui::ProgressBar::new(progress)
                            .show_percentage()
                            .desired_width(bar_w),
                    );
                    ui.checkbox(&mut self.show_all_logs, "Összes napló")
                        .on_hover_text("Ha nincs kipipálva, csak az aktuális modul utolsó tesztjének naplója látszik.");
                    let fmts = ["TXT", "JSON", "MD"];
                    egui::ComboBox::from_id_salt("open_fmt")
                        .width(64.0)
                        .selected_text(fmts[self.open_format])
                        .show_ui(ui, |ui| {
                            for (i, f) in fmts.iter().enumerate() {
                                ui.selectable_value(&mut self.open_format, i, *f);
                            }
                        });
                    if ui
                        .button("Megnyitás külön fájlként")
                        .on_hover_text("A most látható naplót elmenti és megnyitja az alapértelmezett programmal.")
                        .clicked()
                    {
                        let fmt = ["txt", "json", "md"][self.open_format];
                        let sys = self.system_lines();
                        match export_report(&lines, fmt, &sys) {
                            Ok(f) => {
                                log_msg(&self.state, format!("[EXPORT] Riport elmentve: {}", f));
                                if let Err(e) = open_path(&f) {
                                    log_msg(&self.state, format!("[HIBA] A fájl nem nyitható meg: {}", e));
                                }
                            }
                            Err(e) => log_msg(&self.state, format!("[HIBA] Mentés sikertelen: {}", e)),
                        }
                    }
                });
                if !speed_history.is_empty() {
                    draw_speed_graph(ui, &speed_history);
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        if lines.is_empty() {
                            ui.weak("Ehhez a modulhoz még nem futott teszt. (Az „Összes napló” pipával minden bejegyzés látható.)");
                        }
                        for line in &lines {
                            ui.monospace(line);
                        }
                    });
            });

        // ---- középső terület
        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(&ctx.style()).stroke(panel_stroke))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_enabled_ui(!is_running, |ui| match self.active_tab {
                            ActiveTab::Optical => self.ui_optical_tab(ui, &summary),
                            ActiveTab::StorageUsb => self.ui_storage_tab(ui, &summary),
                            ActiveTab::BootCreator => self.ui_boot_tab(ui),
                            ActiveTab::CpuRamStress => self.ui_cpu_ram_tab(ui, &summary),
                            ActiveTab::SystemSensors => self.ui_system_tab(ui, &summary),
                            ActiveTab::ExpansionCards => self.ui_cards_tab(ui, &summary),
                            ActiveTab::LanNetwork => self.ui_lan_tab(ui, &summary),
                        });
                    });
            });
    }
}

fn side_rows(s: &SystemSummary) -> Vec<(&'static str, String)> {
    let mut rows = vec![
        ("Rendszer", s.os.clone()),
        ("CPU", s.cpu_line()),
        ("RAM", s.ram_line()),
    ];
    if !s.gpus.is_empty() {
        rows.push(("Videó", s.gpus.join("\n")));
    }
    if !s.disks.is_empty() {
        rows.push((
            "Háttértár",
            s.disks
                .iter()
                .map(|d| {
                    let n = if d.model.trim().is_empty() {
                        d.name.as_str()
                    } else {
                        d.model.trim()
                    };
                    format!("{} {:.0} GB {}", n, d.size_gb, d.kind)
                })
                .collect::<Vec<_>>()
                .join("\n"),
        ));
    }
    if !s.optical.is_empty() {
        rows.push(("Optikai", s.optical.join("\n")));
    }
    rows.push(("Alaplap", s.board.clone()));
    rows
}

fn draw_speed_graph(ui: &mut egui::Ui, speed_history: &[f32]) {
    let desired_size = egui::vec2(ui.available_width(), 50.0);
    let (rect, _) = ui.allocate_exact_size(desired_size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, Color32::from_rgb(20, 24, 30));
    painter.rect_stroke(rect, 4.0, stroke(1.0, Color32::from_gray(100)));
    let max_val = speed_history.iter().cloned().fold(10.0_f32, f32::max);
    let count = speed_history.len();
    if count > 1 {
        let step_x = rect.width() / (count.max(50) as f32);
        let mut points = Vec::with_capacity(count);
        for (i, &val) in speed_history.iter().enumerate() {
            let x = rect.left() + (i as f32) * step_x;
            let norm_y = (val / max_val).clamp(0.0, 1.0);
            let y = rect.bottom() - norm_y * (rect.height() - 6.0) - 3.0;
            points.push(egui::pos2(x, y));
        }
        painter.add(egui::Shape::line(
            points,
            stroke(2.0_f32, Color32::from_rgb(0, 220, 130)),
        ));
    }
}

impl AllTestsApp {
    fn summary_snapshot(&self) -> Option<SystemSummary> {
        self.summary.lock().ok().and_then(|g| g.clone())
    }

    fn system_lines(&self) -> Vec<String> {
        self.summary_snapshot()
            .map(|s| s.lines())
            .unwrap_or_default()
    }

    fn refresh_summary(&self) {
        let target = Arc::clone(&self.summary);
        thread::spawn(move || {
            let s = gather_summary();
            if let Ok(mut g) = target.lock() {
                *g = Some(s);
            }
        });
    }

    fn refresh_sensors(&mut self) {
        self.last_sensor_refresh = Some(Instant::now());
        let target = Arc::clone(&self.sensors);
        thread::spawn(move || {
            let data = (read_sensors(), read_batteries());
            if let Ok(mut g) = target.lock() {
                *g = Some(data);
            }
        });
    }

    fn start_task<F>(&self, name: &str, task: F)
    where
        F: FnOnce(Arc<Mutex<SharedState>>, Arc<AtomicBool>) + Send + 'static,
    {
        self.stop_flag.store(false, Ordering::SeqCst);
        {
            let mut s = self.state.lock().unwrap();
            s.is_running = true;
            s.progress = 0.0;
            s.speed_history.clear();
            s.status_text = format!("Folyamatban: {}", name);
            s.begin_run(self.active_tab as usize, name);
        }
        let state_clone = Arc::clone(&self.state);
        let stop_clone = Arc::clone(&self.stop_flag);
        let stop_state = Arc::clone(&self.stop_flag);
        thread::spawn(move || {
            task(Arc::clone(&state_clone), stop_clone);
            if let Ok(mut s) = state_clone.lock() {
                let stopped = stop_state.load(Ordering::SeqCst);
                s.is_running = false;
                if !stopped {
                    s.progress = 1.0;
                }
                s.status_text = if stopped { "Leállítva" } else { "Befejezve" }.to_string();
            }
        });
    }

    fn ui_optical_tab(&mut self, ui: &mut egui::Ui, sum: &Option<SystemSummary>) {
        ui.heading("Optikai Meghajtó Diagnosztika (CD / DVD / Blu-Ray)");
        ui.add_space(6.0);
        boxed(ui, "Meghajtó és beállítások", |ui| {
            ui.horizontal(|ui| {
                ui.label("Meghajtó (pl. D vagy /dev/sr0):");
                ui.text_edit_singleline(&mut self.optical_drive);
            });
            ui.horizontal(|ui| {
                ui.label("Elvárt MD5 hash (opcionális):");
                ui.text_edit_singleline(&mut self.expected_md5);
            });
            if let Some(s) = sum {
                if s.optical.is_empty() {
                    ui.label("Észlelt optikai meghajtó: nincs.");
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Észlelt optikai meghajtó:");
                        for o in &s.optical {
                            let first = o.split_whitespace().next().unwrap_or("");
                            let clickable = cfg!(not(target_os = "windows")) && !first.is_empty();
                            if clickable {
                                if ui
                                    .button(o)
                                    .on_hover_text("Kattintásra beírja a meghajtó útvonalát.")
                                    .clicked()
                                {
                                    self.optical_drive = format!("/dev/{}", first);
                                }
                            } else {
                                ui.label(o);
                            }
                        }
                    });
                }
            }
        });
        boxed(ui, "Olvasási, boot és firmware tesztek", |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Teljes Sebesség + MD5 Teszt").clicked() {
                    let raw_path = resolve_raw_device_path(&self.optical_drive);
                    let expected = self.expected_md5.trim().to_lowercase();
                    self.start_task(
                        "Optikai lemez olvasási és MD5 teszt",
                        move |state, stop| {
                            optical_read_test(&state, &stop, &raw_path, &expected);
                        },
                    );
                }
                if ui.button("Boot-szekció (0-19. szektor) Elemző").clicked() {
                    let raw_path = resolve_raw_device_path(&self.optical_drive);
                    self.start_task("Boot-szekció beolvasása", move |state, _| {
                        optical_boot_analysis(&state, &raw_path);
                    });
                }
                if ui.button("Firmware & Cache Teszt").clicked() {
                    let raw_path = resolve_raw_device_path(&self.optical_drive);
                    let drive_input = self.optical_drive.clone();
                    self.start_task("Firmware és Cache teszt", move |state, _| {
                        optical_firmware_cache_test(&state, &drive_input, &raw_path);
                    });
                }
            });
        });
        boxed(ui, "Túlírt Teszt-Image Generátor & Lemezíró", |ui| {
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.selected_disc_type, 0, "CD (~703 MB)");
                ui.radio_value(&mut self.selected_disc_type, 1, "DVD (~4.38 GB)");
                ui.radio_value(&mut self.selected_disc_type, 2, "Blu-Ray (~23.3 GB)");
                if ui.button("ISO + MD5 Generálása").clicked() {
                    let (sectors, fname, mname) = match self.selected_disc_type {
                        0 => (
                            CD_OVERBURN_SECTORS,
                            "CD_Overburn_Test.iso",
                            "CD_Ellenorzes.md5",
                        ),
                        1 => (
                            DVD_OVERBURN_SECTORS,
                            "DVD_Overburn_Test.iso",
                            "DVD_Ellenorzes.md5",
                        ),
                        _ => (
                            BD_OVERBURN_SECTORS,
                            "BD_Overburn_Test.iso",
                            "BD_Ellenorzes.md5",
                        ),
                    };
                    self.start_task("Túlírt teszt-image generálása", move |state, stop| {
                        generate_overburn_image(&state, &stop, sectors, fname, mname);
                    });
                }
            });
            ui.horizontal(|ui| {
                ui.label("Kiírandó ISO fájl:");
                ui.text_edit_singleline(&mut self.iso_to_burn);
                if ui.button("Kiírás lemezre").clicked() {
                    let iso = self.iso_to_burn.trim().to_string();
                    let drive = self.optical_drive.clone();
                    self.start_task("Lemez írása", move |state, _| {
                        burn_image(&state, &iso, &drive);
                    });
                }
            });
        });
    }

    fn ui_storage_tab(&mut self, ui: &mut egui::Ui, sum: &Option<SystemSummary>) {
        ui.heading("HDD / SSD / Flash Kártya & USB Port");
        ui.add_space(6.0);
        boxed(ui, "Észlelt háttértárak", |ui| match sum {
            Some(s) => disks_table(ui, "storage_disks", &s.disks),
            None => {
                ui.label("Lekérdezés folyamatban…");
            }
        });
        boxed(ui, "S.M.A.R.T. / NVMe egészségi állapot", |ui| {
            ui.label("Hőmérséklet, üzemóra, hibás szektorok, kopás. Linuxon/macOS-en a smartctl kell hozzá (sudo-val futtatva), Windowson rendszergazdai jog.");
            if ui.button("S.M.A.R.T. állapot lekérdezése").clicked() {
                self.start_task("S.M.A.R.T. / NVMe állapot", move |state, _| {
                    smart_check(&state);
                });
            }
        });
        boxed(
            ui,
            "Sebességmérés (128 MB írás / flush / olvasás)",
            |ui| {
                ui.horizontal(|ui| {
                    ui.label("Tesztelendő meghajtó / mappa:");
                    ui.text_edit_singleline(&mut self.storage_target);
                });
                if ui.button("Teszt indítása").clicked() {
                    let target = self.storage_target.clone();
                    self.start_task("Háttértár és USB sebességmérés", move |state, _| {
                        storage_benchmark(&state, &target);
                    });
                }
            },
        );
    }

    fn ui_boot_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("Bootolható Pendrive / HDD / SSD Készítő (Rufus mód)");
        ui.add_space(6.0);
        boxed(ui, "Cél eszköz", |ui| {
            ui.horizontal(|ui| {
                ui.label("Cél meghajtó (pl. E:\\ vagy /mnt/usb):");
                ui.text_edit_singleline(&mut self.boot_target);
            });
            ui.label("A cél legyen FAT32 formátumú. A program létrehozza az EFI/BOOT és boot/ mappákat, letölti a Memtest86+-t, és GRUB menüt készít.");
        });
        boxed(ui, "Telepítés", |ui| {
            if ui.button("Boot Menü + Memtest86+ Telepítése").clicked() {
                let target = self.boot_target.clone();
                self.start_task("Bootolható eszköz előkészítése", move |state, _| {
                    create_boot_media(&state, &target);
                });
            }
        });
    }

    fn ui_cpu_ram_tab(&mut self, ui: &mut egui::Ui, sum: &Option<SystemSummary>) {
        ui.heading("RAM & CPU Terhelési Stabilitási Teszt");
        ui.add_space(6.0);
        boxed(ui, "Processzor és memória", |ui| match sum {
            Some(s) => {
                let mut rows = vec![
                    ("Processzor", s.cpu_model.clone()),
                    (
                        "Magok / szálak",
                        format!(
                            "{} fizikai mag, {} logikai szál{}",
                            s.cores.map(|c| c.to_string()).unwrap_or_else(|| "?".into()),
                            s.threads,
                            s.sockets
                                .map(|x| format!(", {} foglalat", x))
                                .unwrap_or_default()
                        ),
                    ),
                ];
                if let Some(g) = s.max_ghz {
                    rows.push(("Max. órajel", format!("{:.2} GHz", g)));
                }
                rows.push(("Memória", s.ram_line()));
                if s.swap_total_mb > 0 {
                    rows.push(("Swap", format!("{:.1} GB", s.swap_total_mb as f64 / 1024.0)));
                }
                kv_grid(ui, "cpu_ram_info", &rows);
            }
            None => {
                ui.label("Lekérdezés folyamatban…");
            }
        });
        boxed(ui, "RAM bit-minta teszt", |ui| {
            ui.horizontal(|ui| {
                ui.label("Tesztelendő RAM méret (MB):");
                ui.add(egui::Slider::new(&mut self.ram_test_mb, 64..=4096));
                if ui.button("RAM Minta-Teszt Indítása").clicked() {
                    let mb = self.ram_test_mb;
                    self.start_task("RAM bit-minta teszt", move |state, stop| {
                        let st = Arc::clone(&state);
                        match ram_pattern_test(mb, &stop, |p| {
                            if let Ok(mut s) = st.lock() {
                                s.progress = p;
                            }
                        }) {
                            Ok(errors) => log_msg(
                                &state,
                                format!("RAM TESZT KÉSZ ({} MB) | Hibák: {}", mb, errors),
                            ),
                            Err(e) => log_msg(&state, format!("RAM TESZT HIBA: {}", e)),
                        }
                    });
                }
            });
        });
        boxed(ui, "CPU / FPU terhelés", |ui| {
            ui.horizontal(|ui| {
                ui.label("CPU terhelés időtartama (mp):");
                ui.add(egui::Slider::new(&mut self.cpu_test_seconds, 5..=120));
                if ui.button("Többmagos CPU/FPU Stressz Teszt").clicked() {
                    let secs = self.cpu_test_seconds;
                    self.start_task("Többmagos CPU/FPU terhelés", move |state, stop| {
                        cpu_stress_test(&state, &stop, secs);
                    });
                }
            });
        });
    }

    fn ui_system_tab(&mut self, ui: &mut egui::Ui, sum: &Option<SystemSummary>) {
        ui.heading("Alaplap, BIOS, CPU, RAM és Szenzorok");
        ui.add_space(6.0);
        boxed(ui, "Gépadatok", |ui| match sum {
            Some(s) => kv_grid(ui, "system_summary", &summary_rows(s)),
            None => {
                ui.label("Lekérdezés folyamatban…");
            }
        });
        if let Some(s) = sum {
            boxed(ui, "Háttértárak", |ui| {
                disks_table(ui, "system_disks", &s.disks)
            });
        }
        let data = self.sensors.lock().ok().and_then(|g| g.clone());
        boxed(
            ui,
            "Szenzorok (hőmérséklet, ventilátor, feszültség)",
            |ui| {
                ui.horizontal(|ui| {
                    if ui.button("↻ Frissítés").clicked() {
                        self.refresh_sensors();
                    }
                    ui.checkbox(&mut self.auto_sensors, "Automatikus frissítés (2 mp)");
                });
                match &data {
                    None => {
                        ui.label("Beolvasás…");
                    }
                    Some((list, _)) if list.is_empty() => {
                        ui.label("Nincs olvasható szenzor.");
                        ui.weak(sensor_support_note());
                    }
                    Some((list, _)) => {
                        egui::Grid::new("sensors_grid")
                            .num_columns(3)
                            .spacing([18.0, 3.0])
                            .striped(true)
                            .show(ui, |ui| {
                                for h in ["Lapka", "Szenzor", "Érték"] {
                                    ui.label(RichText::new(h).strong());
                                }
                                ui.end_row();
                                for r in list {
                                    ui.label(&r.chip);
                                    ui.label(&r.label);
                                    let text = match r.kind {
                                        SensorKind::Voltage | SensorKind::Power => {
                                            format!("{:.2} {}", r.value, r.unit)
                                        }
                                        SensorKind::Fan => format!("{:.0} {}", r.value, r.unit),
                                        SensorKind::Temp => format!("{:.1} {}", r.value, r.unit),
                                    };
                                    let color = if r.kind == SensorKind::Temp && r.value >= 85.0 {
                                        Some(Color32::from_rgb(235, 70, 70))
                                    } else if r.kind == SensorKind::Temp && r.value >= 70.0 {
                                        Some(Color32::from_rgb(235, 160, 50))
                                    } else {
                                        None
                                    };
                                    match color {
                                        Some(c) => ui.label(RichText::new(text).color(c).strong()),
                                        None => ui.label(text),
                                    };
                                    ui.end_row();
                                }
                            });
                    }
                }
            },
        );
        if let Some((_, bats)) = &data {
            if !bats.is_empty() {
                boxed(ui, "Akkumulátor", |ui| {
                    for b in bats {
                        let rows = vec![
                            ("Eszköz", b.name.clone()),
                            ("Állapot", b.status.clone()),
                            (
                                "Töltöttség",
                                b.capacity_pct
                                    .map(|c| format!("{}%", c))
                                    .unwrap_or_else(|| "n/a".into()),
                            ),
                            (
                                "Elhasználódás",
                                b.wear_pct
                                    .map(|w| format!("{:.1}%", w))
                                    .unwrap_or_else(|| "n/a".into()),
                            ),
                            (
                                "Ciklusszám",
                                b.cycles
                                    .map(|c| c.to_string())
                                    .unwrap_or_else(|| "n/a".into()),
                            ),
                        ];
                        kv_grid(ui, &format!("bat_{}", b.name), &rows);
                    }
                });
            }
        }
        boxed(ui, "Részletes kiolvasás (napló)", |ui| {
            if ui.button("Hardver és Szenzor Adatok Kiolvasása").clicked() {
                self.start_task("Rendszer és szenzor lekérdezés", move |state, _| {
                    log_msg(&state, system_info_text().trim().to_string());
                });
            }
        });
    }

    fn ui_cards_tab(&mut self, ui: &mut egui::Ui, sum: &Option<SystemSummary>) {
        ui.heading("Bővítőkártyák és Alaplapi Portok Diagnosztikája");
        ui.add_space(6.0);
        boxed(ui, "1. Felderítés", |ui| {
            ui.label("Először kérdezd le a hardvereket: ami nem létezik a gépben, annak a tesztgombja inaktív marad.");
            if ui
                .button("Bővítőkártyák és Portok Lekérdezése (Scan)")
                .clicked()
            {
                self.start_task("Bővítőkártyák felderítése", move |state, _| {
                    let avail = detect_expansion_cards();
                    log_msg(
                        &state,
                        format!(
                            "LPT: {} | COM: {} | SATA/SAS/M.2: {} | Optikai NIC: {}",
                            avail.has_lpt,
                            avail.has_com,
                            avail.has_sata_sas_m2,
                            avail.has_optical_nic
                        ),
                    );
                    for d in &avail.details {
                        log_msg(&state, format!("  -> {}", d));
                    }
                    if let Ok(mut s) = state.lock() {
                        s.cards = avail;
                    }
                });
            }
        });
        let cards = self
            .state
            .lock()
            .map(|s| s.cards.clone())
            .unwrap_or_default();
        boxed(ui, "2. Állapot-lekérdezések", |ui| {
            if !cards.scanned {
                ui.label("Még nem történt felderítés – kattints a Scan gombra.");
            }
            let tests = [
                (cards.has_lpt, "LPT Port Teszt", CardTest::Lpt),
                (cards.has_com, "COM (Soros) Port Teszt", CardTest::Com),
                (
                    cards.has_sata_sas_m2,
                    "SATA / SAS / M.2 Vezérlő Teszt",
                    CardTest::Storage,
                ),
                (
                    cards.has_optical_nic,
                    "Optikai Hálózati Kártya Teszt",
                    CardTest::OpticalNic,
                ),
            ];
            ui.horizontal_wrapped(|ui| {
                for (enabled, label, kind) in tests {
                    if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                        self.start_task(label, move |state, _| run_card_test(&state, kind));
                    }
                }
            });
            for d in &cards.details {
                ui.label(format!("• {}", d));
            }
        });
        if let Some(s) = sum {
            boxed(ui, "Hálózati kártyák", |ui| {
                nics_table(ui, "cards_nics", &s.nics)
            });
            boxed(ui, "Videókártya(k)", |ui| {
                if s.gpus.is_empty() {
                    ui.label("Nem található.");
                }
                for g in &s.gpus {
                    ui.label(g);
                }
            });
        }
    }

    fn ui_lan_tab(&mut self, ui: &mut egui::Ui, sum: &Option<SystemSummary>) {
        ui.heading("LAN Sebességmérő (2 Gép Oda-Vissza) & Port/Tűzfal Teszt");
        ui.add_space(6.0);
        boxed(ui, "Ez a gép a hálózaton", |ui| {
            match local_ip() {
                Some(ip) => ui.label(format!("Helyi IP-cím: {}", ip)),
                None => ui.label("Helyi IP-cím: nem állapítható meg (nincs hálózat?)"),
            };
            if let Some(s) = sum {
                nics_table(ui, "lan_nics", &s.nics);
            }
        });
        boxed(ui, "Sebességmérés (két gép között)", |ui| {
            if ui
                .button("1. SZERVER MÓD Indítása (Várakozás a másik gépre)")
                .clicked()
            {
                self.start_task("LAN Sebességmérő Szerver", move |state, stop| {
                    lan_server(&state, &stop);
                });
            }
            ui.horizontal(|ui| {
                ui.label("Szerver IP (üres = Auto-keresés):");
                ui.text_edit_singleline(&mut self.lan_target_ip);
                if ui.button("2. KLIENS MÓD (Oda-Vissza Teszt)").clicked() {
                    let manual_ip = self.lan_target_ip.trim().to_string();
                    self.start_task("LAN Kliens Sebességmérés", move |state, _| {
                        lan_client(&state, &manual_ip);
                    });
                }
            });
        });
        boxed(ui, "Port & Tűzfal ellenőrzés", |ui| {
            ui.horizontal(|ui| {
                ui.label("Port & Tűzfal célpont (IP):");
                ui.text_edit_singleline(&mut self.port_scan_host);
                if ui.button("Portok & Tűzfal Ellenőrzése").clicked() {
                    let host = self.port_scan_host.trim().to_string();
                    self.start_task("Port és Tűzfal diagnosztika", move |state, _| {
                        port_scan(&state, &host);
                    });
                }
            });
        });
    }
}
