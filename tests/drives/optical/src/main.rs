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
