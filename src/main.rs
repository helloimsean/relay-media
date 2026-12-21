#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod converter;
mod crop;
mod downloader;
mod library;
mod playback;
mod preview;
mod runner;
mod settings;
#[cfg(windows)]
mod shortcut;
mod tiktok;
mod ui;
#[cfg(windows)]
mod update;
#[cfg(windows)]
mod windows;
use eframe::egui;
fn icon() -> egui::IconData {
    let mut rgba = Vec::new();
    for y in 0i32..64 {
        for x in 0i32..64 {
            let dx = (x - 32).abs();
            let mark = (dx < 4 && (13..37).contains(&y))
                || ((28..44).contains(&y) && dx <= 43 - y)
                || ((47..52).contains(&y) && dx < 18);
            rgba.extend_from_slice(if mark {
                &[15, 24, 40, 255]
            } else if (dx - 20).max(0).pow(2) + ((y - 32).abs() - 20).max(0).pow(2) > 144 {
                &[0, 0, 0, 0]
            } else {
                &[96, 225, 193, 255]
            });
        }
    }
    egui::IconData {
        rgba,
        width: 64,
        height: 64,
    }
}
fn main() -> eframe::Result {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let _enter = runtime.enter();
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([960., 660.])
        .with_min_inner_size([720., 540.])
        .with_icon(icon())
        .with_drag_and_drop(true);
    eframe::run_native(
        "Relay Media",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(ui::App::new(cc.egui_ctx.clone())))),
    )
}
#[cfg(test)]
mod tests;
