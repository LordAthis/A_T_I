use crate::base::state::*;
use crate::base::sys_exec::*;
use std::fs::{self, OpenOptions};
use std::path::Path;
use std::sync::{Arc, Mutex};

// ---------------------------------------------------------------------------
// Bővítőkártyák / portok felderítése
// ---------------------------------------------------------------------------

pub fn is_storage_controller_text(low: &str) -> bool {
    has_word(low, "sata")
        || has_word(low, "sas")
        || has_word(low, "nvme")
        || has_word(low, "ahci")
        || has_word(low, "raid")
        || low.contains("nvm express")
        || low.contains("non-volatile memory controller")
        || low.contains("serial attached scsi")
}

pub fn is_optical_nic_text(low: &str) -> bool {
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
pub fn scan_windows_cards(pnp_csv: &str, nic_names: &str, res: &mut CardAvailability) {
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
pub fn scan_linux_cards(
    lspci: &str,
    serial_proc: &str,
    lp_exists: bool,
    res: &mut CardAvailability,
) {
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

pub fn detect_expansion_cards() -> CardAvailability {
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
pub enum CardTest {
    Lpt,
    Com,
    Storage,
    OpticalNic,
}

/// Valódi állapot-lekérdezések a felderített kártyákhoz / portokhoz.
pub fn run_card_test(state: &Arc<Mutex<SharedState>>, kind: CardTest) {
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
