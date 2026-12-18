use crate::base::download::*;
use crate::base::state::*;
use crate::base::sys_exec::*;
use std::fs::{self};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

// ---------------------------------------------------------------------------
// Bootolható eszköz (Memtest86+)
// ---------------------------------------------------------------------------

pub const MEMTEST_VERSION: &str = "9.20";

pub fn memtest_download_url() -> String {
    format!(
        "https://memtest.org/download/v{v}/mt86plus_{v}.binaries.zip",
        v = MEMTEST_VERSION
    )
}

#[derive(Debug, Default, PartialEq)]
pub struct MemtestFiles {
    pub efi64: Option<PathBuf>,
    pub efi32: Option<PathBuf>,
    pub bin: Option<PathBuf>,
}

/// A kicsomagolt fájlok közül kiválasztja az x86 UEFI (64/32 bites) és a Legacy BIOS binárist.
pub fn pick_memtest_files(files: &[PathBuf]) -> MemtestFiles {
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

pub fn build_grub_cfg(efi_name: Option<&str>, bin_name: Option<&str>) -> String {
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

pub fn create_boot_media(state: &Arc<Mutex<SharedState>>, target: &str) {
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
