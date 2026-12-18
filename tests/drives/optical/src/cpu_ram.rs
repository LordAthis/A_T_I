use crate::base::state::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// RAM bit-minta teszt (GUI és CLI közös)
// ---------------------------------------------------------------------------

pub fn ram_pattern_test(
    mb: usize,
    stop: &AtomicBool,
    mut progress: impl FnMut(f32),
) -> Result<u64, String> {
    let len = mb
        .checked_mul(1024 * 1024)
        .ok_or_else(|| "Túl nagy méret".to_string())?;
    let mut mem: Vec<u8> = Vec::new();
    mem.try_reserve_exact(len)
        .map_err(|e| format!("Nem foglalható le {} MB memória: {}", mb, e))?;
    mem.resize(len, 0);
    let patterns = [0x00u8, 0xFF, 0xAA, 0x55];
    let mut errors = 0u64;
    for (idx, &pat) in patterns.iter().enumerate() {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        mem.fill(pat);
        // Nélküle a fordító a fill+összehasonlítást "mindig igaz"-ra optimalizálná.
        std::hint::black_box(&mut mem);
        errors += mem.iter().filter(|&&b| b != pat).count() as u64;
        progress((idx + 1) as f32 / patterns.len() as f32);
    }
    Ok(errors)
}

// ---------------------------------------------------------------------------
// CPU / FPU terhelés
// ---------------------------------------------------------------------------

pub fn cpu_stress_test(state: &Arc<Mutex<SharedState>>, stop: &Arc<AtomicBool>, secs: u64) {
    let threads = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let total_ops = Arc::new(Mutex::new(0u64));
    let mut handles = Vec::new();
    let start = Instant::now();
    for _ in 0..threads {
        let stop_t = Arc::clone(&stop);
        let ops_t = Arc::clone(&total_ops);
        handles.push(thread::spawn(move || {
            let mut local_ops = 0u64;
            let mut acc = 1.0001_f64;
            while start.elapsed().as_secs() < secs && !stop_t.load(Ordering::SeqCst) {
                for _ in 0..100_000 {
                    acc = (acc * 1.000001).sqrt() + 0.5;
                }
                local_ops += 100_000;
            }
            if !acc.is_nan() {
                *ops_t.lock().unwrap() += local_ops;
            }
        }));
    }
    while start.elapsed().as_secs() < secs && !stop.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(250));
        if let Ok(mut s) = state.lock() {
            s.progress = (start.elapsed().as_secs_f32() / secs as f32).min(1.0);
        }
    }
    for h in handles {
        let _ = h.join();
    }
    let ops = *total_ops.lock().unwrap();
    let mops = (ops as f64 / 1_000_000.0) / start.elapsed().as_secs_f64();
    log_msg(
        &state,
        format!(
            "CPU TESZT KÉSZ ({} szál) | Teljesítmény: {:.2} MOPS",
            threads, mops
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ram_test_finds_no_errors_and_honours_stop() {
        let stop = AtomicBool::new(false);
        assert_eq!(ram_pattern_test(1, &stop, |_| {}), Ok(0));
        stop.store(true, Ordering::SeqCst);
        let mut calls = 0;
        assert_eq!(ram_pattern_test(1, &stop, |_| calls += 1), Ok(0));
        assert_eq!(calls, 0);
    }
}
