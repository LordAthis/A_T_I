use crate::base::sys_exec::*;
use std::fs::{self};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiskInfo {
    pub name: String,
    pub model: String,
    pub size_gb: f64,
    /// pl. "NVMe SSD", "SSD", "HDD", "USB"
    pub kind: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NicInfo {
    pub name: String,
    pub state: String,
    pub speed_mbps: Option<u32>,
}

/// A gép legfontosabb adatai egy helyen (a GUI oldalsávja, a riport és a CLI is ezt használja).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemSummary {
    pub hostname: String,
    pub os: String,
    pub kernel: String,
    pub arch: String,
    pub cpu_model: String,
    pub sockets: Option<usize>,
    pub cores: Option<usize>,
    pub threads: usize,
    pub max_ghz: Option<f64>,
    pub ram_total_mb: u64,
    pub ram_available_mb: u64,
    pub swap_total_mb: u64,
    pub board: String,
    pub bios: String,
    pub gpus: Vec<String>,
    pub disks: Vec<DiskInfo>,
    pub optical: Vec<String>,
    pub nics: Vec<NicInfo>,
}

fn gb(mb: u64) -> String {
    format!("{:.1} GB", mb as f64 / 1024.0)
}

impl SystemSummary {
    pub fn cpu_line(&self) -> String {
        let mut s = self.cpu_model.clone();
        let mut parts = Vec::new();
        if let Some(c) = self.cores {
            parts.push(format!("{} mag", c));
        }
        parts.push(format!("{} szál", self.threads));
        if let Some(g) = self.max_ghz {
            parts.push(format!("max {:.2} GHz", g));
        }
        s.push_str(&format!(" ({})", parts.join(", ")));
        s
    }

    pub fn ram_line(&self) -> String {
        if self.ram_total_mb == 0 {
            return "ismeretlen".to_string();
        }
        let used = self.ram_total_mb.saturating_sub(self.ram_available_mb);
        format!(
            "{} összesen, {} használt, {} szabad",
            gb(self.ram_total_mb),
            gb(used),
            gb(self.ram_available_mb)
        )
    }

    /// Szöveges sorok a riport fejlécéhez és a CLI-hez.
    pub fn lines(&self) -> Vec<String> {
        let mut v = vec![
            format!("Gépnév: {}", self.hostname),
            format!(
                "Operációs rendszer: {} ({} {})",
                self.os, self.kernel, self.arch
            ),
            format!("Processzor: {}", self.cpu_line()),
            format!("Memória: {}", self.ram_line()),
        ];
        if !self.board.trim().is_empty() {
            v.push(format!("Alaplap: {}", self.board));
        }
        if !self.bios.trim().is_empty() {
            v.push(format!("BIOS: {}", self.bios));
        }
        for g in &self.gpus {
            v.push(format!("Videókártya: {}", g));
        }
        for d in &self.disks {
            let model = if d.model.trim().is_empty() {
                String::new()
            } else {
                format!(" – {}", d.model.trim())
            };
            v.push(format!(
                "Háttértár: {}{} ({:.0} GB, {})",
                d.name, model, d.size_gb, d.kind
            ));
        }
        for o in &self.optical {
            v.push(format!("Optikai meghajtó: {}", o));
        }
        for n in &self.nics {
            let speed = n
                .speed_mbps
                .map(|s| format!("{} Mb/s", s))
                .unwrap_or_else(|| "n/a".to_string());
            v.push(format!("Hálózat: {} ({}, {})", n.name, n.state, speed));
        }
        v
    }
}

// ---------------------------------------------------------------------------
// Linux elemzők (tiszta függvények, tesztelhetők)
// ---------------------------------------------------------------------------

pub fn parse_os_release(text: &str) -> String {
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("PRETTY_NAME=") {
            return v.trim().trim_matches('"').to_string();
        }
    }
    String::new()
}

/// (összes MB, elérhető MB, swap MB)
pub fn parse_meminfo(text: &str) -> (u64, u64, u64) {
    let get = |key: &str| -> u64 {
        text.lines()
            .find_map(|l| l.strip_prefix(key))
            .and_then(|r| r.trim().split_whitespace().next())
            .and_then(|n| n.parse::<u64>().ok())
            .map(|kb| kb / 1024)
            .unwrap_or(0)
    };
    (get("MemTotal:"), get("MemAvailable:"), get("SwapTotal:"))
}

#[derive(Debug, Default, PartialEq)]
pub struct CpuInfo {
    pub model: String,
    pub sockets: Option<usize>,
    pub cores: Option<usize>,
    pub max_ghz: Option<f64>,
}

pub fn parse_lscpu(text: &str) -> CpuInfo {
    let mut info = CpuInfo::default();
    let mut cores_per_socket = None;
    for line in text.lines() {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let v = v.trim();
        match k.trim() {
            "Model name" => info.model = v.to_string(),
            "Socket(s)" => info.sockets = v.parse().ok(),
            "Core(s) per socket" => cores_per_socket = v.parse::<usize>().ok(),
            "CPU max MHz" => info.max_ghz = v.parse::<f64>().ok().map(|m| m / 1000.0),
            _ => {}
        }
    }
    if let Some(c) = cores_per_socket {
        info.cores = Some(c * info.sockets.unwrap_or(1));
    }
    info
}

/// `lsblk -dn -b -P -o NAME,SIZE,ROTA,TRAN,MODEL,TYPE` kimenetéből: (háttértárak, optikai meghajtók)
pub fn parse_lsblk_pairs(text: &str) -> (Vec<DiskInfo>, Vec<String>) {
    let mut disks = Vec::new();
    let mut optical = Vec::new();
    for line in text.lines() {
        let map = parse_pairs(line);
        let get = |k: &str| map.iter().find(|(kk, _)| kk == k).map(|(_, v)| v.as_str());
        let name = get("NAME").unwrap_or("").to_string();
        let model = get("MODEL").unwrap_or("").trim().to_string();
        // virtuális eszközök (zram, loop, ram) és 0 méretű csomópontok kihagyása
        let virtual_dev = ["zram", "loop", "ram"].iter().any(|p| name.starts_with(p));
        match get("TYPE").unwrap_or("") {
            "disk" if virtual_dev => {}
            "disk"
                if get("SIZE")
                    .and_then(|s| s.parse::<f64>().ok())
                    .unwrap_or(0.0)
                    < 100e6 => {}
            "disk" => {
                let size_gb = get("SIZE")
                    .and_then(|s| s.parse::<f64>().ok())
                    .unwrap_or(0.0)
                    / 1e9;
                let tran = get("TRAN").unwrap_or("");
                let rota = get("ROTA").unwrap_or("");
                let kind = if tran == "nvme" || name.starts_with("nvme") {
                    "NVMe SSD"
                } else if tran == "usb" {
                    "USB"
                } else if rota == "0" {
                    "SSD"
                } else if rota == "1" {
                    "HDD"
                } else {
                    "?"
                };
                disks.push(DiskInfo {
                    name,
                    model,
                    size_gb,
                    kind: kind.to_string(),
                });
            }
            "rom" => optical.push(format!("{} {}", name, model).trim().to_string()),
            _ => {}
        }
    }
    (disks, optical)
}

/// `KEY="value" KEY2="va lue"` sor szétbontása.
fn parse_pairs(line: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = line.trim();
    while let Some(eq) = rest.find("=\"") {
        let key = rest[..eq].trim().to_string();
        let after = &rest[eq + 2..];
        let Some(end) = after.find('"') else { break };
        out.push((key, after[..end].to_string()));
        rest = after[end + 1..].trim_start();
    }
    out
}

/// `lspci` kimenetéből a videókártyák.
pub fn parse_lspci_gpus(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| {
            let low = l.to_lowercase();
            low.contains("vga compatible controller")
                || low.contains("3d controller")
                || low.contains("display controller")
        })
        .filter_map(|l| l.split_once(": ").map(|(_, d)| d.trim().to_string()))
        .collect()
}

/// `kulcs=érték` sorok (Windows PowerShell kimenet) -> (kulcs, érték) lista.
pub fn parse_kv_lines(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| l.trim().split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

fn read_sys(file: &str) -> String {
    fs::read_to_string(format!("/sys/class/dmi/id/{}", file))
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn linux_nics() -> Vec<NicInfo> {
    let mut v = Vec::new();
    if let Ok(rd) = fs::read_dir("/sys/class/net") {
        let mut names: Vec<String> = rd
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        for name in names {
            let base = format!("/sys/class/net/{}", name);
            if name == "lo" || !std::path::Path::new(&format!("{}/device", base)).exists() {
                continue;
            }
            let rd = |f: &str| {
                fs::read_to_string(format!("{}/{}", base, f))
                    .map(|s| s.trim().to_string())
                    .ok()
            };
            v.push(NicInfo {
                state: rd("operstate").unwrap_or_else(|| "?".into()),
                speed_mbps: rd("speed")
                    .and_then(|s| s.parse::<i64>().ok())
                    .filter(|&s| s > 0)
                    .map(|s| s as u32),
                name,
            });
        }
    }
    v
}

fn gather_linux() -> SystemSummary {
    let mut s = SystemSummary::default();
    s.os = parse_os_release(&fs::read_to_string("/etc/os-release").unwrap_or_default());
    s.hostname = fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|h| h.trim().to_string())
        .unwrap_or_default();
    s.kernel = fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|h| h.trim().to_string())
        .unwrap_or_default();
    s.arch = std::env::consts::ARCH.to_string();
    let cpu = parse_lscpu(&run_cmd("sh", &["-c", "LC_ALL=C lscpu"]).unwrap_or_default());
    s.cpu_model = cpu.model;
    s.sockets = cpu.sockets;
    s.cores = cpu.cores;
    s.max_ghz = cpu.max_ghz;
    let (t, a, sw) = parse_meminfo(&fs::read_to_string("/proc/meminfo").unwrap_or_default());
    s.ram_total_mb = t;
    s.ram_available_mb = a;
    s.swap_total_mb = sw;
    s.board = format!("{} {}", read_sys("board_vendor"), read_sys("board_name"))
        .trim()
        .to_string();
    let bios_date = read_sys("bios_date");
    s.bios = format!("{} {}", read_sys("bios_vendor"), read_sys("bios_version"))
        .trim()
        .to_string();
    if !s.bios.is_empty() && !bios_date.is_empty() {
        s.bios.push_str(&format!(" ({})", bios_date));
    }
    let lsblk = run_cmd(
        "sh",
        &[
            "-c",
            "LC_ALL=C lsblk -dn -b -P -o NAME,SIZE,ROTA,TRAN,MODEL,TYPE 2>/dev/null",
        ],
    )
    .unwrap_or_default();
    let (d, o) = parse_lsblk_pairs(&lsblk);
    s.disks = d;
    s.optical = o;
    s.gpus = parse_lspci_gpus(&run_cmd("sh", &["-c", "lspci 2>/dev/null"]).unwrap_or_default());
    s.nics = linux_nics();
    s
}

fn gather_windows() -> SystemSummary {
    let script = r#"$os=Get-CimInstance Win32_OperatingSystem; $cpu=Get-CimInstance Win32_Processor | Select-Object -First 1; $cs=Get-CimInstance Win32_ComputerSystem; $b=Get-CimInstance Win32_BaseBoard; $bi=Get-CimInstance Win32_BIOS;
"os=$($os.Caption) $($os.Version)"; "host=$($cs.Name)"; "cpu=$($cpu.Name)"; "cores=$($cpu.NumberOfCores)"; "threads=$($cpu.NumberOfLogicalProcessors)"; "mhz=$($cpu.MaxClockSpeed)";
"ram_mb=$([math]::Round($cs.TotalPhysicalMemory/1MB))"; "free_mb=$([math]::Round($os.FreePhysicalMemory/1KB))"; "board=$($b.Manufacturer) $($b.Product)"; "bios=$($bi.SMBIOSBIOSVersion)";
Get-CimInstance Win32_VideoController | ForEach-Object { "gpu=$($_.Name)" };
Get-CimInstance Win32_DiskDrive | ForEach-Object { "disk=$($_.Model)|$([math]::Round($_.Size/1GB))|$($_.MediaType)|$($_.InterfaceType)" };
Get-CimInstance Win32_CDROMDrive | ForEach-Object { "optical=$($_.Name)" };
Get-CimInstance Win32_NetworkAdapter -Filter 'PhysicalAdapter=True' | ForEach-Object { "nic=$($_.NetConnectionID)|$($_.NetEnabled)|$($_.Speed)" }"#;
    let text = run_ps(script).unwrap_or_default();
    let mut s = SystemSummary::default();
    s.arch = std::env::consts::ARCH.to_string();
    for (k, v) in parse_kv_lines(&text) {
        match k.as_str() {
            "os" => s.os = v,
            "host" => s.hostname = v,
            "cpu" => s.cpu_model = v,
            "cores" => s.cores = v.parse().ok(),
            "threads" => s.threads = v.parse().unwrap_or(0),
            "mhz" => s.max_ghz = v.parse::<f64>().ok().map(|m| m / 1000.0),
            "ram_mb" => s.ram_total_mb = v.parse().unwrap_or(0),
            "free_mb" => s.ram_available_mb = v.parse().unwrap_or(0),
            "board" => s.board = v,
            "bios" => s.bios = v,
            "gpu" => s.gpus.push(v),
            "optical" => s.optical.push(v),
            "disk" => {
                let p: Vec<&str> = v.split('|').collect();
                if p.len() >= 4 {
                    let kind = if p[3].eq_ignore_ascii_case("USB") {
                        "USB".to_string()
                    } else if p[2].to_lowercase().contains("fixed") {
                        "Fix lemez".to_string()
                    } else {
                        p[2].to_string()
                    };
                    s.disks.push(DiskInfo {
                        name: p[0].to_string(),
                        model: p[0].to_string(),
                        size_gb: p[1].parse().unwrap_or(0.0),
                        kind,
                    });
                }
            }
            "nic" => {
                let p: Vec<&str> = v.split('|').collect();
                if p.len() >= 3 {
                    s.nics.push(NicInfo {
                        name: p[0].to_string(),
                        state: if p[1].eq_ignore_ascii_case("true") {
                            "up"
                        } else {
                            "down"
                        }
                        .to_string(),
                        speed_mbps: p[2].parse::<u64>().ok().map(|b| (b / 1_000_000) as u32),
                    });
                }
            }
            _ => {}
        }
    }
    s
}

fn gather_macos() -> SystemSummary {
    let mut s = SystemSummary::default();
    let sysctl = |k: &str| {
        run_cmd("sysctl", &["-n", k])
            .map(|t| t.trim().to_string())
            .unwrap_or_default()
    };
    s.os = format!(
        "{} {}",
        run_cmd("sw_vers", &["-productName"])
            .unwrap_or_default()
            .trim(),
        run_cmd("sw_vers", &["-productVersion"])
            .unwrap_or_default()
            .trim()
    );
    s.hostname = run_cmd("hostname", &[])
        .unwrap_or_default()
        .trim()
        .to_string();
    s.kernel = run_cmd("uname", &["-r"])
        .unwrap_or_default()
        .trim()
        .to_string();
    s.arch = std::env::consts::ARCH.to_string();
    s.cpu_model = sysctl("machdep.cpu.brand_string");
    s.cores = sysctl("hw.physicalcpu").parse().ok();
    s.ram_total_mb = sysctl("hw.memsize").parse::<u64>().unwrap_or(0) / 1024 / 1024;
    s.max_ghz = sysctl("hw.cpufrequency_max")
        .parse::<f64>()
        .ok()
        .map(|h| h / 1e9);
    let gpu = run_cmd(
        "sh",
        &[
            "-c",
            "system_profiler SPDisplaysDataType 2>/dev/null | grep 'Chipset Model'",
        ],
    )
    .unwrap_or_default();
    s.gpus = gpu
        .lines()
        .filter_map(|l| l.split_once(':').map(|(_, v)| v.trim().to_string()))
        .collect();
    s.board = sysctl("hw.model");
    s
}

/// A gép adatainak összegyűjtése (lassabb lehet: háttérszálból hívandó).
pub fn gather_summary() -> SystemSummary {
    let mut s = if cfg!(target_os = "windows") {
        gather_windows()
    } else if cfg!(target_os = "macos") {
        gather_macos()
    } else {
        gather_linux()
    };
    if s.threads == 0 {
        s.threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
    }
    if s.cpu_model.is_empty() {
        s.cpu_model = "ismeretlen processzor".to_string();
    }
    s
}

/// Alaplap / BIOS / CPU / RAM / szenzor adatok szövegesen (platformfüggő).
pub fn system_info_text() -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_release_and_meminfo() {
        assert_eq!(
            parse_os_release("NAME=\"Linux Mint\"\nPRETTY_NAME=\"Linux Mint 22.1\"\n"),
            "Linux Mint 22.1"
        );
        let (t, a, s) = parse_meminfo("MemTotal:       16384000 kB\nMemAvailable:    8192000 kB\nSwapTotal:       2048000 kB\n");
        assert_eq!((t, a, s), (16000, 8000, 2000));
    }

    #[test]
    fn lscpu_parsing() {
        let t = "Model name:                              Intel(R) Core(TM) i5-2500S CPU @ 2.70GHz\nSocket(s):                               1\nCore(s) per socket:                      4\nCPU max MHz:                             3700.0000\n";
        let c = parse_lscpu(t);
        assert_eq!(c.cores, Some(4));
        assert_eq!(c.sockets, Some(1));
        assert!((c.max_ghz.unwrap() - 3.7).abs() < 1e-9);
        assert!(c.model.contains("i5-2500S"));
    }

    #[test]
    fn lsblk_parsing() {
        let t = "NAME=\"sda\" SIZE=\"500107862016\" ROTA=\"0\" TRAN=\"sata\" MODEL=\"Samsung SSD 860 \" TYPE=\"disk\"\nNAME=\"nvme0n1\" SIZE=\"256060514304\" ROTA=\"0\" TRAN=\"nvme\" MODEL=\"KXG60\" TYPE=\"disk\"\nNAME=\"sr0\" SIZE=\"1073741312\" ROTA=\"1\" TRAN=\"sata\" MODEL=\"DVDRW\" TYPE=\"rom\"\nNAME=\"sdb\" SIZE=\"1000204886016\" ROTA=\"1\" TRAN=\"sata\" MODEL=\"WDC WD10\" TYPE=\"disk\"\nNAME=\"zram0\" SIZE=\"4000000000\" ROTA=\"0\" TRAN=\"\" MODEL=\"\" TYPE=\"disk\"\nNAME=\"vdb\" SIZE=\"0\" ROTA=\"1\" TRAN=\"\" MODEL=\"\" TYPE=\"disk\"\n";
        let (d, o) = parse_lsblk_pairs(t);
        assert_eq!(d.len(), 3);
        assert_eq!(d[0].kind, "SSD");
        assert_eq!(d[1].kind, "NVMe SSD");
        assert_eq!(d[2].kind, "HDD");
        assert!((d[0].size_gb - 500.1).abs() < 0.1);
        assert_eq!(o, vec!["sr0 DVDRW".to_string()]);
    }

    #[test]
    fn gpu_and_kv_parsing() {
        let t = "00:02.0 VGA compatible controller: Intel Corporation HD Graphics 2000\n00:1f.2 SATA controller: Intel\n";
        assert_eq!(
            parse_lspci_gpus(t),
            vec!["Intel Corporation HD Graphics 2000"]
        );
        let kv = parse_kv_lines("os=Windows 7\ncpu=Intel(R) Pentium(R) 4 CPU = 3.0GHz\nbad line\n");
        assert_eq!(kv[0], ("os".into(), "Windows 7".into()));
        assert_eq!(kv[1].0, "cpu");
    }

    #[test]
    fn summary_lines() {
        let s = SystemSummary {
            cpu_model: "X".into(),
            cores: Some(4),
            threads: 8,
            max_ghz: Some(3.5),
            ram_total_mb: 16384,
            ram_available_mb: 8192,
            ..Default::default()
        };
        assert_eq!(s.cpu_line(), "X (4 mag, 8 szál, max 3.50 GHz)");
        assert!(s
            .ram_line()
            .starts_with("16.0 GB összesen, 8.0 GB használt"));
        assert!(s.lines().iter().any(|l| l.starts_with("Processzor:")));
    }
}
