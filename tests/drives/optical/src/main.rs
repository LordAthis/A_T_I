use eframe::egui;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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
    ExpansionCards,
    LanNetwork,
}

#[derive(PartialEq, Clone, Copy)]
enum ReportFormat {
    Markdown,
    Json,
    Txt,
}

#[derive(Default, Clone)]
struct DetectedHardware {
    scanned: bool,
    lpt_ports: Vec<String>,
    com_ports: Vec<String>,
    storage_controllers: Vec<String>,
    optical_nics: Vec<String>,
}

struct SharedState {
    logs: Vec<String>,
    speed_history: Vec<f32>,
    is_running: bool,
    progress: f32,
    status_text: String,
    hardware: DetectedHardware,
}

impl Default for SharedState {
    fn default() -> Self {
        Self {
            logs: vec!["All Tests Informatical Pieces (a_t_i) v0.5.0 elindítva.".to_string()],
            speed_history: Vec::new(),
            is_running: false,
            progress: 0.0,
            status_text: "Készenlétben".to_string(),
            hardware: DetectedHardware::default(),
        }
    }
}

struct AllTestsApp {
    active_tab: ActiveTab,
    dark_mode: bool,
    report_format: ReportFormat,
    state: Arc<Mutex<SharedState>>,
    stop_flag: Arc<AtomicBool>,

    optical_drive: String,
    expected_md5: String,
    iso_to_burn: String,
    selected_disc_type: usize,

    storage_target: String,
    boot_target: String,

    ram_test_mb: usize,
    cpu_test_seconds: u64,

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
            dark_mode: true,
            report_format: ReportFormat::Markdown,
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
    let text = msg.into();
    println!("{}", text);
    if let Ok(mut s) = state.lock() {
        s.logs.push(text);
        if s.logs.len() > 500 {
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

fn export_report(logs: &[String], format: ReportFormat) -> Result<String, String> {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let (ext, content) = match format {
        ReportFormat::Markdown => {
            let mut md = format!("# All Tests Informatical Pieces (`a_t_i` v0.5.0) - Tesztriport\n\n");
            md.push_str(&format!("- **Időbélyeg (Unix):** `{}`\n", ts));
            md.push_str(&format!("- **Operációs rendszer:** `{}`\n\n## Mérési napló\n\n```text\n", env::consts::OS));
            for line in logs {
                md.push_str(line);
                md.push('\n');
            }
            md.push_str("```\n");
            ("md", md)
        }
        ReportFormat::Json => {
            let escaped_lines: Vec<String> = logs
                .iter()
                .map(|l| format!("    \"{}\"", l.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', " ")))
                .collect();
            let json = format!(
                "{{\n  \"tool\": \"a_t_i\",\n  \"version\": \"0.5.0\",\n  \"os\": \"{}\",\n  \"timestamp\": {},\n  \"logs\": [\n{}\n  ]\n}}\n",
                env::consts::OS,
                ts,
                escaped_lines.join(",\n")
            );
            ("json", json)
        }
        ReportFormat::Txt => {
            let mut txt = format!("ALL TESTS INFORMATICAL PIECES (a_t_i v0.5.0) - TESZTRIPORT\nOS: {} | Timestamp: {}\n{}\n", env::consts::OS, ts, "=".repeat(60));
            for line in logs {
                txt.push_str(line);
                txt.push('\n');
            }
            ("txt", txt)
        }
    };

    let filename = format!("a_t_i_report_{}.{}", ts, ext);
    fs::write(&filename, content).map_err(|e| e.to_string())?;
    Ok(filename)
}

fn scan_expansion_hardware() -> DetectedHardware {
    let mut hw = DetectedHardware {
        scanned: true,
        ..Default::default()
    };

    if cfg!(target_os = "windows") {
        let ps = r#"
            Get-CimInstance Win32_ParallelPort | ForEach-Object { Write-Output "LPT:$($_.Name)" }
            Get-CimInstance Win32_SerialPort | ForEach-Object { Write-Output "COM:$($_.DeviceID) - $($_.Name)" }
            Get-CimInstance Win32_SCSIController | ForEach-Object { Write-Output "STOR:$($_.Name)" }
            Get-CimInstance Win32_DiskDrive | Where-Object { $_.InterfaceType -match 'SCSI|IDE|NVMe' } | ForEach-Object { Write-Output "STOR:Drive $($_.Model) ($($_.InterfaceType))" }
            Get-CimInstance Win32_NetworkAdapter | Where-Object { $_.Name -match 'Fiber|Fibre|Optical|SFP|10Gb|40Gb|Optikai' } | ForEach-Object { Write-Output "OPTNIC:$($_.Name)" }
        "#;
        if let Ok(o) = Command::new("powershell").args(&["-NoProfile", "-Command", ps]).output() {
            let out = String::from_utf8_lossy(&o.stdout);
            for line in out.lines() {
                let l = line.trim();
                if let Some(rest) = l.strip_prefix("LPT:") {
                    hw.lpt_ports.push(rest.to_string());
                } else if let Some(rest) = l.strip_prefix("COM:") {
                    hw.com_ports.push(rest.to_string());
                } else if let Some(rest) = l.strip_prefix("STOR:") {
                    hw.storage_controllers.push(rest.to_string());
                } else if let Some(rest) = l.strip_prefix("OPTNIC:") {
                    hw.optical_nics.push(rest.to_string());
                }
            }
        }
    } else {
        // Linux / macOS detektálás
        if let Ok(entries) = fs::read_dir("/dev") {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("lp") || name.starts_with("parport") {
                    hw.lpt_ports.push(format!("/dev/{}", name));
                } else if name.starts_with("ttyS") || name.starts_with("ttyUSB") || name.starts_with("cu.") {
                    hw.com_ports.push(format!("/dev/{}", name));
                } else if name.starts_with("nvme") || name.starts_with("sd") || name.starts_with("disk") {
                    hw.storage_controllers.push(format!("/dev/{}", name));
                }
            }
        }
        if let Ok(o) = Command::new("sh").args(&["-c", "lspci 2>/dev/null | grep -iE 'Fiber|Fibre|SFP|Optical|10-Gigabit|SAS|NVMe|SATA' || true"]).output() {
            for line in String::from_utf8_lossy(&o.stdout).lines() {
                let l = line.trim();
                if l.to_lowercase().contains("fiber") || l.to_lowercase().contains("fibre") || l.to_lowercase().contains("sfp") || l.to_lowercase().contains("optical") {
                    hw.optical_nics.push(l.to_string());
                } else if !l.is_empty() {
                    hw.storage_controllers.push(l.to_string());
                }
            }
        }
    }

    hw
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
                ui.heading("All Tests Informatical Pieces (a_t_i) v0.5.0");
                ui.separator();
                ui.label(format!("OS: {}", env::consts::OS));

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let theme_btn = if self.dark_mode { "Világos mód" } else { "Dark Skin" };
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
egui::SidePanel::left("side_panel").min_width(220.0).show(ctx, |ui| {
ui.add_space(8.0);
ui.label("DIAGNOSZTIKAI MODULOK");
ui.separator();
ui.selectable_value(&mut self.active_tab, ActiveTab::Optical, "1. Optikai Meghajtó (CD/DVD/BD)");
ui.selectable_value(&mut self.active_tab, ActiveTab::StorageUsb, "2. HDD / SSD / Flash & USB");
ui.selectable_value(&mut self.active_tab, ActiveTab::BootCreator, "3. Boot Pendrive (Memtest86+)");
ui.selectable_value(&mut self.active_tab, ActiveTab::CpuRamStress, "4. CPU & RAM Stabilitási Teszt");
ui.selectable_value(&mut self.active_tab, ActiveTab::SystemSensors, "5. Alaplap, BIOS & Szenzorok");
ui.selectable_value(&mut self.active_tab, ActiveTab::ExpansionCards, "6. Bővítőkártyák & Portok");
ui.selectable_value(&mut self.active_tab, ActiveTab::LanNetwork, "7. LAN Sebesség & Tűzfal Teszt");
ui.add_space(16.0);
ui.separator();
ui.label("RIPORT EXPORTÁLÁS");
ui.horizontal(|ui| {
ui.radio_value(&mut self.report_format, ReportFormat::Markdown, "MD");
ui.radio_value(&mut self.report_format, ReportFormat::Json, "JSON");
ui.radio_value(&mut self.report_format, ReportFormat::Txt, "TXT");
});
if ui.button("Riport Mentése Fájlba").clicked() {
let logs = self.state.lock().unwrap().logs.clone();
match export_report(&logs, self.report_format) {
Ok(fname) => log_msg(&self.state, format!("[EXPORT] Riport elmentve: {}", fname)),
Err(e) => log_msg(&self.state, format!("[HIBA] Riport mentése sikertelen: {}", e)),
}
}
ui.add_space(8.0);
if ui.button("Napló törlése").clicked() {
if let Ok(mut s) = self.state.lock() {
s.logs.clear();
s.speed_history.clear();
s.progress = 0.0;
s.status_text = "Napló törölve.".to_string();
}
}
});
egui::TopBottomPanel::bottom("bottom_panel").min_height(210.0).show(ctx, |ui| {
let (status_text, progress, speed_history, logs) = {
let s = self.state.lock().unwrap();
(s.status_text.clone(), s.progress, s.speed_history.clone(), s.logs.clone())
};
ui.horizontal(|ui| {
ui.label(format!("Állapot: {}", status_text));
ui.add(egui::ProgressBar::new(progress).show_percentage());
});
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
egui::CentralPanel::default().show(ctx, |ui| {
ui.add_enabled_ui(!is_running, |ui| match self.active_tab {
ActiveTab::Optical => self.ui_optical_tab(ui),
ActiveTab::StorageUsb => self.ui_storage_tab(ui),
ActiveTab::BootCreator => self.ui_boot_tab(ui),
ActiveTab::CpuRamStress => self.ui_cpu_ram_tab(ui),
ActiveTab::SystemSensors => self.ui_system_tab(ui),
ActiveTab::ExpansionCards => self.ui_expansion_tab(ui),
ActiveTab::LanNetwork => self.ui_lan_tab(ui),
});
});
}
}
impl AllTestsApp {
fn start_task(&self, name: &str, task: F)
where
F: FnOnce(Arc<Mutex>, Arc) + Send + 'static,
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
log_msg(&state, "Teszt megszakítva.");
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
let speed = ((win_bytes as f64 / 1048576.0) / elapsed) as f32;
if let Ok(mut s) = state.lock() {
s.speed_history.push(speed);
if s.speed_history.len() > 120 {
s.speed_history.remove(0);
}
s.status_text = format!("Olvasva: {:.1} MB | {:.2} MB/s", total_bytes as f64 / 1048576.0, speed);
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
self.start_task("Boot-szekció beolvasása", move |state, | {
let mut device = match OpenOptions::new().read(true).open(&raw_path) {
Ok(f) => f,
Err(e) => {
log_msg(&state, format!("HIBA: {}", e));
return;
}
};
let mut boot_area = vec![0u8; 20 * SECTOR_SIZE];
match device.read_exact(&mut boot_area) {
Ok() => {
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
self.start_task("Firmware és Cache teszt", move |state, | {
if cfg!(target_os = "windows") {
let d = drive_input.replace(":", "").to_uppercase();
let ps = format!("Get-CimInstance Win32_CDROMDrive | Where-Object {{ $.Drive -eq '{}:' }} | Select-Object Name, PNPDeviceID | Format-List", d);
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
