//! Bảng chẩn đoán bộ nhớ (F12): RAM của tiến trình, kích thước font atlas, số khung hình/giây.

use eframe::egui;

/// RAM của tiến trình, tính bằng byte: (bộ nhớ riêng, working set).
pub fn process_memory() -> Option<(u64, u64)> {
    imp::process_memory()
}

#[cfg(windows)]
mod imp {
    #[repr(C)]
    #[derive(Default)]
    struct ProcessMemoryCountersEx {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
        private_usage: usize,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(
            process: isize,
            counters: *mut ProcessMemoryCountersEx,
            cb: u32,
        ) -> i32;
    }

    pub fn process_memory() -> Option<(u64, u64)> {
        let mut c = ProcessMemoryCountersEx {
            cb: std::mem::size_of::<ProcessMemoryCountersEx>() as u32,
            ..Default::default()
        };
        // SAFETY: `c` là struct hợp lệ đúng kích thước `cb`; handle tiến trình hiện tại không cần đóng.
        let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
        (ok != 0).then_some((c.private_usage as u64, c.working_set_size as u64))
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn process_memory() -> Option<(u64, u64)> {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        let field = |name: &str| -> Option<u64> {
            let line = status.lines().find(|l| l.starts_with(name))?;
            let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
            Some(kb * 1024)
        };
        Some((field("RssAnon:")?, field("VmRSS:")?))
    }
}

#[derive(Default)]
pub struct Diag {
    pub open: bool,
    frames: u32,
    window_start: f64,
    fps: f32,
}

impl Diag {
    pub fn ui(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let now = ctx.input(|i| i.time);
        self.frames += 1;
        if now - self.window_start >= 1.0 {
            self.fps = self.frames as f32 / (now - self.window_start) as f32;
            self.frames = 0;
            self.window_start = now;
        }
        let mb = |b: u64| b as f64 / (1024.0 * 1024.0);
        let mem = match process_memory() {
            Some((private, ws)) => {
                format!(
                    "RAM riêng: {:.0} MB · Working set: {:.0} MB",
                    mb(private),
                    mb(ws)
                )
            }
            None => "RAM: không đọc được".to_owned(),
        };
        let atlas = ctx.fonts(|f| f.font_image_resolution());
        let renderer = if cfg!(feature = "dx") {
            "wgpu (DirectX 12)"
        } else {
            "OpenGL"
        };
        egui::Area::new(egui::Id::unique("diag"))
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-12.0, -52.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.label(egui::RichText::new("Chẩn đoán (F12)").strong());
                    ui.label(mem);
                    ui.label(format!("Font atlas: {} × {}", atlas[0], atlas[1]));
                    ui.label(format!(
                        "Tỉ lệ màn hình: {:.2} · Khung hình/giây: {:.0}",
                        ctx.pixels_per_point(),
                        self.fps
                    ));
                    ui.label(format!("Bộ vẽ: {renderer}"));
                });
            });
        // Cập nhật số liệu mỗi giây, kể cả khi không có thao tác.
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
    }
}
