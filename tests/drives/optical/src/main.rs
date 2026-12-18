use eframe::egui;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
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

#[derive(Default, Clone)]
struct CardAvailability {
    scanned: bool,
    has_lpt: bool,
    has_com: bool,
    has_sata_sas_m2: bool,
    has_optical_nic: bool,
    details: Vec<String>,
}

struct SharedState {
    logs: Vec<String>,
    speed_history: Vec<f32>,
    is_running: bool,
    progress: f32,
    status_text: String,
    cards: CardAvailability,
}

impl Default for SharedState {
    fn default() -> Self {
        Self {
            logs: vec![format!(
                "All Tests Informatical Pieces (a_t_i) v{} elindítva.",
                APP_VERSION
            )],
            speed_history: Vec::new(),
            is_running: false,
            progress: 0.0,
            status_text: "Készenlétben".to_string(),
            cards: CardAvailability::default(),
        }
    }
}

struct AllTestsApp {
    active_tab: ActiveTab,
    dark_mode: bool,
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
        let drive = trimmed
            .replace(':', "")
            .replace(['\\', '/'], "")
            .to_uppercase();
        format!(r"\\.\{}:", drive)
    } else if trimmed.starts_with("/dev/") {
        trimmed.to_string()
    } else {
        format!("/dev/{}", trimmed)
    }
}

/// Helyes JSON-karakterlánc escape (idézőjel, backslash és vezérlőkarakterek).
fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 2);
    for c in input.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn build_report(logs: &[String], format: &str, ts: u64) -> String {
    match format {
        "md" => {
            let mut out = String::from(
                "# All Tests Informatical Pieces (`a_t_i`) - Diagnosztikai Riport\n\n",
            );
            out.push_str(&format!(
                "- **Verzió:** `v{}`\n- **Időbélyeg (UNIX):** `{}`\n\n## Mérési napló\n\n```text\n",
                APP_VERSION, ts
            ));
            for line in logs {
                out.push_str(line);
                out.push('\n');
            }
            out.push_str("```\n");
            out
        }
        "json" => {
            let mut out =
                String::from("{\n  \"tool\": \"All Tests Informatical Pieces (a_t_i)\",\n");
            out.push_str(&format!("  \"version\": \"{}\",\n", APP_VERSION));
            out.push_str(&format!("  \"timestamp\": {},\n  \"logs\": [\n", ts));
            for (i, line) in logs.iter().enumerate() {
                let comma = if i + 1 < logs.len() { "," } else { "" };
                out.push_str(&format!("    \"{}\"{}\n", json_escape(line), comma));
            }
            out.push_str("  ]\n}\n");
            out
        }
        _ => {
            let mut out = format!(
                "ALL TESTS INFORMATICAL PIECES (a_t_i) v{} - RIPORT ({})\n=================================================================\n\n",
                APP_VERSION, ts
            );
            for line in logs {
                out.push_str(line);
                out.push('\n');
            }
            out
        }
    }
}

fn export_report(logs: &[String], format: &str) -> Result<String, String> {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let filename = format!("a_t_i_riport_{}.{}", ts, format);
    fs::write(&filename, build_report(logs, format, ts)).map_err(|e| e.to_string())?;
    Ok(filename)
}

// ---------------------------------------------------------------------------
// Segédfüggvények
// ---------------------------------------------------------------------------

fn run_cmd(program: &str, args: &[&str]) -> Option<String> {
    Command::new(program).args(args).output().ok().map(|o| {
        let mut text = String::from_utf8_lossy(&o.stdout).to_string();
        let err = String::from_utf8_lossy(&o.stderr);
        if text.trim().is_empty() && !err.trim().is_empty() {
            text = err.to_string();
        }
        text
    })
}

fn run_ps(script: &str) -> Option<String> {
    run_cmd(
        "powershell",
        &["-NoProfile", "-NonInteractive", "-Command", script],
    )
}

/// Parancs kimenetének soronkénti naplózása; hiányzó parancsnál tájékoztat.
fn log_output(state: &Arc<Mutex<SharedState>>, title: &str, output: Option<String>) {
    match output {
        Some(text) if !text.trim().is_empty() => {
            for line in text.lines().filter(|l| !l.trim().is_empty()) {
                log_msg(state, format!("[{}] {}", title, line.trim_end()));
            }
        }
        Some(_) => log_msg(state, format!("[{}] (üres válasz)", title)),
        None => log_msg(
            state,
            format!(
                "[{}] A szükséges parancs nem futtatható / nincs telepítve.",
                title
            ),
        ),
    }
}

/// Teljes szavas keresés (pl. a "sas" ne illeszkedjen a "message" szóra).
fn has_word(haystack_lower: &str, word: &str) -> bool {
    haystack_lower
        .split(|c: char| !c.is_alphanumeric())
        .any(|t| t == word)
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>, depth: u32) {
    if depth > 4 {
        return;
    }
    if let Ok(rd) = fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                collect_files(&p, out, depth + 1);
            } else {
                out.push(p);
            }
        }
    }
}

fn local_ip() -> Option<IpAddr> {
    // UDP "connect" nem küld csomagot, csak kiválasztja a kimenő interfészt.
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("192.0.2.1:9").ok()?;
    sock.local_addr().ok().map(|a| a.ip())
}

// ---------------------------------------------------------------------------
// Boot-szekció elemzés
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
struct BootInfo {
    md5: String,
    mbr: bool,
    iso9660: bool,
    el_torito: bool,
}

fn analyze_boot_area(area: &[u8]) -> Option<BootInfo> {
    if area.len() < 20 * SECTOR_SIZE {
        return None;
    }
    let s16 = 16 * SECTOR_SIZE;
    let s17 = 17 * SECTOR_SIZE;
    Some(BootInfo {
        md5: format!("{:x}", md5::compute(area)),
        mbr: area[510] == 0x55 && area[511] == 0xAA,
        iso9660: &area[s16 + 1..s16 + 6] == b"CD001",
        el_torito: area[s17] == 0 && &area[s17 + 7..s17 + 30] == b"EL TORITO SPECIFICATION",
    })
}

fn format_boot_info(info: &BootInfo) -> String {
    format!(
        "Boot MD5: {} | MBR (55 AA): {} | ISO9660: {} | El Torito: {}",
        info.md5, info.mbr, info.iso9660, info.el_torito
    )
}

// ---------------------------------------------------------------------------
// RAM bit-minta teszt (GUI és CLI közös)
// ---------------------------------------------------------------------------

fn ram_pattern_test(
    mb: usize,
    stop: &AtomicBool,
    mut progress: impl FnMut(f32),
) -> Result<u64, String> {
    let len = mb
        .checked_mul(1024 * 1024)
        .ok_or_else(|| "Túl nagy méret".to_string())?;
    let mut mem: Vec<u8> = Vec::new();
    mem.try_reserve_exact(len)
        .map_err(|e| format!("Nem foglalható le {} MB memória: {}", mb, e))?;
    mem.resize(len, 0);
    let patterns = [0x00u8, 0xFF, 0xAA, 0x55];
    let mut errors = 0u64;
    for (idx, &pat) in patterns.iter().enumerate() {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        mem.fill(pat);
        // Nélküle a fordító a fill+összehasonlítást "mindig igaz"-ra optimalizálná.
        std::hint::black_box(&mut mem);
        errors += mem.iter().filter(|&&b| b != pat).count() as u64;
        progress((idx + 1) as f32 / patterns.len() as f32);
    }
    Ok(errors)
}

fn print_cli_help() {
    println!("All Tests Informatical Pieces (a_t_i) v{}", APP_VERSION);
    println!("Használat:");
    println!("  a_t_i                    Grafikus felület (GUI) indítása");
    println!("  a_t_i --cli              Parancssori (CLI) mód indítása");
    println!("  a_t_i -h | -H | -? | -Help | --help   Ezen súgó megjelenítése");
    println!("\nCLI alparancsok:");
    println!("  a_t_i --cli sysinfo      Alaplap, BIOS, CPU, RAM és szenzorok lekérdezése");
    println!("  a_t_i --cli cards        Bővítőkártyák és portok (LPT, COM, SATA/M.2, Optikai NIC) detektálása");
    println!("  a_t_i --cli ram <MB>     RAM bit-minta teszt futtatása (pl. a_t_i --cli ram 512)");
    println!("  a_t_i --cli cpu <MP>     Többmagos CPU/FPU terhelés (pl. a_t_i --cli cpu 10)");
    println!(
        "  a_t_i --cli boot <MEGH>  Boot-szekció (0-19. szektor) olvasása (pl. D vagy /dev/sr0)"
    );
}

fn run_cli_mode(args: &[String]) {
    let sub = args.get(2).map(|s| s.as_str()).unwrap_or("");
    match sub {
        "sysinfo" => {
            println!("=== RENDSZER ÉS SZENZOR LEKÉRDEZÉS ===");
            println!("{}", system_info_text());
        }
        "cards" => {
            println!("=== BŐVÍTŐKÁRTYÁK ÉS PORTOK ELLENŐRZÉSE ===");
            let avail = detect_expansion_cards();
            let yn = |b: bool| if b { "ELÉRHETŐ" } else { "Nem található" };
            println!("LPT port:            {}", yn(avail.has_lpt));
            println!("COM (Soros) port:    {}", yn(avail.has_com));
            println!("SATA / SAS / M.2:    {}", yn(avail.has_sata_sas_m2));
            println!("Optikai hálózati k.: {}", yn(avail.has_optical_nic));
            for d in avail.details {
                println!("  -> {}", d);
            }
        }
        "ram" => {
            let mb: usize = args.get(3).and_then(|v| v.parse().ok()).unwrap_or(256);
            println!("RAM teszt indítása ({} MB)...", mb);
            let stop = AtomicBool::new(false);
            match ram_pattern_test(mb, &stop, |_| {}) {
                Ok(errors) => println!("RAM teszt kész! Talált hibák: {}", errors),
                Err(e) => println!("HIBA: {}", e),
            }
        }
        "cpu" => {
            let secs: u64 = args.get(3).and_then(|v| v.parse().ok()).unwrap_or(10);
            let threads = thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4);
            println!("CPU teszt indítása ({} szál, {} mp)...", threads, secs);
            let start = Instant::now();
            let mut handles = Vec::new();
            for _ in 0..threads {
                handles.push(thread::spawn(move || {
                    let mut acc = 1.0001_f64;
                    let mut ops = 0u64;
                    while start.elapsed().as_secs() < secs {
                        for _ in 0..100_000 {
                            acc = (acc * 1.000001).sqrt() + 0.5;
                        }
                        ops += 100_000;
                    }
                    if std::hint::black_box(acc).is_nan() {
                        0
                    } else {
                        ops
                    }
                }));
            }
            let total_ops: u64 = handles.into_iter().map(|h| h.join().unwrap_or(0)).sum();
            let mops = (total_ops as f64 / 1_000_000.0) / start.elapsed().as_secs_f64().max(1e-9);
            println!("CPU teszt kész! Teljesítmény: {:.2} MOPS", mops);
        }
        "boot" => {
            let drv = args.get(3).map(|s| s.as_str()).unwrap_or("D");
            let raw = resolve_raw_device_path(drv);
            println!("Boot szekció olvasása: {}", raw);
            match OpenOptions::new().read(true).open(&raw) {
                Ok(mut dev) => {
                    let mut boot_area = vec![0u8; 20 * SECTOR_SIZE];
                    if dev.read_exact(&mut boot_area).is_ok() {
                        if let Some(info) = analyze_boot_area(&boot_area) {
                            println!("{}", format_boot_info(&info));
                        }
                    } else {
                        println!("HIBA: Nem olvasható a boot szekció!");
                    }
                }
                Err(e) => println!(
                    "HIBA: Nem nyitható meg az eszköz ({}) - futtasd rendszergazdaként/sudo-val!",
                    e
                ),
            }
        }
        _ => {
            println!("Hiányzó vagy ismeretlen CLI parancs!\n");
            print_cli_help();
        }
    }
}

/// Alaplap / BIOS / CPU / RAM / szenzor adatok szövegesen (platformfüggő).
fn system_info_text() -> String {
    let out = if cfg!(target_os = "windows") {
        let ps = "$mb = Get-CimInstance Win32_BaseBoard; $bios = Get-CimInstance Win32_BIOS; Write-Host 'Alaplap:' $mb.Manufacturer $mb.Product '| BIOS:' $bios.SMBIOSBIOSVersion; Get-CimInstance Win32_Processor | ForEach-Object { Write-Host 'CPU:' $_.Name }; Get-CimInstance Win32_PhysicalMemory | ForEach-Object { Write-Host 'RAM:' ([math]::Round($_.Capacity/1GB,2)) 'GB @' $_.Speed 'MHz' }";
        run_ps(ps)
    } else if cfg!(target_os = "macos") {
        run_cmd("system_profiler", &["SPHardwareDataType"])
    } else {
        let mut text = String::new();
        // Alaplap + BIOS a sysfs-ből (root nélkül is olvasható)
        for (label, file) in [
            ("Alaplap gyártó", "board_vendor"),
            ("Alaplap típus", "board_name"),
            ("BIOS gyártó", "bios_vendor"),
            ("BIOS verzió", "bios_version"),
            ("BIOS dátum", "bios_date"),
        ] {
            if let Ok(v) = fs::read_to_string(format!("/sys/class/dmi/id/{}", file)) {
                text.push_str(&format!("{}: {}\n", label, v.trim()));
            }
        }
        if let Some(o) = run_cmd(
            "sh",
            &[
                "-c",
                "lscpu | grep -E 'Model name|^CPU\\(s\\)'; free -h; sensors 2>/dev/null || echo '(lm-sensors nincs telepítve: sudo apt install lm-sensors)'",
            ],
        ) {
            text.push_str(&o);
        }
        Some(text)
    };
    out.unwrap_or_else(|| "A rendszerinformációs parancs nem futtatható.".to_string())
}

// ---------------------------------------------------------------------------
// Bővítőkártyák / portok felderítése
// ---------------------------------------------------------------------------

fn is_storage_controller_text(low: &str) -> bool {
    has_word(low, "sata")
        || has_word(low, "sas")
        || has_word(low, "nvme")
        || has_word(low, "ahci")
        || has_word(low, "raid")
        || low.contains("nvm express")
        || low.contains("non-volatile memory controller")
        || low.contains("serial attached scsi")
}

fn is_optical_nic_text(low: &str) -> bool {
    has_word(low, "fiber")
        || has_word(low, "fibre")
        || has_word(low, "sfp")
        || has_word(low, "10g")
        || has_word(low, "25g")
        || has_word(low, "40g")
        || has_word(low, "100g")
        || [
            "10-gigabit",
            "10 gigabit",
            "25-gigabit",
            "40-gigabit",
            "100-gigabit",
        ]
        .iter()
        .any(|k| low.contains(k))
}

/// `pnp_csv`: Win32_PnPEntity (Name, PNPClass) CSV; `nic_names`: fizikai hálózati kártyák nevei soronként.
fn scan_windows_cards(pnp_csv: &str, nic_names: &str, res: &mut CardAvailability) {
    for line in pnp_csv.lines().skip(1) {
        let low = line.to_lowercase();
        if low.contains("(lpt") || low.contains("printer port") || low.contains("parallel port") {
            res.has_lpt = true;
            res.details.push(format!("LPT: {}", line));
        }
        if low.contains("(com") {
            res.has_com = true;
            res.details.push(format!("COM: {}", line));
        }
        if is_storage_controller_text(&low) {
            res.has_sata_sas_m2 = true;
            res.details.push(format!("Tároló vezérlő: {}", line));
        }
    }
    for line in nic_names.lines() {
        if is_optical_nic_text(&line.to_lowercase()) {
            res.has_optical_nic = true;
            res.details.push(format!("Optikai NIC: {}", line.trim()));
        }
    }
}

/// `lspci`: `lspci` kimenete; `serial_proc`: /proc/tty/driver/serial tartalma.
fn scan_linux_cards(lspci: &str, serial_proc: &str, lp_exists: bool, res: &mut CardAvailability) {
    if lp_exists {
        res.has_lpt = true;
        res.details
            .push("LPT: /dev/lp0 (parport) elérhető".to_string());
    }
    // A /dev/ttyS* csomópontok port nélkül is léteznek; csak a valós UART-ot számoljuk.
    for line in serial_proc.lines() {
        if let Some(pos) = line.find("uart:") {
            let uart = line[pos + 5..].split_whitespace().next().unwrap_or("");
            if !uart.is_empty() && uart != "unknown" {
                let idx = line.split(':').next().unwrap_or("?").trim();
                res.has_com = true;
                res.details
                    .push(format!("COM: /dev/ttyS{} (UART: {})", idx, uart));
            }
        }
    }
    for line in lspci.lines() {
        let low = line.to_lowercase();
        if low.contains("parallel") && !low.contains("parallel ata") {
            res.has_lpt = true;
            res.details.push(format!("LPT: {}", line));
        }
        if low.contains("serial controller") {
            res.has_com = true;
            res.details.push(format!("COM: {}", line));
        }
        if is_storage_controller_text(&low) {
            res.has_sata_sas_m2 = true;
            res.details.push(format!("Tároló vezérlő: {}", line));
        }
        if (low.contains("ethernet controller") || low.contains("network controller"))
            && is_optical_nic_text(&low)
        {
            res.has_optical_nic = true;
            res.details.push(format!("Optikai NIC: {}", line));
        }
    }
}

fn detect_expansion_cards() -> CardAvailability {
    let mut res = CardAvailability {
        scanned: true,
        ..Default::default()
    };
    if cfg!(target_os = "windows") {
        let pnp = run_ps("Get-CimInstance Win32_PnPEntity | Select-Object Name, PNPClass | ConvertTo-Csv -NoTypeInformation")
            .unwrap_or_default();
        let nics = run_ps("Get-CimInstance Win32_NetworkAdapter -Filter 'PhysicalAdapter=True' | ForEach-Object { $_.Name }")
            .unwrap_or_default();
        scan_windows_cards(&pnp, &nics, &mut res);
    } else if cfg!(target_os = "macos") {
        let out = run_cmd(
            "system_profiler",
            &["SPNVMeDataType", "SPSerialATADataType", "SPStorageDataType"],
        )
        .unwrap_or_default();
        if out.contains("Model") || out.contains("Capacity") {
            res.has_sata_sas_m2 = true;
            res.details
                .push("Tároló vezérlő: NVMe/SATA meghajtó található (system_profiler)".to_string());
        }
    } else {
        let lspci = run_cmd("lspci", &[]).unwrap_or_default();
        let serial = fs::read_to_string("/proc/tty/driver/serial").unwrap_or_default();
        let lp = Path::new("/dev/lp0").exists();
        scan_linux_cards(&lspci, &serial, lp, &mut res);
    }
    res
}

#[derive(Clone, Copy)]
enum CardTest {
    Lpt,
    Com,
    Storage,
    OpticalNic,
}

/// Valódi állapot-lekérdezések a felderített kártyákhoz / portokhoz.
fn run_card_test(state: &Arc<Mutex<SharedState>>, kind: CardTest) {
    let win = cfg!(target_os = "windows");
    let mac = cfg!(target_os = "macos");
    match kind {
        CardTest::Lpt => {
            if win {
                log_output(
                    state,
                    "LPT",
                    run_ps("Get-CimInstance Win32_ParallelPort | Select-Object Name, Status, Availability | Format-List"),
                );
            } else if Path::new("/dev/lp0").exists() {
                match OpenOptions::new().write(true).open("/dev/lp0") {
                    Ok(_) => log_msg(
                        state,
                        "[LPT] /dev/lp0 megnyitható: a párhuzamos port elérhető.",
                    ),
                    Err(e) => log_msg(
                        state,
                        format!(
                            "[LPT] /dev/lp0 nem nyitható meg: {} (sudo szükséges lehet)",
                            e
                        ),
                    ),
                }
            } else {
                log_msg(
                    state,
                    "[LPT] Nincs /dev/lp* eszköz. (Betöltés: sudo modprobe lp)",
                );
            }
        }
        CardTest::Com => {
            if win {
                log_output(
                    state,
                    "COM",
                    run_ps("Get-CimInstance Win32_SerialPort | Select-Object Name, Status, MaxBaudRate | Format-List"),
                );
            } else if !mac {
                let serial = fs::read_to_string("/proc/tty/driver/serial").unwrap_or_default();
                let mut found = false;
                for line in serial.lines() {
                    if let Some(pos) = line.find("uart:") {
                        let uart = line[pos + 5..].split_whitespace().next().unwrap_or("");
                        let idx = line.split(':').next().unwrap_or("").trim();
                        if uart.is_empty() || uart == "unknown" || idx.parse::<u32>().is_err() {
                            continue;
                        }
                        found = true;
                        let dev = format!("/dev/ttyS{}", idx);
                        let out = run_cmd("stty", &["-F", &dev, "-a"]);
                        let first = out
                            .as_deref()
                            .and_then(|t| t.lines().next())
                            .unwrap_or("stty nem érhető el")
                            .to_string();
                        log_msg(
                            state,
                            format!("[COM] {} (UART: {}) -> {}", dev, uart, first),
                        );
                    }
                }
                if !found {
                    log_msg(
                        state,
                        "[COM] Nem található valós UART (/proc/tty/driver/serial).",
                    );
                }
            } else {
                log_msg(
                    state,
                    "[COM] macOS alatt: ls /dev/cu.* (soros eszközök listája).",
                );
                log_output(
                    state,
                    "COM",
                    run_cmd("sh", &["-c", "ls /dev/cu.* 2>/dev/null"]),
                );
            }
        }
        CardTest::Storage => {
            if win {
                log_output(
                    state,
                    "TÁROLÓ",
                    run_ps("Get-PhysicalDisk | Select-Object FriendlyName, BusType, MediaType, HealthStatus, OperationalStatus | Format-Table -AutoSize | Out-String -Width 200"),
                );
            } else if mac {
                log_output(state, "TÁROLÓ", run_cmd("diskutil", &["list"]));
            } else {
                log_output(
                    state,
                    "TÁROLÓ",
                    run_cmd("lsblk", &["-d", "-o", "NAME,TYPE,TRAN,SIZE,MODEL,ROTA"]),
                );
                match run_cmd("smartctl", &["--scan"]) {
                    Some(scan) if !scan.trim().is_empty() => {
                        for dev in scan.lines().filter_map(|l| l.split_whitespace().next()) {
                            let h = run_cmd("smartctl", &["-H", dev]).unwrap_or_default();
                            let verdict = h
                                .lines()
                                .find(|l| l.contains("overall-health") || l.contains("SMART Health Status"))
                                .unwrap_or("SMART állapot nem olvasható (sudo?)");
                            log_msg(state, format!("[SMART] {} -> {}", dev, verdict.trim()));
                        }
                    }
                    _ => log_msg(
                        state,
                        "[SMART] smartctl nincs telepítve / nincs eszköz (sudo apt install smartmontools).",
                    ),
                }
            }
        }
        CardTest::OpticalNic => {
            if win {
                log_output(
                    state,
                    "NIC",
                    run_ps("Get-NetAdapter -Physical | Select-Object Name, InterfaceDescription, Status, LinkSpeed | Format-Table -AutoSize | Out-String -Width 200"),
                );
            } else if mac {
                log_output(
                    state,
                    "NIC",
                    run_cmd(
                        "sh",
                        &["-c", "ifconfig -a | grep -E '^[a-z0-9]+:|status|media'"],
                    ),
                );
            } else if let Ok(rd) = fs::read_dir("/sys/class/net") {
                let mut names: Vec<_> = rd.flatten().map(|e| e.file_name()).collect();
                names.sort();
                for name in names {
                    let name = name.to_string_lossy().to_string();
                    let base = format!("/sys/class/net/{}", name);
                    if name == "lo" || !Path::new(&format!("{}/device", base)).exists() {
                        continue; // virtuális interfész
                    }
                    let rd = |f: &str| {
                        fs::read_to_string(format!("{}/{}", base, f))
                            .map(|s| s.trim().to_string())
                            .unwrap_or_else(|_| "n/a".to_string())
                    };
                    log_msg(
                        state,
                        format!(
                            "[NIC] {} | állapot: {} | link: {} | sebesség: {} Mb/s",
                            name,
                            rd("operstate"),
                            rd("carrier"),
                            rd("speed")
                        ),
                    );
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Hosszabb futású tesztek (külön szálon futnak)
// ---------------------------------------------------------------------------

const MAX_READ_ERRORS: u32 = 200;

fn optical_read_test(
    state: &Arc<Mutex<SharedState>>,
    stop: &AtomicBool,
    raw_path: &str,
    expected: &str,
) {
    let mut device = match OpenOptions::new().read(true).open(raw_path) {
        Ok(f) => f,
        Err(e) => {
            log_msg(
                state,
                format!(
                    "HIBA: Nem nyitható meg ({}) - Futtasd Rendszergazdaként/sudo-val!",
                    e
                ),
            );
            return;
        }
    };
    // Az eszköz mérete (ha lekérdezhető) a folyamatjelzőhöz.
    let device_size = device.seek(SeekFrom::End(0)).ok().filter(|&n| n > 0);
    if device.seek(SeekFrom::Start(0)).is_err() {
        log_msg(state, "HIBA: Az eszköz elejére nem lehet pozicionálni.");
        return;
    }
    let mut context = md5::Context::new();
    let mut buffer = vec![0u8; 64 * SECTOR_SIZE];
    let total_start = Instant::now();
    let mut win_start = Instant::now();
    let mut win_bytes = 0u64;
    let mut total_bytes = 0u64;
    let mut pos = 0u64;
    let mut errors = 0u32;
    let mut skipped = 0u64;
    let mut interrupted = false;
    loop {
        if stop.load(Ordering::SeqCst) {
            interrupted = true;
            break;
        }
        match device.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => {
                context.consume(&buffer[..n]);
                total_bytes += n as u64;
                win_bytes += n as u64;
                pos += n as u64;
                let elapsed = win_start.elapsed().as_secs_f64();
                if elapsed >= 0.4 {
                    let speed = ((win_bytes as f64 / 1048576.0) / elapsed) as f32;
                    if let Ok(mut s) = state.lock() {
                        s.speed_history.push(speed);
                        if s.speed_history.len() > 120 {
                            s.speed_history.remove(0);
                        }
                        if let Some(size) = device_size {
                            s.progress = (pos as f32 / size as f32).min(1.0);
                        }
                        s.status_text = format!(
                            "Olvasva: {:.1} MB | {:.2} MB/s",
                            total_bytes as f64 / 1048576.0,
                            speed
                        );
                    }
                    win_start = Instant::now();
                    win_bytes = 0;
                }
            }
            Err(e) => {
                errors += 1;
                log_msg(
                    state,
                    format!("OLVASÁSI HIBA {} MB-nál: {}", pos / 1048576, e),
                );
                if errors >= MAX_READ_ERRORS {
                    log_msg(
                        state,
                        format!(
                            "A teszt megszakítva: {} olvasási hiba után.",
                            MAX_READ_ERRORS
                        ),
                    );
                    break;
                }
                // Hibás szektor átugrása (az MD5-be ez már nem kerül bele).
                pos += SECTOR_SIZE as u64;
                skipped += SECTOR_SIZE as u64;
                if device.seek(SeekFrom::Start(pos)).is_err() {
                    break;
                }
            }
        }
    }
    let calc_md5 = format!("{:x}", context.compute());
    let secs = total_start.elapsed().as_secs_f64();
    let avg = if secs > 0.0 {
        (total_bytes as f64 / 1048576.0) / secs
    } else {
        0.0
    };
    log_msg(
        state,
        format!(
            "{}: {:.2} MB | Átlag: {:.2} MB/s | Hibák: {} (kihagyva: {} KB) | MD5: {}",
            if interrupted { "MEGSZAKÍTVA" } else { "KÉSZ" },
            total_bytes as f64 / 1048576.0,
            avg,
            errors,
            skipped / 1024,
            calc_md5
        ),
    );
    if interrupted {
        return;
    }
    if !expected.is_empty() {
        if calc_md5 == expected {
            log_msg(state, "[SIKER] Az MD5 hash bitpontosan megegyezik!");
        } else {
            log_msg(state, "[HIBA] Az MD5 hash NEM egyezik!");
        }
    }
}

fn optical_boot_analysis(state: &Arc<Mutex<SharedState>>, raw_path: &str) {
    let mut device = match OpenOptions::new().read(true).open(raw_path) {
        Ok(f) => f,
        Err(e) => {
            log_msg(state, format!("HIBA: {}", e));
            return;
        }
    };
    let mut boot_area = vec![0u8; 20 * SECTOR_SIZE];
    match device.read_exact(&mut boot_area) {
        Ok(_) => {
            if let Some(info) = analyze_boot_area(&boot_area) {
                log_msg(state, format_boot_info(&info));
            }
        }
        Err(e) => log_msg(state, format!("Boot olvasási hiba: {}", e)),
    }
}

fn optical_firmware_cache_test(state: &Arc<Mutex<SharedState>>, drive_input: &str, raw_path: &str) {
    // Firmware / modell információ
    if cfg!(target_os = "windows") {
        let d = drive_input.replace(':', "").to_uppercase();
        let ps = format!(
            "Get-CimInstance Win32_CDROMDrive | Where-Object {{ $_.Drive -eq '{}:' }} | Select-Object Name, PNPDeviceID | Format-List",
            d
        );
        log_output(state, "FW", run_ps(&ps));
    } else if cfg!(target_os = "macos") {
        log_output(
            state,
            "FW",
            run_cmd("system_profiler", &["SPDiscBurningDataType"]),
        );
    } else {
        let info = run_cmd(
            "udevadm",
            &["info", "--query=property", &format!("--name={}", raw_path)],
        )
        .unwrap_or_default();
        let wanted: Vec<&str> = info
            .lines()
            .filter(|l| {
                [
                    "ID_MODEL=",
                    "ID_VENDOR=",
                    "ID_REVISION=",
                    "ID_SERIAL_SHORT=",
                    "ID_CDROM_MEDIA_",
                ]
                .iter()
                .any(|k| l.starts_with(k))
            })
            .collect();
        if wanted.is_empty() {
            log_msg(
                state,
                "[FW] udevadm nem adott információt (nincs udev / nincs meghajtó).",
            );
        }
        for l in wanted {
            log_msg(state, format!("[FW] {}", l));
        }
    }
    // Cache-teszt: ugyanazon blokk kétszeri olvasása; a második a meghajtó cache-éből jön.
    let mut device = match OpenOptions::new().read(true).open(raw_path) {
        Ok(f) => f,
        Err(e) => {
            log_msg(state, format!("HIBA: {}", e));
            return;
        }
    };
    for kb in [64usize, 512, 1024, 2048, 4096] {
        let mut buf = vec![0u8; kb * 1024];
        let offset = 16 * SECTOR_SIZE as u64;
        if device.seek(SeekFrom::Start(offset)).is_ok() && device.read_exact(&mut buf).is_ok() {
            let _ = device.seek(SeekFrom::Start(offset));
            let st = Instant::now();
            if device.read_exact(&mut buf).is_ok() {
                let spd = (kb as f64 / 1024.0) / st.elapsed().as_secs_f64().max(1e-9);
                log_msg(
                    state,
                    format!("Blokk: {:>4} KB -> Cache olvasás: {:.2} MB/s", kb, spd),
                );
            }
        } else {
            log_msg(
                state,
                format!(
                    "Blokk: {:>4} KB -> nem olvasható (nincs lemez / túl rövid?)",
                    kb
                ),
            );
        }
    }
}

fn generate_overburn_image(
    state: &Arc<Mutex<SharedState>>,
    stop: &AtomicBool,
    sectors: u64,
    fname: &str,
    mname: &str,
) {
    let mut file = match File::create(fname) {
        Ok(f) => f,
        Err(e) => {
            log_msg(state, format!("Fájl hiba: {}", e));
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
            drop(file);
            let _ = fs::remove_file(fname);
            log_msg(
                state,
                "Image-generálás megszakítva, a részleges fájl törölve.",
            );
            return;
        }
        let w = (sectors - written).min(chunk_sec);
        let slice = &buf[..(w as usize) * SECTOR_SIZE];
        if let Err(e) = file.write_all(slice) {
            drop(file);
            let _ = fs::remove_file(fname);
            log_msg(state, format!("ÍRÁSI HIBA (elfogyott a hely?): {}", e));
            return;
        }
        ctx.consume(slice);
        written += w;
        if let Ok(mut s) = state.lock() {
            s.progress = written as f32 / sectors as f32;
        }
    }
    if let Err(e) = file.sync_all() {
        log_msg(state, format!("Figyelem: lemezre írás (sync) hiba: {}", e));
    }
    let hash = format!("{:x}", ctx.compute());
    if let Err(e) = fs::write(mname, format!("{} *{}\n", hash, fname)) {
        log_msg(state, format!("Az MD5 fájl nem menthető: {}", e));
    }
    log_msg(
        state,
        format!("KÉSZ: {} | MD5: {} (mentve: {})", fname, hash, mname),
    );
}

fn burn_image(state: &Arc<Mutex<SharedState>>, iso: &str, drive_input: &str) {
    if !Path::new(iso).is_file() {
        log_msg(state, format!("HIBA: A(z) '{}' fájl nem található.", iso));
        return;
    }
    let drive = drive_input.trim();
    let result = if cfg!(target_os = "windows") {
        // A Windows beépített írója (isoburn.exe) – nyers ISO-t is kiír.
        let letter = format!("{}:", drive.replace(':', "").to_uppercase());
        log_msg(state, format!("Írás: isoburn.exe /Q {} {}", letter, iso));
        Command::new("isoburn.exe")
            .args(["/Q", &letter, iso])
            .status()
    } else if cfg!(target_os = "macos") {
        log_msg(state, format!("Írás: hdiutil burn {}", iso));
        Command::new("hdiutil").args(["burn", iso]).status()
    } else {
        let dev = resolve_raw_device_path(drive);
        log_msg(
            state,
            format!("Írás: xorriso -as cdrecord -v dev={} -eject {}", dev, iso),
        );
        log_msg(
            state,
            "Megjegyzés: a túlírt (overburn) image-hez a meghajtónak/írónak támogatnia kell a túlírást.",
        );
        Command::new("xorriso")
            .args([
                "-as",
                "cdrecord",
                "-v",
                &format!("dev={}", dev),
                "-eject",
                iso,
            ])
            .status()
    };
    match result {
        Ok(s) if s.success() => log_msg(state, "[KÉSZ] Az író parancs sikeresen lefutott."),
        Ok(s) => log_msg(
            state,
            format!("[HIBA] Az író parancs hibával állt le: {}", s),
        ),
        Err(e) => log_msg(
            state,
            format!(
                "[HIBA] Az író eszköz nem indítható ({}). Linuxon: sudo apt install xorriso.",
                e
            ),
        ),
    }
}

fn storage_benchmark(state: &Arc<Mutex<SharedState>>, target: &str) {
    let dir = PathBuf::from(target.trim());
    if !dir.is_dir() {
        log_msg(
            state,
            format!("HIBA: '{}' nem létező mappa / meghajtó.", target),
        );
        return;
    }
    let path = dir.join("a_t_i_bench.tmp");
    let data = vec![0x5Au8; 1024 * 1024];
    let w_start = Instant::now();
    let mut f = match File::create(&path) {
        Ok(file) => file,
        Err(e) => {
            log_msg(state, format!("HIBA: {}", e));
            return;
        }
    };
    for i in 0..128 {
        if let Err(e) = f.write_all(&data) {
            log_msg(state, format!("ÍRÁSI HIBA ({} MB-nál): {}", i, e));
            drop(f);
            let _ = fs::remove_file(&path);
            return;
        }
        if let Ok(mut s) = state.lock() {
            s.progress = (i as f32) / 256.0;
        }
    }
    let _ = f.sync_all();
    drop(f);
    let w_sec = w_start.elapsed().as_secs_f64().max(1e-9);
    let r_start = Instant::now();
    let mut read_ok = true;
    match File::open(&path) {
        Ok(mut rf) => {
            let mut rbuf = vec![0u8; 1024 * 1024];
            for i in 0..128 {
                if rf.read_exact(&mut rbuf).is_err() {
                    read_ok = false;
                    break;
                }
                if let Ok(mut s) = state.lock() {
                    s.progress = 0.5 + (i as f32) / 256.0;
                }
            }
        }
        Err(_) => read_ok = false,
    }
    let r_sec = r_start.elapsed().as_secs_f64().max(1e-9);
    let _ = fs::remove_file(&path);
    log_msg(
        state,
        format!(
            "Írás (Cache-flush): {:.2} MB/s | Olvasás: {:.2} MB/s{}",
            128.0 / w_sec,
            128.0 / r_sec,
            if read_ok { "" } else { " (olvasási hiba!)" }
        ),
    );
    log_msg(
        state,
        "Megjegyzés: az olvasási érték az operációs rendszer gyorsítótárát is tükrözheti.",
    );
}

// ---------------------------------------------------------------------------
// Bootolható eszköz (Memtest86+)
// ---------------------------------------------------------------------------

const MEMTEST_VERSION: &str = "9.20";

fn memtest_download_url() -> String {
    format!(
        "https://memtest.org/download/v{v}/mt86plus_{v}.binaries.zip",
        v = MEMTEST_VERSION
    )
}

fn download_and_extract(url: &str, zip: &Path, dest: &Path) -> bool {
    if cfg!(target_os = "windows") {
        let ps = format!(
            "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; Invoke-WebRequest -UseBasicParsing -Uri '{}' -OutFile '{}'; Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
            url,
            zip.display(),
            zip.display(),
            dest.display()
        );
        Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    } else {
        let dl = Command::new("curl")
            .args(["-fL", "--retry", "2", "-o"])
            .arg(zip)
            .arg(url)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        dl && Command::new("unzip")
            .arg("-o")
            .arg(zip)
            .arg("-d")
            .arg(dest)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
}

#[derive(Debug, Default, PartialEq)]
struct MemtestFiles {
    efi64: Option<PathBuf>,
    efi32: Option<PathBuf>,
    bin: Option<PathBuf>,
}

/// A kicsomagolt fájlok közül kiválasztja az x86 UEFI (64/32 bites) és a Legacy BIOS binárist.
fn pick_memtest_files(files: &[PathBuf]) -> MemtestFiles {
    let mut sorted: Vec<&PathBuf> = files.iter().collect();
    sorted.sort();
    let name = |p: &PathBuf| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    };
    let ext = |p: &PathBuf| {
        p.extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    };
    let foreign = |n: &str| {
        ["aa64", "arm", "loong", "riscv"]
            .iter()
            .any(|k| n.contains(k))
    };
    let is32 = |n: &str| n.contains("32") && !n.contains("64");
    let mut out = MemtestFiles::default();
    for p in &sorted {
        let n = name(p);
        if foreign(&n) {
            continue;
        }
        match ext(p).as_str() {
            "efi" if is32(&n) => {
                out.efi32.get_or_insert_with(|| (*p).clone());
            }
            "efi" => {
                out.efi64.get_or_insert_with(|| (*p).clone());
            }
            "bin" if !is32(&n) => {
                // 64 bites (vagy egységes) bináris az előnyös
                if out.bin.is_none() || n.contains("64") {
                    out.bin = Some((*p).clone());
                }
            }
            "bin" => {
                out.bin.get_or_insert_with(|| (*p).clone());
            }
            _ => {}
        }
    }
    out
}

fn build_grub_cfg(efi_name: Option<&str>, bin_name: Option<&str>) -> String {
    let mut cfg = String::from("set timeout=15\nset default=0\n\n");
    if let Some(e) = efi_name {
        cfg.push_str(&format!(
            "menuentry \"Memtest86+ (UEFI)\" {{\n    chainloader /EFI/BOOT/{}\n}}\n\n",
            e
        ));
    }
    if let Some(b) = bin_name {
        cfg.push_str(&format!(
            "menuentry \"Memtest86+ (Legacy BIOS)\" {{\n    linux /boot/tools/{}\n}}\n",
            b
        ));
    }
    cfg
}

fn create_boot_media(state: &Arc<Mutex<SharedState>>, target: &str) {
    let root = PathBuf::from(target.trim());
    if !root.is_dir() {
        log_msg(
            state,
            format!("[HIBA] '{}' nem létező mappa / meghajtó.", target),
        );
        return;
    }
    let grub_dir = root.join("boot").join("grub");
    let tools_dir = root.join("boot").join("tools");
    let efi_dir = root.join("EFI").join("BOOT");
    for d in [&grub_dir, &tools_dir, &efi_dir] {
        if let Err(e) = fs::create_dir_all(d) {
            log_msg(state, format!("Könyvtár hiba ({}): {}", d.display(), e));
            return;
        }
    }
    let url = memtest_download_url();
    log_msg(state, format!("Memtest86+ letöltése: {}", url));
    let zip_path = tools_dir.join("memtest86plus.zip");
    if !download_and_extract(&url, &zip_path, &tools_dir) {
        log_msg(
            state,
            "[FIGYELEM] Memtest86+ letöltés/kicsomagolás sikertelen (nincs net? curl/unzip hiányzik?). Csak a menü sablon készül el.",
        );
    } else {
        log_msg(state, "[OK] Memtest86+ letöltve és kicsomagolva.");
    }
    let _ = fs::remove_file(&zip_path);

    let mut files = Vec::new();
    collect_files(&tools_dir, &mut files, 0);
    let picked = pick_memtest_files(&files);

    let mut efi_name = None;
    if let Some(src) = &picked.efi64 {
        match fs::copy(src, efi_dir.join("BOOTX64.EFI")) {
            Ok(_) => {
                efi_name = Some("BOOTX64.EFI");
                log_msg(state, "[OK] UEFI (64 bit): EFI/BOOT/BOOTX64.EFI – FAT32 pendrive-ról közvetlenül bootol.");
            }
            Err(e) => log_msg(state, format!("[HIBA] BOOTX64.EFI másolása: {}", e)),
        }
    }
    if let Some(src) = &picked.efi32 {
        match fs::copy(src, efi_dir.join("BOOTIA32.EFI")) {
            Ok(_) => log_msg(state, "[OK] UEFI (32 bit): EFI/BOOT/BOOTIA32.EFI"),
            Err(e) => log_msg(state, format!("[HIBA] BOOTIA32.EFI másolása: {}", e)),
        }
    }
    let bin_name = picked
        .bin
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_string());
    if let (Some(src), Some(name)) = (&picked.bin, &bin_name) {
        let dst = tools_dir.join(name);
        if src != &dst {
            let _ = fs::copy(src, &dst);
        }
    }
    if picked.efi64.is_none() && picked.bin.is_none() {
        log_msg(
            state,
            "[FIGYELEM] Nem található Memtest86+ binárisok a letöltött csomagban; kézzel másold a boot/tools mappába.",
        );
    }
    let cfg = build_grub_cfg(efi_name, bin_name.as_deref());
    let cfg_path = grub_dir.join("grub.cfg");
    match fs::write(&cfg_path, cfg) {
        Ok(_) => log_msg(
            state,
            format!("[KÉSZ] Boot menü létrehozva: {}", cfg_path.display()),
        ),
        Err(e) => log_msg(state, format!("[HIBA] grub.cfg írása: {}", e)),
    }
    log_msg(
        state,
        "Legacy BIOS bootoláshoz a GRUB-ot telepíteni kell az eszközre, pl. Linuxon: sudo grub-install --target=i386-pc --boot-directory=<mount>/boot /dev/sdX",
    );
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
                    let threads = thread::available_parallelism()
                        .map(|n| n.get())
                        .unwrap_or(4);
                    let total_ops = Arc::new(Mutex::new(0u64));
                    let mut handles = Vec::new();
                    let start = Instant::now();
                    for _ in 0..threads {
                        let stop_t = Arc::clone(&stop);
                        let ops_t = Arc::clone(&total_ops);
                        handles.push(thread::spawn(move || {
                            let mut local_ops = 0u64;
                            let mut acc = 1.0001_f64;
                            while start.elapsed().as_secs() < secs && !stop_t.load(Ordering::SeqCst)
                            {
                                for _ in 0..100_000 {
                                    acc = (acc * 1.000001).sqrt() + 0.5;
                                }
                                local_ops += 100_000;
                            }
                            if !acc.is_nan() {
                                *ops_t.lock().unwrap() += local_ops;
                            }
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
                    log_msg(
                        &state,
                        format!(
                            "CPU TESZT KÉSZ ({} szál) | Teljesítmény: {:.2} MOPS",
                            threads, mops
                        ),
                    );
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
                log_msg(
                    &state,
                    format!(
                        "Szerver figyel a {} porton (UDP felderítés: {})...",
                        BENCH_PORT, DISCOVERY_PORT
                    ),
                );
                if let Some(ip) = local_ip() {
                    log_msg(
                        &state,
                        format!("A szerver IP-címe: {} (ezt add meg a kliensen)", ip),
                    );
                }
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
                        log_msg(
                            &state,
                            format!(
                                "Mérés kész ({}) -> Fogadás: {:.2} MB/s | Küldés: {:.2} MB/s",
                                addr, rx_spd, tx_spd
                            ),
                        );
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            });
        }
        ui.horizontal(|ui| {
ui.label("Szerver IP (üres = Auto-keresés):");
ui.text_edit_singleline(&mut self.lan_target_ip);
if ui.button("2. KLIENS MÓD (Oda-Vissza Teszt)").clicked() {
let manual_ip = self.lan_target_ip.trim().to_string();
self.start_task("LAN Kliens Sebességmérés", move |state, _| {
let mut target: Option<IpAddr> = manual_ip.parse().ok();
if target.is_none() {
if let Ok(udp) = UdpSocket::bind("0.0.0.0:0") {
let _ = udp.set_broadcast(true);
let _ = udp.set_read_timeout(Some(Duration::from_secs(2)));
let _ = udp.send_to(b"ALLTESTS_DISCOVER", format!("255.255.255.255:{}", DISCOVERY_PORT));
let mut buf = [0u8; 64];
if let Ok((len, src)) = udp.recv_from(&mut buf) {
if &buf[..len] == b"ALLTESTS_HERE" {
target = Some(src.ip());
}
}
}
}
let ip = match target {
Some(i) => i,
None => {
log_msg(&state, "[HIBA] Nem található szerver (Tűzfal blokkolhatja az UDP felderítést).");
return;
}
};
let addr = SocketAddr::new(ip, BENCH_PORT);
let p_start = Instant::now();
let mut stream = match TcpStream::connect_timeout(&addr, Duration::from_secs(4)) {
Ok(s) => s,
Err(e) => {
log_msg(&state, format!("[TŰZFAL / ÁTJÁRÓ HIBA] TCP {} port elérhetetlen: {}", BENCH_PORT, e));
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
                    for (p, name) in [
                        (22, "SSH"),
                        (80, "HTTP"),
                        (443, "HTTPS"),
                        (445, "SMB"),
                        (3389, "RDP"),
                        (BENCH_PORT, "a_t_i Bench"),
                    ] {
                        if let Ok(addr) = format!("{}:{}", host, p).parse::<SocketAddr>() {
                            let res =
                                match TcpStream::connect_timeout(&addr, Duration::from_millis(700))
                                {
                                    Ok(_) => "[NYITVA] Elérhető".to_string(),
                                    Err(e) => match e.kind() {
                                        io::ErrorKind::TimedOut => {
                                            "[BLOKKOLVA] Tűzfal / Átjáró hiba (Timeout)".to_string()
                                        }
                                        io::ErrorKind::ConnectionRefused => {
                                            "[ZÁRVA] Gép elérhető, szolgáltatás nem fut".to_string()
                                        }
                                        _ => format!("[HIBA] {}", e),
                                    },
                                };
                            log_msg(&state, format!("Port {:<5} ({:<14}) -> {}", p, name, res));
                        } else {
                            log_msg(
                                &state,
                                format!("[HIBA] '{}' nem érvényes IP-cím (pl. 192.168.1.1).", host),
                            );
                            return;
                        }
                    }
                });
            }
        });
    }
}
fn main() -> eframe::Result<()> {
    let args: Vec<String> = env::args().collect();
    if args.len() > 1 {
        let flag = args[1].to_lowercase();
        if flag == "-h" || flag == "--help" || flag == "-help" || flag == "-?" || flag == "/?" {
            print_cli_help();
            return Ok(());
        }
        if flag == "--cli" || flag == "-cli" {
            run_cli_mode(&args);
            return Ok(());
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1020.0, 700.0])
            .with_title(format!(
                "All Tests Informatical Pieces (a_t_i) v{}",
                APP_VERSION
            )),
        ..Default::default()
    };
    eframe::run_native(
        "All Tests Informatical Pieces (a_t_i)",
        options,
        Box::new(|_cc| Ok(Box::new(AllTestsApp::default()))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_device_path_resolution() {
        if cfg!(target_os = "windows") {
            assert_eq!(resolve_raw_device_path("d:"), r"\\.\D:");
        } else {
            assert_eq!(resolve_raw_device_path("sr0"), "/dev/sr0");
            assert_eq!(resolve_raw_device_path(" /dev/sr1 "), "/dev/sr1");
        }
    }

    #[test]
    fn json_report_is_valid_and_escaped() {
        let logs = vec!["a \"idézet\"".to_string(), "C:\\x\ttab\r\nsor".to_string()];
        let out = build_report(&logs, "json", 42);
        assert!(out.contains("\"timestamp\": 42"));
        assert!(out.contains("a \\\"idézet\\\""));
        assert!(out.contains("C:\\\\x\\ttab\\r\\nsor"));
        assert!(!out.contains('\t'));
        assert_eq!(json_escape("\u{1}"), "\\u0001");
    }

    #[test]
    fn markdown_and_text_reports() {
        let logs = vec!["sor".to_string()];
        assert!(build_report(&logs, "md", 1).contains("```text\nsor\n```"));
        assert!(build_report(&logs, "txt", 1).contains("RIPORT (1)"));
    }

    #[test]
    fn boot_area_detection() {
        let mut area = vec![0u8; 20 * SECTOR_SIZE];
        let none = analyze_boot_area(&area).unwrap();
        assert!(!none.mbr && !none.iso9660 && !none.el_torito);
        area[510] = 0x55;
        area[511] = 0xAA;
        area[16 * SECTOR_SIZE + 1..16 * SECTOR_SIZE + 6].copy_from_slice(b"CD001");
        let sig = b"EL TORITO SPECIFICATION";
        area[17 * SECTOR_SIZE + 7..17 * SECTOR_SIZE + 7 + sig.len()].copy_from_slice(sig);
        let info = analyze_boot_area(&area).unwrap();
        assert!(info.mbr && info.iso9660 && info.el_torito);
        assert!(analyze_boot_area(&[0u8; 100]).is_none());
    }

    #[test]
    fn ram_test_finds_no_errors_and_honours_stop() {
        let stop = AtomicBool::new(false);
        assert_eq!(ram_pattern_test(1, &stop, |_| {}), Ok(0));
        stop.store(true, Ordering::SeqCst);
        let mut calls = 0;
        assert_eq!(ram_pattern_test(1, &stop, |_| calls += 1), Ok(0));
        assert_eq!(calls, 0);
    }

    #[test]
    fn word_matching_avoids_false_positives() {
        assert!(has_word("lsi sas controller", "sas"));
        assert!(!has_word("message passing", "sas"));
        assert!(!is_optical_nic_text("microsoft optical mouse"));
        assert!(is_optical_nic_text(
            "intel 82599es 10-gigabit sfi/sfp+ network connection"
        ));
    }

    #[test]
    fn linux_card_scan() {
        let lspci = "00:1f.2 SATA controller: Intel Corporation AHCI\n\
                     03:00.0 Ethernet controller: Intel 82599ES 10-Gigabit SFI/SFP+ Network Connection\n\
                     00:16.3 Serial controller: Intel AMT SOL";
        let serial = "serinfo:1.0\n0: uart:16550A port:000003F8 irq:4\n1: uart:unknown port:000002F8 irq:3\n";
        let mut r = CardAvailability::default();
        scan_linux_cards(lspci, serial, false, &mut r);
        assert!(r.has_sata_sas_m2 && r.has_optical_nic && r.has_com);
        assert!(!r.has_lpt);
        assert_eq!(
            r.details
                .iter()
                .filter(|d| d.starts_with("COM: /dev/ttyS"))
                .count(),
            1
        );
        let mut empty = CardAvailability::default();
        scan_linux_cards("", "0: uart:unknown port:000003F8 irq:4", false, &mut empty);
        assert!(!empty.has_com);
    }

    #[test]
    fn windows_card_scan() {
        let csv = "\"Name\",\"PNPClass\"\n\"Communications Port (COM1)\",\"Ports\"\n\"ECP Printer Port (LPT1)\",\"Ports\"\n\"Standard SATA AHCI Controller\",\"HDC\"\n\"Microsoft Optical Mouse\",\"Mouse\"";
        let mut r = CardAvailability::default();
        scan_windows_cards(
            csv,
            "Intel(R) Ethernet Connection\nMellanox SFP+ Adapter",
            &mut r,
        );
        assert!(r.has_com && r.has_lpt && r.has_sata_sas_m2 && r.has_optical_nic);
        let mut m = CardAvailability::default();
        scan_windows_cards(csv, "Microsoft Optical Mouse", &mut m);
        assert!(!m.has_optical_nic);
    }

    #[test]
    fn memtest_file_selection_and_grub_cfg() {
        let files: Vec<PathBuf> = [
            "x/memtest32.efi",
            "x/memtest64.efi",
            "x/memtest64.bin",
            "x/memtest32.bin",
            "x/memtestaa64.efi",
            "x/README.txt",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        let p = pick_memtest_files(&files);
        assert_eq!(p.efi64, Some(PathBuf::from("x/memtest64.efi")));
        assert_eq!(p.efi32, Some(PathBuf::from("x/memtest32.efi")));
        assert_eq!(p.bin, Some(PathBuf::from("x/memtest64.bin")));
        let cfg = build_grub_cfg(Some("BOOTX64.EFI"), Some("memtest64.bin"));
        assert!(cfg.contains("menuentry \"Memtest86+ (UEFI)\""));
        assert!(cfg.contains("linux /boot/tools/memtest64.bin"));
        assert!(memtest_download_url().starts_with("https://memtest.org/download/v"));
    }

    #[test]
    fn overburn_image_sizes_match_disc_capacity() {
        let mib = |s: u64| s * SECTOR_SIZE as u64 / 1_048_576;
        assert_eq!(mib(CD_OVERBURN_SECTORS), 703);
        assert_eq!(mib(DVD_OVERBURN_SECTORS), 4483);
    }
}
