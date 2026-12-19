use crate::base::APP_VERSION;
use std::fs::{self};
use std::time::{SystemTime, UNIX_EPOCH};

/// Helyes JSON-karakterlánc escape (idézőjel, backslash és vezérlőkarakterek).
pub fn json_escape(input: &str) -> String {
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

/// Riport összeállítása. A `system` sorok (gépadatok) a riport fejlécébe kerülnek.
pub fn build_report(logs: &[String], format: &str, ts: u64, system: &[String]) -> String {
    match format {
        "md" => {
            let mut out = String::from(
                "# All Tests Informatical Pieces (`a_t_i`) - Diagnosztikai Riport\n\n",
            );
            out.push_str(&format!(
                "- **Verzió:** `v{}`\n- **Időbélyeg (UNIX):** `{}`\n\n",
                APP_VERSION, ts
            ));
            if !system.is_empty() {
                out.push_str("## Rendszer\n\n```text\n");
                for line in system {
                    out.push_str(line);
                    out.push('\n');
                }
                out.push_str("```\n\n");
            }
            out.push_str("## Mérési napló\n\n```text\n");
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
            out.push_str(&format!("  \"timestamp\": {},\n  \"system\": [\n", ts));
            for (i, line) in system.iter().enumerate() {
                let comma = if i + 1 < system.len() { "," } else { "" };
                out.push_str(&format!("    \"{}\"{}\n", json_escape(line), comma));
            }
            out.push_str("  ],\n  \"logs\": [\n");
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
            if !system.is_empty() {
                out.push_str("RENDSZER\n--------\n");
                for line in system {
                    out.push_str(line);
                    out.push('\n');
                }
                out.push_str("\nMÉRÉSI NAPLÓ\n------------\n");
            }
            for line in logs {
                out.push_str(line);
                out.push('\n');
            }
            out
        }
    }
}

/// Riport mentése a munkakönyvtárba; a fájl nevét adja vissza.
pub fn export_report(logs: &[String], format: &str, system: &[String]) -> Result<String, String> {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let filename = format!("a_t_i_riport_{}.{}", ts, format);
    fs::write(&filename, build_report(logs, format, ts, system)).map_err(|e| e.to_string())?;
    Ok(filename)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_report_is_valid_and_escaped() {
        let logs = vec!["a \"idézet\"".to_string(), "C:\\x\ttab\r\nsor".to_string()];
        let out = build_report(&logs, "json", 42, &["Gép: X".to_string()]);
        assert!(out.contains("\"timestamp\": 42"));
        assert!(out.contains("a \\\"idézet\\\""));
        assert!(out.contains("C:\\\\x\\ttab\\r\\nsor"));
        assert!(!out.contains('\t'));
        assert_eq!(json_escape("\u{1}"), "\\u0001");
    }

    #[test]
    fn markdown_and_text_reports() {
        let logs = vec!["sor".to_string()];
        assert!(build_report(&logs, "md", 1, &["Gép: X".to_string()]).contains("```text\nsor\n```"));
        assert!(build_report(&logs, "txt", 1, &[]).contains("RIPORT (1)"));
        let md = build_report(&logs, "md", 1, &["Gép: X".to_string()]);
        assert!(md.contains("## Rendszer\n\n```text\nGép: X\n```"));
    }
}
