//! Beállítások (`settings.inf`): két példányban él.
//!
//! * a rendszer ideiglenes mappájában (`<TMP>/a_t_i/settings.inf`) – ez az **alapértelmezett** forrás,
//!   így ugyanaz a beállítás érvényes, bárhonnan indítjuk a programot;
//! * a program (exe) mellett – ide mindig klónozódik a "Rendszer-TMP" példány, hogy a program
//!   hordozható maradjon. Ha a TMP példány hiányzik (pl. újraindítás után törlődött), a program
//!   melletti példányból áll vissza.
//!
//! Formátum: egyszerű `kulcs=érték` sorok, `#` kezdetű sor megjegyzés.

use std::path::{Path, PathBuf};

pub const SETTINGS_FILE: &str = "settings.inf";

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// "dark" | "light" | "custom"
    pub skin: String,
    /// Napló: az összes napló látszik-e (különben csak az aktuális fülé).
    pub all_logs: bool,
    /// Napló megnyitás formátuma: 0 = TXT, 1 = JSON, 2 = MD.
    pub log_format: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            skin: "dark".to_string(),
            all_logs: false,
            log_format: 0,
        }
    }
}

impl Settings {
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let (k, v) = (k.trim().to_lowercase(), v.trim());
            match k.as_str() {
                "skin" => {
                    let v = v.to_lowercase();
                    if ["dark", "light", "custom"].contains(&v.as_str()) {
                        s.skin = v;
                    }
                }
                "all_logs" => {
                    s.all_logs = matches!(v.to_lowercase().as_str(), "1" | "true" | "igen")
                }
                "log_format" => {
                    if let Ok(n) = v.parse::<usize>() {
                        if n <= 2 {
                            s.log_format = n;
                        }
                    }
                }
                _ => {}
            }
        }
        s
    }

    pub fn to_text(&self, version: &str) -> String {
        format!(
            "# a_t_i beállítások (v{})\n# skin: dark | light | custom\nskin={}\nall_logs={}\nlog_format={}\n",
            version,
            self.skin,
            if self.all_logs { 1 } else { 0 },
            self.log_format
        )
    }
}

/// A "Rendszer-TMP" példány helye.
pub fn system_path() -> PathBuf {
    std::env::temp_dir().join("a_t_i").join(SETTINGS_FILE)
}

/// A program melletti példány helye (ha az exe útvonala nem kérdezhető le: az aktuális mappa).
pub fn local_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(SETTINGS_FILE)))
        .unwrap_or_else(|| PathBuf::from(SETTINGS_FILE))
}

fn write_file(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
    }
    std::fs::write(path, text).map_err(|e| format!("{}: {}", path.display(), e))
}

/// Betöltés + szinkron: a rendszer-TMP az elsődleges, utána a program melletti, végül az alapértelmezés.
/// Mindkét helyre kiírja az érvényes állapotot (klónozás). A visszatérés: beállítások + hibaüzenetek.
pub fn load_and_sync(sys: &Path, local: &Path, version: &str) -> (Settings, Vec<String>) {
    let from_sys = std::fs::read_to_string(sys)
        .ok()
        .map(|t| Settings::parse(&t));
    let from_local = std::fs::read_to_string(local)
        .ok()
        .map(|t| Settings::parse(&t));
    let settings = from_sys.or(from_local).unwrap_or_default();
    let errors = save(sys, local, &settings, version);
    (settings, errors)
}

/// Mentés mindkét helyre; a hibákat (pl. csak olvasható mappa) visszaadja, de nem áll le.
pub fn save(sys: &Path, local: &Path, s: &Settings, version: &str) -> Vec<String> {
    let text = s.to_text(version);
    let mut errors = Vec::new();
    for p in [sys, local] {
        if let Err(e) = write_file(p, &text) {
            errors.push(format!("A beállítás nem menthető: {}", e));
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("a_t_i_test_{}_{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn parse_and_roundtrip() {
        let s = Settings::parse("# x\nskin = Custom\nall_logs=1\nlog_format=2\nrandom=5\n");
        assert_eq!(s.skin, "custom");
        assert!(s.all_logs);
        assert_eq!(s.log_format, 2);
        assert_eq!(Settings::parse(&s.to_text("0.11.0")), s);
    }

    #[test]
    fn invalid_values_fall_back() {
        let s = Settings::parse("skin=pink\nlog_format=9\n");
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn system_copy_wins_and_is_cloned_next_to_exe() {
        let d = tmpdir("sync1");
        let (sys, local) = (d.join("tmp/settings.inf"), d.join("exe/settings.inf"));
        std::fs::create_dir_all(sys.parent().unwrap()).unwrap();
        std::fs::create_dir_all(local.parent().unwrap()).unwrap();
        std::fs::write(&sys, "skin=light\n").unwrap();
        std::fs::write(&local, "skin=custom\n").unwrap();
        let (s, errs) = load_and_sync(&sys, &local, "t");
        assert!(errs.is_empty());
        assert_eq!(s.skin, "light");
        assert_eq!(
            Settings::parse(&std::fs::read_to_string(&local).unwrap()).skin,
            "light"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn restores_from_local_and_creates_both() {
        let d = tmpdir("sync2");
        let (sys, local) = (d.join("tmp/settings.inf"), d.join("exe/settings.inf"));
        std::fs::create_dir_all(local.parent().unwrap()).unwrap();
        std::fs::write(&local, "skin=custom\n").unwrap();
        let (s, _) = load_and_sync(&sys, &local, "t");
        assert_eq!(s.skin, "custom");
        assert!(sys.exists());
        // semmi sincs: alapértelmezés, és mindkettő létrejön
        let d2 = tmpdir("sync3");
        let (sys2, local2) = (d2.join("a/settings.inf"), d2.join("b/settings.inf"));
        let (s2, e2) = load_and_sync(&sys2, &local2, "t");
        assert_eq!(s2, Settings::default());
        assert!(e2.is_empty() && sys2.exists() && local2.exists());
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&d2);
    }
}
