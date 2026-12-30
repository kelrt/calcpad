mod app;
mod config;
mod editor;
mod engine;
mod plugins;
mod rates;
mod settings;
mod sheets;
mod storage;
mod theme;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([920.0, 580.0])
            .with_min_inner_size([420.0, 240.0])
            .with_app_id("calcpad"), // lets you target it in sway: for_window [app_id="calcpad"] ...
        // With vsync, drawing while hidden in sway's scratchpad waits for a frame that never comes,
        // and the app stops reading Wayland events until it is shown again.
        vsync: false,
        ..Default::default()
    };
    eframe::run_native("Calcpad", options, Box::new(|cc| Box::new(app::App::new(&cc.egui_ctx, storage::Dirs::from_env()))))
}
