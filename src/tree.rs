//! Cây thư mục bên trái, nạp lười (chỉ đọc thư mục con khi mở nhánh).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui;

use crate::fs_util;
use crate::places::Places;
use crate::theme;
use crate::widgets::{self, Icon};

#[derive(Default)]
pub struct SidebarOutput {
    /// Mở thư mục trong tab hiện tại.
    pub navigate: Option<PathBuf>,
    /// Mở thư mục trong tab mới (chuột giữa hoặc menu).
    pub new_tab: Option<PathBuf>,
}

/// Menu chuột phải chung: Mở trong tab mới, Ghim / Bỏ ghim.
fn pin_menu(resp: egui::Response, path: &Path, places: &mut Places, out: &mut SidebarOutput) {
    resp.context_menu(|ui| {
        ui.set_min_width(190.0);
        if ui.button("Mở trong tab mới").clicked() {
            out.new_tab = Some(path.to_path_buf());
            ui.close();
        }
        let label = if places.is_pinned(path) {
            "Bỏ ghim"
        } else {
            "Ghim vào Truy cập nhanh"
        };
        if ui.button(label).clicked() {
            places.toggle(path.to_path_buf());
            ui.close();
        }
    });
}

#[derive(Default)]
pub struct FolderTree {
    cache: HashMap<PathBuf, Vec<PathBuf>>,
    /// Dữ liệu thanh bên chỉ tính lại khi cần, không đọc ổ đĩa ở mỗi khung hình.
    places: Option<PlacesCache>,
}

struct PlacesCache {
    revision: u64,
    roots: Vec<PathBuf>,
    quick: Vec<(&'static str, PathBuf)>,
    pinned: Vec<(PathBuf, bool)>,
    frequent: Vec<PathBuf>,
}

impl PlacesCache {
    fn build(
        places: &Places,
        roots: Option<Vec<PathBuf>>,
        quick: Option<Vec<(&'static str, PathBuf)>>,
    ) -> Self {
        let roots = roots.unwrap_or_else(fs_util::roots);
        let quick = quick.unwrap_or_else(fs_util::quick_access);
        let exclude: Vec<PathBuf> = quick.iter().map(|(_, p)| p.clone()).collect();
        Self {
            revision: places.revision(),
            pinned: places
                .pinned()
                .iter()
                .map(|p| (p.clone(), p.is_dir()))
                .collect(),
            frequent: places.frequent(5, &exclude),
            roots,
            quick,
        }
    }
}

#[derive(Default)]
struct Snapshot {
    roots: Vec<PathBuf>,
    quick: Vec<(&'static str, PathBuf)>,
    pinned: Vec<(PathBuf, bool)>,
    frequent: Vec<PathBuf>,
}

impl PlacesCache {
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            roots: self.roots.clone(),
            quick: self.quick.clone(),
            pinned: self.pinned.clone(),
            frequent: self.frequent.clone(),
        }
    }
}

impl FolderTree {
    /// Xoá bộ đệm để đọc lại (sau khi tạo/xoá thư mục hoặc đổi cài đặt ẩn).
    pub fn clear(&mut self) {
        self.cache.clear();
        self.places = None;
    }

    fn refresh_places(&mut self, places: &Places) {
        match self.places.take() {
            // Chỉ danh sách ghim / hay mở đổi: giữ ổ đĩa và thư mục truy cập nhanh.
            Some(c) if c.revision != places.revision() => {
                self.places = Some(PlacesCache::build(places, Some(c.roots), Some(c.quick)));
            }
            Some(c) => self.places = Some(c),
            None => self.places = Some(PlacesCache::build(places, None, None)),
        }
    }

    /// Vẽ thanh bên: Đã ghim, Hay mở, Truy cập nhanh, Máy tính.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        current: &Path,
        show_hidden: bool,
        places: &mut Places,
    ) -> SidebarOutput {
        let mut out = SidebarOutput::default();
        let p = theme::current(ui);
        self.refresh_places(places);
        let cached = self
            .places
            .as_ref()
            .map(PlacesCache::snapshot)
            .unwrap_or_default();
        egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            // --- Đã ghim
            section(ui, "ĐÃ GHIM");
            if places.pinned().is_empty() {
                ui.label(
                    egui::RichText::new("Chuột phải vào thư mục → Ghim,\nhoặc bấm Ctrl+D")
                        .small()
                        .color(p.text_weak),
                );
            }
            let pinned = cached.pinned;
            let n = pinned.len();
            for (i, (path, exists)) in pinned.iter().enumerate() {
                let exists = *exists;
                let mut label = fs_util::display_name(path);
                if !exists {
                    label += " (không tồn tại)";
                }
                let resp = widgets::nav_row(ui, Icon::Pinned, &label, current == path);
                if resp.clicked() && exists {
                    out.navigate = Some(path.clone());
                }
                if resp.middle_clicked() && exists {
                    out.new_tab = Some(path.clone());
                }
                resp.on_hover_text(path.to_string_lossy())
                    .context_menu(|ui| {
                        ui.set_min_width(190.0);
                        if exists && ui.button("Mở trong tab mới").clicked() {
                            out.new_tab = Some(path.clone());
                            ui.close();
                        }
                        if i > 0 && ui.button("Chuyển lên").clicked() {
                            places.move_pinned(i, -1);
                            ui.close();
                        }
                        if i + 1 < n && ui.button("Chuyển xuống").clicked() {
                            places.move_pinned(i, 1);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Bỏ ghim").clicked() {
                            places.unpin(path);
                            ui.close();
                        }
                    });
            }

            // --- Hay mở (tự động)
            let quick = cached.quick;
            let frequent = cached.frequent;
            if !frequent.is_empty() {
                ui.add_space(10.0);
                section(ui, "HAY MỞ");
                for path in frequent {
                    let resp = widgets::nav_row(
                        ui,
                        Icon::Folder,
                        &fs_util::display_name(&path),
                        current == path,
                    );
                    if resp.clicked() {
                        out.navigate = Some(path.clone());
                    }
                    if resp.middle_clicked() {
                        out.new_tab = Some(path.clone());
                    }
                    pin_menu(
                        resp.on_hover_text(path.to_string_lossy()),
                        &path,
                        places,
                        &mut out,
                    );
                }
            }

            // --- Truy cập nhanh (thư mục hệ thống)
            ui.add_space(10.0);
            section(ui, "TRUY CẬP NHANH");
            for (label, path) in quick {
                let resp = widgets::nav_row(ui, Icon::Star, label, current == path);
                if resp.clicked() {
                    out.navigate = Some(path.clone());
                }
                if resp.middle_clicked() {
                    out.new_tab = Some(path.clone());
                }
                pin_menu(
                    resp.on_hover_text(path.to_string_lossy()),
                    &path,
                    places,
                    &mut out,
                );
            }

            ui.add_space(10.0);
            section(ui, "MÁY TÍNH");
            for root in cached.roots {
                self.node(ui, &root, current, show_hidden, places, &mut out);
            }
        });
        out
    }

    fn node(
        &mut self,
        ui: &mut egui::Ui,
        path: &Path,
        current: &Path,
        show_hidden: bool,
        places: &mut Places,
        out: &mut SidebarOutput,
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
            Icon::Drive
        } else {
            Icon::Folder
        };
        let label = fs_util::display_name(path);
        let is_current = current == path;
        state
            .show_header(ui, |ui| {
                let resp = widgets::nav_row(ui, icon, &label, is_current);
                if resp.clicked() {
                    out.navigate = Some(path.to_path_buf());
                }
                if resp.middle_clicked() {
                    out.new_tab = Some(path.to_path_buf());
                }
                pin_menu(resp, path, places, out);
            })
            .body(|ui| {
                let children = self
                    .cache
                    .entry(path.to_path_buf())
                    .or_insert_with(|| fs_util::sub_dirs(path, show_hidden))
                    .clone();
                if children.is_empty() {
                    ui.weak("  (trống)");
                }
                for child in children {
                    self.node(ui, &child, current, show_hidden, places, out);
                }
            });
    }
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(title)
            .small()
            .strong()
            .color(crate::theme::current(ui).text_weak),
    );
    ui.add_space(2.0);
}
