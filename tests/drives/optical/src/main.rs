use eframe::egui;
use std::env;

mod app;
mod base;
mod boot;
mod cards;
mod cli;
mod cpu_ram;
mod lan;
mod optical;
mod storage;
mod sysinfo;

use crate::app::AllTestsApp;
use crate::base::APP_VERSION;
use crate::cli::{print_cli_help, run_cli_mode};

/// Hibanapló: a panic és az indítási hibák az `a_t_i_error.log` fájlba is bekerülnek,
/// mert fájlkezelőből indítva a konzolüzenet elvész.
fn log_error_to_file(msg: &str) {
    use std::io::Write;
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("a_t_i_error.log")
    {
        let _ = writeln!(f, "[{}] v{} {}", ts, APP_VERSION, msg);
    }
}

fn main() -> eframe::Result<()> {
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("PANIC: {}", info);
        eprintln!("{}", msg);
        log_error_to_file(&msg);
    }));
    let args: Vec<String> = env::args().collect();
    if args.len() > 1 {
        let flag = args[1].to_lowercase();
        if flag == "-h" || flag == "--help" || flag == "-help" || flag == "-?" || flag == "/?" {
            print_cli_help();
            return Ok(());
        }
        if flag == "--cli" || flag == "-cli" {
            run_cli_mode(&args);
            return Ok(());
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1020.0, 700.0])
            .with_title(format!(
                "All Tests Informatical Pieces (a_t_i) v{}",
                APP_VERSION
            )),
        ..Default::default()
    };
    let result = eframe::run_native(
        "All Tests Informatical Pieces (a_t_i)",
        options,
        Box::new(|_cc| Ok(Box::new(AllTestsApp::default()))),
    );
    if let Err(e) = &result {
        let msg = format!("Az ablak nem indítható: {}", e);
        eprintln!("{}", msg);
        log_error_to_file(&msg);
    }
    result
}
