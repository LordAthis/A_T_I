//! Szenzorréteg: hőmérséklet, ventilátor, feszültség, teljesítmény, akkumulátor.
//! Linuxon közvetlenül a sysfs-ből olvas (nem kell hozzá lm-sensors, root sem).

use crate::base::sys_exec::run_ps;
use std::fs;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SensorKind {
    Temp,
    Fan,
    Voltage,
    Power,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SensorReading {
    pub chip: String,
    pub label: String,
    pub kind: SensorKind,
    pub value: f64,
    pub unit: &'static str,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BatteryInfo {
    pub name: String,
    pub status: String,
    pub capacity_pct: Option<u32>,
    /// Kopás: 100% - (jelenlegi teljes kapacitás / tervezett kapacitás)
    pub wear_pct: Option<f64>,
    pub cycles: Option<u32>,
}

fn read_trim(p: &Path) -> Option<String> {
    fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

fn read_num(p: &Path) -> Option<f64> {
    read_trim(p)?.parse::<f64>().ok()
}

/// A hwmon és thermal_zone fák beolvasása. A `hwmon_root` általában `/sys/class/hwmon`,
/// a `thermal_root` pedig `/sys/class/thermal` (teszthez más könyvtár is megadható).
pub fn read_linux_sensors(hwmon_root: &Path, thermal_root: &Path) -> Vec<SensorReading> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(hwmon_root) {
        let mut dirs: Vec<_> = rd.flatten().map(|e| e.path()).collect();
        dirs.sort();
        for dir in dirs {
            let chip = read_trim(&dir.join("name")).unwrap_or_else(|| {
                dir.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default()
            });
            let mut files: Vec<String> = match fs::read_dir(&dir) {
                Ok(rd) => rd
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .collect(),
                Err(_) => continue,
            };
            files.sort();
            for f in files {
                let (prefix, kind, unit, div) = if f.starts_with("temp") && f.ends_with("_input") {
                    ("temp", SensorKind::Temp, "°C", 1000.0)
                } else if f.starts_with("fan") && f.ends_with("_input") {
                    ("fan", SensorKind::Fan, "RPM", 1.0)
                } else if f.starts_with("in") && f.ends_with("_input") {
                    ("in", SensorKind::Voltage, "V", 1000.0)
                } else if f.starts_with("power") && f.ends_with("_input") {
                    ("power", SensorKind::Power, "W", 1_000_000.0)
                } else {
                    continue;
                };
                let idx = &f[prefix.len()..f.len() - "_input".len()];
                if idx.is_empty() || !idx.chars().all(|c| c.is_ascii_digit()) {
                    continue;
                }
                let Some(raw) = read_num(&dir.join(&f)) else {
                    continue;
                };
                let label = read_trim(&dir.join(format!("{}{}_label", prefix, idx)))
                    .unwrap_or_else(|| format!("{}{}", prefix, idx));
                out.push(SensorReading {
                    chip: chip.clone(),
                    label,
                    kind,
                    value: raw / div,
                    unit,
                });
            }
        }
    }
    if let Ok(rd) = fs::read_dir(thermal_root) {
        let mut zones: Vec<_> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .map(|n| n.to_string_lossy().starts_with("thermal_zone"))
                    .unwrap_or(false)
            })
            .collect();
        zones.sort();
        for z in zones {
            if let Some(raw) = read_num(&z.join("temp")) {
                out.push(SensorReading {
                    chip: "thermal".to_string(),
                    label: read_trim(&z.join("type")).unwrap_or_else(|| "zone".to_string()),
                    kind: SensorKind::Temp,
                    value: raw / 1000.0,
                    unit: "°C",
                });
            }
        }
    }
    out
}

/// Linux akkumulátorok a `/sys/class/power_supply` alól.
pub fn read_linux_batteries(root: &Path) -> Vec<BatteryInfo> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(root) else {
        return out;
    };
    let mut dirs: Vec<_> = rd.flatten().map(|e| e.path()).collect();
    dirs.sort();
    for d in dirs {
        if read_trim(&d.join("type")).as_deref() != Some("Battery") {
            continue;
        }
        let full = read_num(&d.join("energy_full")).or_else(|| read_num(&d.join("charge_full")));
        let design = read_num(&d.join("energy_full_design"))
            .or_else(|| read_num(&d.join("charge_full_design")));
        let wear = match (full, design) {
            (Some(f), Some(dz)) if dz > 0.0 => Some(((1.0 - f / dz) * 100.0).max(0.0)),
            _ => None,
        };
        out.push(BatteryInfo {
            name: d
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            status: read_trim(&d.join("status")).unwrap_or_else(|| "?".to_string()),
            capacity_pct: read_num(&d.join("capacity")).map(|v| v as u32),
            wear_pct: wear,
            cycles: read_num(&d.join("cycle_count"))
                .map(|v| v as u32)
                .filter(|&c| c > 0),
        });
    }
    out
}

/// Windows: ACPI hőzónák (a legtöbb gépen rendszergazdai jog kell, és nem mindegyik gép adja).
fn read_windows_sensors() -> Vec<SensorReading> {
    let script = "Get-CimInstance -Namespace root/wmi -ClassName MSAcpi_ThermalZoneTemperature -ErrorAction SilentlyContinue | ForEach-Object { \"$($_.InstanceName)|$($_.CurrentTemperature)\" }";
    let mut out = Vec::new();
    if let Some(text) = run_ps(script) {
        for line in text.lines() {
            if let Some((name, raw)) = line.trim().split_once('|') {
                if let Ok(tenth_kelvin) = raw.trim().parse::<f64>() {
                    out.push(SensorReading {
                        chip: "ACPI".to_string(),
                        label: name.trim().to_string(),
                        kind: SensorKind::Temp,
                        value: tenth_kelvin / 10.0 - 273.15,
                        unit: "°C",
                    });
                }
            }
        }
    }
    out
}

pub fn read_sensors() -> Vec<SensorReading> {
    if cfg!(target_os = "windows") {
        read_windows_sensors()
    } else if cfg!(target_os = "macos") {
        Vec::new()
    } else {
        read_linux_sensors(
            Path::new("/sys/class/hwmon"),
            Path::new("/sys/class/thermal"),
        )
    }
}

pub fn read_batteries() -> Vec<BatteryInfo> {
    if cfg!(target_os = "linux") {
        read_linux_batteries(Path::new("/sys/class/power_supply"))
    } else {
        Vec::new()
    }
}

/// Mit tud a program az adott rendszeren (a "nincs adat" okának kiírásához).
pub fn sensor_support_note() -> &'static str {
    if cfg!(target_os = "windows") {
        "Windows: az ACPI hőzónák rendszergazdai jogot igényelnek, és nem minden gép adja ki őket. A ventilátor/feszültség adatokhoz külső szenzorprogram kell."
    } else if cfg!(target_os = "macos") {
        "macOS: a szenzorok rendszergazdai jogot igénylő eszközzel (powermetrics) érhetők el; ez a verzió még nem olvassa őket."
    } else {
        "Linux: a /sys/class/hwmon alól olvas; ha üres, hiányzik a hardver-monitor kernelmodul (pl. sudo sensors-detect)."
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("a_t_i_test_{}_{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn hwmon_parsing() {
        let root = tmp("hwmon");
        let hw = root.join("hwmon0");
        fs::create_dir_all(&hw).unwrap();
        fs::write(hw.join("name"), "coretemp\n").unwrap();
        fs::write(hw.join("temp1_input"), "45500\n").unwrap();
        fs::write(hw.join("temp1_label"), "Package id 0\n").unwrap();
        fs::write(hw.join("fan1_input"), "1144\n").unwrap();
        fs::write(hw.join("in0_input"), "1212\n").unwrap();
        fs::write(hw.join("power1_input"), "15000000\n").unwrap();
        fs::write(hw.join("temp2_max"), "100000\n").unwrap(); // nem _input: kihagyandó
        let th = root.join("thermal");
        fs::create_dir_all(th.join("thermal_zone0")).unwrap();
        fs::write(th.join("thermal_zone0/temp"), "50000\n").unwrap();
        fs::write(th.join("thermal_zone0/type"), "acpitz\n").unwrap();
        let r = read_linux_sensors(&root, &th);
        let _ = fs::remove_dir_all(&root);
        // a `root` maga is "hwmon-gyökér": a hwmon0 mappát és a thermal mappát is bejárja
        assert!(r.iter().any(|s| s.label == "Package id 0"
            && s.kind == SensorKind::Temp
            && (s.value - 45.5).abs() < 1e-9));
        assert!(r
            .iter()
            .any(|s| s.kind == SensorKind::Fan && s.value == 1144.0));
        assert!(r
            .iter()
            .any(|s| s.kind == SensorKind::Voltage && (s.value - 1.212).abs() < 1e-9));
        assert!(r
            .iter()
            .any(|s| s.kind == SensorKind::Power && (s.value - 15.0).abs() < 1e-9));
        assert!(r.iter().any(|s| s.chip == "thermal" && s.label == "acpitz"));
        assert_eq!(r.iter().filter(|s| s.kind == SensorKind::Temp).count(), 2);
    }

    #[test]
    fn battery_parsing() {
        let root = tmp("bat");
        let b = root.join("BAT0");
        fs::create_dir_all(&b).unwrap();
        fs::write(b.join("type"), "Battery\n").unwrap();
        fs::write(b.join("status"), "Discharging\n").unwrap();
        fs::write(b.join("capacity"), "80\n").unwrap();
        fs::write(b.join("energy_full"), "40000000\n").unwrap();
        fs::write(b.join("energy_full_design"), "50000000\n").unwrap();
        fs::write(b.join("cycle_count"), "312\n").unwrap();
        let ac = root.join("AC");
        fs::create_dir_all(&ac).unwrap();
        fs::write(ac.join("type"), "Mains\n").unwrap();
        let r = read_linux_batteries(&root);
        let _ = fs::remove_dir_all(&root);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].capacity_pct, Some(80));
        assert_eq!(r[0].cycles, Some(312));
        assert!((r[0].wear_pct.unwrap() - 20.0).abs() < 1e-9);
    }
}
