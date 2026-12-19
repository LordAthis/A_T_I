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

/// Windowson a `SetErrorMode` letiltja a "Alkalmazáshiba" párbeszédablakot az ablakkezelő
/// (gyermek)folyamatban: az összeomlást a szülő folyamat kezeli és érthetően jelzi.
#[cfg(windows)]
fn suppress_crash_dialog() {
    extern "system" {
        fn SetErrorMode(mode: u32) -> u32;
    }
    // SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX
    unsafe {
        SetErrorMode(0x0001 | 0x0002);
    }
}

#[cfg(not(windows))]
fn suppress_crash_dialog() {}

/// Windowson a grafikus felület külön folyamatban indul. A régi gépeken / driverekkel (pl. Windows 7,
/// hiányzó OpenGL 2.0) az ablak-létrehozás natív szinten összeomolhat (null függvénymutató), amit
/// programon belül nem lehet elkapni. Ilyenkor a szülő folyamat szöveges módra vált és tájékoztat.
fn run_gui_supervised(args: &[String]) -> Option<eframe::Result<()>> {
    let child_mode = args.iter().any(|a| a == "--gui-child");
    if child_mode {
        suppress_crash_dialog();
        return None; // a gyermek simán indítja a GUI-t
    }
    if !cfg!(windows) || std::env::var("A_T_I_NO_SUPERVISOR").is_ok() {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let status = std::process::Command::new(exe)
        .arg("--gui-child")
        .status()
        .ok()?;
    if status.success() {
        return Some(Ok(()));
    }
    let msg = format!(
        "A grafikus felület összeomlott (kilépési kód: {:?}). Valószínű ok: a videódriver nem támogat OpenGL 2.0-t.",
        status.code()
    );
    eprintln!("{}", msg);
    log_error_to_file(&msg);
    eprintln!("\nMegoldások:");
    eprintln!(
        " 1) Frissítsd a videókártya-drivert (a Windows alap VGA driver csak OpenGL 1.1-et tud)."
    );
    eprintln!(
        " 2) Szoftveres OpenGL: tegyél a program mellé egy Mesa3D `opengl32.dll` fájlt (llvmpipe)."
    );
    eprintln!(" 3) Szöveges mód: a_t_i --cli  (alább a gép adatai).\n");
    run_cli_mode(&[
        "a_t_i".to_string(),
        "--cli".to_string(),
        "summary".to_string(),
    ]);
    eprintln!("\nNyomj Entert a kilépéshez...");
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    Some(Ok(()))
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
    if let Some(r) = run_gui_supervised(&args) {
        return r;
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
