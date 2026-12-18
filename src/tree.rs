//! Cây thư mục bên trái, nạp lười (chỉ đọc thư mục con khi mở nhánh).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui;

use crate::fs_util;

#[derive(Default)]
pub struct FolderTree {
    cache: HashMap<PathBuf, Vec<PathBuf>>,
}

impl FolderTree {
    /// Xoá bộ đệm để đọc lại (sau khi tạo/xoá thư mục hoặc đổi cài đặt ẩn).
    pub fn clear(&mut self) {
        self.cache.clear();
    }

    /// Vẽ cây. Trả về thư mục người dùng vừa bấm (nếu có).
    pub fn ui(&mut self, ui: &mut egui::Ui, current: &Path, show_hidden: bool) -> Option<PathBuf> {
        let mut clicked = None;
        egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            ui.strong("Truy cập nhanh");
            for (label, path) in fs_util::quick_access() {
                let resp = ui.selectable_label(current == path, format!("⭐ {label}"));
                if resp.clicked() {
                    clicked = Some(path.clone());
                }
                resp.on_hover_text(path.to_string_lossy());
            }
            ui.separator();
            ui.strong("Máy tính");
            for root in fs_util::roots() {
                self.node(ui, &root, current, show_hidden, &mut clicked);
            }
        });
        clicked
    }

    fn node(
        &mut self,
        ui: &mut egui::Ui,
        path: &Path,
        current: &Path,
        show_hidden: bool,
        clicked: &mut Option<PathBuf>,
    ) {
        let id = ui.make_persistent_id(("tree", path));
        // Tự mở các nhánh là tổ tiên của thư mục đang xem.
        let default_open = current.starts_with(path) && current != path;
        let state = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            id,
            default_open,
        );
        let icon = if path.parent().is_none() {
            "💽"
        } else {
            "📁"
        };
        let label = format!("{icon} {}", fs_util::display_name(path));
        let is_current = current == path;
        state
            .show_header(ui, |ui| {
                if ui.selectable_label(is_current, label).clicked() {
                    *clicked = Some(path.to_path_buf());
                }
            })
            .body(|ui| {
                let children = self
                    .cache
                    .entry(path.to_path_buf())
                    .or_insert_with(|| fs_util::sub_dirs(path, show_hidden))
                    .clone();
                if children.is_empty() {
                    ui.weak("(trống)");
                }
                for child in children {
                    self.node(ui, &child, current, show_hidden, clicked);
                }
            });
    }
}
