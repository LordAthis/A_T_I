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

fn main() -> eframe::Result<()> {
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
    eframe::run_native(
        "All Tests Informatical Pieces (a_t_i)",
        options,
        Box::new(|_cc| Ok(Box::new(AllTestsApp::default()))),
    )
}
