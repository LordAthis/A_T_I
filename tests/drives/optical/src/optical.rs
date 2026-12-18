use crate::base::state::*;
use crate::base::sys_exec::*;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub const SECTOR_SIZE: usize = 2048;

pub const CD_OVERBURN_SECTORS: u64 = 360_300;

pub const DVD_OVERBURN_SECTORS: u64 = 2_295_500;

pub const BD_OVERBURN_SECTORS: u64 = 12_219_800;

// ---------------------------------------------------------------------------
// Boot-szekció elemzés
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
pub struct BootInfo {
    pub md5: String,
    pub mbr: bool,
    pub iso9660: bool,
    pub el_torito: bool,
}

pub fn analyze_boot_area(area: &[u8]) -> Option<BootInfo> {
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

pub fn format_boot_info(info: &BootInfo) -> String {
    format!(
        "Boot MD5: {} | MBR (55 AA): {} | ISO9660: {} | El Torito: {}",
        info.md5, info.mbr, info.iso9660, info.el_torito
    )
}

// ---------------------------------------------------------------------------
// Hosszabb futású tesztek (külön szálon futnak)
// ---------------------------------------------------------------------------

pub const MAX_READ_ERRORS: u32 = 200;

pub fn optical_read_test(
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

pub fn optical_boot_analysis(state: &Arc<Mutex<SharedState>>, raw_path: &str) {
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

pub fn optical_firmware_cache_test(
    state: &Arc<Mutex<SharedState>>,
    drive_input: &str,
    raw_path: &str,
) {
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

pub fn generate_overburn_image(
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

pub fn burn_image(state: &Arc<Mutex<SharedState>>, iso: &str, drive_input: &str) {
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn overburn_image_sizes_match_disc_capacity() {
        let mib = |s: u64| s * SECTOR_SIZE as u64 / 1_048_576;
        assert_eq!(mib(CD_OVERBURN_SECTORS), 703);
        assert_eq!(mib(DVD_OVERBURN_SECTORS), 4483);
    }
}
