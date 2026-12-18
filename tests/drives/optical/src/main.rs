#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const SECTOR_SIZE: usize = 2048;
const CD_OVERBURN_SECTORS: u64 = 360_300;
const DVD_OVERBURN_SECTORS: u64 = 2_295_500;
const BD_OVERBURN_SECTORS: u64 = 12_219_800;

const DISCOVERY_PORT: u16 = 45678;
const BENCH_PORT: u16 = 45679;

#[derive(PartialEq, Clone, Copy)]
enum ActiveTab {
    Optical,
    StorageUsb,
    BootCreator,
    CpuRamStress,
    SystemSensors,
    LanNetwork,
}

struct SharedState {
    logs: Vec<String>,
    speed_history: Vec<f32>,
    is_running: bool,
    progress: f32,
    status_text: String,
}

impl Default for SharedState {
    fn default() -> Self {
        Self {
            logs: vec!["All Tests Informatical Pieces v0.4.0 elindítva. Válassz modult a bal oldalon!".to_string()],
            speed_history: Vec::new(),
            is_running: false,
            progress: 0.0,
            status_text: "Készenlétben".to_string(),
        }
    }
}

struct AllTestsApp {
    active_tab: ActiveTab,
    dark_mode: bool,
    state: Arc<Mutex<SharedState>>,
    stop_flag: Arc<AtomicBool>,

    // Optikai meghajtó mezők
    optical_drive: String,
    expected_md5: String,
    iso_to_burn: String,
    selected_disc_type: usize,

    // Háttértár & USB mezők
    storage_target: String,

    // Boot készítő mezők
    boot_target: String,

    // CPU & RAM teszt mezők
    ram_test_mb: usize,
    cpu_test_seconds: u64,

    // Hálózat mezők
    lan_target_ip: String,
    port_scan_host: String,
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
            dark_mode: true, // Alapértelmezett Dark Skin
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

fn log_msg(state: &Arc<Mutex<SharedState>>, msg: impl Into<String>) {
    if let Ok(mut s) = state.lock() {
        s.logs.push(msg.into());
        if s.logs.len() > 300 {
            s.logs.remove(0);
        }
    }
}

fn resolve_raw_device_path(input: &str) -> String {
    let trimmed = input.trim();
    if cfg!(target_os = "windows") {
        let drive = trimmed.replace(":", "").replace("\\", "").to_uppercase();
        format!(r"\\.\{}:", drive)
    } else if trimmed.starts_with("/dev/") {
        trimmed.to_string()
    } else {
        format!("/dev/{}", trimmed)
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

        // Felső fejléc sáv
        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("All Tests Informatical Pieces v0.4.0");
                ui.separator();
                let os_label = if cfg!(target_os = "windows") {
                    "Windows"
                } else if cfg!(target_os = "macos") {
                    "macOS"
                } else {
                    "Linux"
                };
                ui.label(format!("Platform: {}", os_label));

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let theme_btn = if self.dark_mode { "Világos mód" } else { "Dark Skin (Sötét)" };
                    if ui.button(theme_btn).clicked() {
                        self.dark_mode = !self.dark_mode;
                    }
                    if is_running {
                        if ui.button("TESZT LEÁLLÍTÁSA").clicked() {
                            self.stop_flag.store(true, Ordering::SeqCst);
                        }
                    }
                });
            });
        });

        // Bal oldali modulválasztó menü
        egui::SidePanel::left("side_panel").min_width(210.0).show(ctx, |ui| {
            ui.add_space(8.0);
            ui.label("DIAGNOSZTIKAI MODULOK");
            ui.separator();

            ui.selectable_value(&mut self.active_tab, ActiveTab::Optical, "1. Optikai Meghajtó (CD/DVD/BD)");
            ui.selectable_value(&mut self.active_tab, ActiveTab::StorageUsb, "2. HDD / SSD / Flash & USB");
            ui.selectable_value(&mut self.active_tab, ActiveTab::BootCreator, "3. Boot Pendrive (Memtest86+)");
            ui.selectable_value(&mut self.active_tab, ActiveTab::CpuRamStress, "4. CPU & RAM Stabilitási Teszt");
            ui.selectable_value(&mut self.active_tab, ActiveTab::SystemSensors, "5. Alaplap, BIOS & Szenzorok");
            ui.selectable_value(&mut self.active_tab, ActiveTab::LanNetwork, "6. LAN Sebesség & Tűzfal Teszt");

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

        // Alsó napló és élő grafikon panel
        egui::TopBottomPanel::bottom("bottom_panel").min_height(210.0).show(ctx, |ui| {
            let (status_text, progress, speed_history, logs) = {
                let s = self.state.lock().unwrap();
                (s.status_text.clone(), s.progress, s.speed_history.clone(), s.logs.clone())
            };

            ui.horizontal(|ui| {
                ui.label(format!("Állapot: {}", status_text));
                ui.add(egui::ProgressBar::new(progress).show_percentage());
            });

            // Élő sebességgrafikon rajzolása (Nero Speed Test stílus)
            if !speed_history.is_empty() {
                ui.label("Élő sebességgörbe (MB/s):");
                let desired_size = egui::vec2(ui.available_width(), 55.0);
                let (rect, _response) = ui.allocate_exact_size(desired_size, egui::Sense::hover());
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
                        egui::Stroke::new(2.0, egui::Color32::from_rgb(0, 220, 130)),
                    ));
                }
            }

            ui.separator();
            egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                for line in &logs {
                    ui.monospace(line);
                }
            });
        });

        // Központi munkaterület
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_enabled_ui(!is_running, |ui| {
                match self.active_tab {
                    ActiveTab::Optical => self.ui_optical_tab(ui),
                    ActiveTab::StorageUsb => self.ui_storage_tab(ui),
                    ActiveTab::BootCreator => self.ui_boot_tab(ui),
                    ActiveTab::CpuRamStress => self.ui_cpu_ram_tab(ui),
                    ActiveTab::SystemSensors => self.ui_system_tab(ui),
                    ActiveTab::LanNetwork => self.ui_lan_tab(ui),
                }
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

        thread::spawn(move || {
            task(Arc::clone(&state_clone), stop_clone);
            if let Ok(mut s) = state_clone.lock() {
                s.is_running = false;
                s.progress = 1.0;
                s.status_text = "Befejezve".to_string();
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
                self.start_task("Optikai lemez olvasási és MD5 teszt", move |state, stop| {
                    let mut device = match OpenOptions::new().read(true).open(&raw_path) {
                        Ok(f) => f,
                        Err(e) => {
                            log_msg(&state, format!("HIBA: Nem nyitható meg ({}) - Futtasd Rendszergazdaként!", e));
                            return;
                        }
                    };

                    let mut context = md5::Context::new();
                    let mut buffer = vec![0u8; 64 * SECTOR_SIZE];
                    let total_start = Instant::now();
                    let mut win_start = Instant::now();
                    let mut win_bytes = 0u64;
                    let mut total_bytes = 0u64;
                    let mut errors = 0u32;

                    loop {
                        if stop.load(Ordering::SeqCst) {
                            log_msg(&state, "Teszt megszakítva a felhasználó által.");
                            break;
                        }
                        match device.read(&mut buffer) {
                            Ok(0) => break,
                            Ok(n) => {
                                context.consume(&buffer[..n]);
                                total_bytes += n as u64;
                                win_bytes += n as u64;
                                let elapsed = win_start.elapsed().as_secs_f64();
                                if elapsed >= 0.4 {
                                    let speed = ((win_bytes as f64 / (1024.0 * 1024.0)) / elapsed) as f32;
                                    if let Ok(mut s) = state.lock() {
                                        s.speed_history.push(speed);
                                        if s.speed_history.len() > 120 {
                                            s.speed_history.remove(0);
                                        }
                                        s.status_text = format!("Olvasva: {:.1} MB | Sebesség: {:.2} MB/s", total_bytes as f64 / 1048576.0, speed);
                                    }
                                    win_start = Instant::now();
                                    win_bytes = 0;
                                }
                            }
                            Err(e) => {
                                errors += 1;
                                log_msg(&state, format!("OLVASÁSI HIBA {} MB-nál: {}", total_bytes / 1048576, e));
                                if device.seek(SeekFrom::Current(SECTOR_SIZE as i64)).is_err() {
                                    break;
                                }
                            }
                        }
                    }

                    let calc_md5 = format!("{:x}", context.compute());
                    let secs = total_start.elapsed().as_secs_f64();
                    let avg = if secs > 0.0 { (total_bytes as f64 / 1048576.0) / secs } else { 0.0 };
                    log_msg(&state, format!("KÉSZ: {:.2} MB | Átlag: {:.2} MB/s | Hibák: {} | MD5: {}", total_bytes as f64 / 1048576.0, avg, errors, calc_md5));
                    if !expected.is_empty() {
                        if calc_md5 == expected {
                            log_msg(&state, "[SIKER] Az MD5 hash bitpontosan megegyezik!");
                        } else {
                            log_msg(&state, "[HIBA] Az MD5 hash NEM egyezik!");
                        }
                    }
                });
            }

            if ui.button("Boot-szekció (0-19. szektor) Elemző").clicked() {
                let raw_path = resolve_raw_device_path(&self.optical_drive);
                self.start_task("Boot-szekció beolvasása", move |state, _| {
                    let mut device = match OpenOptions::new().read(true).open(&raw_path) {
                        Ok(f) => f,
                        Err(e) => {
                            log_msg(&state, format!("HIBA: {}", e));
                            return;
                        }
                    };
                    let mut boot_area = vec![0u8; 20 * SECTOR_SIZE];
                    match device.read_exact(&mut boot_area) {
                        Ok(_) => {
                            let md5_str = format!("{:x}", md5::compute(&boot_area));
                            let mbr = boot_area[510] == 0x55 && boot_area[511] == 0xAA;
                            let iso = &boot_area[16 * SECTOR_SIZE + 1..16 * SECTOR_SIZE + 6] == b"CD001";
                            let el_torito = boot_area[17 * SECTOR_SIZE] == 0
                                && &boot_area[17 * SECTOR_SIZE + 7..17 * SECTOR_SIZE + 30] == b"EL TORITO SPECIFICATION";
                            log_msg(&state, format!("Boot MD5: {} | MBR (55 AA): {} | ISO9660: {} | El Torito Boot: {}", md5_str, mbr, iso, el_torito));
                        }
                        Err(e) => log_msg(&state, format!("Boot olvasási hiba: {}", e)),
                    }
                });
            }

            if ui.button("Firmware & Cache Teszt").clicked() {
                let raw_path = resolve_raw_device_path(&self.optical_drive);
                let drive_input = self.optical_drive.clone();
                self.start_task("Firmware és Cache teszt", move |state, _| {
                    if cfg!(target_os = "windows") {
                        let d = drive_input.replace(":", "").to_uppercase();
                        let ps = format!("Get-CimInstance Win32_CDROMDrive | Where-Object {{ $_.Drive -eq '{}:' }} | Select-Object Name, PNPDeviceID | Format-List", d);
                        if let Ok(o) = Command::new("powershell").args(&["-NoProfile", "-Command", &ps]).output() {
                            log_msg(&state, String::from_utf8_lossy(&o.stdout).trim().to_string());
                        }
                    }
                    let mut device = match OpenOptions::new().read(true).open(&raw_path) {
                        Ok(f) => f,
                        Err(e) => {
                            log_msg(&state, format!("HIBA: {}", e));
                            return;
                        }
                    };
                    for kb in [64usize, 512, 1024, 2048, 4096] {
                        let mut buf = vec![0u8; kb * 1024];
                        if device.seek(SeekFrom::Start(16 * SECTOR_SIZE as u64)).is_ok() && device.read_exact(&mut buf).is_ok() {
                            let _ = device.seek(SeekFrom::Start(16 * SECTOR_SIZE as u64));
                            let st = Instant::now();
                            if device.read_exact(&mut buf).is_ok() {
                                let spd = (kb as f64 / 1024.0) / st.elapsed().as_secs_f64();
                                log_msg(&state, format!("Blokk: {:>4} KB -> Cache olvasási sebesség: {:.2} MB/s", kb, spd));
                            }
                        }
                    }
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
                let dtype = self.selected_disc_type;
                self.start_task("Túlírt teszt-image generálása", move |state, stop| {
                    let (sectors, fname, mname) = match dtype {
                        0 => (CD_OVERBURN_SECTORS, "CD_Overburn_Test.iso", "CD_Ellenorzes.md5"),
                        1 => (DVD_OVERBURN_SECTORS, "DVD_Overburn_Test.iso", "DVD_Ellenorzes.md5"),
                        _ => (BD_OVERBURN_SECTORS, "BD_Overburn_Test.iso", "BD_Ellenorzes.md5"),
                    };
                    let mut file = match File::create(fname) {
                        Ok(f) => f,
                        Err(e) => {
                            log_msg(&state, format!("Fájl létrehozási hiba: {}", e));
                            return;
                        }
                    };
                    let mut ctx = md5::Context::new();
                    let chunk_sec = 512u64;
                    let mut buf = vec![0u8; (chunk_sec as usize) * SECTOR_SIZE];
                    for s in 0..chunk_sec {
                        let off = (s as usize) * SECTOR_SIZE;
                        buf[off..off + 8].copy_from_slice(b"ALLTESTS");
                        for i in 8..SECTOR_SIZE {
                            buf[off + i] = ((i ^ (s as usize)) & 0xFF) as u8;
                        }
                    }
                    let mut written = 0u64;
                    while written < sectors {
                        if stop.load(Ordering::SeqCst) {
                            return;
                        }
                        let w = (sectors - written).min(chunk_sec);
                        let slice = &buf[..(w as usize) * SECTOR_SIZE];
                        let _ = file.write_all(slice);
                        ctx.consume(slice);
                        written += w;
                        if let Ok(mut s) = state.lock() {
                            s.progress = written as f32 / sectors as f32;
                        }
                    }
                    let hash = format!("{:x}", ctx.compute());
                    let _ = fs::write(mname, format!("{} *{}\n", hash, fname));
                    log_msg(&state, format!("KÉSZ: {} | MD5: {} (mentve: {})", fname, hash, mname));
                });
            }
        });

        ui.horizontal(|ui| {
            ui.label("Kiírandó ISO fájl:");
            ui.text_edit_singleline(&mut self.iso_to_burn);
            if ui.button("Kiírás lemezre").clicked() {
                let iso = self.iso_to_burn.clone();
                let drv = self.optical_drive.replace(":", "").to_uppercase();
                self.start_task("Lemez írása", move |state, _| {
                    if cfg!(target_os = "windows") {
                        let ps = format!(
                            "$iso = Resolve-Path '{}'; $rec = New-Object -ComObject IMAPI2.MsftDiscRecorder2; $dm = New-Object -ComObject IMAPI2.MsftDiscMaster2; foreach ($id in $dm) {{ $rec.InitializeDiscRecorder($id); if ($rec.VolumePathNames -match '{}:') {{ break }} }}; $dw = New-Object -ComObject IMAPI2.MsftDiscFormat2Data; $dw.Recorder = $rec; $dw.ForceMediaToBeClosed = $true; $st = New-Object -ComObject ADODB.Stream; $st.Type = 1; $st.Open(); $st.LoadFromFile($iso.Path); $dw.Write($st); $st.Close(); Write-Host 'Írás kész!'",
                            iso, drv
                        );
                        if let Ok(o) = Command::new("powershell").args(&["-NoProfile", "-Command", &ps]).output() {
                            log_msg(&state, String::from_utf8_lossy(&o.stdout).to_string());
                            if !o.status.success() {
                                log_msg(&state, String::from_utf8_lossy(&o.stderr).to_string());
                            }
                        }
                    } else {
                        log_msg(&state, "Linux/macOS alatt használd a xorriso / hdiutil eszközt a terminálból.");
                    }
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

        if ui.button("128 MB Írás / Cache-Flush / Olvasás Teszt Indítása").clicked() {
            let target = self.storage_target.clone();
            self.start_task("Háttértár és USB sebességmérés", move |state, _| {
                let sep = if target.ends_with('\\') || target.ends_with('/') { "" } else if cfg!(target_os = "windows") { "\\" } else { "/" };
                let path = format!("{}{}alltests_bench.tmp", target, sep);
                let data = vec![0x5Au8; 1024 * 1024];

                let w_start = Instant::now();
                let mut f = match File::create(&path) {
                    Ok(file) => file,
                    Err(e) => {
                        log_msg(&state, format!("HIBA: {}", e));
                        return;
                    }
                };
                for i in 0..128 {
                    let _ = f.write_all(&data);
                    if let Ok(mut s) = state.lock() {
                        s.progress = (i as f32) / 256.0;
                    }
                }
                let _ = f.sync_all();
                drop(f);
                let w_sec = w_start.elapsed().as_secs_f64();

                let r_start = Instant::now();
                if let Ok(mut rf) = File::open(&path) {
                    let mut rbuf = vec![0u8; 1024 * 1024];
                    for i in 0..128 {
                        let _ = rf.read_exact(&mut rbuf);
                        if let Ok(mut s) = state.lock() {
                            s.progress = 0.5 + (i as f32) / 256.0;
                        }
                    }
                }
                let r_sec = r_start.elapsed().as_secs_f64();
                let _ = fs::remove_file(&path);

                let w_mb = 128.0 / w_sec;
                let r_mb = 128.0 / r_sec;
                log_msg(&state, format!("Írás (Cache-flush): {:.2} MB/s | Olvasás: {:.2} MB/s", w_mb, r_mb));
            });
        }
    }

    fn ui_boot_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("Bootolható Pendrive / HDD / SSD Készítő (Rufus mód)");
        ui.label("Automatikusan letölti a legfrissebb Memtest86+ csomagot, és felépíti a bővíthető boot menüt.");
        ui.separator();

        ui.horizontal(|ui| {
            ui.label("Cél meghajtó (pl. E:\\ vagy /mnt/usb):");
            ui.text_edit_singleline(&mut self.boot_target);
        });

        if ui.button("Boot Menü + Memtest86+ Telepítése").clicked() {
            let target = self.boot_target.clone();
            self.start_task("Bootolható eszköz előkészítése", move |state, _| {
                let sep = if target.ends_with('\\') || target.ends_with('/') { "" } else if cfg!(target_os = "windows") { "\\" } else { "/" };
                let grub_dir = format!("{}{}boot{}grub", target, sep, sep);
                let tools_dir = format!("{}{}boot{}tools", target, sep, sep);

                if let Err(e) = fs::create_dir_all(&grub_dir).and_then(|_| fs::create_dir_all(&tools_dir)) {
                    log_msg(&state, format!("Könyvtár hiba: {}", e));
                    return;
                }

                let zip_path = format!("{}{}memtest86plus.zip", tools_dir, sep);
                let url = "https://www.memtest.org/download/v7.20/mt86plus_7.20.binaries.zip";
                log_msg(&state, "Memtest86+ letöltése...");

                let ok = if cfg!(target_os = "windows") {
                    Command::new("powershell")
                        .args(&["-NoProfile", "-Command", &format!("Invoke-WebRequest -Uri '{}' -OutFile '{}'; Expand-Archive -Path '{}' -DestinationPath '{}' -Force", url, zip_path, zip_path, tools_dir)])
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false)
                } else {
                    Command::new("sh")
                        .args(&["-c", &format!("curl -L '{}' -o '{}' && unzip -o '{}' -d '{}'", url, zip_path, zip_path, tools_dir)])
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false)
                };

                if ok {
                    log_msg(&state, "[OK] Memtest86+ letöltve és kicsomagolva!");
                } else {
                    log_msg(&state, "[FIGYELEM] Memtest86+ letöltés sikertelen, a menü sablon ettől függetlenül elkészül.");
                }

                let grub_cfg = "set timeout=15\nset default=0\n\nmenuentry \"1. Memtest86+ (64-bit EFI)\" {\n    linux /boot/tools/memtest64.efi\n}\n\nmenuentry \"2. Memtest86+ (Legacy BIOS)\" {\n    linux /boot/tools/memtest64.bin\n}\n";
                let cfg_path = format!("{}{}grub.cfg", grub_dir, sep);
                let _ = fs::write(&cfg_path, grub_cfg);
                log_msg(&state, format!("[KÉSZ] Boot menü létrehozva: {}", cfg_path));
            });
        }
    }

    fn ui_cpu_ram_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("RAM & CPU Terheléses Stabilitási Teszt");
        ui.separator();

        ui.horizontal(|ui| {
            ui.label("Tesztelendő RAM méret (MB):");
            ui.add(egui::Slider::new(&mut self.ram_test_mb, 64..=4096));
            if ui.button("RAM Minta-Teszt Indítása").clicked() {
                let mb = self.ram_test_mb;
                self.start_task("RAM bit-minta írás-olvasás teszt", move |state, stop| {
                    log_msg(&state, format!("{} MB memória lefoglalása és ellenőrzése...", mb));
                    let total_bytes = mb * 1024 * 1024;
                    let mut mem = vec![0u8; total_bytes];
                    let patterns: [u8; 4] = [0x00, 0xFF, 0xAA, 0x55];
                    let mut errors = 0u64;

                    for (idx, &pat) in patterns.iter().enumerate() {
                        if stop.load(Ordering::SeqCst) {
                            return;
                        }
                        log_msg(&state, format!("Minta {}/4 írása és visszaolvasása: 0x{:02X}", idx + 1, pat));
                        mem.fill(pat);
                        for &byte in &mem {
                            if byte != pat {
                                errors += 1;
                            }
                        }
                        if let Ok(mut s) = state.lock() {
                            s.progress = (idx + 1) as f32 / 4.0;
                        }
                    }
                    log_msg(&state, format!("RAM TESZT KÉSZ ({} MB) | Talált bit-hibák: {}", mb, errors));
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
                    let threads = thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
                    log_msg(&state, format!("{} CPU szál terhelése {} másodpercig...", threads, secs));

                    let total_ops = Arc::new(Mutex::new(0u64));
                    let mut handles = Vec::new();
                    let start = Instant::now();

                    for _ in 0..threads {
                        let stop_t = Arc::clone(&stop);
                        let ops_t = Arc::clone(&total_ops);
                        handles.push(thread::spawn(move || {
                            let mut local_ops = 0u64;
                            let mut acc = 1.0001_f64;
                            while start.elapsed().as_secs() < secs && !stop_t.load(Ordering::SeqCst) {
                                for _ in 0..100_000 {
                                    acc = (acc * 1.000001).sqrt() + 0.5;
                                }
                                local_ops += 100_000;
                            }
                            if acc.is_nan() {
                                local_ops = 0;
                            }
                            *ops_t.lock().unwrap() += local_ops;
                        }));
                    }

                    while start.elapsed().as_secs() < secs && !stop.load(Ordering::SeqCst) {
                        thread::sleep(Duration::from_millis(250));
                        if let Ok(mut s) = state.lock() {
                            s.progress = (start.elapsed().as_secs_f32() / secs as f32).min(1.0);
                        }
                    }

                    for h in handles {
                        let _ = h.join();
                    }

                    let ops = *total_ops.lock().unwrap();
                    let mops = (ops as f64 / 1_000_000.0) / start.elapsed().as_secs_f64();
                    log_msg(&state, format!("CPU TESZT KÉSZ ({} szál) | Teljesítmény: {:.2} MOPS (millió művelet/mp)", threads, mops));
                });
            }
        });
    }

    fn ui_system_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("Alaplap, BIOS, CPU, RAM és Szenzorok");
        ui.separator();

        if ui.button("Hardver és Szenzor Adatok Kiolvasása").clicked() {
            self.start_task("Rendszer és szenzor lekérdezés", move |state, _| {
                if cfg!(target_os = "windows") {
                    let ps = "$mb = Get-CimInstance Win32_BaseBoard; $bios = Get-CimInstance Win32_BIOS; Write-Host 'Alaplap:' $mb.Manufacturer $mb.Product '| BIOS:' $bios.SMBIOSBIOSVersion; Get-CimInstance Win32_Processor | ForEach-Object { Write-Host 'CPU:' $_.Name }; Get-CimInstance Win32_PhysicalMemory | ForEach-Object { Write-Host 'RAM:' ([math]::Round($_.Capacity/1GB,2)) 'GB @' $_.Speed 'MHz' }";
                    if let Ok(o) = Command::new("powershell").args(&["-NoProfile", "-Command", ps]).output() {
                        log_msg(&state, String::from_utf8_lossy(&o.stdout).trim().to_string());
                    }
                } else if cfg!(target_os = "macos") {
                    if let Ok(o) = Command::new("system_profiler").args(&["SPHardwareDataType"]).output() {
                        log_msg(&state, String::from_utf8_lossy(&o.stdout).trim().to_string());
                    }
                } else {
                    if let Ok(o) = Command::new("sh").args(&["-c", "lscpu | grep -E 'Model name|CPU\\(s\\)'; free -h; sensors 2>/dev/null || true"]).output() {
                        log_msg(&state, String::from_utf8_lossy(&o.stdout).trim().to_string());
                    }
                }
            });
        }
    }

    fn ui_lan_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("LAN Sebességmérő (2 Gép Oda-Vissza) & Port/Tűzfal Teszt");
        ui.separator();

        ui.horizontal(|ui| {
            if ui.button("1. SZERVER MÓD Indítása (Várakozás a másik gépre)").clicked() {
                self.start_task("LAN Sebességmérő Szerver", move |state, stop| {
                    log_msg(&state, format!("Szerver figyel a {} porton (UDP felderítés: {})...", BENCH_PORT, DISCOVERY_PORT));
                    let stop_udp = Arc::clone(&stop);
                    thread::spawn(move || {
                        if let Ok(udp) = UdpSocket::bind(format!("0.0.0.0:{}", DISCOVERY_PORT)) {
                            let _ = udp.set_read_timeout(Some(Duration::from_millis(500)));
                            let mut buf = [0u8; 64];
                            while !stop_udp.load(Ordering::SeqCst) {
                                if let Ok((len, src)) = udp.recv_from(&mut buf) {
                                    if &buf[..len] == b"ALLTESTS_DISCOVER" {
                                        let _ = udp.send_to(b"ALLTESTS_HERE", src);
                                    }
                                }
                            }
                        }
                    });

                    let listener = match TcpListener::bind(format!("0.0.0.0:{}", BENCH_PORT)) {
                        Ok(l) => l,
                        Err(e) => {
                            log_msg(&state, format!("TŰZFAL / PORT HIBA: {}", e));
                            return;
                        }
                    };
                    let _ = listener.set_nonblocking(true);

                    while !stop.load(Ordering::SeqCst) {
                        if let Ok((mut stream, addr)) = listener.accept() {
                            let _ = stream.set_nonblocking(false);
                            log_msg(&state, format!("Kliens csatlakozott: {}", addr));
                            let total = 64 * 1024 * 1024usize;
                            let mut buf = vec![0u8; 65536];
                            let mut rx = 0;
                            let st_rx = Instant::now();
                            while rx < total {
                                match stream.read(&mut buf) {
                                    Ok(0) | Err(_) => break,
                                    Ok(n) => rx += n,
                                }
                            }
                            let rx_spd = (rx as f64 / 1048576.0) / st_rx.elapsed().as_secs_f64();

                            let chunk = vec![0xEEu8; 65536];
                            let mut tx = 0;
                            let st_tx = Instant::now();
                            while tx < total {
                                match stream.write(&chunk) {
                                    Ok(0) | Err(_) => break,
                                    Ok(n) => tx += n,
                                }
                            }
                            let tx_spd = (tx as f64 / 1048576.0) / st_tx.elapsed().as_secs_f64();
                            log_msg(&state, format!("Mérés kész ({}) -> Fogadás: {:.2} MB/s | Küldés: {:.2} MB/s", addr, rx_spd, tx_spd));
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                });
            }
        });

        ui.horizontal(|ui| {
            ui.label("Szerver IP (üres = Auto-keresés):");
            ui.text_edit_singleline(&mut self.lan_target_ip);
            if ui.button("2. KLIENS MÓD (Oda-Vissza Teszt)").clicked() {
                let manual_ip = self.lan_target_ip.trim().to_string();
                self.start_task("LAN Kliens Sebességmérés", move |state, _| {
                    let mut target: Option<IpAddr> = manual_ip.parse().ok();
                    if target.is_none() {
                        log_msg(&state, "Automatikus keresés UDP Broadcasttal...");
                        if let Ok(udp) = UdpSocket::bind("0.0.0.0:0") {
                            let _ = udp.set_broadcast(true);
                            let _ = udp.set_read_timeout(Some(Duration::from_secs(2)));
                            let _ = udp.send_to(b"ALLTESTS_DISCOVER", format!("255.255.255.255:{}", DISCOVERY_PORT));
                            let mut buf = [0u8; 64];
                            if let Ok((len, src)) = udp.recv_from(&mut buf) {
                                if &buf[..len] == b"ALLTESTS_HERE" {
                                    target = Some(src.ip());
                                    log_msg(&state, format!("Megtalált szerver: {}", src.ip()));
                                }
                            }
                        }
                    }

                    let ip = match target {
                        Some(i) => i,
                        None => {
                            log_msg(&state, "[HIBA] Nem található szerver (Tűzfal blokkolhatja az UDP felderítést, add meg kézzel az IP-t!).");
                            return;
                        }
                    };

                    let addr = SocketAddr::new(ip, BENCH_PORT);
                    let p_start = Instant::now();
                    let mut stream = match TcpStream::connect_timeout(&addr, Duration::from_secs(4)) {
                        Ok(s) => s,
                        Err(e) => {
                            log_msg(&state, format!("[TŰZFAL / ÁTJÁRÓ HIBA] Nem érhető el a TCP {} port: {}", BENCH_PORT, e));
                            return;
                        }
                    };
                    let ping_ms = p_start.elapsed().as_secs_f64() * 1000.0;

                    let total = 64 * 1024 * 1024usize;
                    let chunk = vec![0xAAu8; 65536];
                    let st_tx = Instant::now();
                    let mut tx = 0;
                    while tx < total {
                        match stream.write(&chunk) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => tx += n,
                        }
                    }
                    let tx_spd = (tx as f64 / 1048576.0) / st_tx.elapsed().as_secs_f64();

                    let mut rbuf = vec![0u8; 65536];
                    let st_rx = Instant::now();
                    let mut rx = 0;
                    while rx < total {
                        match stream.read(&mut rbuf) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => rx += n,
                        }
                    }
                    let rx_spd = (rx as f64 / 1048576.0) / st_rx.elapsed().as_secs_f64();
                    log_msg(&state, format!("EREDMÉNY ({} | Ping: {:.2} ms) -> Küldés: {:.2} MB/s | Fogadás: {:.2} MB/s", ip, ping_ms, tx_spd, rx_spd));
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
                    let ports = [
                        (22, "SSH"),
                        (80, "HTTP"),
                        (443, "HTTPS"),
                        (445, "SMB"),
                        (3389, "RDP"),
                        (BENCH_PORT, "AllTests Bench"),
                    ];
                    for (p, name) in ports {
                        if let Ok(addr) = format!("{}:{}", host, p).parse::<SocketAddr>() {
                            let res = match TcpStream::connect_timeout(&addr, Duration::from_millis(700)) {
                                Ok(_) => "[NYITVA] Elérhető".to_string(),
                                Err(e) => match e.kind() {
                                    io::ErrorKind::TimedOut => "[BLOKKOLVA] Tűzfal / Átjáró hiba (Timeout)".to_string(),
                                    io::ErrorKind::ConnectionRefused => "[ZÁRVA] Gép elérhető, szolgáltatás nem fut".to_string(),
                                    _ => format!("[HIBA] {}", e),
                                },
                            };
                            log_msg(&state, format!("Port {:<5} ({:<14}) -> {}", p, name, res));
                        }
                    }
                });
            }
        });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([960.0, 680.0])
            .with_title("All Tests Informatical Pieces v0.4.0"),
        ..Default::default()
    };

    eframe::run_native(
        "All Tests Informatical Pieces",
        options,
        Box::new(|_cc| Ok(Box::new(AllTestsApp::default()))),
    )
}
