use crate::base::sys_exec::*;
use std::fs::{self};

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
