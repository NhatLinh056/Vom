#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod core;
mod bridge;
mod google;
mod live;
mod net;
mod platform;
mod store;
mod ui;
mod update;

fn main() -> eframe::Result {
    // `vom --shot DIR` draws every screen with made-up data and saves pictures of them.
    let args: Vec<String> = std::env::args().collect();
    let demo = args.iter().position(|a| a == "--shot").and_then(|i| args.get(i + 1)).map(std::path::PathBuf::from);
    if demo.is_none() && !platform::single_instance() {
        return Ok(());
    }
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default();
    let view = egui::ViewportBuilder::default()
        .with_title("Vòm")
        .with_inner_size(ui::WINDOW)
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_always_on_top()
        .with_taskbar(false)
        .with_active(false)
        .with_drag_and_drop(true)
        .with_icon(icon);
    #[cfg(windows)]
    if demo.is_none() && !args.iter().any(|a| a == "--gl") && platform::run::run(&view) {
        return Ok(());
    }
    // On Windows the app itself waits for the screen (`Window::next_frame`); waiting twice would halve the rate.
    let opts = eframe::NativeOptions { viewport: view, vsync: cfg!(not(windows)), ..Default::default() };
    eframe::run_native("vom", opts, Box::new(|cc| Ok(Box::new(ui::App::hosted(cc, demo)))))
}
