use crate::base::state::*;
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
