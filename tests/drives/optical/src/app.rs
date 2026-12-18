use crate::base::report::*;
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
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(PartialEq, Clone, Copy)]
pub enum ActiveTab {
    Optical,
    StorageUsb,
    BootCreator,
    CpuRamStress,
    SystemSensors,
    ExpansionCards,
    LanNetwork,
}

pub struct AllTestsApp {
    pub active_tab: ActiveTab,
    pub dark_mode: bool,
    pub state: Arc<Mutex<SharedState>>,
    pub stop_flag: Arc<AtomicBool>,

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

        Self {
            active_tab: ActiveTab::Optical,
            dark_mode: true,
            state: Arc::new(Mutex::new(SharedState::default())),
            stop_flag: Arc::new(AtomicBool::new(false)),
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
        }
    }
}

impl eframe::App for AllTestsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.dark_mode {
            ctx.set_visuals(egui::Visuals::dark());
        } else {
            ctx.set_visuals(egui::Visuals::light());
        }
        let is_running = self.state.lock().map(|s| s.is_running).unwrap_or(false);
        if is_running {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(format!(
                    "All Tests Informatical Pieces (a_t_i) v{}",
                    APP_VERSION
                ));
                ui.separator();
                if ui.button("Mentés: .MD").clicked() {
                    let logs = self.state.lock().unwrap().logs.clone();
                    match export_report(&logs, "md") {
                        Ok(f) => log_msg(&self.state, format!("[EXPORT] Riport elmentve: {}", f)),
                        Err(e) => log_msg(&self.state, format!("[HIBA] Mentés sikertelen: {}", e)),
                    }
                }
                if ui.button("Mentés: .JSON").clicked() {
                    let logs = self.state.lock().unwrap().logs.clone();
                    match export_report(&logs, "json") {
                        Ok(f) => log_msg(&self.state, format!("[EXPORT] Riport elmentve: {}", f)),
                        Err(e) => log_msg(&self.state, format!("[HIBA] Mentés sikertelen: {}", e)),
                    }
                }
                if ui.button("Mentés: .TXT").clicked() {
                    let logs = self.state.lock().unwrap().logs.clone();
                    match export_report(&logs, "txt") {
                        Ok(f) => log_msg(&self.state, format!("[EXPORT] Riport elmentve: {}", f)),
                        Err(e) => log_msg(&self.state, format!("[HIBA] Mentés sikertelen: {}", e)),
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let theme_btn = if self.dark_mode {
                        "Világos mód"
                    } else {
                        "Dark Skin"
                    };
                    if ui.button(theme_btn).clicked() {
                        self.dark_mode = !self.dark_mode;
                    }
                    if is_running && ui.button("LEÁLLÍTÁS").clicked() {
                        self.stop_flag.store(true, Ordering::SeqCst);
                    }
                });
            });
        });
        egui::SidePanel::left("side_panel")
            .min_width(220.0)
            .show(ctx, |ui| {
                ui.add_space(8.0);
                ui.label("DIAGNOSZTIKAI MODULOK");
                ui.separator();
                ui.selectable_value(
                    &mut self.active_tab,
                    ActiveTab::Optical,
                    "1. Optikai Meghajtó (CD/DVD/BD)",
                );
                ui.selectable_value(
                    &mut self.active_tab,
                    ActiveTab::StorageUsb,
                    "2. HDD / SSD / Flash & USB",
                );
                ui.selectable_value(
                    &mut self.active_tab,
                    ActiveTab::BootCreator,
                    "3. Boot Pendrive (Memtest86+)",
                );
                ui.selectable_value(
                    &mut self.active_tab,
                    ActiveTab::CpuRamStress,
                    "4. CPU & RAM Stabilitási Teszt",
                );
                ui.selectable_value(
                    &mut self.active_tab,
                    ActiveTab::SystemSensors,
                    "5. Alaplap, BIOS & Szenzorok",
                );
                ui.selectable_value(
                    &mut self.active_tab,
                    ActiveTab::ExpansionCards,
                    "6. Bővítőkártyák & Portok",
                );
                ui.selectable_value(
                    &mut self.active_tab,
                    ActiveTab::LanNetwork,
                    "7. LAN Sebesség & Tűzfal Teszt",
                );
                ui.add_space(16.0);
                ui.separator();
                if ui.button("Napló törlése").clicked() {
                    if let Ok(mut s) = self.state.lock() {
                        s.logs.clear();
                        s.speed_history.clear();
                        s.progress = 0.0;
                        s.status_text = "Napló törölve.".to_string();
                    }
                }
            });
        egui::TopBottomPanel::bottom("bottom_panel")
            .min_height(210.0)
            .show(ctx, |ui| {
                let (status_text, progress, speed_history, logs) = {
                    let s = self.state.lock().unwrap();
                    (
                        s.status_text.clone(),
                        s.progress,
                        s.speed_history.clone(),
                        s.logs.clone(),
                    )
                };
                ui.horizontal(|ui| {
                    ui.label(format!("Állapot: {}", status_text));
                    ui.add(egui::ProgressBar::new(progress).show_percentage());
                });
                if !speed_history.is_empty() {
                    let desired_size = egui::vec2(ui.available_width(), 50.0);
                    let (rect, _) = ui.allocate_exact_size(desired_size, egui::Sense::hover());
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(20, 24, 30));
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
                            egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(0, 220, 130)),
                        ));
                    }
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for line in &logs {
                            ui.monospace(line);
                        }
                    });
            });
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_enabled_ui(!is_running, |ui| match self.active_tab {
                ActiveTab::Optical => self.ui_optical_tab(ui),
                ActiveTab::StorageUsb => self.ui_storage_tab(ui),
                ActiveTab::BootCreator => self.ui_boot_tab(ui),
                ActiveTab::CpuRamStress => self.ui_cpu_ram_tab(ui),
                ActiveTab::SystemSensors => self.ui_system_tab(ui),
                ActiveTab::ExpansionCards => self.ui_cards_tab(ui),
                ActiveTab::LanNetwork => self.ui_lan_tab(ui),
            });
        });
    }
}

impl AllTestsApp {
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
            s.logs.push(format!("\n>>> INDÍTÁS: {} <<<", name));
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
    fn ui_optical_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("Optikai Meghajtó Diagnosztika (CD / DVD / Blu-Ray)");
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Meghajtó (pl. D vagy /dev/sr0):");
            ui.text_edit_singleline(&mut self.optical_drive);
        });
        ui.horizontal(|ui| {
            ui.label("Elvárt MD5 hash (opcionális):");
            ui.text_edit_singleline(&mut self.expected_md5);
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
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
        ui.add_space(12.0);
        ui.separator();
        ui.heading("Túlírt Teszt-Image Generátor & Lemezíró");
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
    }

    fn ui_storage_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("HDD / SSD / Flash Kártya & USB Port Sebességmérő");
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Tesztelendő meghajtó / mappa:");
            ui.text_edit_singleline(&mut self.storage_target);
        });
        if ui
            .button("128 MB Írás / Cache-Flush / Olvasás Teszt Indítása")
            .clicked()
        {
            let target = self.storage_target.clone();
            self.start_task("Háttértár és USB sebességmérés", move |state, _| {
                storage_benchmark(&state, &target);
            });
        }
    }

    fn ui_boot_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("Bootolható Pendrive / HDD / SSD Készítő (Rufus mód)");
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Cél meghajtó (pl. E:\\ vagy /mnt/usb):");
            ui.text_edit_singleline(&mut self.boot_target);
        });
        ui.label("A cél legyen FAT32 formátumú. A teszt létrehozza az EFI/BOOT és boot/ mappákat, letölti a Memtest86+-t, és GRUB menüt készít.");
        if ui.button("Boot Menü + Memtest86+ Telepítése").clicked() {
            let target = self.boot_target.clone();
            self.start_task("Bootolható eszköz előkészítése", move |state, _| {
                create_boot_media(&state, &target);
            });
        }
    }

    fn ui_cpu_ram_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("RAM & CPU Terhelési Stabilitási Teszt");
        ui.separator();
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
        ui.add_space(12.0);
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
    }
    fn ui_system_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("Alaplap, BIOS, CPU, RAM és Szenzorok");
        ui.separator();
        if ui.button("Hardver és Szenzor Adatok Kiolvasása").clicked() {
            self.start_task("Rendszer és szenzor lekérdezés", move |state, _| {
                log_msg(&state, system_info_text().trim().to_string());
            });
        }
    }
    fn ui_cards_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("Bővítőkártyák és Alaplapi Portok Diagnosztikája");
        ui.label("Először kérdezd le a hardvereket: ami nem létezik a gépben, annak a tesztgombja inaktív marad.");
        ui.separator();
        if ui
            .button("1. Bővítőkártyák és Portok Lekérdezése (Scan)")
            .clicked()
        {
            self.start_task("Bővítőkártyák felderítése", move |state, _| {
                let avail = detect_expansion_cards();
                log_msg(
                    &state,
                    format!(
                        "LPT: {} | COM: {} | SATA/SAS/M.2: {} | Optikai NIC: {}",
                        avail.has_lpt, avail.has_com, avail.has_sata_sas_m2, avail.has_optical_nic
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
        ui.add_space(10.0);
        let cards = self
            .state
            .lock()
            .map(|s| s.cards.clone())
            .unwrap_or_default();
        if !cards.scanned {
            ui.label("Még nem történt felderítés – kattints az 1. gombra.");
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
        ui.horizontal(|ui| {
            for (enabled, label, kind) in tests {
                if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                    self.start_task(label, move |state, _| run_card_test(&state, kind));
                }
            }
        });
    }

    fn ui_lan_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("LAN Sebességmérő (2 Gép Oda-Vissza) & Port/Tűzfal Teszt");
        ui.separator();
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
        ui.add_space(8.0);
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
    }
}
