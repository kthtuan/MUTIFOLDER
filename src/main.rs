//! MUTIFOLDER — trình quản lý thư mục nhiều tab, nhiều pane.

// Ẩn cửa sổ console trên Windows ở bản release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod archive;
mod diag;
mod fs_util;
mod instance;
mod ops;
mod places;
mod search;
mod shell;
mod tab;
mod theme;
mod tree;
mod widgets;

fn main() -> eframe::Result {
    // Đã có cửa sổ đang chạy: gửi thư mục cần mở sang đó rồi thoát.
    let initial = instance::path_from_args();
    if instance::forward_to_running(initial.as_ref()) {
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("MUTIFOLDER")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([640.0, 400.0])
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
                    .unwrap_or_default(),
            ),
        // Không quét toàn bộ font hệ thống để tìm ký tự thiếu: việc quét chặn giao diện
        // và tốn RAM. Font cần thiết được nạp sẵn trong `theme::install_fonts`.
        system_font_fallback: false,
        ..Default::default()
    };
    eframe::run_native(
        "MUTIFOLDER",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, initial)))),
    )
}
