use crate::base::state::*;
use std::fs::{self};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

pub fn resolve_raw_device_path(input: &str) -> String {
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

// ---------------------------------------------------------------------------
// Segédfüggvények
// ---------------------------------------------------------------------------

pub fn run_cmd(program: &str, args: &[&str]) -> Option<String> {
    Command::new(program).args(args).output().ok().map(|o| {
        let mut text = String::from_utf8_lossy(&o.stdout).to_string();
        let err = String::from_utf8_lossy(&o.stderr);
        if text.trim().is_empty() && !err.trim().is_empty() {
            text = err.to_string();
        }
        text
    })
}

pub fn run_ps(script: &str) -> Option<String> {
    run_cmd(
        "powershell",
        &["-NoProfile", "-NonInteractive", "-Command", script],
    )
}

/// Parancs kimenetének soronkénti naplózása; hiányzó parancsnál tájékoztat.
pub fn log_output(state: &Arc<Mutex<SharedState>>, title: &str, output: Option<String>) {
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
pub fn has_word(haystack_lower: &str, word: &str) -> bool {
    haystack_lower
        .split(|c: char| !c.is_alphanumeric())
        .any(|t| t == word)
}

pub fn collect_files(dir: &Path, out: &mut Vec<PathBuf>, depth: u32) {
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
}

/// Fájl megnyitása az operációs rendszer alapértelmezett programjával.
pub fn open_path(path: &str) -> Result<(), String> {
    let result = if cfg!(target_os = "windows") {
        Command::new("cmd").args(["/C", "start", "", path]).spawn()
    } else if cfg!(target_os = "macos") {
        Command::new("open").arg(path).spawn()
    } else {
        Command::new("xdg-open").arg(path).spawn()
    };
    result.map(|_| ()).map_err(|e| e.to_string())
}
