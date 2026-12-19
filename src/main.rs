//! MUTIFOLDER — trình quản lý thư mục nhiều tab, nhiều pane.

// Ẩn cửa sổ console trên Windows ở bản release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod diag;
mod fs_util;
mod ops;
mod places;
mod tab;
mod theme;
mod tree;
mod widgets;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("MUTIFOLDER")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([640.0, 400.0]),
        #[cfg(feature = "dx")]
        renderer: eframe::Renderer::Wgpu,
        #[cfg(not(feature = "dx"))]
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "MUTIFOLDER",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
