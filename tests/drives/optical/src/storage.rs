use crate::base::state::*;
use crate::base::sys_exec::*;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub fn storage_benchmark(state: &Arc<Mutex<SharedState>>, target: &str) {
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
// S.M.A.R.T. / NVMe egészségi állapot
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SmartInfo {
    pub device: String,
    pub model: String,
    /// A meghajtó saját összesítése (PASSED / FAILED / OK ...)
    pub health: Option<String>,
    pub temperature_c: Option<i64>,
    pub power_on_hours: Option<u64>,
    pub reallocated: Option<u64>,
    pub pending: Option<u64>,
    pub uncorrectable: Option<u64>,
    pub percent_used: Option<u64>,
    pub media_errors: Option<u64>,
    pub critical_warning: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SmartVerdict {
    Ok,
    Warning(String),
    Critical(String),
}

fn first_number(text: &str) -> Option<u64> {
    let digits: String = text
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == ',' || *c == '.')
        .filter(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

/// A `smartctl -a` szöveges kimenetének elemzése (ATA és NVMe).
pub fn parse_smartctl(text: &str, device: &str) -> SmartInfo {
    let mut info = SmartInfo {
        device: device.to_string(),
        ..Default::default()
    };
    for line in text.lines() {
        let t = line.trim();
        if let Some(v) = t
            .strip_prefix("Device Model:")
            .or_else(|| t.strip_prefix("Model Number:"))
            .or_else(|| t.strip_prefix("Product:"))
        {
            if info.model.is_empty() {
                info.model = v.trim().to_string();
            }
        } else if let Some(v) = t.strip_prefix("SMART overall-health self-assessment test result:")
        {
            info.health = Some(v.trim().to_string());
        } else if let Some(v) = t.strip_prefix("SMART Health Status:") {
            info.health = Some(v.trim().to_string());
        } else if let Some(v) = t.strip_prefix("Percentage Used:") {
            info.percent_used = first_number(v);
        } else if let Some(v) = t.strip_prefix("Power On Hours:") {
            info.power_on_hours = first_number(v);
        } else if let Some(v) = t.strip_prefix("Media and Data Integrity Errors:") {
            info.media_errors = first_number(v);
        } else if let Some(v) = t.strip_prefix("Critical Warning:") {
            info.critical_warning = u64::from_str_radix(v.trim().trim_start_matches("0x"), 16).ok();
        } else if let Some(v) = t.strip_prefix("Temperature:") {
            // NVMe: "Temperature:  35 Celsius"
            if info.temperature_c.is_none() {
                info.temperature_c = first_number(v).map(|n| n as i64);
            }
        } else {
            // ATA attribútum-tábla: ID NÉV FLAG VALUE WORST THRESH TYPE UPDATED WHEN_FAILED RAW
            let tok: Vec<&str> = t.split_whitespace().collect();
            if tok.len() >= 10 {
                if let Ok(id) = tok[0].parse::<u32>() {
                    let raw = first_number(&tok[9..].join(" "));
                    match id {
                        5 => info.reallocated = raw,
                        9 => info.power_on_hours = raw,
                        190 | 194 => {
                            if info.temperature_c.is_none() {
                                info.temperature_c = raw.map(|n| n as i64);
                            }
                        }
                        197 => info.pending = raw,
                        198 => info.uncorrectable = raw,
                        _ => {}
                    }
                }
            }
        }
    }
    info
}

/// Egyszerű, nyíltan dokumentált heurisztika (nem gyártói küszöbök):
/// kritikus = a meghajtó "FAILED" jelzése, függő/javíthatatlan szektor, NVMe kritikus figyelmeztetés, ≥90% kopás.
pub fn evaluate_smart(i: &SmartInfo) -> SmartVerdict {
    if let Some(h) = &i.health {
        let low = h.to_lowercase();
        if low.contains("fail") {
            return SmartVerdict::Critical(format!("A meghajtó FAILED állapotot jelent ({})", h));
        }
    }
    if i.pending.unwrap_or(0) > 0 || i.uncorrectable.unwrap_or(0) > 0 {
        return SmartVerdict::Critical(
            "Függő / javíthatatlan szektorok – azonnali adatmentés javasolt".to_string(),
        );
    }
    if i.critical_warning.unwrap_or(0) != 0 {
        return SmartVerdict::Critical("NVMe kritikus figyelmeztetés jelzés".to_string());
    }
    if i.percent_used.unwrap_or(0) >= 90 {
        return SmartVerdict::Critical("Az SSD elhasználtsága eléri a 90%-ot".to_string());
    }
    let mut warns = Vec::new();
    if i.reallocated.unwrap_or(0) > 0 {
        warns.push(format!(
            "{} újraallokált szektor",
            i.reallocated.unwrap_or(0)
        ));
    }
    if i.media_errors.unwrap_or(0) > 0 {
        warns.push(format!(
            "{} média/adatintegritási hiba",
            i.media_errors.unwrap_or(0)
        ));
    }
    if i.percent_used.unwrap_or(0) >= 80 {
        warns.push("SSD elhasználtság ≥ 80%".to_string());
    }
    if i.temperature_c.unwrap_or(0) >= 60 {
        warns.push(format!(
            "magas hőmérséklet ({} °C)",
            i.temperature_c.unwrap_or(0)
        ));
    }
    if warns.is_empty() {
        SmartVerdict::Ok
    } else {
        SmartVerdict::Warning(warns.join("; "))
    }
}

pub fn format_smart(i: &SmartInfo, v: &SmartVerdict) -> String {
    let opt = |o: Option<u64>| {
        o.map(|n| n.to_string())
            .unwrap_or_else(|| "n/a".to_string())
    };
    let verdict = match v {
        SmartVerdict::Ok => "[OK]".to_string(),
        SmartVerdict::Warning(m) => format!("[FIGYELEM] {}", m),
        SmartVerdict::Critical(m) => format!("[KRITIKUS] {}", m),
    };
    format!(
        "{} {} | összesítés: {} | hőm.: {} °C | üzemóra: {} | újraallokált: {} | függő: {} | javíthatatlan: {} | kopás: {}% | {}",
        i.device,
        i.model,
        i.health.clone().unwrap_or_else(|| "n/a".into()),
        i.temperature_c.map(|t| t.to_string()).unwrap_or_else(|| "n/a".into()),
        opt(i.power_on_hours),
        opt(i.reallocated),
        opt(i.pending),
        opt(i.uncorrectable),
        opt(i.percent_used),
        verdict
    )
}

/// Az összes meghajtó S.M.A.R.T. állapotának lekérdezése és kiértékelése.
pub fn smart_check(state: &Arc<Mutex<SharedState>>) {
    if cfg!(target_os = "windows") {
        let script = "Get-PhysicalDisk | ForEach-Object { $d=$_; $r=$d | Get-StorageReliabilityCounter; \"$($d.FriendlyName)|$($d.HealthStatus)|$($r.Temperature)|$($r.PowerOnHours)|$($r.Wear)|$($r.ReadErrorsTotal)\" }";
        match run_ps(script) {
            Some(text) if !text.trim().is_empty() => {
                for line in text.lines() {
                    let p: Vec<&str> = line.trim().split('|').collect();
                    if p.len() >= 6 {
                        let num = |s: &str| s.trim().parse::<u64>().ok();
                        let info = SmartInfo {
                            device: "Disk".into(),
                            model: p[0].to_string(),
                            health: Some(p[1].to_string()),
                            temperature_c: num(p[2]).map(|n| n as i64),
                            power_on_hours: num(p[3]),
                            percent_used: num(p[4]),
                            media_errors: num(p[5]),
                            ..Default::default()
                        };
                        let mut info = info;
                        if info.health.as_deref() == Some("Healthy") {
                            info.health = Some("OK".into());
                        } else if info.health.as_deref() != Some("OK") {
                            info.health = Some(format!("FAILED ({})", p[1]));
                        }
                        let v = evaluate_smart(&info);
                        log_msg(state, format_smart(&info, &v));
                    }
                }
            }
            _ => log_msg(
                state,
                "[SMART] Nem olvasható (rendszergazdai jog szükséges, vagy a vezérlő nem adja ki).",
            ),
        }
        return;
    }
    let scan = run_cmd("smartctl", &["--scan"]);
    let Some(scan) = scan else {
        log_msg(
            state,
            "[SMART] A smartctl nincs telepítve (Linux: sudo apt install smartmontools, macOS: brew install smartmontools).",
        );
        return;
    };
    let devices: Vec<String> = scan
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .filter(|d| d.starts_with('/'))
        .map(|d| d.to_string())
        .collect();
    if devices.is_empty() {
        log_msg(
            state,
            "[SMART] Nem található S.M.A.R.T.-képes meghajtó (sudo-val próbáld).",
        );
        return;
    }
    for dev in devices {
        let out = run_cmd("smartctl", &["-a", &dev]).unwrap_or_default();
        if out.contains("Permission denied") {
            log_msg(
                state,
                format!("[SMART] {}: hozzáférés megtagadva – futtasd sudo-val.", dev),
            );
            continue;
        }
        let info = parse_smartctl(&out, &dev);
        let v = evaluate_smart(&info);
        log_msg(state, format_smart(&info, &v));
    }
}

#[cfg(test)]
mod smart_tests {
    use super::*;

    const ATA: &str = "Device Model:     Samsung SSD 860 EVO 500GB\nSMART overall-health self-assessment test result: PASSED\nID# ATTRIBUTE_NAME          FLAG     VALUE WORST THRESH TYPE      UPDATED  WHEN_FAILED RAW_VALUE\n  5 Reallocated_Sector_Ct   0x0033   100   100   010    Pre-fail  Always       -       0\n  9 Power_On_Hours          0x0032   097   097   000    Old_age   Always       -       12345\n194 Temperature_Celsius     0x0022   065   050   000    Old_age   Always       -       35 (Min/Max 20/50)\n197 Current_Pending_Sector  0x0032   100   100   000    Old_age   Always       -       0\n198 Offline_Uncorrectable   0x0030   100   100   000    Old_age   Offline      -       0\n";

    const NVME: &str = "Model Number:                       KXG60ZNV256G\nSMART overall-health self-assessment test result: PASSED\nCritical Warning:                   0x00\nTemperature:                        41 Celsius\nPercentage Used:                    3%\nPower On Hours:                     1,234\nMedia and Data Integrity Errors:    0\n";

    #[test]
    fn parses_ata() {
        let i = parse_smartctl(ATA, "/dev/sda");
        assert_eq!(i.model, "Samsung SSD 860 EVO 500GB");
        assert_eq!(i.health.as_deref(), Some("PASSED"));
        assert_eq!(i.power_on_hours, Some(12345));
        assert_eq!(i.temperature_c, Some(35));
        assert_eq!(i.reallocated, Some(0));
        assert_eq!(evaluate_smart(&i), SmartVerdict::Ok);
    }

    #[test]
    fn parses_nvme() {
        let i = parse_smartctl(NVME, "/dev/nvme0");
        assert_eq!(i.temperature_c, Some(41));
        assert_eq!(i.percent_used, Some(3));
        assert_eq!(i.power_on_hours, Some(1234));
        assert_eq!(i.critical_warning, Some(0));
        assert_eq!(evaluate_smart(&i), SmartVerdict::Ok);
    }

    #[test]
    fn verdicts() {
        let mut i = parse_smartctl(ATA, "/dev/sda");
        i.reallocated = Some(8);
        assert!(matches!(evaluate_smart(&i), SmartVerdict::Warning(_)));
        i.pending = Some(2);
        assert!(matches!(evaluate_smart(&i), SmartVerdict::Critical(_)));
        let mut j = parse_smartctl(NVME, "/dev/nvme0");
        j.percent_used = Some(95);
        assert!(matches!(evaluate_smart(&j), SmartVerdict::Critical(_)));
        j.percent_used = Some(3);
        j.health = Some("FAILED!".into());
        assert!(matches!(evaluate_smart(&j), SmartVerdict::Critical(_)));
        assert!(format_smart(&i, &evaluate_smart(&i)).contains("[KRITIKUS]"));
    }
}
