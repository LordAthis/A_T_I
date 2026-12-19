use crate::base::sensors::*;
use crate::base::state::*;
use crate::base::sys_exec::*;
use crate::base::APP_VERSION;
use crate::cards::*;
use crate::cpu_ram::*;
use crate::optical::*;
use crate::storage::*;
use crate::sysinfo::*;
use std::fs::OpenOptions;
use std::io::Read;
use std::sync::atomic::AtomicBool;
use std::thread;
use std::time::Instant;

pub fn print_cli_help() {
    println!("All Tests Informatical Pieces (a_t_i) v{}", APP_VERSION);
    println!("Használat:");
    println!("  a_t_i                    Grafikus felület (GUI) indítása");
    println!("  a_t_i --cli              Parancssori (CLI) mód indítása");
    println!("  a_t_i -h | -H | -? | -Help | --help   Ezen súgó megjelenítése");
    println!("\nCLI alparancsok:");
    println!("  a_t_i --cli sysinfo      Alaplap, BIOS, CPU, RAM és szenzorok lekérdezése");
    println!(
        "  a_t_i --cli summary      A gép összefoglaló adatai (OS, CPU, RAM, háttértárak, ...)"
    );
    println!(
        "  a_t_i --cli sensors      Hőmérséklet / ventilátor / feszültség / akkumulátor szenzorok"
    );
    println!("  a_t_i --cli smart        S.M.A.R.T. / NVMe egészségi állapot (smartctl, sudo-val)");
    println!("  a_t_i --cli cards        Bővítőkártyák és portok (LPT, COM, SATA/M.2, Optikai NIC) detektálása");
    println!("  a_t_i --cli ram <MB>     RAM bit-minta teszt futtatása (pl. a_t_i --cli ram 512)");
    println!("  a_t_i --cli cpu <MP>     Többmagos CPU/FPU terhelés (pl. a_t_i --cli cpu 10)");
    println!(
        "  a_t_i --cli boot <MEGH>  Boot-szekció (0-19. szektor) olvasása (pl. D vagy /dev/sr0)"
    );
}

pub fn run_cli_mode(args: &[String]) {
    let sub = args.get(2).map(|s| s.as_str()).unwrap_or("");
    match sub {
        "sysinfo" => {
            println!("=== RENDSZER ÉS SZENZOR LEKÉRDEZÉS ===");
            println!("{}", system_info_text());
        }
        "summary" => {
            println!("=== GÉPADATOK ===");
            for l in gather_summary().lines() {
                println!("{}", l);
            }
        }
        "sensors" => {
            println!("=== SZENZOROK ===");
            let list = read_sensors();
            if list.is_empty() {
                println!("Nincs olvasható szenzor. {}", sensor_support_note());
            }
            for r in list {
                println!("{:<14} {:<22} {:>9.2} {}", r.chip, r.label, r.value, r.unit);
            }
            for b in read_batteries() {
                println!(
                    "Akkumulátor {}: {} | töltöttség: {} | kopás: {} | ciklus: {}",
                    b.name,
                    b.status,
                    b.capacity_pct
                        .map(|c| format!("{}%", c))
                        .unwrap_or_else(|| "n/a".into()),
                    b.wear_pct
                        .map(|w| format!("{:.1}%", w))
                        .unwrap_or_else(|| "n/a".into()),
                    b.cycles
                        .map(|c| c.to_string())
                        .unwrap_or_else(|| "n/a".into())
                );
            }
        }
        "smart" => {
            println!("=== S.M.A.R.T. / NVMe ===");
            let state = std::sync::Arc::new(std::sync::Mutex::new(SharedState::default()));
            smart_check(&state);
            let lines: Vec<String> = match state.lock() {
                Ok(s) => s.logs.iter().skip(1).map(|l| l.text.clone()).collect(),
                Err(_) => Vec::new(),
            };
            for l in lines {
                println!("{}", l);
            }
        }
        "cards" => {
            println!("=== BŐVÍTŐKÁRTYÁK ÉS PORTOK ELLENŐRZÉSE ===");
            let avail = detect_expansion_cards();
            let yn = |b: bool| if b { "ELÉRHETŐ" } else { "Nem található" };
            println!("LPT port:            {}", yn(avail.has_lpt));
            println!("COM (Soros) port:    {}", yn(avail.has_com));
            println!("SATA / SAS / M.2:    {}", yn(avail.has_sata_sas_m2));
            println!("Optikai hálózati k.: {}", yn(avail.has_optical_nic));
            for d in avail.details {
                println!("  -> {}", d);
            }
        }
        "ram" => {
            let mb: usize = args.get(3).and_then(|v| v.parse().ok()).unwrap_or(256);
            println!("RAM teszt indítása ({} MB)...", mb);
            let stop = AtomicBool::new(false);
            match ram_pattern_test(mb, &stop, |_| {}) {
                Ok(errors) => println!("RAM teszt kész! Talált hibák: {}", errors),
                Err(e) => println!("HIBA: {}", e),
            }
        }
        "cpu" => {
            let secs: u64 = args.get(3).and_then(|v| v.parse().ok()).unwrap_or(10);
            let threads = thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4);
            println!("CPU teszt indítása ({} szál, {} mp)...", threads, secs);
            let start = Instant::now();
            let mut handles = Vec::new();
            for _ in 0..threads {
                handles.push(thread::spawn(move || {
                    let mut acc = 1.0001_f64;
                    let mut ops = 0u64;
                    while start.elapsed().as_secs() < secs {
                        for _ in 0..100_000 {
                            acc = (acc * 1.000001).sqrt() + 0.5;
                        }
                        ops += 100_000;
                    }
                    if std::hint::black_box(acc).is_nan() {
                        0
                    } else {
                        ops
                    }
                }));
            }
            let total_ops: u64 = handles.into_iter().map(|h| h.join().unwrap_or(0)).sum();
            let mops = (total_ops as f64 / 1_000_000.0) / start.elapsed().as_secs_f64().max(1e-9);
            println!("CPU teszt kész! Teljesítmény: {:.2} MOPS", mops);
        }
        "boot" => {
            let drv = args.get(3).map(|s| s.as_str()).unwrap_or("D");
            let raw = resolve_raw_device_path(drv);
            println!("Boot szekció olvasása: {}", raw);
            match OpenOptions::new().read(true).open(&raw) {
                Ok(mut dev) => {
                    let mut boot_area = vec![0u8; 20 * SECTOR_SIZE];
                    if dev.read_exact(&mut boot_area).is_ok() {
                        if let Some(info) = analyze_boot_area(&boot_area) {
                            println!("{}", format_boot_info(&info));
                        }
                    } else {
                        println!("HIBA: Nem olvasható a boot szekció!");
                    }
                }
                Err(e) => println!(
                    "HIBA: Nem nyitható meg az eszköz ({}) - futtasd rendszergazdaként/sudo-val!",
                    e
                ),
            }
        }
        _ => {
            println!("Hiányzó vagy ismeretlen CLI parancs!\n");
            print_cli_help();
        }
    }
}
