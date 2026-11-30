#![forbid(unsafe_code)]

mod audio;
mod faceplate;
mod gps;
mod guide;
mod legacy;
mod network;
mod protocol;
mod radio;
mod speech;
mod station;
mod tour;
mod ui;

use eframe::egui;
use station::Station;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut locked = None;
    let mut smoke = false;
    while let Some(option) = args.next() {
        match option.as_str() {
            "--help" | "-h" => {
                println!(
                    "VHF-Sim · Maritime radio trainer\n\nUsage: vhf-sim [--mmsi NNNNNNNNN] [--smoke-test]\n\n--mmsi        Lock the vessel identity for this session\n--smoke-test  Render the desktop and exit"
                );
                return Ok(());
            }
            "--version" | "-V" => {
                println!("vhf-sim {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--mmsi" => {
                let value = args.next().ok_or("--mmsi requires nine digits")?;
                if !radio::identity(&value) || value.starts_with('0') {
                    return Err("Invalid ship MMSI".into());
                }
                locked = Some(value);
            }
            "--smoke-test" => smoke = true,
            _ => return Err(format!("Unknown option {option}").into()),
        }
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1020.0, 500.0])
        .with_min_inner_size([510.0, 320.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../data/icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        persist_window: !smoke,
        ..Default::default()
    };
    eframe::run_native(
        "VHF-Sim",
        options,
        Box::new(move |cc| {
            ui::style(&cc.egui_ctx);
            let settings = cc
                .storage
                .and_then(|s| eframe::get_value(s, "station"))
                .or_else(legacy::previous_settings)
                .unwrap_or_default();
            Ok(Box::new(Station::new(settings, locked, smoke)))
        }),
    )?;
    Ok(())
}

#[cfg(test)]
mod regression;
