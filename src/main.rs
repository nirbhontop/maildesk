#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Maildesk")
            .with_app_id("maildesk")
            .with_inner_size([1360.0, 880.0])
            .with_min_inner_size([1040.0, 680.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Maildesk",
        options,
        Box::new(|cc| Ok(Box::new(maildesk::app::App::new(cc)))),
    )
}
